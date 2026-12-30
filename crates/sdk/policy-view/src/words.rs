//! A policy, a party and a default's scope, in the words a person reads.
use ownership_contract::{ONLY_ME, Party, Policy, Scope, Writers};
use view::accounts::{Names, Principal};

use crate::kind;

pub fn writers(write: &Writers, owner: &Party, reader: Option<&Party>, names: &Names) -> String {
    let theirs = reader == Some(owner);
    let listed: Vec<String> = match write {
        Writers::Anyone => return say!(anyone).to_owned(),
        Writers::Owner => Vec::new(),
        Writers::Listed(parties) => parties
            .iter()
            .filter(|listed| *listed != owner)
            .map(|listed| party(listed, names))
            .collect(),
    };
    let named = party(owner, names);
    let (first, alone) = match theirs {
        true => (say!(you), say!(you_in_text)),
        false => (named.as_str(), named.as_str()),
    };
    match listed.split_last() {
        None => say!(only_alone, alone),
        Some((last, [])) => say!(first_and_last, first, last),
        Some((last, rest)) => say!(first_rest_and_last, first, rest = rest.join(", "), last),
    }
}

/// What `policy` is called to a reader. Its owner named it, and the one that lets them alone write calls
/// them "me", which nobody else is.
pub fn policy_name(policy: &Policy, reader: Option<&Party>) -> String {
    let is_the_readers = reader == Some(&policy.owner);
    match policy.name == ONLY_ME && !is_the_readers {
        true => say!(only_its_owner).to_owned(),
        false => policy.name.clone(),
    }
}

fn title<'a>(id: &str, names: &'a Names) -> Option<&'a str> {
    names
        .program_title(id)
        .or_else(|| crate::kinds::without_screen(id).map(|words| words.said()))
}

pub fn party(party: &Party, names: &Names) -> String {
    match party {
        Party::Account(number) => names.member(&Principal::Account(*number)),
        Party::Program(id) => match title(id, names) {
            Some(name) => format!("{name} ({id})"),
            None => id.clone(),
        },
        Party::Group(group) => names.group(*group),
        Party::Vote => say!(validators_vote).to_owned(),
    }
}

pub fn scope(scope: &Scope, names: &Names) -> String {
    match scope {
        Scope::Global => say!(everything).to_owned(),
        Scope::Program(program) => {
            let program = title(program, names).unwrap_or(program);
            say!(everything_in_program, program)
        }
        Scope::Kind(name) => kind(name).map_or_else(|| name.clone(), |kind| kind.label.to_owned()),
    }
}
