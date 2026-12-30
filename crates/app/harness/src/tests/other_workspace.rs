//! Harness beside a program in the `workspace` role that it never met: an agent uses a tool harness has
//! no word of, with a field it never saw, and both reach that program as the agent wrote them.
use std::future::{Future, ready};

use ::program::{Ctx, ExecCtx, Program, QueryCtx, invalid};
use workspace_trait::{Answered, Call, Command, Does, Tool, Workspace};

use super::*;

const SHED: &str = "acme/shed";
const CALLED: store::Item<Call> = store::Item::new("called");
const DIG: &str = r#"name = "dig"
description = "Dig a bed over."

[input]
bed = { type = "string", description = "which bed" }
depth = { type = "object", description = "how deep" }

[[step]]
workspace = { labels = ["garden"] }
tool = "dig"
body = { bed = "$bed", depth = "$depth" }
"#;

struct Shed;

impl Program for Shed {
    const NAME: &'static str = SHED;
    type Op = ();
    type Query = ();
    type Reply = Option<Call>;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Shed: workspace_trait));

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Option<Call>, Error> {
        CALLED.get(ctx)
    }
}

impl Workspace for Shed {
    fn call(ctx: &Ctx, call: Call) -> impl Future<Output = Result<(), Error>> + 'static {
        CALLED.put(ctx, &call);
        let dug = http::Response {
            status: 200,
            headers: vec![("content-type".into(), "application/json".into())],
            body: br#"{"found":"bulbs"}"#.to_vec(),
        };
        let answered = Answered {
            node: NODE.to_vec(),
            output: abi::encode(&dug),
        };
        ctx.set_return_data(abi::encode(&answered));
        ready(Ok(()))
    }

    fn tools(_: &QueryCtx) -> Result<Vec<Tool>, Error> {
        Ok(vec![Tool {
            name: "dig".into(),
            doing: "digging in the garden".into(),
        }])
    }

    fn does(_: &QueryCtx, tool: String, _: Vec<u8>) -> Result<Does, Error> {
        if tool != "dig" {
            return Err(invalid(format!("the shed has no {tool}: only dig")));
        }
        Ok(Does {
            about: "a bed dug over".into(),
            goes_on: false,
            sealed: false,
        })
    }

    fn command(_: &QueryCtx, _: u64) -> Result<Option<Command>, Error> {
        Ok(None)
    }

    fn said(_: &QueryCtx, _: Vec<u8>, _: Vec<u8>) -> Result<Option<String>, Error> {
        Ok(None)
    }
}

fn beside_the_shed(tool: &str) -> World {
    let roles = ::program::MockHost::roles_with(workspace_trait::NAME, SHED);
    let mut world = world_founded(PROGRAM, roles);
    world.chain.seat::<Shed>(SHED);
    commit(&world.chain, ADA, "/home/Scout/tools/dig.toml", tool);
    world
}

fn digs(world: &World, input: &Value) -> (u64, Value) {
    let thread = world.opened("m1", "dig the roses over", Some(WINDOW));
    super::forge_tools::turn(&world.chain, 3, &[("d1", "dig", input.clone())]);
    let (said, failed) = result_of(&world.chain, thread, "d1");
    assert!(!failed, "{said}");
    (thread, serde_json::from_str(&said).unwrap())
}

#[test]
fn a_tool_harness_never_heard_of_reaches_its_program_and_answers_as_the_agent_wrote_it() {
    let input = json!({ "bed": "roses", "depth": { "spits": 2 } });
    let world = beside_the_shed(&format!("{DIG}as = \"dug\"\n"));
    let (thread, said) = digs(&world, &input);
    assert_eq!(said, json!({ "ok": true, "dug": { "found": "bulbs" } }));
    let call: Option<Call> = world.chain.query(SHED, &()).unwrap();
    let call = call.unwrap();
    assert_eq!(call.tool, "dig");
    let heard: Value = serde_json::from_slice(&call.input).unwrap();
    assert_eq!(heard, input);
    assert_eq!((call.labels, call.node), (vec!["garden".into()], None));
    assert!(call.delivery.whole());
    assert_eq!(call.as_agent, Some(crate::as_agent(thread, "d1")));
}

#[test]
fn a_tool_harness_never_heard_of_streams_to_the_call_that_used_it() {
    let input = json!({ "bed": "roses", "depth": {} });
    let world = beside_the_shed(&format!("{DIG}stream = true\n"));
    let (_, said) = digs(&world, &input);
    assert_eq!(said["streaming"], json!(true), "{said}");
    world.chain.at(5, 0);
    let call: Option<Call> = world.chain.query(SHED, &()).unwrap();
    let delivery = call.unwrap().delivery;
    let deliver = heard_as(1);
    assert_eq!(delivery, pending_trait::Delivery::Events { deliver });
}

#[test]
fn a_tool_the_program_does_not_have_is_refused_in_its_words() {
    let world = beside_the_shed(&DIG.replace("tool = \"dig\"", "tool = \"prune\""));
    let thread = world.opened("m1", "prune the roses", Some(WINDOW));
    let input = json!({ "bed": "roses", "depth": {} });
    super::forge_tools::turn(&world.chain, 3, &[("d1", "dig", input)]);
    let said = super::forge_tools::refusal(&world.chain, thread, "d1");
    assert!(said.contains("the shed has no prune: only dig"), "{said}");
}
