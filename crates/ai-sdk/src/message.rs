//! `UIMessage` and its parts, as `ai` v7 defines them in `packages/ai/src/ui/ui-messages.ts`.
//! Serialization matches the TypeScript shape exactly: a tool part is `tool-<name>` (or
//! `dynamic-tool` with `toolName`), a data part is `data-<name>`.
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
}

/// Whether a text or reasoning part is still receiving deltas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PartState {
    Streaming,
    Done,
}

/// A tool invocation's lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToolState {
    InputStreaming,
    InputAvailable,
    ApprovalRequested,
    ApprovalResponded,
    OutputAvailable,
    OutputError,
    OutputDenied,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextPart {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<PartState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub citations: Option<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_metadata: Option<Value>,
}

/// A tool call: static (`tool-<name>`) or dynamic (`dynamic-tool`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolPart {
    #[serde(skip)]
    pub dynamic: bool,
    #[serde(skip)]
    pub tool_name: String,
    pub tool_call_id: String,
    pub state: ToolState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_input: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preliminary: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_executed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call_provider_metadata: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_metadata: Option<Map<String, Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval: Option<Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DataPart {
    pub name: String,
    pub id: Option<String>,
    pub data: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceUrlPart {
    pub source_id: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_metadata: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceDocumentPart {
    pub source_id: String,
    pub media_type: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_metadata: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePart {
    pub media_type: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_metadata: Option<Value>,
}

/// One part of a [`UIMessage`].
#[derive(Debug, Clone, PartialEq)]
pub enum UIMessagePart {
    Text(TextPart),
    Reasoning(TextPart),
    Tool(ToolPart),
    Data(DataPart),
    SourceUrl(SourceUrlPart),
    SourceDocument(SourceDocumentPart),
    File(FilePart),
    ReasoningFile(FilePart),
    StepStart,
    /// `custom` and `steering-message` parts, kept in their wire form.
    Other(Value),
}

impl UIMessagePart {
    /// The part's wire `type`.
    pub fn kind(&self) -> String {
        match self {
            Self::Text(_) => "text".into(),
            Self::Reasoning(_) => "reasoning".into(),
            Self::Tool(t) if t.dynamic => "dynamic-tool".into(),
            Self::Tool(t) => format!("tool-{}", t.tool_name),
            Self::Data(d) => format!("data-{}", d.name),
            Self::SourceUrl(_) => "source-url".into(),
            Self::SourceDocument(_) => "source-document".into(),
            Self::File(_) => "file".into(),
            Self::ReasoningFile(_) => "reasoning-file".into(),
            Self::StepStart => "step-start".into(),
            Self::Other(v) => v.get("type").and_then(Value::as_str).unwrap_or_default().into(),
        }
    }

    pub fn to_value(&self) -> Value {
        let mut map = match self {
            Self::Text(p) | Self::Reasoning(p) => object(p),
            Self::Tool(p) => {
                let mut m = object(p);
                if p.dynamic {
                    m.insert("toolName".into(), Value::String(p.tool_name.clone()));
                }
                m
            }
            Self::Data(d) => {
                let mut m = Map::new();
                if let Some(id) = &d.id {
                    m.insert("id".into(), Value::String(id.clone()));
                }
                m.insert("data".into(), d.data.clone());
                m
            }
            Self::SourceUrl(p) => object(p),
            Self::SourceDocument(p) => object(p),
            Self::File(p) | Self::ReasoningFile(p) => object(p),
            Self::StepStart => Map::new(),
            Self::Other(v) => return v.clone(),
        };
        let mut out = Map::new();
        out.insert("type".into(), Value::String(self.kind()));
        out.append(&mut map);
        Value::Object(out)
    }
}

fn object<T: Serialize>(value: &T) -> Map<String, Value> {
    match serde_json::to_value(value) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

impl Serialize for UIMessagePart {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_value().serialize(serializer)
    }
}

/// One chat message as the UI holds it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UIMessage {
    pub id: String,
    pub role: Role,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Value>,
    pub parts: Vec<UIMessagePart>,
}

impl UIMessage {
    pub fn new(id: impl Into<String>, role: Role) -> Self {
        Self { id: id.into(), role, metadata: None, parts: Vec::new() }
    }

    /// The text of every text part, concatenated in order (`getTextFromParts` in json-render).
    pub fn text(&self) -> String {
        self.parts
            .iter()
            .filter_map(|p| match p {
                UIMessagePart::Text(t) => Some(t.text.as_str()),
                _ => None,
            })
            .collect()
    }

    /// The `data-<name>` parts.
    pub fn data_parts<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a DataPart> + 'a {
        self.parts.iter().filter_map(move |p| match p {
            UIMessagePart::Data(d) if d.name == name => Some(d),
            _ => None,
        })
    }
}
