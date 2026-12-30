//! A step whose input names the server, the tool and its arguments, each agent in words of its own.
use serde_json::Value;

use crate::{Called, arguments};

/// The words in which an agent's input holds them.
pub struct Named {
    pub server: &'static str,
    pub tool: &'static str,
    pub arguments: &'static str,
}

impl Named {
    /// The call `step` shows, where its input is a call of `server` and holds nothing beside it.
    #[must_use]
    pub fn read(&self, step: &Value, server: &str) -> Option<Called> {
        let input = step["rawInput"].as_object()?;
        let known = [self.server, self.tool, self.arguments];
        let holds_more = input.keys().any(|name| !known.contains(&name.as_str()));
        if holds_more || input.get(self.server)?.as_str() != Some(server) {
            return None;
        }
        Some(Called {
            tool: input.get(self.tool)?.as_str()?.to_owned(),
            arguments: Some(arguments(input.get(self.arguments)?)?),
        })
    }
}
