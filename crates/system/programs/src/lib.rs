//! The `programs` program: the roster of programs a network runs and the changes scheduled to
//! it, by the validators' vote or by the account that holds a name (`Query::Owner`), whose change
//! lands at least [`NOTICE`] blocks after it is made. What the kernel asks of it: the README.
mod program;
mod readers;
mod rules;
#[cfg(test)]
mod tests;

pub use program::Programs;
pub use store::{PageRequest, PageResponse};

use ::program::{AccountNumber, Error, Principal, QueryCtx, unauthorized, unexpected_reply};

pub use ::program::source::Source;
pub use programs_contract::*;

pub(crate) fn holds(
    ctx: &QueryCtx,
    holder: &Holder,
    account: AccountNumber,
) -> Result<bool, Error> {
    match holder {
        Holder::Vote => Ok(false),
        Holder::Account(held) => Ok(*held == account),
        Holder::Accounts(held) => Ok(held.contains(&account)),
        Holder::Group(group) => {
            let role = ctx.env().role(abi::role::OWNERSHIP)?.clone();
            let asked = ownership::Query::InGroup {
                group: *group,
                account,
            };
            match ctx.query::<ownership::Query, ownership::Reply>(role.clone(), &asked)? {
                ownership::Reply::InGroup(listed) => Ok(listed),
                other => Err(unexpected_reply(&role, "InGroup", &other)),
            }
        }
        Holder::Key(key) => {
            let role = ctx.env().role(abi::role::IDENTITY)?.clone();
            let asked = identity::Query::OfKey { key: key.clone() };
            match ctx.query::<identity::Query, identity::Reply>(role.clone(), &asked)? {
                identity::Reply::Number(number) => Ok(number == Some(account)),
                other => Err(unexpected_reply(&role, "OfKey", &other)),
            }
        }
    }
}

pub fn by_the_vote_or_the_names_holder(ctx: &QueryCtx, what: &str) -> Result<(), Error> {
    let name = ctx.env().program.clone();
    by_the_vote_or_the_holder_of(ctx, &name, what)
}

pub fn by_the_vote_or_the_holder_of(ctx: &QueryCtx, name: &str, what: &str) -> Result<(), Error> {
    let env = ctx.env();
    if env.authority().is_ok() {
        return Ok(());
    }
    let account = env.sender.as_ref().and_then(Principal::account);
    let held = match account {
        Some(account) => holder_lists(ctx, name, account)?,
        None => false,
    };
    if held {
        return Ok(());
    }
    Err(unauthorized(format!(
        "only the validators' vote or an account holding the name {name} (programs Owner) {what}"
    )))
}

pub fn holder_lists(ctx: &QueryCtx, name: &str, account: AccountNumber) -> Result<bool, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = Query::Owner(name.to_owned());
    let holder = match ctx.query::<Query, Reply>(programs.clone(), &asked)? {
        Reply::Owner { holder, .. } => holder,
        other => return Err(unexpected_reply(&programs, "Owner", &other)),
    };
    match holder {
        Some(holder) => holds(ctx, &holder, account),
        None => Ok(false),
    }
}

/// An op as a person reads it: a title and its fields. The source of the
/// `ducktape.describe` module this program ships (`make wasm-programs`).
fn scheduled_fields(scheduled: &Scheduled) -> (String, Vec<describe::Field>) {
    let height = describe::Value::Text(scheduled.height.to_string());
    change_fields(&scheduled.change, describe::field("height", height))
}

fn change_fields(change: &Change, when: describe::Field) -> (String, Vec<describe::Field>) {
    use describe::{Value, field};
    let mut fields = vec![
        field("change", Value::text(change.verb())),
        field("program", Value::Program(change.program().into())),
        when,
    ];
    fields.extend(
        change
            .code()
            .map(|code| field("code", Value::Hash(code.digest().to_vec()))),
    );
    match change {
        Change::Set(entry) => fields.push(field("params", Value::bytes(&entry.params))),
        Change::Publish { entry, roles } => {
            fields.push(field("params", Value::bytes(&entry.params)));
            fields.push(field(
                "roles",
                Value::List(roles.iter().map(Value::text).collect()),
            ));
        }
        Change::Rename { to, .. } => fields.push(field("to", Value::Program(to.clone()))),
        Change::Remove(_)
        | Change::SetView(_)
        | Change::RemoveView(_)
        | Change::SetHook(_)
        | Change::RemoveHook(_) => {}
    }
    (format!("Schedule · {}", change.program()), fields)
}

fn expected_value(expected: Option<abi::BlobId>) -> describe::Value {
    match expected {
        Some(code) => describe::Value::Hash(code.digest().to_vec()),
        None => describe::Value::text("nothing"),
    }
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let height = |height: &u64| field("height", Value::Text(height.to_string()));
    let (title, fields) = match op {
        Op::ScheduleOver {
            scheduled,
            expected,
        } => {
            let (title, mut fields) = scheduled_fields(scheduled);
            fields.push(field("expected", expected_value(*expected)));
            (title, fields)
        }
        Op::ScheduleOverIn {
            blocks,
            change,
            expected,
        } => {
            let when = field("in", Value::Text(format!("{blocks} blocks")));
            let (title, mut fields) = change_fields(change, when);
            fields.push(field("expected", expected_value(*expected)));
            (title, fields)
        }
        Op::Cancel {
            height: at,
            program,
        } => (
            format!("Cancel · {program}"),
            vec![
                field("program", Value::Program(program.clone())),
                height(at),
            ],
        ),
        Op::Fold => ("Take in the changes that landed".to_owned(), Vec::new()),
        Op::Own { program, holder } => (
            format!("Own · {program}"),
            vec![
                field("program", Value::Program(program.clone())),
                field("holder", holder_value(holder)),
            ],
        ),
        Op::OwnNamespace { namespace, holder } => (
            format!("Own namespace · {namespace}/"),
            vec![
                field("namespace", Value::text(format!("{namespace}/"))),
                field("holder", holder_value(holder)),
            ],
        ),
    };
    describe::Description { title, fields }
}

fn holder_value(holder: &Holder) -> describe::Value {
    use describe::Value;
    match holder {
        Holder::Vote => Value::text("the validators' vote"),
        Holder::Account(account) => Value::Account(*account),
        Holder::Accounts(accounts) => {
            Value::List(accounts.iter().copied().map(Value::Account).collect())
        }
        Holder::Group(group) => Value::text(format!("group #{group}")),
        Holder::Key(key) => {
            let hex: String = key.iter().map(|byte| format!("{byte:02x}")).collect();
            Value::text(format!("the account of key {hex}"))
        }
    }
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "-",
            "Cancel",
            "Own",
            "ScheduleOver",
            "ScheduleOverIn",
            "Fold",
            "OwnNamespace"
        ]
    );
}

#[test]
fn change_variants_only_append() {
    assert_eq!(
        describe::variants::<Change>(),
        [
            "Set",
            "Remove",
            "SetView",
            "RemoveView",
            "SetHook",
            "RemoveHook",
            "Publish",
            "Rename"
        ]
    );
}
