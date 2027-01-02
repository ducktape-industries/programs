//! What a role's crate says of its ops and queries names none that only the program here has: any other
//! program that fills the role says the same words, and has no such thing to send.
use std::collections::BTreeSet;

use borsh::BorshSchema;
use borsh::schema::Definition;
use program::tools::{Described, Tool, Tools};
use program::{Interface, Program};

/// The app's screens that are called as an op or a query of some program is.
const SCREENS: [&str; 1] = ["Nodes"];

struct Role {
    name: &'static str,
    said: Vec<Tool>,
    knows: BTreeSet<String>,
    program: BTreeSet<String>,
}

fn role<R: Interface, P: Program>() -> Role
where
    R::Op: BorshSchema + Described,
    R::Query: BorshSchema + Described,
    R::Reply: BorshSchema,
{
    let every = |told: Tools| -> Vec<Tool> { told.ops.into_iter().chain(told.queries).collect() };
    let asked = program::schema::contract::<R>();
    let enums = asked
        .definitions()
        .filter_map(|(_, definition)| match definition {
            Definition::Enum { variants, .. } => Some(variants),
            _ => None,
        });
    let program = every(P::tools()).into_iter();
    Role {
        name: R::NAME,
        said: every(Tools::of::<R::Op, R::Query>()),
        knows: enums.flatten().map(|(_, name, _)| name.clone()).collect(),
        program: program.map(|tool| tool.variant.to_owned()).collect(),
    }
}

fn roles() -> [Role; 12] {
    [
        role::<access_role::Contract, access::Access>(),
        role::<awaits_role::Contract, awaits::Awaits>(),
        role::<blobs_role::Contract, blobs::Blobs>(),
        role::<crosspond_role::Contract, crosspond::Crosspond>(),
        role::<encryption_role::Contract, encryption::Encryption>(),
        role::<halo_role::Contract, halo::Halo>(),
        role::<identity_role::Contract, identity::Identity>(),
        role::<mls_role::Contract, mls::Mls>(),
        role::<ownership_role::Contract, ownership::Ownership>(),
        role::<programs_role::Contract, programs::Programs>(),
        role::<scheduler_role::Contract, scheduler::Scheduler>(),
        role::<validators_role::Contract, valset::Valset>(),
    ]
}

// The words of `said` written as an op or a query is: with a capital, and one that opens a sentence only
// where another capital follows in it.
fn names(said: &str) -> BTreeSet<&str> {
    let mut opens = true;
    let words = said.split_whitespace().filter_map(|word| {
        let opened = std::mem::replace(&mut opens, word.ends_with(['.', ':', '?', '!']));
        let name = word.trim_matches(|end: char| !end.is_alphanumeric());
        let (first, rest) = name.split_at_checked(1)?;
        let is_capital = first.starts_with(char::is_uppercase);
        let is_a_name = !opened || rest.contains(char::is_uppercase);
        (is_capital && is_a_name).then_some(name)
    });
    words.collect()
}

#[test]
fn a_role_names_no_op_or_query_that_only_todays_program_has() {
    let roles = roles();
    let known: BTreeSet<&String> = roles.iter().flat_map(|role| &role.knows).collect();
    let programs: BTreeSet<&String> = roles.iter().flat_map(|role| &role.program).collect();
    let only_there: BTreeSet<&str> = programs
        .difference(&known)
        .map(|name| name.as_str())
        .collect();
    let mut told = Vec::new();
    for role in &roles {
        for tool in &role.said {
            let names = names(tool.description).into_iter();
            let names = names.filter(|name| only_there.contains(name) && !SCREENS.contains(name));
            told.extend(names.map(|name| format!("{} {}: {name}", role.name, tool.variant)));
        }
    }
    assert!(told.is_empty(), "{told:#?}");
}
