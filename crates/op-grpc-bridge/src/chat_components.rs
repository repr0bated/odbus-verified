//! Catalog check for a chat turn's rendered canvas, and the components a
//! model composes when the canvas uses one the catalog does not have.
//!
//! The catalog is json_render's sealed chat Canvas profile; the browser draws
//! only its components. A turn whose canvas names a component outside it is
//! rejected for that reason (`not_in_catalog`), and that rejection, alone of
//! the rejection reasons, asks the model to define each missing component as
//! a composite: a tree of catalog components (`json_render::pending`). The
//! composites are registered for this identity, flagged pending-review; they
//! never change the sealed catalog (a person promotes through the gallery).
//! The canvas the browser gets is expanded to catalog components only.
use std::collections::{BTreeSet, HashMap};
use std::sync::{LazyLock, Mutex};

use anyhow::{Context, Result, bail, ensure};
use op_plugins::state_plugins::json_render::{
    chat_canvas::{ChatCanvasProfile, ChatCanvasValidator},
    pending::{PENDING_REVIEW_FLAG, PendingComposite, PendingCompositeLayer, admitted_names, validate_expansion},
};
use serde_json::{Map, Value, json};

use crate::ui_render_stream::{component_types, split_all, spec_from_patches};

/// Rejection reason for a canvas component outside the catalog.
pub(crate) const NOT_IN_CATALOG: &str = "not_in_catalog";
/// Pending composites one identity keeps.
const LAYER_LIMIT: usize = 64;
/// Bound on the catalog description given to the model.
const CATALOG_PROMPT_BYTES: usize = 64 * 1024;

/// Pending composites per principal, for this bridge's lifetime.
static LAYERS: LazyLock<Mutex<HashMap<String, PendingCompositeLayer>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(crate) fn layer_for(principal: &str) -> PendingCompositeLayer {
    LAYERS.lock().ok().and_then(|layers| layers.get(principal).cloned()).unwrap_or_default()
}

/// Register composites JEV passed. A name already registered is kept as is.
pub(crate) fn register(principal: &str, composites: Vec<PendingComposite>) -> Result<()> {
    let mut layers = LAYERS.lock().map_err(|_| anyhow::anyhow!("pending composite owner unavailable"))?;
    let layer = layers.entry(principal.to_owned()).or_default();
    for composite in composites {
        if layer.get(&composite.name).is_some() {
            continue;
        }
        ensure!(layer.entries.len() < LAYER_LIMIT, "pending composite limit reached");
        layer.insert(composite)?;
    }
    Ok(())
}

/// The canvas a turn's text renders, if it renders one.
pub(crate) fn turn_spec(text: &str) -> Option<Value> {
    spec_from_patches(&split_all(text).1)
}

/// Component types the canvas uses that neither the catalog nor this
/// identity's pending composites define.
pub(crate) fn missing_types(validator: &ChatCanvasValidator, layer: &PendingCompositeLayer, spec: &Value) -> BTreeSet<String> {
    let sealed = validator.profile().components.iter().map(|component| component.name.clone());
    let admitted = admitted_names(sealed, layer);
    component_types(spec).into_iter().filter(|name| !admitted.contains(name)).collect()
}

/// Whether the canvas uses any pending composite.
pub(crate) fn uses_pending(layer: &PendingCompositeLayer, spec: &Value) -> bool {
    component_types(spec).iter().any(|name| layer.get(name).is_some())
}

/// The model request that defines the missing components.
pub(crate) fn composite_request(profile: &ChatCanvasProfile, missing: &BTreeSet<String>, spec: &Value) -> Value {
    let mut catalog = String::new();
    for component in &profile.components {
        let line = format!("- {}: props {}\n", component.name, compact(&component.props_schema));
        if catalog.len() + line.len() > CATALOG_PROMPT_BYTES {
            catalog.push_str(&format!("- {}\n", component.name));
        } else {
            catalog.push_str(&line);
        }
    }
    let instances: Vec<Value> = spec["elements"]
        .as_object()
        .into_iter()
        .flat_map(|elements| elements.values())
        .filter(|element| element["type"].as_str().is_some_and(|name| missing.contains(name)))
        .take(16)
        .cloned()
        .collect();
    let system = format!(
        "You define reusable UI components for a json-render canvas. Only these catalog components exist, \
each with its props JSON Schema:\n{catalog}\n\
Define each requested component as a composite: a tree of catalog components only. Reply with JSON only, no prose:\n\
{{\"components\":[{{\"name\":\"<requested name>\",\"description\":\"<one line>\",\
\"props_schema\":{{\"type\":\"object\",\"properties\":{{}},\"additionalProperties\":false}},\
\"expansion\":{{\"root\":\"<id>\",\"elements\":{{\"<id>\":{{\"type\":\"<catalog component>\",\"props\":{{}},\"children\":[\"<id>\"]}}}}}}}}]}}\n\
Element ids use letters, digits, '-' and '_'. Inside expansion props, {{\"$prop\":\"<name>\"}} stands for the instance's prop of that name. \
props_schema must describe every prop the instances below use and must set additionalProperties to false. \
Each expansion element's props must satisfy that catalog component's props schema."
    );
    let user = format!(
        "Define these components: {}.\nThey are used like this:\n{}",
        missing.iter().cloned().collect::<Vec<_>>().join(", "),
        compact(&Value::Array(instances))
    );
    json!({
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": user },
        ],
        "max_output_tokens": 4096,
    })
}

fn compact(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

/// The composites in the model's reply: exactly the missing names, each a
/// tree of catalog components (or composites defined in the same reply).
pub(crate) fn parse_composites(
    content: &str,
    principal: &str,
    validator: &ChatCanvasValidator,
    layer: &PendingCompositeLayer,
    missing: &BTreeSet<String>,
) -> Result<Vec<PendingComposite>> {
    let start = content.find('{').context("no component definitions in the reply")?;
    let end = content.rfind('}').context("no component definitions in the reply")?;
    ensure!(end > start, "no component definitions in the reply");
    let reply: Value = serde_json::from_str(&content[start..=end]).context("component definitions are not JSON")?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default();
    let mut composites = Vec::new();
    for item in reply["components"].as_array().context("component definitions absent")? {
        let name = item["name"].as_str().context("component name absent")?;
        if !missing.contains(name) || composites.iter().any(|c: &PendingComposite| c.name == name) {
            continue;
        }
        composites.push(PendingComposite {
            name: name.to_owned(),
            description: item["description"].as_str().unwrap_or_default().chars().take(2000).collect(),
            props_schema: item["props_schema"].clone(),
            slots: vec!["default".to_owned()],
            expansion: item["expansion"].clone(),
            review_flag: PENDING_REVIEW_FLAG.to_owned(),
            created_by_principal: principal.to_owned(),
            created_at_unix: now,
        });
    }
    let defined: BTreeSet<String> = composites.iter().map(|c| c.name.clone()).collect();
    ensure!(defined == *missing, "the model did not define every missing component");
    let mut trial = layer.clone();
    for composite in &composites {
        trial.insert(composite.clone())?;
    }
    let sealed = validator.profile().components.iter().map(|component| component.name.clone());
    let allowed = admitted_names(sealed, &trial);
    for composite in &composites {
        validate_expansion(&composite.expansion, &allowed)?;
    }
    Ok(composites)
}

/// Replace every composite element with its expansion, until only catalog
/// components remain. The instance keeps its id (now its expansion's root),
/// so its parent's children stay valid; its own children join that root.
pub(crate) fn expand(spec: &Value, layer: &PendingCompositeLayer) -> Result<Value> {
    let mut spec = spec.clone();
    for _ in 0..8 {
        let elements = spec["elements"].as_object().context("canvas elements absent")?.clone();
        let composites: Vec<(String, Value, &PendingComposite)> = elements
            .iter()
            .filter_map(|(id, element)| {
                let composite = layer.get(element["type"].as_str()?)?;
                Some((id.clone(), element.clone(), composite))
            })
            .collect();
        if composites.is_empty() {
            return Ok(spec);
        }
        let out = spec["elements"].as_object_mut().context("canvas elements absent")?;
        for (id, instance, composite) in composites {
            out.remove(&id);
            let props = instance.get("props").cloned().unwrap_or_else(|| json!({}));
            let children = instance.get("children").and_then(Value::as_array).cloned().unwrap_or_default();
            let root = composite.expansion["root"].as_str().context("composite expansion root absent")?;
            let rename = |element: &str| -> Result<String> {
                let renamed = if element == root { id.clone() } else { format!("{id}-{element}") };
                ensure!(renamed.len() <= 80, "expanded element id too long");
                Ok(renamed)
            };
            for (element_id, element) in composite.expansion["elements"].as_object().context("composite expansion elements absent")? {
                let mut kids = Vec::new();
                for child in element.get("children").and_then(Value::as_array).into_iter().flatten() {
                    kids.push(Value::String(rename(child.as_str().context("expansion child is not an id")?)?));
                }
                if element_id == root {
                    kids.extend(children.iter().cloned());
                }
                let mut expanded = Map::new();
                expanded.insert("type".into(), element["type"].clone());
                expanded.insert("props".into(), substitute(element.get("props").cloned().unwrap_or_else(|| json!({})), &props));
                if !kids.is_empty() || element.get("children").is_some() {
                    expanded.insert("children".into(), Value::Array(kids));
                }
                let new_id = rename(element_id)?;
                ensure!(!out.contains_key(&new_id), "expanded element id collides");
                out.insert(new_id, Value::Object(expanded));
            }
        }
    }
    bail!("composite expansion is nested too deep")
}

fn substitute(value: Value, props: &Value) -> Value {
    match value {
        Value::Object(object) => {
            if object.len() == 1
                && let Some(name) = object.get("$prop").and_then(Value::as_str)
            {
                return props.get(name).cloned().unwrap_or(Value::Null);
            }
            Value::Object(
                object
                    .into_iter()
                    .map(|(key, value)| (key, substitute(value, props)))
                    .filter(|(_, value)| !value.is_null())
                    .collect(),
            )
        }
        Value::Array(items) => Value::Array(items.into_iter().map(|item| substitute(item, props)).collect()),
        other => other,
    }
}

/// The turn's text with its canvas rewritten as the expanded spec.
pub(crate) fn rewrite_text(text: &str, spec: &Value) -> String {
    let (prose, _) = split_all(text);
    let mut out = prose.trim_end().to_owned();
    out.push_str("\n```spec\n");
    out.push_str(&compact(&json!({ "op": "add", "path": "/root", "value": spec["root"] })));
    out.push('\n');
    for (id, element) in spec["elements"].as_object().into_iter().flatten() {
        let path = format!("/elements/{}", id.replace('~', "~0").replace('/', "~1"));
        out.push_str(&compact(&json!({ "op": "add", "path": path, "value": element })));
        out.push('\n');
    }
    out.push_str("```\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn composite(name: &str, expansion: Value) -> PendingComposite {
        PendingComposite {
            name: name.into(),
            description: String::new(),
            props_schema: json!({"type":"object","properties":{"title":{"type":"string"}},"additionalProperties":false}),
            slots: vec!["default".into()],
            expansion,
            review_flag: PENDING_REVIEW_FLAG.into(),
            created_by_principal: "p".into(),
            created_at_unix: 0,
        }
    }

    #[test]
    fn composite_expands_to_catalog_components_with_props() {
        let mut layer = PendingCompositeLayer::default();
        layer.insert(composite("TitledCard", json!({
            "root": "card",
            "elements": {
                "card": {"type": "Card", "props": {"title": {"$prop": "title"}}, "children": ["note"]},
                "note": {"type": "Text", "props": {"text": "hi"}}
            }
        }))).unwrap();
        let spec = json!({"root": "page", "elements": {
            "page": {"type": "Stack", "props": {}, "children": ["x"]},
            "x": {"type": "TitledCard", "props": {"title": "Q3"}, "children": ["y"]},
            "y": {"type": "Text", "props": {"text": "inner"}}
        }});
        assert!(uses_pending(&layer, &spec));
        let expanded = expand(&spec, &layer).unwrap();
        assert_eq!(expanded["elements"]["x"]["type"], "Card");
        assert_eq!(expanded["elements"]["x"]["props"]["title"], "Q3");
        assert_eq!(expanded["elements"]["x"]["children"], json!(["x-note", "y"]));
        assert_eq!(expanded["elements"]["x-note"]["type"], "Text");
        let text = rewrite_text("Here:\n{\"op\":\"add\",\"path\":\"/root\",\"value\":\"page\"}\n", &expanded);
        assert_eq!(turn_spec(&text).unwrap(), expanded);
    }
}
