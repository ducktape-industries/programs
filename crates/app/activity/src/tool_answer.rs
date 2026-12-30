//! The network_activity tool: what an account sent, from activity's own rows, or why an op of it did
//! not apply, which the nodes alone know and one of them is asked.
use ::program::abi::role::halo::http;
use ::program::abi::{self, Refusal};
use ::program::{Ctx, Error, ExecCtx, HashKind, Principal, code, invalid, wrong_state};
use activity_contract::tool::{ToolOp, ToolSaid};
use pending_trait::Delivery;
use serde_json::{Value, json};
use store::PageRequest;
use tool_answers::{limited, next, principal_named, utc};

pub const FILES: [(&str, &str); 1] = [(
    "network_activity",
    include_str!("../tools/network_activity.toml"),
)];

/// The service a node answers its own reads at, and the read that says why an op was refused: its
/// tag before the op's place, and the tag of the answer.
const NODE: &str = "node";
const READS: &str = "/activity";
const WHY_REFUSED: u8 = 5;
const REFUSED: u8 = 3;

const ASKED: &str = "part";
const ASKED_LINE: &[u8] = b"asked";

const YOUR_OWN: &str = "these are your own acts and nobody else's: whoever you were asked about by name has another number, which network_accounts finds";
const SIGNED_NONE: &str = "an account is listed here by the ops signed with a key of its own, and an agent signs none: what one did stands in its conversations (harness Sessions lists them, Frames reads one), and the newest act of every account in subscriptions Newest";

pub(crate) fn titled(tool: &ToolOp) -> String {
    match tool {
        ToolOp::Did {
            height: Some(height),
            position: Some(position),
            ..
        } => format!("Read why the op at block {height}, place {position} did not apply"),
        ToolOp::Did { account, .. } => format!("Read what account {account} sent"),
    }
}

pub(crate) async fn run(ctx: &Ctx, tool: ToolOp) -> Result<ToolSaid, Error> {
    let ToolOp::Did {
        account,
        limit,
        cursor,
        height,
        position,
    } = tool;
    let answer = match (height, position) {
        (None, None) => sent(ctx, account, limited(&cursor, limit)?)?,
        (Some(height), Some(position)) => why_refused(ctx, height, position).await?,
        _ => {
            return Err(invalid(
                "a frame is named by its height and its position together",
            ));
        }
    };
    Ok(ToolSaid {
        json: answer.to_string(),
    })
}

fn sent(ctx: &ExecCtx, account: u64, page: PageRequest) -> Result<Value, Error> {
    let from_the_newest = page.after.is_none();
    let sent = crate::rules::sent(ctx, account, &page)?;
    let frames: Vec<Value> = (sent.items.iter())
        .filter_map(|one| one.read())
        .map(|one| {
            json!({
                "height": one.height,
                "position": one.position,
                "time": utc(one.time),
                "program": one.program,
                "applied": one.applied,
            })
        })
        .collect();
    let is_the_asker = ctx.sender_account()? == account;
    let named = principal_named(ctx, &Principal::Account(account));
    let who = match is_the_asker {
        true => format!("you, {named}"),
        false => named,
    };
    let mut answer = json!({ "account": who, "frames": frames, "next": next(&sent.next) });
    let signed_none = from_the_newest & sent.items.is_empty() & sent.next.is_none();
    let notes: Vec<&str> = [
        is_the_asker.then_some(YOUR_OWN),
        signed_none.then_some(SIGNED_NONE),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !notes.is_empty() {
        answer["note"] = json!(notes.join("; "));
    }
    Ok(answer)
}

async fn why_refused(ctx: &Ctx, height: u64, position: u32) -> Result<Value, Error> {
    // egress holds what it was asked from the moment it takes it, so each question lets go of the last
    ctx.blob_release_lines(ASKED_LINE);
    let body = [vec![WHY_REFUSED], abi::encode(&(height, position))].concat();
    let part = ctx.blob_put_on(HashKind::Sha256, ASKED, body, ASKED_LINE)?;
    let asked = egress_trait::Request {
        service: NODE.into(),
        head: http::Head {
            method: http::Method::Post,
            target: READS.into(),
            headers: Vec::new(),
        },
        body: vec![part],
        delivery: Delivery::Whole,
    };
    let refusal = refusal_in(egress_trait::request(ctx, asked).await?)?;
    let why = refusal.map(|refusal| json!({ "code": refusal.code, "message": refusal.message }));
    Ok(json!({ "refusal": why }))
}

fn refusal_in(answer: http::Response) -> Result<Option<Error>, Error> {
    let unread =
        |what: &str| Error::new(code::UNEXPECTED_REPLY, format!("the node answered {what}"));
    match answer.status {
        200 => match answer.body.split_first() {
            Some((&REFUSED, refusal)) => {
                abi::decode(refusal).map_err(|_| unread("a refusal that does not decode"))
            }
            _ => Err(unread("no refusal")),
        },
        400 => {
            let refused: Refusal =
                abi::decode(&answer.body).map_err(|_| unread("400 with no reason that decodes"))?;
            Err(Error::new(refused.reason, refused.sentence))
        }
        status => Err(wrong_state(format!(
            "the node answered {status}: {}",
            String::from_utf8_lossy(&answer.body)
        ))),
    }
}
