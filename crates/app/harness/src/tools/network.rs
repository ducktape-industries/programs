//! Tools over the network's people and what they did: accounts as the identity role
//! profiles them, what an account did as the activity program keeps it, and why an op of it did not
//! apply, which the nodes alone know.
use ::program::{AccountNumber, Error, ExecCtx, HashKind, Principal, QueryCtx, code, invalid};
use egress_contract::{self as egress, http};
use identity_contract::{self as role, Category, Kind, Profile, Standing};
use serde::Deserialize;
use serde_json::{Value, json};
use store::PageRequest;

use super::service::whole;
use super::{
    LISTED, Names, Run, Seat, Tool, cursor_schema, next, object, page, principal, unexpected,
};
use crate::PART;

const NODE: &str = "node";
const ACTIVITY: &str = "/activity";
const REFUSAL: u8 = 5;
const REFUSED: u8 = 3;

fn managers<'k>(ctx: &QueryCtx, kinds: impl Iterator<Item = &'k Kind>) -> Names {
    let managers: Vec<Principal> = kinds
        .filter_map(|kind| match kind {
            Kind::Program { manager, .. } => Some(Principal::Account(*manager)),
            Kind::User | Kind::System(_) | Kind::Foreign { .. } => None,
        })
        .collect();
    Names::of(ctx, &managers)
}

fn kind(ctx: &QueryCtx, names: &Names, kind: &Kind) -> Value {
    match kind {
        Kind::User => json!("user"),
        Kind::Program {
            manager,
            category,
            standing,
            script,
        } => {
            let what = match category {
                Category::Agent => "an agent",
                Category::Resource => "of a resource,",
                Category::Computer => "of a computer,",
                Category::Other(_) => "of a kind this build does not know",
            };
            let standing = match standing {
                Standing::Active => "active",
                Standing::Suspended => "suspended",
                Standing::Revoked => "revoked",
            };
            let run = match script {
                Some(script) => format!(", its script calls program {}", script.calls),
                None => String::new(),
            };
            let manager = names.words(ctx, &Principal::Account(*manager));
            json!(format!(
                "program account, {what} managed by {manager}, {standing}{run}"
            ))
        }
        Kind::System(program) => json!(format!("system account of program {program}")),
        Kind::Foreign { link, account } => json!(format!(
            "a user of another network: account {account} there, over link {link}"
        )),
    }
}

// An agent asked what Bo did looked up its own number, and told of itself as of him.
fn is_the_agent(agent: AccountNumber, number: AccountNumber, said: &Value) -> Value {
    match (number == agent, said.as_str()) {
        (true, Some(said)) => json!(format!("you, {said}")),
        _ => said.clone(),
    }
}

fn accounts<'k>(
    ctx: &QueryCtx,
    agent: AccountNumber,
    found: impl Iterator<Item = (AccountNumber, &'k str, &'k Kind)> + Clone,
) -> Vec<Value> {
    let names = managers(ctx, found.clone().map(|(_, _, kind)| kind));
    found
        .map(|(number, name, of)| {
            let kind = is_the_agent(agent, number, &kind(ctx, &names, of));
            json!({ "number": number, "name": name, "kind": kind })
        })
        .collect()
}

fn read(profile: &Profile) -> (AccountNumber, &str, &Kind) {
    (profile.number, &profile.name, &profile.kind)
}

fn ask(ctx: &ExecCtx, agent: AccountNumber, query: role::Query) -> Result<role::Reply, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    crate::readers::query(ctx, agent, &identity, &query)
}

#[derive(Deserialize)]
pub(crate) struct AccountsArgs {
    name: Option<String>,
    cursor: Option<String>,
    limit: Option<u32>,
}

pub(crate) struct Accounts;

impl Tool for Accounts {
    const NAME: &'static str = "network_accounts";
    const DOING: &'static str = "looking up accounts";
    const ICON: &'static str = "users";
    const DESCRIPTION: &'static str = "List the network's accounts in number order, or with name find those whose name starts with it or has a word that does: each one's number, its name and whether it is a user, a program account (as an agent is) or a system account. A name someone says may be a person's or an agent's: look here first. A page holds limit accounts (20 if omitted), and `next` reads on.";
    type Args = AccountsArgs;

    fn schema() -> Value {
        object(
            json!({
                "name": { "type": "string", "description": "what the name, or a word of it, starts with, in any case; every account in number order if omitted" },
                "cursor": cursor_schema(),
                "limit": { "type": "integer", "minimum": 1, "description": "at most this many accounts; 20 if omitted" },
            }),
            &[],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: AccountsArgs) -> Result<Run, Error> {
        if let Some(starts) = args.name {
            let page = PageRequest {
                limit: args.limit.map(u64::from),
                ..page(&args.cursor)?
            };
            return named(ctx, seat.agent, starts, page);
        }
        let after = args
            .cursor
            .filter(|cursor| !cursor.is_empty())
            .map(|cursor| cursor.parse::<u64>())
            .transpose()
            .map_err(|_| invalid("an accounts cursor is the account number to list after: use the next account number returned by the listing"))?;
        let asked = role::Query::Profiles {
            after,
            limit: args.limit.unwrap_or(LISTED as u32),
        };
        match ask(ctx, seat.agent, asked)? {
            role::Reply::Profiles { profiles, next } => Ok(Run::Done(json!({
                "accounts": accounts(ctx, seat.agent, profiles.iter().map(read)),
                "next": next.map(|number| number.to_string()),
            }))),
            other => Err(unexpected("identity", "Profiles", &other)),
        }
    }
}

fn named(
    ctx: &ExecCtx,
    agent: AccountNumber,
    starts: String,
    page: PageRequest,
) -> Result<Run, Error> {
    let found = match ask(
        ctx,
        agent,
        role::Query::Named {
            starts,
            programs: true,
            page,
        },
    )? {
        role::Reply::Found(found) => found,
        other => return Err(unexpected("identity", "Named", &other)),
    };
    let faces = found.items.iter().filter_map(|face| face.read());
    let faces: Vec<_> = faces.collect();
    let found_here = faces
        .iter()
        .map(|face| (face.number, face.name.as_str(), &face.kind));
    Ok(Run::Done(json!({
        "accounts": accounts(ctx, agent, found_here),
        "next": next(&found.next),
    })))
}

#[derive(Deserialize)]
pub(crate) struct AccountArgs {
    number: u64,
}

pub(crate) struct Account;

impl Tool for Account {
    const NAME: &'static str = "network_account";
    const DOING: &'static str = "looking up accounts";
    const ICON: &'static str = "users";
    const DESCRIPTION: &'static str = "One account of the network by number: its name and kind.";
    type Args = AccountArgs;

    fn schema() -> Value {
        object(json!({ "number": { "type": "integer" } }), &["number"])
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: AccountArgs) -> Result<Run, Error> {
        match ask(
            ctx,
            seat.agent,
            role::Query::Profile {
                number: args.number,
            },
        )? {
            role::Reply::Profile(found) => Ok(Run::Done(
                json!({ "account": accounts(ctx, seat.agent, found.iter().map(read)).pop() }),
            )),
            other => Err(unexpected("identity", "Profile", &other)),
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct ActivityArgs {
    account: u64,
    cursor: Option<String>,
    limit: Option<u64>,
    height: Option<u64>,
    position: Option<u32>,
}

fn node_answer(output: &[u8]) -> Result<Vec<u8>, Error> {
    let response: http::Response = abi::decode(output).map_err(|fault| {
        let why = format!("the answer is no HTTP response: {}", fault.sentence);
        Error::new(code::UNEXPECTED_REPLY, why)
    })?;
    match response.status {
        200 => Ok(response.body),
        400 => {
            let refusal: abi::Refusal = abi::decode(&response.body).map_err(|fault| {
                let why = format!("the node's refusal does not decode: {}", fault.sentence);
                Error::new(code::UNEXPECTED_REPLY, why)
            })?;
            Err(Error::new(refusal.reason, refusal.sentence))
        }
        status => Err(Error::new(
            code::WRONG_STATE,
            format!(
                "the node answered {status}: {}",
                String::from_utf8_lossy(&response.body)
            ),
        )),
    }
}

const YOUR_OWN: &str = "these are your own acts and nobody else's: whoever you were asked about by name has another number, which network_accounts finds";
const SIGNED_NONE: &str = "an account is listed here by the ops signed with a key of its own, and an agent signs none: what one did stands in its conversations (harness Sessions lists them, Frames reads one), and the newest act of every account in subscriptions Newest";

fn did(
    ctx: &ExecCtx,
    agent: AccountNumber,
    account: AccountNumber,
    page: PageRequest,
) -> Result<Value, Error> {
    let from_the_newest = page.after.is_none();
    let asked = activity_contract::Query::Sent { account, page };
    let sent = match ctx.query(activity_contract::PROGRAM, &asked)? {
        activity_contract::Reply::Sent(sent) => sent,
        other => return Err(unexpected(activity_contract::PROGRAM, "Sent", &other)),
    };
    let frames: Vec<Value> = (sent.items.iter())
        .filter_map(|one| one.read())
        .map(|one| {
            json!({
                "height": one.height,
                "position": one.position,
                "time": crate::clock::utc(one.time),
                "program": one.program,
                "applied": one.applied,
            })
        })
        .collect();
    let who = principal(ctx, &Principal::Account(account));
    let who = is_the_agent(agent, account, &who);
    let mut answer = json!({ "account": who, "frames": frames, "next": next(&sent.next) });
    let signed_none = from_the_newest & sent.items.is_empty() & sent.next.is_none();
    let notes: Vec<&str> = [
        (account == agent).then_some(YOUR_OWN),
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

fn answered_by_a_node(ctx: &ExecCtx) -> Result<(), Error> {
    let egress_program = ctx.env().role(abi::role::EGRESS)?.clone();
    let asked = egress::Query::Service { name: NODE.into() };
    match ctx.query(egress_program.clone(), &asked)? {
        egress::Reply::Service(Some(_)) => Ok(()),
        egress::Reply::Service(None) => Err(Error::new(
            code::NOT_FOUND,
            "why an op did not apply is known to the nodes alone, and none here answers for it: whoever runs one opens it as egress's service node (egress Register, Assign, Endpoint). Whoever sent the op was told the reason as it was refused, so ask them; that it did not apply stands in the list this tool answers without height and position",
        )),
        other => Err(unexpected(&egress_program, "Service", &other)),
    }
}

fn refusal_of(output: &[u8]) -> Result<Value, Error> {
    let body = node_answer(output)?;
    let unread = || Error::new(code::UNEXPECTED_REPLY, "the node answered no refusal");
    let (tag, rest) = body.split_first().ok_or_else(unread)?;
    if *tag != REFUSED {
        return Err(unread());
    }
    let refusal: Option<Error> = abi::decode(rest).map_err(|_| unread())?;
    let why = refusal.map(|refusal| json!({ "code": refusal.code, "message": refusal.message }));
    Ok(json!({ "refusal": why }))
}

pub(crate) struct Activity;

impl Tool for Activity {
    const NAME: &'static str = "network_activity";
    const DOING: &'static str = "reading what was done";
    const ICON: &'static str = "rotate-ccw-clock";
    const DESCRIPTION: &'static str = "What an account did on the network, newest first, one page at a time: each op it sent, by its block, its place there, its time in UTC and the program it went to, and whether it applied. It tells programs and blocks, not what was said or made there: what people and agents are at, in words, is with the programs that keep it (tasks, rooms, changes, files), and the newest act of every account in one list is the subscriptions program's newest. With height and position (of an op it listed), why that one did not apply instead: its code and message, or null where it applied or the node kept no reason for it; the nodes alone know that, so it is answered only where one is open as egress's service node. It lists what an account signed itself, so an agent's list is empty: what an agent's calls did, and why one was refused, is in its conversations' frames (harness Frames).";
    const WRITES: bool = true;
    const KIND: Option<crate::ToolKind> = Some(crate::ToolKind::Looks);
    type Args = ActivityArgs;

    fn schema() -> Value {
        object(
            json!({
                "account": { "type": "integer", "description": "the account's number: network_accounts finds it by the name someone says" },
                "limit": { "type": "integer", "minimum": 1, "description": "at most this many ops; the normal tool page if omitted" },
                "cursor": cursor_schema(),
                "height": { "type": "integer", "description": "with position: the block of an op to say why it did not apply" },
                "position": { "type": "integer", "description": "with height: the op's place in its block" },
            }),
            &["account"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: ActivityArgs) -> Result<Run, Error> {
        let (height, position) = match (args.height, args.position) {
            (None, None) => {
                let mut page = page(&args.cursor)?;
                page.limit = Some(args.limit.unwrap_or(LISTED));
                return Ok(Run::Done(did(ctx, seat.agent, args.account, page)?));
            }
            (Some(height), Some(position)) => (height, position),
            _ => {
                return Err(invalid(
                    "a frame is named by its height and its position together",
                ));
            }
        };
        answered_by_a_node(ctx)?;
        let body = [vec![REFUSAL], abi::encode(&(height, position))].concat();
        let held = super::held_for(seat.thread, seat.call);
        let part = ctx.blob_put_on(HashKind::Sha256, PART, body, held)?;
        let request = egress::Request::Http {
            service: NODE.into(),
            head: http::Head {
                method: http::Method::Post,
                target: ACTIVITY.into(),
                headers: Vec::new(),
            },
            body: vec![part],
        };
        Ok(Run::Read {
            writes: whole(ctx, request)?,
            read: Box::new(refusal_of),
        })
    }
}
