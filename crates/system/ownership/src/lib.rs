//! The `ownership` program: who may write each owned key a program holds. The kernel asks it once
//! per run that wrote owned keys (`ownership::Ask::Guard`); it records each new key's owner and policy and
//! admits a change only where the key's policy admits the actor.
mod kept;
mod program;
mod refusals;
mod rules;
#[cfg(test)]
mod tests;
mod upgrade;

use ::program::{AccountNumber, ProgramId};
pub use ownership_contract::*;
pub use program::Ownership;

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let policy = |id: &PolicyId| field("policy", Value::text(format!("#{id}")));
    let (title, fields) = match op {
        Op::Create { name, write } => (
            format!("New policy · {name}"),
            vec![field("write", writers(write))],
        ),
        Op::CreateFor { owner, name, write } => (
            format!("New policy · {name}"),
            vec![field("owner", party(owner)), field("write", writers(write))],
        ),
        Op::CreateGroup {
            name,
            manager,
            members,
        } => (
            format!("New group · {name}"),
            vec![
                field("manager", party(manager)),
                field("members", accounts(members)),
            ],
        ),
        Op::EditGroup {
            group,
            name,
            manager,
        } => (
            format!("Edit group · {name}"),
            vec![
                field("group", Value::text(format!("#{group}"))),
                field("manager", party(manager)),
            ],
        ),
        Op::AmendGroup {
            group,
            name,
            manager,
        } => {
            let title = match name {
                Some(name) => format!("Change group · {name}"),
                None => "Change group".to_owned(),
            };
            let mut fields = vec![field("group", Value::text(format!("#{group}")))];
            fields.extend(
                manager
                    .iter()
                    .map(|manager| field("manager", party(manager))),
            );
            (title, fields)
        }
        Op::SetMembers { group, add, remove } => (
            format!("Members · group #{group}"),
            vec![
                field("add", accounts(add)),
                field("remove", accounts(remove)),
            ],
        ),
        Op::Edit {
            policy: id,
            name,
            write,
        } => (
            format!("Edit policy · {name}"),
            vec![policy(id), field("write", writers(write))],
        ),
        Op::Amend {
            policy: id,
            name,
            add,
            remove,
        } => {
            let title = match name {
                Some(name) => format!("Change policy · {name}"),
                None => "Change policy".to_owned(),
            };
            (
                title,
                vec![
                    policy(id),
                    field("add", parties(add)),
                    field("remove", parties(remove)),
                ],
            )
        }
        Op::Regrant {
            policy: id,
            name,
            to,
            add,
            remove,
        } => {
            let title = match name {
                Some(name) => format!("Change who may write · {name}"),
                None => "Change who may write".to_owned(),
            };
            let to = match to {
                Reach::Anyone => writers(&Writers::Anyone),
                Reach::Owner => writers(&Writers::Owner),
                Reach::Listed => Value::text("its owner and the ones it lists"),
            };
            (
                title,
                vec![
                    policy(id),
                    field("write", to),
                    field("add", parties(add)),
                    field("remove", parties(remove)),
                ],
            )
        }
        Op::AmendItem {
            program,
            key,
            name,
            add,
            remove,
            like,
        } => {
            let mut fields = vec![
                field("key", named(key)),
                field("add", parties(add)),
                field("remove", parties(remove)),
                field("new policy's name", Value::text(name)),
            ];
            fields.extend(like.iter().map(policy));
            (format!("Change who may write · {program}"), fields)
        }
        Op::Retire { policy: id } => ("Remove policy".into(), vec![policy(id)]),
        Op::Switch { from, to } => (
            "Switch a policy's items".into(),
            vec![
                field("from", Value::text(format!("#{from}"))),
                field("to", Value::text(format!("#{to}"))),
            ],
        ),
        Op::Relink {
            program,
            key,
            policy: id,
        } => (
            format!("Relink · {program}"),
            vec![field("key", named(key)), policy(id)],
        ),
        Op::Transfer { program, key, to } => (
            format!("Transfer · {program}"),
            vec![field("key", named(key)), field("to", party(to))],
        ),
        Op::SetDefault { scope, policy: id } => {
            let scope = scoped(scope);
            let chosen = match id {
                Some(id) => Value::text(format!("#{id}")),
                None => Value::text("cleared"),
            };
            (
                format!("Default policy · {scope}"),
                vec![field("policy", chosen)],
            )
        }
        Op::Adopt { items } => (
            "Record owners from before the guard".into(),
            vec![field("items", Value::count(items.len() as u64))],
        ),
        Op::Moved { from_key, to_key } => (
            "Move a record to another key".into(),
            vec![field("from", named(from_key)), field("to", named(to_key))],
        ),
        Op::Offer { to } => (
            "Offer a program the records of its keys".into(),
            vec![field("to", Value::Program(to.clone()))],
        ),
        Op::Withdraw { to } => (
            "Withdraw an offer of records".into(),
            vec![field("to", Value::Program(to.clone()))],
        ),
        Op::Take { from, keys } => (
            "Take the records a program offered".into(),
            vec![
                field("from", Value::Program(from.clone())),
                field("keys", Value::count(keys.len() as u64)),
            ],
        ),
        Op::Watch { deliver } => {
            let title = match deliver.is_empty() {
                true => "Stop hearing of keys handed over",
                false => "Hear of keys handed over",
            };
            let prefix = field("prefix", Value::count(deliver.len() as u64));
            (title.into(), vec![prefix])
        }
        Op::NameOwners { group } => (
            "Name the group that owns this network".into(),
            vec![field("group", Value::text(format!("#{group}")))],
        ),
        Op::Migrate { height, rows } => {
            let (table, first, last) = match rows {
                Rows::Records { first, last } => {
                    let at = |(program, key): &(ProgramId, Vec<u8>)| {
                        format!("{program} {}", design::preview(key))
                    };
                    ("records", first.as_ref().map(at), last.as_ref().map(at))
                }
                Rows::Policies { first, last } => {
                    let at = |id: &PolicyId| format!("#{id}");
                    ("policies", first.as_ref().map(at), last.as_ref().map(at))
                }
                Rows::Defaults { first, last } => {
                    let at = |(owner, scope): &(Party, Scope)| format!("{owner} {}", scoped(scope));
                    ("defaults", first.as_ref().map(at), last.as_ref().map(at))
                }
                Rows::Converted { first, last } => {
                    let at = |(program, list): &(ProgramId, String)| format!("{program} {list}");
                    (
                        "converted lists",
                        first.as_ref().map(at),
                        last.as_ref().map(at),
                    )
                }
            };
            let bound = |bound: Option<String>, open: &str| {
                Value::text(bound.unwrap_or_else(|| open.to_owned()))
            };
            (
                format!("Migrate · {table}"),
                vec![
                    field("height", Value::text(height.to_string())),
                    field("first", bound(first, "the first")),
                    field("last", bound(last, "the last")),
                ],
            )
        }
        Op::CarryOn => (
            "Move ownership's older rows on by a page".to_owned(),
            Vec::new(),
        ),
        Op::Index { limit } => (
            "Index".into(),
            vec![field("limit", Value::text(limit.to_string()))],
        ),
    };
    describe::Description { title, fields }
}

fn named(key: &[u8]) -> describe::Value {
    match visible_text_of(key) {
        Some(name) => describe::Value::text(name),
        None => describe::Value::bytes(key),
    }
}

const KEY_END: &[u8] = &[0, 0];

fn visible_text_of(key: &[u8]) -> Option<&str> {
    let unended = key.strip_suffix(KEY_END).unwrap_or(key);
    let seen = |letter: char| letter.is_alphanumeric() || letter.is_ascii_graphic();
    let name = std::str::from_utf8(unended).ok()?;
    (!name.is_empty() && name.chars().all(seen)).then_some(name)
}

fn scoped(scope: &Scope) -> String {
    match scope {
        Scope::Kind(kind) => format!("kind {kind}"),
        Scope::Program(program) => format!("program {program}"),
        Scope::Global => "everything".into(),
    }
}

fn party(party: &Party) -> describe::Value {
    match party {
        Party::Account(number) => describe::Value::Account(*number),
        Party::Program(program) => describe::Value::Program(program.clone()),
        Party::Group(_) | Party::Vote => describe::Value::text(party.to_string()),
    }
}

fn parties(parties: &[Party]) -> describe::Value {
    describe::Value::List(parties.iter().map(party).collect())
}

fn accounts(accounts: &[AccountNumber]) -> describe::Value {
    describe::Value::List(
        accounts
            .iter()
            .copied()
            .map(describe::Value::Account)
            .collect(),
    )
}

fn writers(write: &Writers) -> describe::Value {
    use describe::Value;
    match write {
        Writers::Anyone => Value::text("anyone"),
        Writers::Owner => Value::text("its owner"),
        Writers::Listed(parties) => Value::List(
            std::iter::once(Value::text("its owner"))
                .chain(parties.iter().map(party))
                .collect(),
        ),
    }
}
