//! Tools over the network's people and what they did: accounts as the identity role
//! profiles them, and an account's recent frames as the node's activity index keeps them.
use ::program::{AccountNumber, Error, ExecCtx, HashKind, code, invalid};
use egress_contract::{self as egress, http};
use identity_contract::{self as role, Category, Kind, Profile, Standing};
use serde::Deserialize;
use serde_json::{Value, json};
use store::PageRequest;

use super::service::whole;
use super::{LISTED, Run, Seat, Tool, cursor_schema, next, object, page, unexpected};
use crate::PART;

const NODE: &str = "node";
const ACTIVITY: &str = "/activity";
const REFUSAL: u8 = 5;
const REFUSED: u8 = 3;

fn kind(kind: &Kind) -> Value {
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
            json!(format!(
                "program account, {what} managed by account {manager}, {standing}{run}"
            ))
        }
        Kind::System(program) => json!(format!("system account of program {program}")),
        Kind::Foreign { link, account } => json!(format!(
            "a user of another network: account {account} there, over link {link}"
        )),
    }
}

fn account(number: AccountNumber, name: &str, of: &Kind) -> Value {
    json!({ "number": number, "name": name, "kind": kind(of) })
}

fn profile(profile: &Profile) -> Value {
    account(profile.number, &profile.name, &profile.kind)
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
    const DESCRIPTION: &'static str = "List the network's accounts in number order, or with name find those whose name starts with it or has a word that does: each one's number, its name and whether it is a user, a program account or a system account. A page holds limit accounts (20 if omitted), and `next` reads on.";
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
            .map(|cursor| cursor.parse::<u64>())
            .transpose()
            .map_err(|_| invalid("an accounts cursor is the account number to list after: use the next account number returned by the listing"))?;
        let asked = role::Query::Profiles {
            after,
            limit: args.limit.unwrap_or(LISTED as u32),
        };
        match ask(ctx, seat.agent, asked)? {
            role::Reply::Profiles { profiles, next } => Ok(Run::Done(json!({
                "accounts": profiles.iter().map(profile).collect::<Vec<_>>(),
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
    let accounts = faces.map(|face| account(face.number, &face.name, &face.kind));
    Ok(Run::Done(json!({
        "accounts": accounts.collect::<Vec<_>>(),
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
            role::Reply::Profile(found) => {
                Ok(Run::Done(json!({ "account": found.as_ref().map(profile) })))
            }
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

fn frames_of(output: &[u8]) -> Result<Value, Error> {
    let body = node_answer(output)?;
    let reply: activity_contract::Reply = abi::decode(&body).map_err(|fault| {
        let why = format!("the node's activity does not decode: {}", fault.sentence);
        Error::new(code::UNEXPECTED_REPLY, why)
    })?;
    let activity_contract::Reply::Frames(frames) = reply else {
        return Err(unexpected("node", "Acted", &reply));
    };
    let acted: Vec<Value> = frames
        .items
        .iter()
        .map(|frame| {
            json!({
                "height": frame.height,
                "position": frame.position,
                "time": frame.time,
                "program": frame.target,
                "applied": frame.applied,
            })
        })
        .collect();
    Ok(json!({ "frames": acted, "next": next(&frames.next) }))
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
    const DESCRIPTION: &'static str = "An account's recent frames on the network, newest first, as the connected node's activity index keeps them, one page at a time: the block, the program it targeted, and whether it applied. With height and position (a frame it listed), why that frame did not apply instead: its code and message, or null where it applied or the node kept no reason for it. A node that keeps no activity index refuses both; what your own calls did is then in your conversation's frames (harness Frames).";
    const WRITES: bool = true;
    const KIND: Option<crate::ToolKind> = Some(crate::ToolKind::Looks);
    type Args = ActivityArgs;

    fn schema() -> Value {
        object(
            json!({
                "account": { "type": "integer" },
                "limit": { "type": "integer", "minimum": 1, "description": "at most this many frames; the normal tool page if omitted" },
                "cursor": cursor_schema(),
                "height": { "type": "integer", "description": "with position: the block of a frame to say why it did not apply" },
                "position": { "type": "integer", "description": "with height: the frame's place in its block" },
            }),
            &["account"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: ActivityArgs) -> Result<Run, Error> {
        let (body, read): (Vec<u8>, super::Reading) = match (args.height, args.position) {
            (None, None) => {
                let mut page = page(&args.cursor)?;
                page.limit = Some(args.limit.unwrap_or(LISTED));
                let asked = activity_contract::Query::Acted {
                    account: args.account,
                    page,
                };
                (abi::encode(&asked), Box::new(frames_of))
            }
            (Some(height), Some(position)) => {
                let asked = [vec![REFUSAL], abi::encode(&(height, position))].concat();
                (asked, Box::new(refusal_of))
            }
            _ => {
                return Err(invalid(
                    "a frame is named by its height and its position together",
                ));
            }
        };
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
            read,
        })
    }
}
