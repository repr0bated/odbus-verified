//! Preserve declared JSON integers after protobuf Value decodes them as f64.
//! Opaque JSON and declared floating-point numbers keep their original shape.
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;

pub(crate) fn normalize_declared_integers(schema: &Value, input: &mut Value) -> Result<()> {
    visit(schema, schema, input, 0)
}
/// Arguments that crossed a protobuf `Value` (the browser door) carry every number as a
/// double, so a declared integer such as `limit: 500` arrives as `500.0` and no typed input
/// accepts it. Give declared integer fields their integer shape back before any digest,
/// validation or typed decode sees the arguments. A value that cannot be an exact integer is
/// left as sent, and the method's input contract refuses it.
pub(crate) fn restore_declared_integers(declaration: &op_state_store::MethodDecl, args: Value) -> Value {
    let Ok(schema) = serde_json::to_value(&declaration.args) else {
        return args;
    };
    let mut restored = args.clone();
    match normalize_declared_integers(&schema, &mut restored) {
        Ok(()) => restored,
        Err(_) => args,
    }
}

fn visit(root: &Value, schema: &Value, input: &mut Value, depth: usize) -> Result<()> {
    ensure!(
        depth <= 128,
        "integer argument schema nesting exceeds limit"
    );
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        let pointer = reference
            .strip_prefix('#')
            .context("external argument schema reference is unsupported")?;
        let referred = root
            .pointer(pointer)
            .context("argument schema reference is missing")?;
        visit(root, referred, input, depth + 1)?;
    }
    for keyword in ["anyOf", "oneOf"] {
        if let Some(branches) = schema.get(keyword).and_then(Value::as_array) {
            let mut matching = Vec::new();
            for branch in branches {
                let mut contract = branch.clone();
                if let Some(object) = contract.as_object_mut() {
                    for definitions in ["$defs", "definitions"] {
                        if let Some(value) = root.get(definitions) {
                            object.entry(definitions).or_insert_with(|| value.clone());
                        }
                    }
                }
                if jsonschema::Validator::new(&contract)?.is_valid(input) {
                    matching.push(branch);
                }
            }
            // Do not decide an ambiguous union's numeric representation.
            if matching.len() == 1 {
                visit(root, matching[0], input, depth + 1)?;
            }
        }
    }
    if let Some(branches) = schema.get("allOf").and_then(Value::as_array) {
        for branch in branches {
            visit(root, branch, input, depth + 1)?;
        }
    }
    let integer = match schema.get("type") {
        Some(Value::String(kind)) => kind == "integer",
        Some(Value::Array(kinds)) => {
            kinds.iter().any(|kind| kind == "integer")
                && kinds.iter().all(|kind| kind == "integer" || kind == "null")
        }
        _ => false,
    };
    if integer
        && let Value::Number(number) = input
        && number.is_f64()
    {
        let value = number.as_f64().context("invalid numeric argument")?;
        ensure!(
            value.is_finite() && value.fract() == 0.0,
            "declared integer argument is not integral"
        );
        // Protobuf Value transports every JSON number as a double.
        // Outside the exact IEEE-754 integer range, the caller's
        // integer has already been rounded and cannot be recovered.
        ensure!(
            value.abs() <= 9_007_199_254_740_991.0,
            "declared integer argument cannot be represented exactly by the transport"
        );
        // Exclusive upper limits prevent Rust's saturating float cast
        // from accepting 2^64 or rounding it to u64::MAX.
        if (0.0..18_446_744_073_709_551_616.0).contains(&value) {
            *number = (value as u64).into();
        } else if (-9_223_372_036_854_775_808.0..0.0).contains(&value) {
            *number = (value as i64).into();
        } else {
            bail!("declared integer argument exceeds supported integer range");
        }
    }
    match input {
        Value::Object(object) => {
            for (key, value) in object {
                let field = schema
                    .get("properties")
                    .and_then(|fields| fields.get(key))
                    .or_else(|| {
                        schema
                            .get("additionalProperties")
                            .filter(|extra| extra.is_object())
                    });
                if let Some(field) = field {
                    visit(root, field, value, depth + 1)?;
                }
            }
        }
        Value::Array(array) => {
            for (index, value) in array.iter_mut().enumerate() {
                let item = schema
                    .get("prefixItems")
                    .and_then(Value::as_array)
                    .and_then(|items| items.get(index))
                    .or_else(|| schema.get("items").filter(|items| items.is_object()));
                if let Some(item) = item {
                    visit(root, item, value, depth + 1)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn nullable_nested_and_referenced_integers_preserve_exact_integer_shape() {
        let schema = json!({"type":"object", "$defs":{"counter":{"type":"integer","minimum":0}},
            "properties":{"limit":{"anyOf":[{"$ref":"#/$defs/counter"},{"type":"null"}]},
                "items":{"type":"array","items":{"type":"object","properties":{"id":{"$ref":"#/$defs/counter"}}}},
                "number":{"type":"number"},"opaque":{} }});
        let mut args =
            json!({"limit":1.0,"items":[{"id":2.0}],"number":3.0,"opaque":{"count":4.0}});
        normalize_declared_integers(&schema, &mut args).unwrap();
        assert_eq!(args["limit"].as_u64(), Some(1));
        assert_eq!(args["items"][0]["id"].as_u64(), Some(2));
        assert!(args["number"].as_number().unwrap().is_f64());
        assert!(args["opaque"]["count"].as_number().unwrap().is_f64());
        let mut null = json!({"limit":null});
        normalize_declared_integers(&schema, &mut null).unwrap();
        assert_eq!(null, json!({"limit":null}));
    }

    #[test]
    fn restored_arguments_decode_into_typed_integer_inputs() {
        // model_registry.list_models as sealed: `limit` is ["integer","null"], format uint32.
        let declaration = op_state_store::MethodDecl {
            name: "list_models".into(),
            args: simd_json::serde::to_owned_value(json!({"type":"object","properties":{
                "provider_id":{"type":["string","null"]},
                "limit":{"type":["integer","null"],"format":"uint32","minimum":0}}}))
            .unwrap(),
            returns: None,
            side_effect: op_state_store::SideEffect::Read,
            idempotent: true,
            required_capability: None,
            subid: "obs.service.model-registry.models.list@v1".into(),
        };
        #[derive(serde::Deserialize)]
        struct Input {
            provider_id: Option<String>,
            limit: Option<u32>,
        }
        let sent = json!({"provider_id":"openrouter","limit":500.0});
        assert!(serde_json::from_value::<Input>(sent.clone()).is_err());
        let restored = restore_declared_integers(&declaration, sent);
        assert_eq!(restored, json!({"provider_id":"openrouter","limit":500}));
        let input: Input = serde_json::from_value(restored).unwrap();
        assert_eq!((input.provider_id.as_deref(), input.limit), (Some("openrouter"), Some(500)));
        // Not an exact integer: left as sent for the input contract to refuse.
        let fractional = json!({"limit":1.5});
        assert_eq!(restore_declared_integers(&declaration, fractional.clone()), fractional);
        // Already integral arguments are unchanged, so restoring twice is a no-op.
        let exact = json!({"limit":500});
        assert_eq!(restore_declared_integers(&declaration, exact.clone()), exact);
    }
    #[test]
    fn integer_boundaries_are_checked_and_native_u64_is_never_rounded() {
        let schema = json!({"type":"integer"});
        let mut exact = json!(u64::MAX);
        normalize_declared_integers(&schema, &mut exact).unwrap();
        assert_eq!(exact.as_u64(), Some(u64::MAX));
        let mut min = json!(-9_223_372_036_854_775_808.0);
        assert!(normalize_declared_integers(&schema, &mut min).is_err());
        for mut invalid in [
            json!(9_007_199_254_740_992.0),
            json!(18_446_744_073_709_551_616.0),
            json!(1.5),
        ] {
            assert!(normalize_declared_integers(&schema, &mut invalid).is_err());
        }
    }
}
