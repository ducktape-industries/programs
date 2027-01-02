//! What an agent does on a computer, as a call carries it: a command, and the files its shell reaches. The
//! tools for a screen, a mouse and a keyboard keep their names and tags, and every call of one is refused.
#![allow(deprecated)]
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::Deserialize;

/// Why a call that wants the screen, the mouse or the keyboard is refused, and what does its work.
pub const NO_SCREEN: &str = "no computer hands an agent its screen, mouse or keyboard: run a command there instead, or lead its person through it a step at a time";

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, Deserialize,
)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Tool {
    Bash {
        command: String,
        #[serde(default)]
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
    #[deprecated(
        note = "no computer hands an agent its screen, mouse or keyboard: run a command there instead"
    )]
    Screenshot {
        longest: Option<u32>,
    },
    #[deprecated(
        note = "no computer hands an agent its screen, mouse or keyboard: run a command there instead"
    )]
    Move {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    },
    #[deprecated(
        note = "no computer hands an agent its screen, mouse or keyboard: run a command there instead"
    )]
    Click {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        button: Option<Button>,
        count: Option<u8>,
    },
    #[deprecated(
        note = "no computer hands an agent its screen, mouse or keyboard: run a command there instead"
    )]
    Drag {
        from: (u32, u32),
        to: (u32, u32),
        width: u32,
        height: u32,
        button: Option<Button>,
    },
    #[deprecated(
        note = "no computer hands an agent its screen, mouse or keyboard: run a command there instead"
    )]
    Scroll {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        dx: i32,
        dy: i32,
    },
    #[deprecated(
        note = "no computer hands an agent its screen, mouse or keyboard: run a command there instead"
    )]
    Type {
        text: String,
    },
    #[deprecated(
        note = "no computer hands an agent its screen, mouse or keyboard: run a command there instead"
    )]
    Key {
        keys: Vec<String>,
    },
}

impl Tool {
    /// Whether it wants the screen, the mouse or the keyboard, which no computer hands over.
    pub fn at_the_screen(&self) -> bool {
        match self {
            Tool::Screenshot { .. }
            | Tool::Move { .. }
            | Tool::Click { .. }
            | Tool::Drag { .. }
            | Tool::Scroll { .. }
            | Tool::Type { .. }
            | Tool::Key { .. } => true,
            Tool::Bash { .. }
            | Tool::Stop { .. }
            | Tool::Read { .. }
            | Tool::Write { .. }
            | Tool::Edit { .. }
            | Tool::Grep { .. }
            | Tool::Glob { .. } => false,
        }
    }
}
