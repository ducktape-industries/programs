//! Tools over any program of the network by the schema and tools sections its code carries, in
//! `borsh_json::discover`'s words: the programs that run, a program's index, one op or query
//! unfolded with an example to edit, a query asked and its reply read back, and an op sent.
use ::program::ends::When;
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, code, invalid};
use borsh_json::discover::{self, Ask, Refusal, Side};
use borsh_json::{spelled, unread};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{ReadTool, Reading, Run, Seat, Tool, Write};

use crate::calls::refusal;
use crate::codec::{Fault, spoken};
use crate::schema::{
    Interface, code_of, ends_in, guide_in, running, schema_in, schema_of, told_in,
};

fn refused(fault: Fault) -> Error {
    invalid(fault.to_string())
}

fn declined(refusal: Refusal) -> Error {
    match refusal {
        Refusal::Asked(why) => invalid(why),
        Refusal::Corrupt(why) => Error::new(code::CORRUPT, why),
    }
}

pub(crate) fn encoded(ctx: &ExecCtx, program: &str, op: &Value) -> Result<Vec<u8>, Error> {
    let interface = schema_of(ctx, program)?;
    interface.encode_op(&spoken(op)).map_err(refused)
}

#[derive(Deserialize)]
pub(crate) struct SchemaArgs {
    program: Option<String>,
    op: Option<String>,
    query: Option<String>,
    whole: Option<bool>,
    guide: Option<bool>,
    heading: Option<String>,
}

pub(crate) struct Schema;

impl Tool for Schema {
    const NAME: &'static str = discover::SCHEMA;
    const DOING: &'static str = "reading what a program does";
    const ICON: &'static str = "book-open";
    const DESCRIPTION: &'static str = discover::SCHEMA_DESCRIPTION;
    type Args = SchemaArgs;

    fn schema() -> Value {
        discover::schema_input()
    }

    fn run(ctx: &ExecCtx, _: &Seat, args: SchemaArgs) -> Result<Run, Error> {
        let asked = Ask::of(
            args.program,
            args.op,
            args.query,
            args.whole,
            args.guide,
            args.heading,
        )
        .map_err(invalid)?;
        let program = match &asked {
            Ask::Roster => return Ok(Run::Done(roster(ctx)?)),
            Ask::Index(program)
            | Ask::Whole(program)
            | Ask::Op(program, _)
            | Ask::Query(program, _)
            | Ask::Guide(program)
            | Ask::Heading(program, _) => program.clone(),
        };
        let code = code_of(ctx, &program)?;
        let answer = match asked {
            Ask::Guide(_) => discover::guide_headings(&program, guide_in(ctx, code)?.as_deref()),
            Ask::Heading(_, heading) => {
                discover::guide_section(&program, guide_in(ctx, code)?.as_deref(), &heading)
            }
            Ask::Whole(_) => discover::whole(&program, &schema_in(ctx, &program, code)?),
            Ask::Index(_) => {
                let mut index = discover::index(
                    &program,
                    &schema_in(ctx, &program, code)?,
                    &told_in(ctx, &program, code)?,
                );
                let later = ends_in(ctx, &program, code)?
                    .into_iter()
                    .filter(|(_, when)| *when == When::Later);
                let later: Vec<String> = later.map(|(op, _)| spelled(&op)).collect();
                if !later.is_empty() {
                    index["end_later"] = json!(later);
                }
                Ok(index)
            }
            Ask::Op(_, op) => {
                let interface = schema_in(ctx, &program, code)?;
                let told = told_in(ctx, &program, code)?;
                let ends = ends_in(ctx, &program, code)?;
                discover::unfold(&program, &interface, &told, Side::Op, &op).map(|mut unfolded| {
                    let when = ends
                        .iter()
                        .find(|(variant, _)| unfolded["op"] == spelled(variant));
                    if let Some((_, when)) = when {
                        unfolded["ends"] = json!(when.word());
                    }
                    unfolded
                })
            }
            Ask::Query(_, query) => {
                let interface = schema_in(ctx, &program, code)?;
                let told = told_in(ctx, &program, code)?;
                discover::unfold(&program, &interface, &told, Side::Query, &query)
            }
            Ask::Roster => unreachable!("the roster is answered above"),
        };
        answer.map(Run::Done).map_err(declined)
    }
}

// Every program that runs, each with what its code says it is for, or why that does not read.
fn roster(ctx: &ExecCtx) -> Result<Value, Error> {
    let told = running(ctx)?
        .into_iter()
        .map(|entry| {
            let told = told_in(ctx, &entry.program, entry.code).map_err(|error| refusal(&error));
            (entry.program, told)
        })
        .collect();
    Ok(discover::roster(told))
}

#[derive(Deserialize)]
pub(crate) struct QueryArgs {
    pub(crate) program: String,
    query: Value,
}

pub(crate) struct Query;

impl ReadTool for Query {
    const NAME: &'static str = discover::QUERY;
    const DOING: &'static str = "reading the network";
    const ICON: &'static str = "book-open";
    const DESCRIPTION: &'static str = discover::QUERY_DESCRIPTION;
    type Args = QueryArgs;

    fn schema() -> Value {
        discover::query_input()
    }

    fn read(ctx: &QueryCtx, seat: &Seat, args: QueryArgs) -> Result<Value, Error> {
        read_as(ctx, seat.agent, args.program, &args.query)
    }
}

pub(crate) fn read_as(
    ctx: &QueryCtx,
    agent: AccountNumber,
    program: String,
    query: &Value,
) -> Result<Value, Error> {
    let interface = schema_of(ctx, &program)?;
    let answer = asked_in(ctx, agent, &interface, &program, query)?;
    Ok(discover::replied(&interface, &answer))
}

fn asked_in(
    ctx: &QueryCtx,
    agent: AccountNumber,
    interface: &Interface,
    program: &str,
    query: &Value,
) -> Result<Vec<u8>, Error> {
    let asked = interface.encode_query(&spoken(query)).map_err(refused)?;
    crate::reading::raw_for(ctx, agent, program.to_owned(), asked)
}

pub(crate) fn asked_as(
    ctx: &QueryCtx,
    agent: AccountNumber,
    program: &str,
    query: &Value,
) -> Result<Vec<u8>, Error> {
    let interface = schema_of(ctx, program)?;
    asked_in(ctx, agent, &interface, program, query)
}

pub(crate) fn queried(ctx: &QueryCtx, tool: &str, input: &str) -> Option<QueryArgs> {
    let is_a_query = tool == discover::QUERY;
    if !is_a_query {
        return None;
    }
    let args: QueryArgs = serde_json::from_str(input).ok()?;
    let asks_harness = ctx.same_program(&args.program, &ctx.env().program).ok()?;
    match asks_harness {
        true => None,
        false => Some(args),
    }
}

pub(crate) fn asked_of(
    ctx: &QueryCtx,
    agent: AccountNumber,
    args: &QueryArgs,
) -> Result<Vec<u8>, Error> {
    let interface = crate::readers::read(ctx, agent, &args.program, |ctx| {
        schema_of(ctx, &args.program)
    })?;
    let query = spoken(&args.query);
    let asked = interface.encode_query(&query).map_err(refused)?;
    crate::reading::asked_as(ctx, agent, &args.program, asked)
}

pub(crate) fn replied(ctx: &QueryCtx, program: &str, reply: &[u8]) -> Result<Value, Error> {
    let interface = schema_of(ctx, program)?;
    Ok(discover::replied(&interface, reply))
}

pub(super) fn doing_in(tool: &str, input: &Value) -> Option<String> {
    let program = input["program"].as_str()?;
    let name = program.rsplit('/').next().unwrap_or(program);
    match tool {
        discover::CALL => Some(format!("making a change in {name}")),
        discover::QUERY => Some(format!("reading {name}")),
        _ => None,
    }
}

#[derive(Deserialize)]
pub(crate) struct CallArgs {
    program: String,
    op: Value,
    #[serde(default)]
    rollback: bool,
}

pub(crate) struct Call;

impl Tool for Call {
    const NAME: &'static str = discover::CALL;
    const DOING: &'static str = "making a change";
    const ICON: &'static str = "wrench";
    const DESCRIPTION: &'static str = discover::CALL_DESCRIPTION;
    const WRITES: bool = true;
    type Args = CallArgs;

    fn schema() -> Value {
        let mut input = discover::call_input();
        input["properties"]["rollback"] = json!({
            "type": "boolean",
            "description": "an explicit rollback: a programs Set, direct or as the validators' vote, may run code built from an ancestor of the source live under its name; false if omitted, and then a Set must descend from it"
        });
        input["properties"]["owed"] = crate::owed::schema();
        input
    }

    fn run(ctx: &ExecCtx, _: &Seat, args: CallArgs) -> Result<Run, Error> {
        let interface = schema_of(ctx, &args.program)?;
        let op = spoken(&args.op);
        let payload = interface.encode_op(&op).map_err(refused)?;
        let read = reading(&args.program, interface, &payload);
        let writes = vec![Write {
            target: args.program,
            payload,
            rollback: args.rollback,
        }];
        Ok(Run::Read { writes, read })
    }
}

#[derive(Deserialize)]
pub(crate) struct EncodeArgs {
    program: String,
    op: Option<Value>,
    payload: Option<String>,
}

pub(crate) struct Encode;

impl ReadTool for Encode {
    const NAME: &'static str = "network_encode";
    const DOING: &'static str = "preparing a change";
    const ICON: &'static str = "wrench";
    const DESCRIPTION: &'static str = "An op of a program as the bytes its live code decodes, without sending it: written from JSON by the schema that code carries, as network_call writes the op it sends. For an op that carries another program's op as bytes, such as an approvals ask's target payload or a validators' vote's role op. Answers the bytes as hex and their length. With payload in place of op, the way back: such bytes, as hex, read as the op they are, which says what an approvals request or a vote asks before you or a person answers it.";
    type Args = EncodeArgs;

    fn schema() -> Value {
        json!({
            "type": "object",
            "properties": {
                "program": {
                    "type": "string",
                    "description": "a program id, such as files or ducktape-industries/approvals"
                },
                "op": {
                    "description": "the op, in the program's op shape, as network_call takes it; give this or payload"
                },
                "payload": {
                    "type": "string",
                    "description": "instead of op: an op's bytes as hex, as a request's target or a vote holds them, answered as the op"
                }
            },
            "required": ["program"]
        })
    }

    fn read(ctx: &QueryCtx, _: &Seat, args: EncodeArgs) -> Result<Value, Error> {
        let interface = schema_of(ctx, &args.program)?;
        match (args.op, args.payload) {
            (Some(op), None) => {
                let bytes = interface.encode_op(&spoken(&op)).map_err(refused)?;
                Ok(json!({ "hex": abi::hex(&bytes), "len": bytes.len() }))
            }
            (None, Some(payload)) => {
                let bytes = design::unhex(&payload)
                    .ok_or_else(|| invalid("payload is an op's bytes as hex digits"))?;
                let op = interface.decode_op(&bytes).map_err(refused)?;
                Ok(json!({ "op": op }))
            }
            _ => Err(invalid(
                "network_encode takes op, to write as bytes, or payload, to read as an op: give one",
            )),
        }
    }
}

pub(crate) fn reading(program: &str, interface: Interface, payload: &[u8]) -> Reading {
    let (program, payload) = (program.to_owned(), payload.to_vec());
    Box::new(move |output| Ok(interface.returned(&program, &payload, output)))
}

pub(crate) fn answered(ctx: &QueryCtx, program: &str, payload: &[u8], output: &[u8]) -> Value {
    let read =
        schema_of(ctx, program).and_then(|interface| reading(program, interface, payload)(output));
    match read {
        Ok(value) => value,
        Err(_) if output.is_empty() => json!({ "ok": true }),
        Err(error) => unread(output, &refusal(&error)),
    }
}
