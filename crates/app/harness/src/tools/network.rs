//! Tools over the network's people: accounts as the identity role profiles them.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid};
use identity_contract::{self as role, Category, Kind, Profile, Standing, name_and_number};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use store::PageRequest;

use super::{LISTED, Run, Seat, Tool, cursor_schema, next, object, page, unexpected};

type Called = BTreeMap<AccountNumber, String>;

fn kind(called: &Called, kind: &Kind) -> Value {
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
            let named = called.get(manager).map_or("", String::as_str);
            let manager = name_and_number(named, *manager);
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

fn accounts(ctx: &QueryCtx, agent: AccountNumber, found: &[Profile]) -> Result<Vec<Value>, Error> {
    let managers = found.iter().filter_map(|profile| match profile.kind {
        Kind::Program { manager, .. } => Some(manager),
        Kind::User | Kind::System(_) | Kind::Foreign { .. } => None,
    });
    let named = found.iter().map(|profile| profile.number).chain(managers);
    let called = tool_answers::names_of(ctx, named.collect())?;
    let said = |profile: &Profile| {
        let kind = kind(&called, &profile.kind);
        let name = called.get(&profile.number);
        let kind = is_the_agent(agent, profile.number, &kind);
        json!({ "number": profile.number, "name": name, "kind": kind })
    };
    Ok(found.iter().map(said).collect())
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
                "accounts": accounts(ctx, seat.agent, &profiles)?,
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
    let profiles = faces.map(|face| Profile {
        number: face.number,
        name: face.name,
        kind: face.kind,
    });
    let profiles: Vec<Profile> = profiles.collect();
    Ok(Run::Done(json!({
        "accounts": accounts(ctx, agent, &profiles)?,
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
                let account = accounts(ctx, seat.agent, found.as_slice())?.pop();
                Ok(Run::Done(json!({ "account": account })))
            }
            other => Err(unexpected("identity", "Profile", &other)),
        }
    }
}
