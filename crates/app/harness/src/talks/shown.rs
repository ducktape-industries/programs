//! A talk's frames as harness answers them. Nobody who reads there has a key, its agent neither, so one
//! name stands where words are encrypted.
use sealed_words::is_sealed;
use serde_json::json;

use crate::replies::text_mut;
use crate::{Body, HarnessNotice, Said};

/// What whoever keeps the conversations shows in the place of a sealed message.
const SEALED: &str = "🔒 Sealed message";

pub(crate) fn without_sealed(text: &str) -> String {
    sealed_words::hidden(text, SEALED)
}

fn hide(text: &mut String) {
    *text = without_sealed(text);
}

/// A call's input is read as JSON, and so is the name in its place. An act's stands open as it is.
pub(crate) fn hide_input(input: &mut String) {
    if is_sealed(input) {
        *input = json!(without_sealed(input)).to_string();
    }
}

fn hide_said(said: &mut Said) {
    match said {
        Said::ToolUse { input, .. } | Said::ServerToolUse { input, .. } => hide_input(input),
        Said::Thinking { text, signature } => {
            hide(text);
            hide(signature);
        }
        Said::Cited { text, citations } => {
            hide(text);
            citations.iter_mut().for_each(hide);
        }
        said @ (Said::Text(_) | Said::RedactedThinking(_) | Said::ServerToolResult(_)) => {
            hide(text_mut(said));
        }
    }
}

pub(crate) fn hide_body(body: &mut Body) {
    match body {
        Body::Heard { items } => {
            for item in items {
                hide(&mut item.envelope.text);
            }
        }
        Body::Turn { said, .. } => said.iter_mut().for_each(hide_said),
        Body::Compaction { block, .. } => hide(block),
        Body::Notice { text }
        | Body::Result { text, .. }
        | Body::Refused { problem: text, .. }
        | Body::Arrived { text, .. } => hide(text),
        Body::Harness {
            notice: HarnessNotice::Notes { text: Some(notes) },
        } => hide(notes),
        _ => {}
    }
}
