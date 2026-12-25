//! MCP over HTTP for a connected agent account: one JSON-RPC message a POST, answered as JSON
//! (Streamable HTTP without a stream), with borsh-json's network tools; reads run at this node's
//! head, and every op goes to connect's Act, which acts as the account the bearer token connects.
use borsh_json::discover::{self, Ask, Refusal, Side};
use borsh_json::tools::Described;
use borsh_json::{Interface, spoken};
use connect::{Op, Query, Reply};
use program::Ctx;
use programs_contract::Section;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::hosted::{self, said};
use crate::oauth::hashed;
use crate::wire::{Answer, Asked};

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

const REVISIONS: [&str; 3] = ["2024-11-05", "2025-03-26", "2025-06-18"];
const LATEST: &str = "2025-06-18";

struct Session {
    token: Vec<u8>,
    resource: String,
    account: u64,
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

pub(crate) async fn answered(ctx: &Ctx, door: &Asked) -> Answer {
    let resource = format!("{}/mcp", door.base());
    let Some(session) = session(ctx, door, resource).await else {
        return unauthorized(door);
    };
    let message: Value = match serde_json::from_slice(&door.body) {
        Ok(message) => message,
        Err(fault) => {
            let why = format!("the message is no JSON: {fault}");
            return Answer::json(400, &error(Value::Null, PARSE_ERROR, why));
        }
    };
    let Some(id) = message.get("id").cloned() else {
        return Answer::empty(202);
    };
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        let a_response = message.get("result").is_some() || message.get("error").is_some();
        return match a_response {
            true => Answer::empty(202),
            false => {
                let why = "a request names its method".to_owned();
                Answer::json(400, &error(id, INVALID_REQUEST, why))
            }
        };
    };
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let answered = match method {
        "initialize" => Ok(initialize(&session, &params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => call(ctx, &session, params).await,
        other => Err((METHOD_NOT_FOUND, format!("there is no method {other}"))),
    };
    let reply = match answered {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, why)) => error(id, code, why),
    };
    Answer::json(200, &reply)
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
            discover::SCHEMA_DESCRIPTION,
            discover::schema_input(),
        ),
        (
            discover::QUERY,
            discover::QUERY_DESCRIPTION,
            discover::query_input(),
        ),
        (
            discover::CALL,
            discover::CALL_DESCRIPTION,
            discover::call_input(),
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

async fn call(ctx: &Ctx, session: &Session, params: Value) -> Result<Value, (i64, String)> {
    let called: Called = serde_json::from_value(params).map_err(|fault| {
        let why = format!("tools/call takes a tool's name and its arguments: {fault}");
        (INVALID_PARAMS, why)
    })?;
    let ran = match called.name.as_str() {
        discover::SCHEMA => schema(ctx, called.arguments).await,
        discover::QUERY => query(ctx, session, called.arguments).await,
        discover::CALL => send(ctx, session, called.arguments).await,
        other => {
            let why = format!(
                "there is no tool {other}; the tools are {}, {} and {}",
                discover::SCHEMA,
                discover::QUERY,
                discover::CALL
            );
            return Err((INVALID_PARAMS, why));
        }
    };
    Ok(match ran {
        Ok(value) => json!({ "content": [{ "type": "text", "text": value.to_string() }] }),
        Err(why) => json!({ "content": [{ "type": "text", "text": why }], "isError": true }),
    })
}

fn args<T: DeserializeOwned>(tool: &str, arguments: Value) -> Result<T, String> {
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

async fn programs(
    ctx: &Ctx,
    asked: &programs_contract::Query,
) -> Result<programs_contract::Reply, String> {
    let programs = (ctx.env().role(abi::role::PROGRAMS).cloned()).map_err(said)?;
    hosted::read(ctx, &programs, asked).await.map_err(said)
}

async fn one(ctx: &Ctx, program: &str) -> Result<Code, String> {
    let sections = [
        borsh_json::SECTION,
        program::tools::SECTION,
        program::tools::GUIDE_SECTION,
    ];
    let asked = programs_contract::Query::CarriedBy {
        program: program.to_owned(),
        sections: sections.map(str::to_owned).to_vec(),
    };
    let programs_contract::Reply::CarriedBy(carried) = programs(ctx, &asked).await? else {
        return Err("programs answered CarriedBy with another reply".to_owned());
    };
    let Some(carried) = carried else {
        return Err(unknown(ctx, program).await?);
    };
    let [schema, tools, guide]: [Section; 3] = carried
        .try_into()
        .map_err(|_| "programs answered other sections than were asked".to_owned())?;
    Ok(Code {
        interface: shaped(schema),
        told: described(tools),
        guide: held(guide)?,
    })
}

async fn unknown(ctx: &Ctx, program: &str) -> Result<String, String> {
    match programs(ctx, &programs_contract::Query::Roster).await? {
        programs_contract::Reply::Roster { programs, .. } => {
            Ok(programs_contract::no_program(program, &programs))
        }
        _ => Err("programs answered Roster with another reply".to_owned()),
    }
}

async fn roster(ctx: &Ctx) -> Result<Value, String> {
    let mut told = Vec::new();
    let mut page = programs_contract::PageRequest::default();
    loop {
        let asked = programs_contract::Query::Carried {
            section: program::tools::SECTION.to_owned(),
            page: page.clone(),
        };
        let programs_contract::Reply::Carried(carried) = programs(ctx, &asked).await? else {
            return Err("programs answered Carried with another reply".to_owned());
        };
        let running = carried.items.into_iter();
        told.extend(running.map(|one| (one.program, described(one.section))));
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
    let interface = one(ctx, &asked.program).await?.interface?;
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
    hosted::land(ctx, &made)
        .await
        .map_err(|error| format!("rejected {}: {}", error.code, error.message))?;
    Ok(name)
}

#[derive(Deserialize)]
struct CallArgs {
    program: String,
    op: Value,
}

async fn send(ctx: &Ctx, session: &Session, arguments: Value) -> Result<Value, String> {
    let asked: CallArgs = args(discover::CALL, arguments)?;
    let interface = one(ctx, &asked.program).await?.interface?;
    let payload = interface
        .encode_op(&spoken(&asked.op))
        .map_err(|fault| fault.to_string())?;
    let act = Op::Act {
        token: session.token.clone(),
        resource: session.resource.clone(),
        target: asked.program.clone(),
        payload: payload.clone(),
    };
    let output = hosted::land(ctx, &act)
        .await
        .map_err(|error| format!("rejected {}: {}", error.code, error.message))?;
    Ok(interface.returned(&asked.program, &payload, &output))
}
