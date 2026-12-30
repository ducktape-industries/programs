//! A policy and a party in the words a person reads.
use ownership_role::{ONLY_ME, Party, Policy, Writers};
use view::accounts::{Names, Principal};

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

pub fn party(party: &Party, names: &Names) -> String {
    match party {
        Party::Account(number) => names.member(&Principal::Account(*number)),
        Party::Program(id) => match names.program_title(id) {
            Some(title) => format!("{title} ({id})"),
            None => id.clone(),
        },
        Party::Group(group) => names.group(*group),
        Party::Vote => say!(validators_vote).to_owned(),
    }
}
