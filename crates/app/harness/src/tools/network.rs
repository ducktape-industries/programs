//! Tools over the network's people: accounts as the identity role knows them.
use ::program::{AccountNumber, Error, QueryCtx};
use abi::open::Open;
use identity_role::{
    self as role, Category, Kind, Known, Reference, Standing, Which, name_and_number,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use store::PageRequest;

use super::{LISTED, Look, Seat, cursor_schema, next, object, page, unexpected};
use crate::schema::Keeps;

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

fn accounts(ctx: &QueryCtx, agent: AccountNumber, found: &[Known]) -> Result<Vec<Value>, Error> {
    let managers = found.iter().filter_map(|known| match known.kind() {
        Some(Kind::Program { manager, .. }) => Some(manager),
        _ => None,
    });
    let named = found.iter().map(|known| known.number).chain(managers);
    let called = tool_answers::names_of(ctx, named.collect())?;
    let said = |known: &Known| {
        let kind = match known.kind() {
            Some(known) => kind(&called, &known),
            None => json!("of a kind this build does not know"),
        };
        let name = called.get(&known.number);
        let kind = is_the_agent(agent, known.number, &kind);
        let mut said = json!({ "number": known.number, "name": name, "kind": kind });
        if let Some(status) = &known.status {
            said["status"] = json!(status.text);
        }
        said
    };
    Ok(found.iter().map(said).collect())
}

fn ask(ctx: &QueryCtx, agent: AccountNumber, query: role::Query) -> Result<role::Reply, Error> {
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

impl Look for Accounts {
    const NAME: &'static str = "network_accounts";
    const DOING: &'static str = "looking up accounts";
    const ICON: &'static str = "users";
    const DESCRIPTION: &'static str = "List the network's accounts in number order, or with name find those whose name starts with it or has a word that does: each one's number, its name, whether it is a user, a program account (as an agent is) or a system account, and the status it shows, such as that somebody is away. A name someone says may be a person's or an agent's: look here first. A page holds limit accounts (20 if omitted), and `next` reads on.";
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

    fn look(ctx: &dyn Keeps, seat: &Seat, args: AccountsArgs) -> Result<Value, Error> {
        let ctx = ctx.query_ctx();
        let which = match args.name {
            Some(starts) => Which::Named {
                starts,
                programs: true,
            },
            None => Which::Every,
        };
        let limit = args.limit.map_or(LISTED, u64::from);
        let page = PageRequest {
            limit: Some(limit),
            ..page(&args.cursor)?
        };
        let found = match ask(ctx, seat.agent, role::Query::Find { which, page })? {
            role::Reply::Listed(found) => found.accounts,
            other => return Err(unexpected("identity", "Listed", &other)),
        };
        let known: Vec<Known> = found.items.iter().filter_map(Open::read).collect();
        Ok(json!({
            "accounts": accounts(ctx, seat.agent, &known)?,
            "next": next(&found.next),
        }))
    }
}

#[derive(Deserialize)]
pub(crate) struct AccountArgs {
    number: u64,
}

pub(crate) struct Account;

impl Look for Account {
    const NAME: &'static str = "network_account";
    const DOING: &'static str = "looking up accounts";
    const ICON: &'static str = "users";
    const DESCRIPTION: &'static str = "One account of the network by number: its name, its kind and the status it shows, if it does.";
    type Args = AccountArgs;

    fn schema() -> Value {
        object(json!({ "number": { "type": "integer" } }), &["number"])
    }

    fn look(ctx: &dyn Keeps, seat: &Seat, args: AccountArgs) -> Result<Value, Error> {
        let ctx = ctx.query_ctx();
        let are = vec![Reference::Account(args.number)];
        let found = match ask(ctx, seat.agent, role::Query::Who { are })? {
            role::Reply::Known(found) => found.into_iter().flatten(),
            other => return Err(unexpected("identity", "Known", &other)),
        };
        let known: Vec<Known> = found.filter_map(|known| known.read()).collect();
        let account = accounts(ctx, seat.agent, &known)?.pop();
        Ok(json!({ "account": account }))
    }
}
