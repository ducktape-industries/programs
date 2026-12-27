//! A policy, a party and a default's scope, in the words a person reads.
use ownership_contract::{Party, Scope, Writers};
use view::accounts::{Names, Principal};
use view::design::program_name;
use view::says;

use crate::kind;

pub fn writers(write: &Writers, owner: &Party, reader: Option<&Party>, names: &Names) -> String {
    let theirs = reader == Some(owner);
    let listed: Vec<String> = match write {
        Writers::Anyone => return says!("Anyone", "누구나").to_owned(),
        Writers::Owner => Vec::new(),
        Writers::Listed(parties) => parties
            .iter()
            .filter(|listed| *listed != owner)
            .map(|listed| party(listed, names))
            .collect(),
    };
    let named = party(owner, names);
    let (first, alone) = match theirs {
        true => (says!("You", "나"), says!("you", "나")),
        false => (named.as_str(), named.as_str()),
    };
    match listed.split_last() {
        None => says!(format!("Only {alone}"), format!("{alone}만")),
        Some((last, [])) => says!(format!("{first} and {last}"), format!("{first}, {last}")),
        Some((last, rest)) => says!(
            format!("{first}, {} and {last}", rest.join(", ")),
            format!("{first}, {}, {last}", rest.join(", "))
        ),
    }
}

pub fn party(party: &Party, names: &Names) -> String {
    match party {
        Party::Account(number) => names.member(&Principal::Account(*number)),
        Party::Program(program) => program.clone(),
        Party::Group(group) => names.group(*group),
        Party::Vote => says!("the validators' vote", "검증인 투표").to_owned(),
    }
}

// Where a default applies: "Everything", "Everything in chat", "Chat messages".
pub fn scope(scope: &Scope) -> String {
    match scope {
        Scope::Global => says!("Everything", "전체").to_owned(),
        Scope::Program(program) => {
            let program = program_name(program);
            says!(
                format!("Everything in {program}"),
                format!("{program} 전체")
            )
        }
        Scope::Kind(name) => kind(name).map_or_else(|| name.clone(), |kind| kind.label.to_owned()),
    }
}
