use serde_json::json;

use crate::chunk::{FinishReason, KnownChunk, UIMessageChunk};
use crate::message::{PartState, ToolState, UIMessagePart};
use crate::reader::{read_ui_message_stream, read_ui_message_stream_json};
use crate::sse;
use crate::writer::UIMessageStreamWriter;

fn chunk(v: serde_json::Value) -> UIMessageChunk {
    UIMessageChunk::from_value(v).expect("valid chunk")
}

#[test]
fn chunks_round_trip_the_typescript_wire_format() {
    let wire = [
        json!({"type":"start","messageId":"m1"}),
        json!({"type":"start-step"}),
        json!({"type":"text-start","id":"t1"}),
        json!({"type":"text-delta","id":"t1","delta":"Hi"}),
        json!({"type":"text-end","id":"t1"}),
        json!({"type":"tool-input-available","toolCallId":"c1","toolName":"weather","input":{"city":"Paris"},"dynamic":true}),
        json!({"type":"tool-output-available","toolCallId":"c1","output":{"temp":20}}),
        json!({"type":"data-spec","id":"s1","data":{"type":"flat","spec":{"root":"a"}}}),
        json!({"type":"finish-step"}),
        json!({"type":"finish","finishReason":"tool-calls"}),
    ];
    for v in wire {
        assert_eq!(chunk(v.clone()).to_value(), v);
    }
}

#[test]
fn unknown_fields_are_ignored_like_loose_objects() {
    let c = chunk(json!({"type":"text-start","id":"t1","extra":1}));
    assert_eq!(c, UIMessageChunk::Known(KnownChunk::TextStart { id: "t1".into(), provider_metadata: None }));
}

#[test]
fn unknown_types_and_empty_data_names_are_rejected() {
    assert!(UIMessageChunk::from_value(json!({"type":"nope"})).is_err());
    assert!(UIMessageChunk::from_value(json!({"type":"data-"})).is_err());
    assert!(UIMessageChunk::from_value(json!({"id":"x"})).is_err());
}

#[test]
fn writer_and_reader_build_the_message_the_client_would() {
    let mut w = UIMessageStreamWriter::new("p");
    w.start(Some("msg".into()), None).start_step();
    w.tool_input("call-1", "fuse.get_catalog", json!({}), true, None);
    w.tool_output("call-1", json!({"views":[]}), true);
    w.text(["Hello, ", "world"]);
    w.data("spec", None, json!({"type":"flat","spec":{"root":"r","elements":{}}}));
    w.finish_step().finish(Some(FinishReason::Stop));

    let out = read_ui_message_stream("ignored", w.chunks().iter().cloned()).unwrap();
    assert_eq!(out.message.id, "msg");
    assert_eq!(out.finish_reason, Some(FinishReason::Stop));
    assert_eq!(out.message.text(), "Hello, world");
    let kinds: Vec<String> = out.message.parts.iter().map(UIMessagePart::kind).collect();
    assert_eq!(kinds, ["step-start", "dynamic-tool", "text", "data-spec"]);
    let UIMessagePart::Tool(tool) = &out.message.parts[1] else { panic!() };
    assert_eq!(tool.state, ToolState::OutputAvailable);
    assert_eq!(out.message.parts[1].to_value()["toolName"], "fuse.get_catalog");
    let UIMessagePart::Text(text) = &out.message.parts[2] else { panic!() };
    assert_eq!(text.state, Some(PartState::Done));
    assert_eq!(out.message.data_parts("spec").count(), 1);
}

#[test]
fn static_tools_are_typed_by_name() {
    let out = read_ui_message_stream_json("m", &[
        json!({"type":"tool-input-available","toolCallId":"c","toolName":"search","input":{"q":"x"}}),
        json!({"type":"tool-output-error","toolCallId":"c","errorText":"boom"}),
    ]).unwrap();
    let v = out.message.parts[0].to_value();
    assert_eq!(v["type"], "tool-search");
    assert_eq!(v["state"], "output-error");
    assert_eq!(v["errorText"], "boom");
    assert!(v.get("toolName").is_none());
}

#[test]
fn out_of_order_chunks_fail_like_the_client() {
    let err = read_ui_message_stream_json("m", &[json!({"type":"text-delta","id":"t","delta":"x"})]).unwrap_err();
    assert_eq!(err.chunk_type, "text-delta");
    assert!(read_ui_message_stream_json("m", &[json!({"type":"text-end","id":"t"})]).is_err());
    assert!(read_ui_message_stream_json("m", &[json!({"type":"tool-output-available","toolCallId":"c","output":1})]).is_err());
    assert!(read_ui_message_stream_json("m", &[json!({"type":"reasoning-delta","id":"r","delta":"x"})]).is_err());
}

#[test]
fn data_parts_with_the_same_id_are_replaced_and_transient_ones_skipped() {
    let out = read_ui_message_stream_json("m", &[
        json!({"type":"data-status","id":"s","data":1}),
        json!({"type":"data-status","id":"s","data":2}),
        json!({"type":"data-status","data":3}),
        json!({"type":"data-status","data":4,"transient":true}),
    ]).unwrap();
    let data: Vec<_> = out.message.data_parts("status").map(|d| d.data.clone()).collect();
    assert_eq!(data, [json!(2), json!(3)]);
    assert_eq!(out.transient.len(), 1);
}

#[test]
fn streamed_tool_input_parses_when_complete() {
    let out = read_ui_message_stream_json("m", &[
        json!({"type":"tool-input-start","toolCallId":"c","toolName":"t","dynamic":true}),
        json!({"type":"tool-input-delta","toolCallId":"c","inputTextDelta":"{\"a\":"}),
        json!({"type":"tool-input-delta","toolCallId":"c","inputTextDelta":"1}"}),
    ]).unwrap();
    let v = out.message.parts[0].to_value();
    assert_eq!(v["state"], "input-streaming");
    assert_eq!(v["input"], json!({"a":1}));
}

#[test]
fn reset_step_drops_the_current_step() {
    let out = read_ui_message_stream_json("m", &[
        json!({"type":"start-step"}),
        json!({"type":"text-start","id":"a"}),
        json!({"type":"text-end","id":"a"}),
        json!({"type":"start-step"}),
        json!({"type":"text-start","id":"b"}),
        json!({"type":"reset-step"}),
    ]).unwrap();
    assert_eq!(out.message.parts.len(), 3);
}

#[test]
fn approvals_follow_the_tool_call() {
    let out = read_ui_message_stream_json("m", &[
        json!({"type":"tool-input-available","toolCallId":"c","toolName":"delete","input":{}}),
        json!({"type":"tool-approval-request","approvalId":"ap","toolCallId":"c"}),
        json!({"type":"tool-approval-response","approvalId":"ap","approved":false}),
        json!({"type":"tool-output-denied","toolCallId":"c"}),
    ]).unwrap();
    let v = out.message.parts[0].to_value();
    assert_eq!(v["state"], "output-denied");
    assert_eq!(v["approval"], json!({"id":"ap","approved":false}));
}

#[test]
fn metadata_merges_and_errors_are_collected() {
    let out = read_ui_message_stream_json("m", &[
        json!({"type":"start","messageMetadata":{"a":1}}),
        json!({"type":"message-metadata","messageMetadata":{"b":2}}),
        json!({"type":"error","errorText":"bad"}),
        json!({"type":"abort"}),
    ]).unwrap();
    assert_eq!(out.message.metadata, Some(json!({"a":1,"b":2})));
    assert_eq!(out.errors, ["bad"]);
    assert!(out.aborted);
}

#[test]
fn sse_matches_json_to_sse_transform_stream() {
    let mut w = UIMessageStreamWriter::new("p");
    w.text(["x"]);
    let body = sse::encode(w.chunks());
    // Framing as JsonToSseTransformStream writes it (key order inside the JSON is not significant).
    let events: Vec<&str> = body.split_inclusive("\n\n").collect();
    assert_eq!(events.len(), 4);
    assert!(events[..3].iter().all(|e| e.starts_with("data: {") && e.ends_with("}\n\n")));
    assert_eq!(events[3], sse::DONE);
    assert!(events[1].contains("\"type\":\"text-delta\"") && events[1].contains("\"delta\":\"x\""));
    assert_eq!(sse::decode(&body).unwrap(), w.into_chunks());
}
