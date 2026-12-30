#![allow(deprecated)]
use ::program::MockHost;
use serde_json::{Value, json};
use workspace::{Button, Tool, ToolCall, Want};

use crate::state::{Streamed, WATCHES};

const ROUTED: u8 = 4;
const ROUTED_TO: u8 = 5;

fn tools() -> Vec<Tool> {
    let text = |text: &str| text.to_owned();
    let (x, y, width, height) = (3, 4, 800, 600);
    let button = Some(Button::Right);
    vec![
        Tool::Bash {
            command: text("make"),
            background: true,
        },
        Tool::Stop { id: 7 },
        Tool::Read {
            path: text("notes.md"),
            offset: Some(2),
            limit: None,
            pages: Some(3),
        },
        Tool::Write {
            path: text("notes.md"),
            content: text("dug"),
        },
        Tool::Edit {
            path: text("notes.md"),
            old: text("dug"),
            new: text("dig"),
            all: Some(true),
        },
        Tool::Grep {
            pattern: text("bed"),
            path: None,
            glob: Some(text("*.md")),
            ignore_case: Some(true),
            output_mode: None,
            before: Some(1),
            after: Some(2),
            context: None,
            multiline: Some(false),
        },
        Tool::Glob {
            pattern: text("*.md"),
            path: None,
        },
        Tool::Screenshot {
            longest: Some(1568),
        },
        Tool::Move {
            x,
            y,
            width,
            height,
        },
        Tool::Click {
            x,
            y,
            width,
            height,
            button,
            count: Some(2),
        },
        Tool::Drag {
            from: (1, 2),
            to: (3, 4),
            width,
            height,
            button,
        },
        Tool::Scroll {
            x,
            y,
            width,
            height,
            dx: -1,
            dy: 2,
        },
        Tool::Type { text: text("dug") },
        Tool::Key {
            keys: vec![text("cmd"), text("s")],
        },
    ]
}

#[test]
fn a_watch_of_a_call_kept_in_workspaces_own_words_reads_as_its_tool_and_arguments() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    let node = Some(vec![7; 32]);
    let reads = |row: Vec<u8>| {
        ctx.set(WATCHES.0.key(&4u64), row);
        let row = WATCHES.get(&ctx, &4).unwrap().unwrap();
        let Streamed::Tool(asked) = row.request else {
            panic!("a tool call reads as one")
        };
        let input: Value = serde_json::from_slice(&asked.input).unwrap();
        let named = json!({ (asked.tool): input });
        let tool: Tool = serde_json::from_value(named).unwrap();
        (tool, asked.labels, asked.node)
    };
    for tool in tools() {
        let want = Want {
            labels: vec!["host=yard".into()],
        };
        let labels = want.labels.clone();
        let call = ToolCall {
            tool: tool.clone(),
            every: Some(3),
        };
        let watch = (4u64, 21u64, "b1", "bash", "workspace bash: make");
        let routed = abi::encode(&(watch, ROUTED, &want, &call));
        assert_eq!(reads(routed), (tool.clone(), labels.clone(), None));
        let routed_to = abi::encode(&(watch, ROUTED_TO, &node, &want, &call));
        assert_eq!(reads(routed_to), (tool, labels, node.clone()));
    }
}
