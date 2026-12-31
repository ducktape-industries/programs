//! acp's placed code without a halo: an answer's words with sign-ins taken out, the protocol's lines as
//! one agent writes them and as others may, what one tells of its person's plan, the MCP server of this
//! network's tools, and whole turns on a computer that is played here.
mod plan;
mod saying;
mod talking;
mod tools;
mod turns;

use acp_adapter_trait::{
    About, Adapter, Called, Lasts, Later, Limit, Named, Opening, SetUp, Value, json,
};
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
/// The version that answers `/left` with how much of a plan is used.
const TELLS_WHEN_ASKED: &str = "3.0";
/// The version whose usage sums every prompt since its command opened the session.
const SUMS_USAGE: &str = "4.0";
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
            reads: Later(None),
            files: vec!["coder".into()],
        }
    }

    fn set_up(folder: &str, _server: &str) -> Result<SetUp, Error> {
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
            asks_left: {
                let tells = initialized["agentInfo"]["version"] == TELLS_WHEN_ASKED;
                Later(tells.then(|| "/left".to_owned()))
            },
            sums_usage: Later(initialized["agentInfo"]["version"] == SUMS_USAGE),
        })
    }

    fn left(answer: &str) -> Option<Vec<Limit>> {
        let percent = answer.strip_suffix("% of the week is used")?;
        Some(vec![a_week(percent.parse::<u32>().ok()? * 10_000)])
    }

    fn calls(step: &Value, server: &str) -> Option<Called> {
        CALL.read(step, server)
    }
}

fn a_week(used: u32) -> Limit {
    Limit {
        name: Some("Weekly".into()),
        part: None,
        lasts: Some(Lasts::Minutes(10_080)),
        used,
        resets: None,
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
