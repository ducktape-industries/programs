//! Tools over any program of the network by the schema and tools sections its code carries, in
//! `borsh_json::discover`'s words: the programs that run, a program's index, one op or query
//! unfolded with an example to edit, a query asked and its reply read back, and an op sent.
use ::program::ends::When;
use ::program::implements::Called;
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, code, invalid};
use abi::role::halo::http;
use borsh_json::discover::{self, Ask, Refusal, Side};
use borsh_json::{spelled, unread};
use identity_role::{Acted, WholeOp};
use serde::Deserialize;
use serde_json::{Value, json};

use super::inner_op::{Inner, Packed, held, packed, to_copy, unpacked};
use super::turn_end::ENDS_TURN;
use super::{Look, ReadTool, Reading, Run, Seat, Tool, Write};

use crate::calls::refusal;
use crate::codec::{Fault, spoken};
use crate::network_list::say_elsewhere;
use crate::schema::{
    Interface, Keeps, code_of, ends_in, guide_in, named_in, running, schema_in, schema_of, told_in,
};

fn refused(fault: Fault) -> Error {
    invalid(fault.to_string())
}

fn unfit(
    ctx: &dyn Keeps,
    program: &str,
    interface: &Interface,
    side: Side,
    given: &Value,
    fault: Fault,
) -> Error {
    if let Some(why) = written_out(side, given) {
        return invalid(why);
    }
    let Some(mut unfolded) = unfolded(ctx, program, interface, side, given) else {
        return refused(fault);
    };
    let example = unfolded["example"].take();
    let example = match side {
        Side::Op => unpacked(ctx, example),
        Side::Query => example,
    };
    // who guessed the fields has read nothing of it, so what it does is told with them
    let does = unfolded["description"]
        .as_str()
        .map(|does| format!(" What it does: {does}"));
    let example = Some(example).filter(|example| !example.is_null());
    let example = example.map(|example| format!(" An example to edit: {}", to_copy(&example)));
    let (does, example) = (does.unwrap_or_default(), example.unwrap_or_default());
    invalid(format!("{fault}.{does}{example}"))
}

// An op or a query as its caller meant it, one that came as its text too. An object that is whole
// in it with only brackets left over, which close nothing, is that object: small models miscount
// them, and told so send the same again.
fn meant(given: &Value) -> Value {
    whole(given).unwrap_or_else(|| spoken(given))
}

fn whole(given: &Value) -> Option<Value> {
    let text = given.as_str()?.trim_start();
    if !text.starts_with('{') {
        return None;
    }
    let mut held = serde_json::Deserializer::from_str(text).into_iter::<Value>();
    let object = held.next()?.ok()?;
    let closes = |left: char| matches!(left, '}' | ']') || left.is_whitespace();
    let left = text.get(held.byte_offset()..)?;
    left.chars().all(closes).then_some(object)
}

// Why an object that came as its text could not be read as one.
fn written_out(side: Side, given: &Value) -> Option<String> {
    let text = given
        .as_str()
        .filter(|text| text.trim_start().starts_with('{'))?;
    let why = serde_json::from_str::<Value>(text).err()?;
    let side = match side {
        Side::Op => "op",
        Side::Query => "query",
    };
    Some(format!(
        "{side} came as a string, and the JSON in it does not read: {why}. Give {side} as an object, not as a string that holds one"
    ))
}

fn unfolded(
    ctx: &dyn Keeps,
    program: &str,
    interface: &Interface,
    side: Side,
    given: &Value,
) -> Option<Value> {
    // what belongs inside the one named may stand beside it, as a page's `next` did
    let named: Vec<&String> = match given {
        Value::String(name) => vec![name],
        Value::Object(given) => given.keys().collect(),
        _ => return None,
    };
    let code = code_of(ctx.query_ctx(), program).ok()?;
    let told = told_in(ctx, program, code).ok()?;
    let unfold =
        |named: &String| discover::unfold(program, interface, &told, side, &spelled(named)).ok();
    named.into_iter().find_map(unfold)
}

fn declined(refusal: Refusal) -> Error {
    match refusal {
        Refusal::Asked(why) => invalid(why),
        Refusal::Corrupt(why) => Error::new(code::CORRUPT, why),
    }
}

/// An op as the bytes its program decodes, with the ops of other programs it held as JSON.
pub(crate) struct Written {
    pub bytes: Vec<u8>,
    pub inner: Vec<Inner>,
}

pub(crate) fn written(ctx: &dyn Keeps, program: &str, op: &Value) -> Result<Written, Error> {
    let interface = schema_of(ctx, program)?;
    let op = meant(op);
    let unread = match interface.encode_op(&op) {
        Ok(bytes) => {
            let inner = Vec::new();
            return Ok(Written { bytes, inner });
        }
        Err(unread) => unread,
    };
    let Packed { op, inner } = packed(ctx, &op, &unread)?;
    interface
        .encode_op(&op)
        .map(|bytes| Written { bytes, inner })
        .map_err(|fault| unfit(ctx, program, &interface, Side::Op, &op, fault))
}

pub(crate) fn encoded(ctx: &dyn Keeps, program: &str, op: &Value) -> Result<Vec<u8>, Error> {
    written(ctx, program, op).map(|written| written.bytes)
}

pub(super) fn op_name(op: &Value) -> Option<String> {
    match meant(op) {
        Value::Object(op) => op.keys().next().cloned(),
        Value::String(op) => Some(op),
        _ => None,
    }
}

// Each op's first sentence beside every shape: a shape alone does not say what its op does, and all
// that each says of itself would triple what a program's whole answer adds to a conversation.
fn in_a_line(described: &Value) -> Value {
    let each = described.as_object().into_iter().flatten();
    let first = each.filter_map(|(name, said)| {
        let said = said.as_str()?;
        let line = said.split_once(". ").map_or(said, |(line, _)| line);
        Some((name.clone(), json!(line)))
    });
    Value::Object(first.collect())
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

impl Look for Schema {
    const NAME: &'static str = discover::SCHEMA;
    const DOING: &'static str = "reading what a program does";
    const ICON: &'static str = "book-open";
    const DESCRIPTION: &'static str = discover::SCHEMA_DESCRIPTION;
    type Args = SchemaArgs;

    fn schema() -> Value {
        discover::schema_input()
    }

    fn look(ctx: &dyn Keeps, _: &Seat, args: SchemaArgs) -> Result<Value, Error> {
        // the programs' own words name an op as its code does (`CreateRoom`), and calls take it in
        // snake_case
        let named = |name: Option<String>| name.map(|name| spelled(&name));
        let asked = Ask::of(
            args.program,
            named(args.op),
            named(args.query),
            args.whole,
            args.guide,
            args.heading,
        )
        .map_err(invalid)?;
        let program = match &asked {
            Ask::Roster => return roster(ctx.query_ctx()),
            Ask::Index(program)
            | Ask::Whole(program)
            | Ask::Op(program, _)
            | Ask::Query(program, _)
            | Ask::Guide(program)
            | Ask::Heading(program, _) => program.clone(),
        };
        let code = code_of(ctx.query_ctx(), &program)?;
        let answer = match asked {
            Ask::Guide(_) => {
                discover::guide_headings(&program, guide_in(ctx.query_ctx(), code)?.as_deref())
            }
            Ask::Heading(_, heading) => {
                let guide = guide_in(ctx.query_ctx(), code)?;
                discover::guide_section(&program, guide.as_deref(), &heading)
            }
            Ask::Whole(_) => {
                let interface = schema_in(ctx, &program, code)?;
                let index = discover::index(&program, &interface, &told_in(ctx, &program, code)?);
                discover::whole(&program, &interface).map(|mut whole| {
                    whole["does"] = json!({
                        "ops": in_a_line(&index["ops"]),
                        "queries": in_a_line(&index["queries"]),
                    });
                    whole
                })
            }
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
                    unfolded["example"] = unpacked(ctx, unfolded["example"].take());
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
        answer.map_err(declined)
    }
}

// Every program that runs, each with what its code says it is for, or why that does not read.
fn roster(ctx: &QueryCtx) -> Result<Value, Error> {
    let told = running(ctx)?
        .into_iter()
        .map(|entry| {
            let told = named_in(ctx, &entry.program, entry.code);
            let told = told.map_err(|error| refusal(&error));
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
    Ok(read_back(ctx, &program, &interface, query, &answer))
}

fn read_back(
    ctx: &QueryCtx,
    program: &str,
    interface: &Interface,
    query: &Value,
    reply: &[u8],
) -> Value {
    let mut answer = discover::replied(interface, reply);
    let holds = held(ctx, &answer["reply"]);
    if !holds.is_empty() {
        answer["holds"] = json!(holds);
    }
    if let Some(moments) = crate::clock::moments(ctx, &answer["reply"]) {
        answer["times"] = json!(moments);
    }
    let query = meant(query);
    super::page::say_the_rest(interface, &query, &mut answer);
    if super::page::a_search_found_nothing(&answer) {
        let texts = super::page::asked_with(&query).map(super::page::sought);
        say_elsewhere(program, &texts.unwrap_or_default(), &mut answer);
    }
    answer
}

pub(crate) fn reply_of(
    ctx: &QueryCtx,
    agent: AccountNumber,
    interface: &Interface,
    program: &str,
    query: &Value,
) -> Result<Value, Error> {
    let answer = asked_in(ctx, agent, interface, program, query)?;
    Ok(discover::replied(interface, &answer)["reply"].take())
}

fn asked_in(
    ctx: &QueryCtx,
    agent: AccountNumber,
    interface: &Interface,
    program: &str,
    query: &Value,
) -> Result<Vec<u8>, Error> {
    let query = meant(query);
    let asked = interface
        .encode_query(&query)
        .map_err(|fault| unfit(ctx, program, interface, Side::Query, &query, fault))?;
    crate::reading::raw_for(ctx, agent, program.to_owned(), interface, asked)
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
    let query = meant(&args.query);
    let asked = interface
        .encode_query(&query)
        .map_err(|fault| unfit(ctx, &args.program, &interface, Side::Query, &query, fault))?;
    Ok(crate::reading::asked_as(agent, &interface, asked))
}

pub(crate) fn replied(ctx: &QueryCtx, asked: &QueryArgs, reply: &[u8]) -> Result<Value, Error> {
    let interface = schema_of(ctx, &asked.program)?;
    Ok(read_back(
        ctx,
        &asked.program,
        &interface,
        &asked.query,
        reply,
    ))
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
    pub program: String,
    pub op: Value,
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
        input["properties"]["op"]["description"] = json!(
            "the op, in the program's op shape. An op it carries for another program (what someone is asked to sign, a vote's op) is written there as that op itself, beside the program it goes to or the role that program fills; its hex is taken too"
        );
        input["properties"]["owed"] = crate::owed::schema();
        input["properties"][ENDS_TURN] = json!({
            "type": "boolean",
            "description": "true where nothing is left for you to do in this turn once this op applied: it ends here, and you are asked again only if the op is refused or answers something you have to read. Left out, its answer asks you again, also where another call of the same reply ends the turn: so where a reply is your last, say it on every op in it"
        });
        input
    }

    fn run(ctx: &ExecCtx, _: &Seat, args: CallArgs) -> Result<Run, Error> {
        let Written { bytes, inner } = written(ctx, &args.program, &args.op)?;
        let answered = reading(ctx, &args.program, &bytes)?;
        let read: Reading = Box::new(move |ctx, output| {
            let mut answer = answered(ctx, output)?;
            if let (false, Some(answer)) = (inner.is_empty(), answer.as_object_mut()) {
                answer.insert("holds".to_owned(), json!(inner));
            }
            Ok(answer)
        });
        let writes = vec![Write {
            target: args.program.clone(),
            payload: bytes.clone(),
            rollback: args.rollback,
        }];
        let sent = Run::Read { writes, read };
        crate::foreseen::checked(ctx, &args.program, &bytes, sent)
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
    const DESCRIPTION: &'static str = "An op of a program as the bytes its live code decodes, without sending it: written from JSON by the schema that code carries, as network_call writes the op it sends. An op that carries another program's op needs none of this, since network_call takes that op in it as JSON (what someone is asked to sign, a vote's op); it is for the bytes themselves. Answers the bytes as hex and their length, beside the program and the op they are. With payload in place of op, the way back: such bytes, as hex, read as the op they are, which says what an approvals request or a vote asks before you or a person answers it.";
    type Args = EncodeArgs;

    fn schema() -> Value {
        json!({
            "type": "object",
            "properties": {
                "program": {
                    "type": "string",
                    "description": "a program id, such as valset or ducktape-industries/approvals"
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
        match (args.op, args.payload) {
            (Some(op), None) => {
                let Written { bytes, inner } = written(ctx, &args.program, &op)?;
                let mut answer = json!({
                    "program": args.program,
                    "op": op_name(&op),
                    "hex": abi::hex(&bytes),
                    "len": bytes.len(),
                });
                if !inner.is_empty() {
                    answer["holds"] = json!(inner);
                }
                answer["note"] = json!(asks_nobody(ctx));
                Ok(answer)
            }
            (None, Some(payload)) => {
                let bytes = design::unhex(&payload)
                    .ok_or_else(|| invalid("payload is an op's bytes as hex digits"))?;
                let interface = schema_of(ctx, &args.program)?;
                let op = interface.decode_op(&bytes).map_err(refused)?;
                Ok(json!({ "op": unpacked(ctx, op) }))
            }
            _ => Err(invalid(
                "network_encode takes op, to write as bytes, or payload, to read as an op: give one",
            )),
        }
    }
}

// agents took the bytes for the end of the work, and gave them to a person to vote with
fn asks_nobody(ctx: &QueryCtx) -> String {
    let asked = match ctx.env().role(abi::role::APPROVALS) {
        Ok(approvals) => {
            format!("where someone else must sign it, ask them through {approvals}")
        }
        Err(_) => "where someone else must sign it, tell them what it does".to_owned(),
    };
    format!(
        "nothing is sent and nobody is asked yet, and the bytes are no use to a person: send the op itself with network_call, or {asked}"
    )
}

fn read_as_somebody(ctx: &dyn Keeps, sent: Vec<WholeOp>) -> Result<Reading, Error> {
    let each = sent
        .iter()
        .map(|sent| reading(ctx, &sent.program, &sent.op));
    let each: Vec<Reading> = each.collect::<Result<_, Error>>()?;
    Ok(Box::new(move |ctx, output| {
        let acted: Acted = abi::decode(output)
            .map_err(|_| invalid("ActAs answers what each op it sent answered, as bytes"))?;
        let each = each.into_iter().zip(&acted.answers);
        let mut said = each
            .map(|(read, answer)| read(ctx, answer.as_slice()))
            .collect::<Result<Vec<Value>, Error>>()?;
        Ok(match said.len() {
            1 => said.remove(0),
            _ => json!({ "answers": said }),
        })
    }))
}

pub(crate) fn reading(ctx: &dyn Keeps, program: &str, payload: &[u8]) -> Result<Reading, Error> {
    let as_somebody = super::entrusted::sends(ctx.query_ctx(), program, payload);
    if !as_somebody.is_empty() {
        return read_as_somebody(ctx, as_somebody);
    }
    let interface = schema_of(ctx, program)?;
    let (program, payload) = (program.to_owned(), payload.to_vec());
    Ok(Box::new(move |ctx, output| {
        let said = workspace_trait::said(ctx, &program, &payload, output);
        Ok(said.unwrap_or_else(|| interface.returned(&program, &payload, output)))
    }))
}

// What a request harness made by the `egress` trait came back with, whichever program answers it.
fn web_said(payload: &[u8], output: &[u8]) -> Option<Value> {
    Called::read(payload).filter(|called| called.of == egress_trait::NAME)?;
    let response = abi::decode::<http::Response>(output).ok()?;
    let mut said = json!({ "ok": true, "status": response.status, "headers": response.headers });
    said["body"] = serde_json::from_slice(&response.body)
        .unwrap_or_else(|_| json!(String::from_utf8_lossy(&response.body)));
    Some(said)
}

pub(crate) fn answered(ctx: &QueryCtx, program: &str, payload: &[u8], output: &[u8]) -> Value {
    if let Some(said) = web_said(payload, output) {
        return said;
    }
    let read = reading(ctx, program, payload).and_then(|read| read(ctx, output));
    match read {
        Ok(value) => value,
        Err(_) if output.is_empty() => json!({ "ok": true }),
        Err(error) => unread(output, &refusal(&error)),
    }
}
