//! The tool calls that `watched/` rows of before the `workspace` trait hold, in the words of the one
//! program that took them then: read so for good, and handed on by their name and arguments.
#[cfg(test)]
mod tests;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::Serialize;
use serde_json::Value;

use super::Want;
use crate::state::ToolAsked;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, Serialize,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Tool {
    Bash {
        command: String,
        background: bool,
    },
    Stop {
        id: u64,
    },
    Read {
        path: String,
        offset: Option<u64>,
        limit: Option<u64>,
        pages: Option<u32>,
    },
    Write {
        path: String,
        content: String,
    },
    Edit {
        path: String,
        old: String,
        new: String,
        all: Option<bool>,
    },
    Grep {
        pattern: String,
        path: Option<String>,
        glob: Option<String>,
        ignore_case: Option<bool>,
        output_mode: Option<String>,
        before: Option<u64>,
        after: Option<u64>,
        context: Option<u64>,
        multiline: Option<bool>,
    },
    Glob {
        pattern: String,
        path: Option<String>,
    },
    Screenshot {
        longest: Option<u32>,
    },
    Move {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    },
    Click {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        button: Option<Button>,
        count: Option<u8>,
    },
    Drag {
        from: (u32, u32),
        to: (u32, u32),
        width: u32,
        height: u32,
        button: Option<Button>,
    },
    Scroll {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        dx: i32,
        dy: i32,
    },
    Type {
        text: String,
    },
    Key {
        keys: Vec<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct ToolCall {
    pub tool: Tool,
    pub every: Option<u64>,
}

/// The call as it is asked today; none where its tool names nothing.
pub(super) fn asked(node: Option<Vec<u8>>, want: Want, call: ToolCall) -> Option<ToolAsked> {
    let Ok(Value::Object(named)) = serde_json::to_value(call.tool) else {
        return None;
    };
    let (tool, input) = named.into_iter().next()?;
    Some(ToolAsked {
        tool,
        input: input.to_string().into_bytes(),
        labels: want.labels,
        node,
    })
}
