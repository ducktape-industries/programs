//! Explicitly gather independent calls into one ordered result.
use ::program::{Error, ExecCtx, invalid};
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use crate::gathered::{GATHER, without_its_namespace};

use super::{Run, Seat, Tool};

#[derive(Deserialize)]
pub(crate) struct Call {
    #[serde(deserialize_with = "tool_named")]
    pub tool: String,
    pub input: Value,
}

#[derive(Deserialize)]
pub(crate) struct Args {
    pub calls: Vec<Call>,
}

fn tool_named<'de, D: Deserializer<'de>>(written: D) -> Result<String, D::Error> {
    let written = String::deserialize(written)?;
    Ok(without_its_namespace(&written).to_owned())
}

pub(crate) struct Gather;

// the tools a gather's calls name; an input that reads as no gather names none
pub(crate) fn named(input: &str) -> Vec<String> {
    let args = serde_json::from_str::<Args>(input);
    let calls = args.map(|args| args.calls).unwrap_or_default();
    calls.into_iter().map(|call| call.tool).collect()
}

impl Tool for Gather {
    const NAME: &'static str = GATHER;
    const DOING: &'static str = "running tools together";
    const ICON: &'static str = "layers";
    const DESCRIPTION: &'static str = "Run independent tool calls concurrently and receive all their success or failure outcomes together, in input order. Choose gather when every call's result should land in one model input rather than trigger intermediate replies: several shell commands or checks whose results you read together, which made side by side would each ask you again as it ends. The outcome of a tool that streams is how its stream ended; a message, or a note a stream sends, still reaches you meanwhile. The gather answers once the slowest of its calls has, so a build that may take hours stays outside it, or has detach: true: that call's outcome is then that it started, and its end comes later as a message of its own. Each call uses the normal tool authorization and execution; writes are not atomic and successful effects remain if another call fails.";
    const WRITES: bool = true;
    const KIND: Option<crate::ToolKind> = None;
    type Args = Args;

    fn schema() -> Value {
        json!({"type":"object","properties":{"calls":{"type":"array","items":{"type":"object","properties":{"tool":{"type":"string"},"input":{"type":"object"}},"required":["tool","input"],"additionalProperties":false}}},"required":["calls"],"additionalProperties":false})
    }

    fn run(_: &ExecCtx, _: &Seat, args: Args) -> Result<Run, Error> {
        if args.calls.is_empty() {
            return Err(invalid(
                "a gather with no calls waits for nothing: what you called already answers by itself, and each answer wakes you, so to wait for it end the turn with no call",
            ));
        }
        Ok(Run::Gather(args.calls))
    }
}
