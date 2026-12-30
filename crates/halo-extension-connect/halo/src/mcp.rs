//! MCP over HTTP for a connected agent account: one JSON-RPC message a POST, answered as JSON
//! (Streamable HTTP without a stream), with borsh-json's network tools. Reads run at this node's head;
//! every op is connect's Send, whose later answer is waited for in `calls.rs`.
use borsh_json::discover::{self, Ask, Refusal, Side};
use borsh_json::tools::Described;
use borsh_json::{Interface, spoken};
use connect::{Op, Query, Reply};
use program::Ctx;
use programs_role::{CarriedSections, Section};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::calls::{self, Told};
use crate::hosted::{self, said};
use crate::oauth::hashed;
use crate::wire::{Answer, Asked};

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

const REVISIONS: [&str; 3] = ["2024-11-05", "2025-03-26", "2025-06-18"];
const LATEST: &str = "2025-06-18";

pub(crate) struct Session {
    pub(crate) token: Vec<u8>,
    resource: String,
    account: u64,
    pub(crate) began: u64,
}

async fn session(ctx: &Ctx, door: &Asked, resource: String) -> Option<Session> {
    let bearer = door.header("authorization")?;
    let token = hashed(bearer.strip_prefix("Bearer ")?.trim());
    let asked = Query::Token {
        hash: token.clone(),
    };
    let Ok(Reply::Token(Some(view))) = hosted::connect(ctx, &asked).await else {
        return None;
    };
    (view.resource == resource).then_some(Session {
        token,
        resource,
        account: view.account,
        began: ctx.env().time,
    })
}

fn unauthorized(door: &Asked) -> Answer {
    let metadata = format!(
        "Bearer resource_metadata=\"{}/.well-known/oauth-protected-resource\"",
        door.base()
    );
    Answer::json(401, &json!({ "error": "invalid_token" })).with("www-authenticate", &metadata)
}

fn error(id: Value, code: i64, why: String) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": why } })
}

/// The answer, and the op that tells connect it was written, where nothing more of the call comes.
pub(crate) type Served = (Answer, Option<Op>);

pub(crate) async fn answered(ctx: &Ctx, door: &Asked) -> Served {
    let resource = format!("{}/mcp", door.base());
    let Some(session) = session(ctx, door, resource).await else {
        return (unauthorized(door), None);
    };
    let message: Value = match serde_json::from_slice(&door.body) {
        Ok(message) => message,
        Err(fault) => {
            let why = format!("the message is no JSON: {fault}");
            let answer = Answer::json(400, &error(Value::Null, PARSE_ERROR, why));
            return (answer, None);
        }
    };
    let Some(id) = message.get("id").cloned() else {
        return (Answer::empty(202), None);
    };
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        let a_response = message.get("result").is_some() || message.get("error").is_some();
        let answer = match a_response {
            true => Answer::empty(202),
            false => {
                let why = "a request names its method".to_owned();
                Answer::json(400, &error(id, INVALID_REQUEST, why))
            }
        };
        return (answer, None);
    };
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let answered = match method {
        "initialize" => Ok((initialize(&session, &params), None)),
        "ping" => Ok((json!({}), None)),
        "tools/list" => Ok((json!({ "tools": tools() }), None)),
        "tools/call" => call(ctx, &session, params).await,
        other => Err((METHOD_NOT_FOUND, format!("there is no method {other}"))),
    };
    let (reply, handed) = match answered {
        Ok((result, handed)) => {
            let reply = json!({ "jsonrpc": "2.0", "id": id, "result": result });
            (reply, handed)
        }
        Err((code, why)) => (error(id, code, why), None),
    };
    (Answer::json(200, &reply), handed)
}

fn initialize(session: &Session, params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let revision = asked
        .filter(|asked| REVISIONS.contains(asked))
        .unwrap_or(LATEST);
    let instructions = format!(
        "You act on this ducktape network as agent account {}, which a person connected and manages: every op you send is that account's. network_schema tells what each program does and how to write its ops and queries.",
        session.account
    );
    json!({
        "protocolVersion": revision,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": "ducktape", "version": env!("CARGO_PKG_VERSION") },
        "instructions": instructions,
    })
}

fn tools() -> Vec<Value> {
    [
        (
            discover::SCHEMA,
            discover::SCHEMA_DESCRIPTION.to_owned(),
            discover::schema_input(),
        ),
        (
            discover::QUERY,
            discover::QUERY_DESCRIPTION.to_owned(),
            discover::query_input(),
        ),
        (
            discover::CALL,
            calls::call_description(),
            discover::call_input(),
        ),
        (
            calls::ANSWER,
            calls::ANSWER_DESCRIPTION.to_owned(),
            calls::answer_input(),
        ),
    ]
    .into_iter()
    .map(|(name, description, input)| {
        json!({ "name": name, "description": description, "inputSchema": input })
    })
    .collect()
}

fn nothing() -> Value {
    json!({})
}

#[derive(Deserialize)]
struct Called {
    name: String,
    #[serde(default = "nothing")]
    arguments: Value,
}

async fn call(
    ctx: &Ctx,
    session: &Session,
    params: Value,
) -> Result<(Value, Option<Op>), (i64, String)> {
    let called: Called = serde_json::from_value(params).map_err(|fault| {
        let why = format!("tools/call takes a tool's name and its arguments: {fault}");
        (INVALID_PARAMS, why)
    })?;
    let told = match called.name.as_str() {
        discover::SCHEMA => Told::now(schema(ctx, called.arguments).await),
        discover::QUERY => Told::now(query(ctx, session, called.arguments).await),
        discover::CALL => Told::from(send(ctx, session, called.arguments).await),
        calls::ANSWER => Told::from(calls::asked(ctx, session, called.arguments).await),
        other => {
            let why = format!(
                "there is no tool {other}; the tools are {}, {}, {} and {}",
                discover::SCHEMA,
                discover::QUERY,
                discover::CALL,
                calls::ANSWER
            );
            return Err((INVALID_PARAMS, why));
        }
    };
    let handed = told.over.map(|call| Op::Handed {
        token: session.token.clone(),
        call,
    });
    let result = match told.said {
        Ok(value) => json!({ "content": [{ "type": "text", "text": value.to_string() }] }),
        Err(why) => json!({ "content": [{ "type": "text", "text": why }], "isError": true }),
    };
    Ok((result, handed))
}

pub(crate) fn args<T: DeserializeOwned>(tool: &str, arguments: Value) -> Result<T, String> {
    serde_json::from_value(arguments)
        .map_err(|fault| format!("{tool}'s arguments do not read: {fault}"))
}

fn declined(refusal: Refusal) -> String {
    match refusal {
        Refusal::Asked(why) | Refusal::Corrupt(why) => why,
    }
}

struct Code {
    interface: Result<Interface, String>,
    told: Result<Described, String>,
    guide: Option<Vec<u8>>,
}

fn described(tools: Section) -> Result<Described, String> {
    let tools = held(tools)?.ok_or_else(|| "its code carries no tools section".to_owned())?;
    borsh_json::tools::read(&tools)
}

fn held(section: Section) -> Result<Option<Vec<u8>>, String> {
    match section {
        Section::Read(section) => Ok(Some(section)),
        Section::Absent => Ok(None),
        Section::Unread(why) => Err(why),
    }
}

fn shaped(schema: Section) -> Result<Interface, String> {
    let schema = held(schema)?.ok_or_else(|| "its code carries no schema section".to_owned())?;
    Interface::read(&schema).map_err(|why| format!("its schema section {why}"))
}

async fn programs(ctx: &Ctx, asked: &programs_role::Query) -> Result<programs_role::Reply, String> {
    let programs = (ctx.env().role(abi::role::PROGRAMS).cloned()).map_err(said)?;
    hosted::read(ctx, &programs, asked).await.map_err(said)
}

pub(crate) async fn interface(ctx: &Ctx, program: &str) -> Result<Interface, String> {
    one(ctx, program).await?.interface
}

async fn one(ctx: &Ctx, program: &str) -> Result<Code, String> {
    let sections = [
        borsh_json::SECTION,
        program::tools::SECTION,
        program::tools::GUIDE_SECTION,
    ];
    let page = programs_role::PageRequest::default();
    let carried = carried(ctx, vec![program.to_owned()], &sections, page).await?;
    let Some(carried) = carried.items.into_iter().next() else {
        return Err(unknown(ctx, program).await?);
    };
    let [schema, tools, guide]: [Section; 3] = (carried.sections)
        .try_into()
        .map_err(|_| "programs answered other sections than were asked".to_owned())?;
    Ok(Code {
        interface: shaped(schema),
        told: described(tools),
        guide: held(guide)?,
    })
}

async fn carried(
    ctx: &Ctx,
    of: Vec<String>,
    sections: &[&str],
    page: programs_role::PageRequest,
) -> Result<programs_role::PageRows<CarriedSections>, String> {
    let asked = programs_role::Query::Carries {
        programs: of,
        sections: sections.iter().map(|name| (*name).to_owned()).collect(),
        page,
    };
    match programs(ctx, &asked).await? {
        programs_role::Reply::Carries(carried) => Ok(carried),
        _ => Err("programs answered Carries with another reply".to_owned()),
    }
}

async fn unknown(ctx: &Ctx, program: &str) -> Result<String, String> {
    match programs(ctx, &programs_role::Query::Roster).await? {
        programs_role::Reply::Roster { programs, .. } => {
            Ok(programs_role::no_program(program, &programs))
        }
        _ => Err("programs answered Roster with another reply".to_owned()),
    }
}

async fn roster(ctx: &Ctx) -> Result<Value, String> {
    let mut told = Vec::new();
    let mut page = programs_role::PageRequest::default();
    loop {
        let sections = [program::tools::SECTION];
        let carried = carried(ctx, Vec::new(), &sections, page.clone()).await?;
        for one in carried.items {
            let program = one.program;
            told.extend(
                (one.sections.into_iter()).map(|tools| (program.clone(), described(tools))),
            );
        }
        if carried.next.is_none() {
            return Ok(discover::roster(told));
        }
        page.after = carried.next;
    }
}

#[derive(Deserialize)]
struct SchemaArgs {
    program: Option<String>,
    op: Option<String>,
    query: Option<String>,
    whole: Option<bool>,
    guide: Option<bool>,
    heading: Option<String>,
}

async fn schema(ctx: &Ctx, arguments: Value) -> Result<Value, String> {
    let asked: SchemaArgs = args(discover::SCHEMA, arguments)?;
    let ask = Ask::of(
        asked.program,
        asked.op,
        asked.query,
        asked.whole,
        asked.guide,
        asked.heading,
    )?;
    match ask {
        Ask::Roster => roster(ctx).await,
        Ask::Index(program) => {
            let code = one(ctx, &program).await?;
            Ok(discover::index(&program, &code.interface?, &code.told?))
        }
        Ask::Whole(program) => {
            let interface = one(ctx, &program).await?.interface?;
            discover::whole(&program, &interface).map_err(declined)
        }
        Ask::Op(program, op) => unfolded(ctx, &program, Side::Op, &op).await,
        Ask::Query(program, query) => unfolded(ctx, &program, Side::Query, &query).await,
        Ask::Guide(program) => {
            let guide = one(ctx, &program).await?.guide;
            discover::guide_headings(&program, guide.as_deref()).map_err(declined)
        }
        Ask::Heading(program, heading) => {
            let guide = one(ctx, &program).await?.guide;
            discover::guide_section(&program, guide.as_deref(), &heading).map_err(declined)
        }
    }
}

async fn unfolded(ctx: &Ctx, program: &str, side: Side, name: &str) -> Result<Value, String> {
    let code = one(ctx, program).await?;
    discover::unfold(program, &code.interface?, &code.told?, side, name).map_err(declined)
}

#[derive(Deserialize)]
struct QueryArgs {
    program: String,
    query: Value,
}

async fn query(ctx: &Ctx, session: &Session, arguments: Value) -> Result<Value, String> {
    let asked: QueryArgs = args(discover::QUERY, arguments)?;
    let interface = interface(ctx, &asked.program).await?;
    let request = interface
        .encode_query(&spoken(&asked.query))
        .map_err(|fault| fault.to_string())?;
    let reader = reader(ctx, session).await?;
    let answer = hosted::asked_as(ctx, &reader, &asked.program, request)
        .await
        .map_err(said)?;
    Ok(discover::replied(&interface, &answer))
}

async fn reader(ctx: &Ctx, session: &Session) -> Result<String, String> {
    let name = format!("reader-{}", session.account);
    let key = hosted::key(ctx, &name).await.map_err(said)?;
    let read_as = hosted::reads_as(ctx, key.clone()).await.map_err(said)?;
    if read_as == Some(session.account) {
        return Ok(name);
    }
    let made = Op::Reader {
        token: session.token.clone(),
        resource: session.resource.clone(),
        key,
    };
    hosted::land(ctx, &made).await.map_err(calls::rejected)?;
    Ok(name)
}

#[derive(Deserialize)]
struct CallArgs {
    program: String,
    op: Value,
}

async fn send(ctx: &Ctx, session: &Session, arguments: Value) -> Result<Told, String> {
    let asked: CallArgs = args(discover::CALL, arguments)?;
    let interface = interface(ctx, &asked.program).await?;
    let payload = interface
        .encode_op(&spoken(&asked.op))
        .map_err(|fault| fault.to_string())?;
    let call = hosted::number_any_json_reader_holds(ctx)
        .await
        .map_err(said)?;
    let op = Op::Send {
        token: session.token.clone(),
        resource: session.resource.clone(),
        target: asked.program.clone(),
        payload: payload.clone(),
        call,
    };
    let output = hosted::land(ctx, &op).await.map_err(calls::rejected)?;
    let landed_at = ctx.env().height;
    match calls::kept(ctx, session, call, landed_at).await? {
        Some(_) => calls::first_answer(ctx, session, call).await,
        None => {
            let answer = calls::returned(ctx, &interface, &asked.program, &payload, &output).await;
            Ok(Told::now(Ok(answer)))
        }
    }
}
