//! The chat turn as one ordered UI render stream.
//!
//! A model writes prose and json-render spec lines in one text: a line that
//! is a JSON patch (`{"op":…,"path":…}`), or any line inside a ```` ```spec ````
//! fence, is a patch to the turn's canvas; everything else is prose. This is
//! the same split `@json-render/core`'s `createJsonRenderTransform` makes, done
//! here so the wire carries typed UI events (`text-delta`, `data-spec`) and the
//! browser renders patches as they land.
use serde_json::{Value, json};

const FENCE_OPEN: &str = "```spec";
const FENCE_CLOSE: &str = "```";

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RenderEvent {
    Text(String),
    Patch(Value),
}

/// Incremental splitter: feed text deltas in order, then `flush` at the end.
#[derive(Default)]
pub(crate) struct RenderCompiler {
    line: String,
    buffering: bool,
    in_fence: bool,
}

/// A spec-stream line: a JSON object with an `op` and a `path`.
pub(crate) fn parse_patch(line: &str) -> Option<Value> {
    let trimmed = line.trim();
    if !trimmed.starts_with('{') {
        return None;
    }
    let patch: Value = serde_json::from_str(trimmed).ok()?;
    let op = patch.get("op")?;
    let truthy = match op {
        Value::Null | Value::Bool(false) => false,
        Value::String(text) => !text.is_empty(),
        _ => true,
    };
    (truthy && patch.get("path").is_some()).then_some(patch)
}

impl RenderCompiler {
    pub(crate) fn feed(&mut self, delta: &str) -> Vec<RenderEvent> {
        let mut out = Vec::new();
        for ch in delta.chars() {
            if ch == '\n' {
                if self.buffering {
                    let line = std::mem::take(&mut self.line);
                    self.buffering = false;
                    self.complete_line(&line, &mut out);
                } else if !self.in_fence {
                    push_text(&mut out, "\n");
                }
            } else if self.line.is_empty() && !self.buffering {
                if self.in_fence || ch == '{' || ch == '`' {
                    self.buffering = true;
                    self.line.push(ch);
                } else {
                    let mut buf = [0u8; 4];
                    push_text(&mut out, ch.encode_utf8(&mut buf));
                }
            } else if self.buffering {
                self.line.push(ch);
            } else {
                let mut buf = [0u8; 4];
                push_text(&mut out, ch.encode_utf8(&mut buf));
            }
        }
        out
    }

    pub(crate) fn flush(&mut self) -> Vec<RenderEvent> {
        let mut out = Vec::new();
        if self.line.is_empty() {
            return out;
        }
        let line = std::mem::take(&mut self.line);
        self.buffering = false;
        let trimmed = line.trim();
        if self.in_fence {
            if let Some(patch) = parse_patch(trimmed).filter(|_| !trimmed.is_empty()) {
                out.push(RenderEvent::Patch(patch));
            }
            return out;
        }
        match parse_patch(trimmed) {
            Some(patch) if !trimmed.is_empty() => out.push(RenderEvent::Patch(patch)),
            _ => push_text(&mut out, &line),
        }
        out
    }

    fn complete_line(&mut self, line: &str, out: &mut Vec<RenderEvent>) {
        let trimmed = line.trim();
        if !self.in_fence && trimmed.starts_with(FENCE_OPEN) {
            self.in_fence = true;
            return;
        }
        if self.in_fence && trimmed == FENCE_CLOSE {
            self.in_fence = false;
            return;
        }
        if self.in_fence {
            if let Some(patch) = parse_patch(trimmed) {
                out.push(RenderEvent::Patch(patch));
            }
            return;
        }
        if trimmed.is_empty() {
            push_text(out, "\n");
            return;
        }
        match parse_patch(trimmed) {
            Some(patch) => out.push(RenderEvent::Patch(patch)),
            None => {
                push_text(out, line);
                push_text(out, "\n");
            }
        }
    }
}

fn push_text(out: &mut Vec<RenderEvent>, text: &str) {
    if let Some(RenderEvent::Text(last)) = out.last_mut() {
        last.push_str(text);
    } else {
        out.push(RenderEvent::Text(text.to_owned()));
    }
}

/// The whole of one text, split: its prose and its patches in order.
pub(crate) fn split_all(text: &str) -> (String, Vec<Value>) {
    let mut compiler = RenderCompiler::default();
    let mut events = compiler.feed(text);
    events.extend(compiler.flush());
    let mut prose = String::new();
    let mut patches = Vec::new();
    for event in events {
        match event {
            RenderEvent::Text(text) => prose.push_str(&text),
            RenderEvent::Patch(patch) => patches.push(patch),
        }
    }
    (prose, patches)
}

/// Apply spec-stream patches (`add`/`replace`/`remove` by JSON pointer) to a
/// `{root, elements}` spec, the way json-render builds the canvas from parts.
pub(crate) fn spec_from_patches(patches: &[Value]) -> Option<Value> {
    if patches.is_empty() {
        return None;
    }
    let mut spec = json!({ "root": "", "elements": {} });
    for patch in patches {
        let (Some(op), Some(path)) = (patch["op"].as_str(), patch["path"].as_str()) else {
            continue;
        };
        let value = patch.get("value").cloned().unwrap_or(Value::Null);
        apply(&mut spec, op, path, value);
    }
    Some(spec)
}

fn apply(root: &mut Value, op: &str, path: &str, value: Value) {
    let segments: Vec<String> = path
        .split('/')
        .skip(1)
        .map(|segment| segment.replace("~1", "/").replace("~0", "~"))
        .collect();
    let Some((last, parents)) = segments.split_last() else {
        if matches!(op, "add" | "replace") {
            *root = value;
        }
        return;
    };
    let mut node = root;
    for segment in parents {
        if !node.is_object() && !node.is_array() {
            *node = json!({});
        }
        node = match node {
            Value::Object(map) => map.entry(segment.clone()).or_insert_with(|| json!({})),
            Value::Array(items) => match segment.parse::<usize>().ok().filter(|index| *index < items.len()) {
                Some(index) => &mut items[index],
                None => return,
            },
            _ => return,
        };
    }
    match (op, node) {
        ("add" | "replace", Value::Object(map)) => {
            map.insert(last.clone(), value);
        }
        ("add", Value::Array(items)) if last == "-" => items.push(value),
        ("add", Value::Array(items)) => {
            if let Some(index) = last.parse::<usize>().ok().filter(|index| *index <= items.len()) {
                items.insert(index, value);
            }
        }
        ("replace", Value::Array(items)) => {
            if let Some(slot) = last.parse::<usize>().ok().and_then(|index| items.get_mut(index)) {
                *slot = value;
            }
        }
        ("remove", Value::Object(map)) => {
            map.remove(last);
        }
        ("remove", Value::Array(items)) => {
            if let Some(index) = last.parse::<usize>().ok().filter(|index| *index < items.len()) {
                items.remove(index);
            }
        }
        _ => {}
    }
}

/// Component types a spec uses.
pub(crate) fn component_types(spec: &Value) -> std::collections::BTreeSet<String> {
    spec["elements"]
        .as_object()
        .into_iter()
        .flat_map(|elements| elements.values())
        .filter_map(|element| element["type"].as_str().map(str::to_owned))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prose_and_patches_split_across_deltas() {
        let mut compiler = RenderCompiler::default();
        let mut events = Vec::new();
        for delta in ["Here is", " a card:\n{\"op\":\"add\",\"pa", "th\":\"/root\",\"value\":\"c\"}\nDone"] {
            events.extend(compiler.feed(delta));
        }
        events.extend(compiler.flush());
        let prose: String = events.iter().filter_map(|e| match e { RenderEvent::Text(t) => Some(t.as_str()), _ => None }).collect();
        assert_eq!(prose, "Here is a card:\nDone");
        assert!(events.contains(&RenderEvent::Patch(json!({"op":"add","path":"/root","value":"c"}))));
    }

    #[test]
    fn fenced_spec_builds_a_canvas() {
        let text = "Look:\n```spec\n{\"op\":\"add\",\"path\":\"/root\",\"value\":\"a\"}\n{\"op\":\"add\",\"path\":\"/elements/a\",\"value\":{\"type\":\"Card\",\"props\":{},\"children\":[]}}\n```\nok";
        let (prose, patches) = split_all(text);
        assert_eq!(prose, "Look:\nok");
        let spec = spec_from_patches(&patches).unwrap();
        assert_eq!(spec["root"], "a");
        assert_eq!(component_types(&spec).into_iter().collect::<Vec<_>>(), vec!["Card".to_owned()]);
    }

    #[test]
    fn a_brace_that_is_not_a_patch_stays_prose() {
        let (prose, patches) = split_all("{not json}\nok");
        assert_eq!(prose, "{not json}\nok");
        assert!(patches.is_empty());
    }
}
