//! acp's placed code without a halo: an answer's words with sign-ins taken out, the protocol's lines as
//! one agent writes them and as others may, the MCP server of this network's tools, and whole turns on a
//! computer that is played here.
mod saying;
mod talking;
mod tools;
mod turns;

use model_wire::{Block, Event};

/// What events say, a line for each block: its kind and its text.
fn told(events: &[Event]) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for event in events {
        match event {
            Event::Block { block, .. } => lines.push(match block {
                Block::Text { text, .. } => format!("words: {text}"),
                Block::Reasoning { text, .. } => format!("thoughts: {text}"),
                Block::ToolUse { name, input, .. } => format!("call {name}: {input}"),
                Block::ServerToolUse { name, input, .. } => format!("step {name}: {input}"),
                Block::ServerToolResult { sealed } => format!("done: {sealed}"),
                Block::Unknown => "begins".to_owned(),
                other => format!("{other:?}"),
            }),
            Event::Delta { text, .. } => lines.last_mut().expect("a block grows").push_str(text),
            Event::Had { call } => lines.push(format!("had {call}")),
            Event::Over(over) => lines.push(format!("over: {:?}", over.stop)),
            Event::End { .. } => {}
            other => lines.push(format!("{other:?}")),
        }
    }
    lines
}
