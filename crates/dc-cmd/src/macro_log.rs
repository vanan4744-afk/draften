//! Deterministic macro recording and replay over the Unified Command Bus.

use crate::command::{CommandEnvelope, CommandSource};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const MACRO_FORMAT_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum MacroError {
    #[error("macro serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("unsupported macro format version: {0}")]
    UnsupportedVersion(u32),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacroScript {
    pub format_version: u32,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub commands: Vec<CommandEnvelope>,
}

impl MacroScript {
    pub fn new(name: impl Into<String>, commands: Vec<CommandEnvelope>) -> Self {
        Self {
            format_version: MACRO_FORMAT_VERSION,
            name: name.into(),
            created_at: Utc::now(),
            commands,
        }
    }

    pub fn to_json_pretty(&self) -> Result<String, MacroError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn from_json(raw: &str) -> Result<Self, MacroError> {
        let parsed: Self = serde_json::from_str(raw)?;
        if parsed.format_version > MACRO_FORMAT_VERSION {
            return Err(MacroError::UnsupportedVersion(parsed.format_version));
        }
        Ok(parsed)
    }

    /// Returns envelopes re-tagged as `CommandSource::Macro` for audit clarity on replay.
    pub fn replay_envelopes(&self) -> Vec<CommandEnvelope> {
        self.commands
            .iter()
            .cloned()
            .map(|mut env| {
                env.source = CommandSource::Macro;
                env
            })
            .collect()
    }
}

#[derive(Debug, Default)]
pub struct MacroRecorder {
    recording_name: Option<String>,
    recorded: Vec<CommandEnvelope>,
}

impl MacroRecorder {
    pub fn is_recording(&self) -> bool {
        self.recording_name.is_some()
    }

    pub fn start(&mut self, name: impl Into<String>) {
        self.recording_name = Some(name.into());
        self.recorded.clear();
    }

    pub fn record(&mut self, envelope: &CommandEnvelope) {
        if self.recording_name.is_some() {
            self.recorded.push(envelope.clone());
        }
    }

    pub fn stop(&mut self) -> Option<MacroScript> {
        let name = self.recording_name.take()?;
        let cmds = std::mem::take(&mut self.recorded);
        Some(MacroScript::new(name, cmds))
    }
}
