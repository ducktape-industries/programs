//! What a connection's op answers after the run that sent it. Its request stays open for the answer a
//! little less than the 60 seconds MCP's TypeScript SDK waits; past that it is answered `under_way`
//! with the call's number, on which `network_answer` waits in the same way.
use awaits_contract::{WorkEnd, WorkWent};
use borsh_json::{Interface, discover};
use connect::{CallGlance, CallRow, PageRequest, Query, Reply, Stands};
use program::kernel::error_from;
use program::{Ctx, Error};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::hosted::{self, said};
use crate::mcp::{Session, args, interface};

const MILLISECONDS_A_REQUEST_STAYS_OPEN: u64 = 45_000;

const MORE_COMES: &str = "Some ops are answered only once something was done, as a command on a computer or a page of the web is: the answer is waited for, up to 45 seconds. One that takes longer comes back as `under_way` with its `call` number, on which network_answer waits further; so does work that goes on after its first answer, such as a merge or a vote, and it isn't done until network_answer says how it ended. Nothing is streamed to you, so ask workspace and egress for delivery whole, and a compute run with an empty deliver, which answers how the run ended.";

pub(crate) const ANSWER: &str = "network_answer";
pub(crate) const ANSWER_DESCRIPTION: &str = "What a network_call that came back `under_way` came to. With its `call` number, it waits up to 45 seconds for what comes next and answers that as network_call does, or `under_way` again: ask once more then. Once all of it came, it is handed over once and asked for no more. With no call, it lists the calls of this connection that are still open or whose answer you have not read, as after a request that was cut off. Only the connection that sent a call can ask for it here, but what programs answer is public on this network's chain like everything else, so let no op answer a secret.";

pub(crate) fn call_description() -> String {
    format!("{} {MORE_COMES}", discover::CALL_DESCRIPTION)
}

pub(crate) fn answer_input() -> Value {
    let call = json!({
        "type": "integer",
        "description": "the number network_call answered under_way with; omitted, the calls there are",
    });
    json!({ "type": "object", "properties": { "call": call }, "required": [] })
}

/// What a tool says, and the call of which nothing more comes once the client has heard it.
pub(crate) struct Told {
    pub(crate) said: Result<Value, String>,
    pub(crate) over: Option<u64>,
}

impl Told {
    pub(crate) fn now(said: Result<Value, String>) -> Told {
        Told { said, over: None }
    }
}

impl From<Result<Told, String>> for Told {
    fn from(told: Result<Told, String>) -> Told {
        told.unwrap_or_else(|why| Told::now(Err(why)))
    }
}

pub(crate) fn rejected(error: Error) -> String {
    format!("rejected {}: {}", error.code, error.message)
}

#[derive(Deserialize)]
struct AnswerArgs {
    call: Option<u64>,
}

pub(crate) async fn asked(ctx: &Ctx, session: &Session, arguments: Value) -> Result<Told, String> {
    let asked: AnswerArgs = args(ANSWER, arguments)?;
    match asked.call {
        Some(call) => heard(ctx, session, call, over).await,
        None => Ok(Told::now(Ok(listed(ctx, session).await?))),
    }
}

fn over(stands: &Stands) -> bool {
    matches!(stands, Stands::Over { .. })
}

pub(crate) async fn first_answer(ctx: &Ctx, session: &Session, call: u64) -> Result<Told, String> {
    heard(ctx, session, call, |stands| *stands != Stands::Open).await
}

async fn heard(
    ctx: &Ctx,
    session: &Session,
    call: u64,
    enough: impl Fn(&Stands) -> bool,
) -> Result<Told, String> {
    let mut height = ctx.env().height;
    loop {
        let row = kept(ctx, session, call, height).await?.ok_or_else(|| {
            format!(
                "this connection has no call {call} to hear of: its answer was read already, or another connection sent it. {ANSWER} with no call lists the ones it has"
            )
        })?;
        let waited = ctx.env().time.saturating_sub(session.began);
        let answers_now = enough(&row.stands) || waited >= MILLISECONDS_A_REQUEST_STAYS_OPEN;
        if answers_now {
            return told(ctx, call, row).await;
        }
        height = height.max(ctx.env().height) + 1;
    }
}

pub(crate) async fn kept(
    ctx: &Ctx,
    session: &Session,
    call: u64,
    height: u64,
) -> Result<Option<CallRow>, String> {
    let token = session.token.clone();
    let asked = Query::Called { token, call };
    let answered = hosted::connect_from(ctx, height, &asked).await;
    let Reply::Called(row) = answered.map_err(rejected)? else {
        return Err("connect answered Called with another reply".to_owned());
    };
    row.map(|row| {
        row.read()
            .ok_or_else(|| "connect answered Called with a call that does not read".to_owned())
    })
    .transpose()
}

async fn told(ctx: &Ctx, call: u64, row: CallRow) -> Result<Told, String> {
    let (answer, end) = match row.stands {
        Stands::Open => {
            let says = format!("No answer yet: ask {ANSWER} with this call.");
            let under_way = json!({ "under_way": { "call": call, "says": says } });
            return Ok(Told::now(Ok(under_way)));
        }
        Stands::GoesOn { output, about } => {
            let mut answer = read(ctx, &row.program, &row.op, &output).await;
            let says = format!(
                "Not done yet: this is the first answer, and the work goes on. {ANSWER} with this call says how it ends."
            );
            answer["under_way"] = json!({ "call": call, "about": about, "says": says });
            return Ok(Told::now(Ok(answer)));
        }
        Stands::Over { answer, end } => (answer, end),
    };
    let said = match answer {
        Ok(output) => {
            let mut answer = read(ctx, &row.program, &row.op, &output).await;
            if let Some(end) = end {
                answer["ended"] = ended(end);
            }
            Ok(answer)
        }
        Err(refusal) => Err(rejected(error_from(refusal))),
    };
    Ok(Told {
        said,
        over: Some(call),
    })
}

async fn read(ctx: &Ctx, program: &str, op: &[u8], output: &[u8]) -> Value {
    match interface(ctx, program).await {
        Ok(interface) => returned(&interface, program, op, output),
        Err(why) => borsh_json::unread(output, &why),
    }
}

pub(crate) fn returned(interface: &Interface, program: &str, op: &[u8], output: &[u8]) -> Value {
    let by_a_machine = match program {
        workspace::PROGRAM => workspace::said(op, output),
        _ => None,
    };
    by_a_machine.unwrap_or_else(|| interface.returned(program, op, output))
}

fn ended(end: WorkEnd) -> Value {
    let went = match end.went {
        WorkWent::Done => "done",
        WorkWent::Failed => "failed",
        WorkWent::Withdrawn => "withdrawn",
    };
    json!({ "went": went, "said": end.said, "link": end.link })
}

async fn listed(ctx: &Ctx, session: &Session) -> Result<Value, String> {
    let mut calls = Vec::new();
    let mut page = PageRequest::default();
    loop {
        let asked = Query::Calls {
            token: session.token.clone(),
            page: page.clone(),
        };
        let Reply::Calls(held) = hosted::connect(ctx, &asked).await.map_err(said)? else {
            return Err("connect answered Calls with another reply".to_owned());
        };
        calls.extend(held.items.iter().filter_map(|one| one.read()).map(glanced));
        if held.next.is_none() {
            return Ok(json!({ "calls": calls }));
        }
        page.after = held.next;
    }
}

fn glanced(glance: CallGlance) -> Value {
    json!({
        "call": glance.call,
        "program": glance.program,
        "sent_at_height": glance.since,
        "about": glance.about,
        "answered_in_full": glance.over,
    })
}
