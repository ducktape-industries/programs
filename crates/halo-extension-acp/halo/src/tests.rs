//! acp's placed code without a halo: an answer's words with sign-ins taken out, the protocol's lines as
//! one agent writes them and as others may, the MCP server of this network's tools, and whole turns on a
//! computer that is played here.
mod saying;
mod talking;
mod tools;
mod turns;

use acp_adapter_trait::{About, Adapter, Called, Later, Named, Opening, SetUp, Value, json};
use model_wire::{Block, Event};
use program::implements::Implements;
use program::within::Nothing;
use program::{Error, ExecCtx, Program, QueryCtx};

/// The program that knows a coding agent nobody makes.
struct Gardener;

const GARDENER: &str = "harbor/acp-adapter-gardener";
const A_SIGN_IN: &str = "gd-key-";
/// The version of it that takes a further prompt while a turn of its goes.
const HEARS_PROMPTS: &str = "2.0";
const CALL: Named = Named {
    server: "of",
    tool: "tool",
    arguments: "with",
};

impl Program for Gardener {
    const NAME: &'static str = GARDENER;
    const IMPLEMENTS: Option<Implements> = Some(program::implements!(Gardener: acp_adapter_trait));
    type Op = Nothing;
    type Query = ();
    type Reply = ();

    fn execute(_: &ExecCtx, op: Nothing) -> Result<(), Error> {
        match op {}
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Adapter for Gardener {
    fn about() -> About {
        About {
            product: "gardener".into(),
            name: "Gardener".into(),
            maker: "Harbor".into(),
            terms: "Free for everyone.".into(),
            tried: None,
            sign_ins: vec![A_SIGN_IN.into()],
            files: vec!["coder".into()],
        }
    }

    fn set_up(folder: &str, _server: &str) -> SetUp {
        panic!("a computer sets nothing up in {folder}");
    }

    fn opens(initialized: &Value, system: &str) -> Option<Opening> {
        let is_it = initialized["agentInfo"]["name"] == "Gardener";
        is_it.then(|| Opening {
            asks_first: Some("careful".into()),
            meta: Some(
                json!({ "garden": { "rules": system } })
                    .to_string()
                    .into_bytes(),
            ),
            takes_prompts_meanwhile: Later(initialized["agentInfo"]["version"] == HEARS_PROMPTS),
        })
    }

    fn calls(step: &Value, server: &str) -> Option<Called> {
        CALL.read(step, server)
    }
}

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
            Event::UnderWay { call } => lines.push(format!("under way {call}")),
            Event::Over(over) => lines.push(format!("over: {:?}", over.stop)),
            Event::End { .. } => {}
            other => lines.push(format!("{other:?}")),
        }
    }
    lines
}
