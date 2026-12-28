//! Small value types shared by commands and events.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

/// Vendor CLI that runs a session; unknown names are kept verbatim so new providers never break a client.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum Provider {
    /// Anthropic Claude Code.
    Claude,
    /// OpenAI Codex CLI.
    Codex,
    /// Cursor CLI.
    Cursor,
    /// xAI Grok, over ACP.
    Grok,
    /// OpenCode, over ACP.
    Opencode,
    /// Google Gemini CLI, over ACP.
    Gemini,
    /// A provider this build does not know, by its wire name.
    Other(String),
}

impl Provider {
    /// Wire name of the provider.
    pub fn as_str(&self) -> &str {
        match self {
            Provider::Claude => "claude",
            Provider::Codex => "codex",
            Provider::Cursor => "cursor",
            Provider::Grok => "grok",
            Provider::Opencode => "opencode",
            Provider::Gemini => "gemini",
            Provider::Other(name) => name,
        }
    }
}

impl From<String> for Provider {
    fn from(name: String) -> Self {
        match name.as_str() {
            "claude" => Provider::Claude,
            "codex" => Provider::Codex,
            "cursor" => Provider::Cursor,
            "grok" => Provider::Grok,
            "opencode" => Provider::Opencode,
            "gemini" => Provider::Gemini,
            _ => Provider::Other(name),
        }
    }
}

impl From<Provider> for String {
    fn from(provider: Provider) -> Self {
        provider.as_str().to_owned()
    }
}

impl JsonSchema for Provider {
    fn schema_name() -> Cow<'static, str> {
        "Provider".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "Vendor CLI that runs a session. Open set: accept names not listed in `examples`.",
            "type": "string",
            "examples": ["claude", "codex", "cursor", "grok", "opencode", "gemini"]
        })
    }
}

/// `raw` as a session title: trimmed of surrounding whitespace, then one non-empty line of at
/// most [`crate::MAX_TITLE_CHARS`] characters with no control characters; `None` when it is not
/// one.
pub fn clean_title(raw: &str) -> Option<&str> {
    let title = raw.trim();
    let valid = !title.is_empty()
        && title.chars().count() <= crate::MAX_TITLE_CHARS
        && !title.chars().any(char::is_control);
    valid.then_some(title)
}

/// `raw` as a session summary: trimmed, non-empty, at most [`crate::MAX_SUMMARY_CHARS`]
/// characters with no control characters; `None` when it is not one.
pub fn clean_summary(raw: &str) -> Option<&str> {
    let summary = raw.trim();
    let valid = !summary.is_empty()
        && summary.chars().count() <= crate::MAX_SUMMARY_CHARS
        && !summary.chars().any(char::is_control);
    valid.then_some(summary)
}

/// How much the agent may do without asking.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    /// Reads only; every write or command is refused.
    ReadOnly,
    /// Asks before every write or command.
    Ask,
    /// Edits files freely; asks before commands.
    AutoEdit,
    /// A classifier approves what is safe and holds back what is not, instead of a person.
    /// Between [`Self::AutoEdit`] and [`Self::FullAccess`]; an agent without one runs it as
    /// the closest mode it has.
    Auto,
    /// Does anything without asking.
    FullAccess,
}

/// Something a person does in a session's browser.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BrowserInput {
    /// Click at a point of the page, in its CSS pixels from its top left.
    Click {
        /// From the left.
        x: f64,
        /// From the top.
        y: f64,
    },
    /// Type text where the focus is.
    Type {
        /// The text.
        text: String,
    },
    /// Press a key: Enter, Tab, Escape, Backspace, an arrow, PageUp or PageDown.
    Key {
        /// The key, as the browser names it.
        key: String,
    },
    /// Scroll by pixels; negative scrolls up.
    Scroll {
        /// How far.
        dy: i64,
    },
    /// Open an address.
    Open {
        /// The address.
        url: String,
    },
    /// Go back to the previous page.
    Back,
    /// Point at the element at a point of the page, in its CSS pixels from its top left,
    /// without clicking it: answered with `browser_picked`, describing it.
    Pick {
        /// From the left.
        x: f64,
        /// From the top.
        y: f64,
    },
}

/// A picture of a session's browser page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BrowserFrame {
    /// The picture, a JPEG.
    pub data: crate::Bytes,
    /// The page's width in CSS pixels, which clicks are measured in.
    pub width: u32,
    /// The page's height in CSS pixels.
    pub height: u32,
}
