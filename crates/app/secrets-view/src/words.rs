//! What the secrets view says.
use secrets_sealed::{Shut, ToChange};
use view::{Words, design};

use crate::open::AgentPicked;

pub(crate) const SHARED: Words = crate::sentences::shared_with_you;
pub(crate) const PUT_NEW: Words = crate::sentences::put_new_value;

pub(crate) fn already_yours(name: &str) -> String {
    say!(you_already_have_secret_named, name)
}

pub(crate) fn unread(what: &str, why: &str) -> String {
    format!("{what}: {why}")
}

pub(crate) fn refused_of(name: &str, said: &str) -> String {
    format!("{name}: {said}")
}

pub(crate) fn from(owner: &str) -> String {
    say!(from_owner, owner)
}

pub(crate) fn from_with(owner: &str, label: &str) -> String {
    match label.is_empty() {
        true => from(owner),
        false => say!(from_owner_label, owner, label),
    }
}

pub(crate) fn not_shared(name: &str) -> String {
    say!(name_isnt_shared_with_you, name)
}

pub(crate) fn not_shared_hint(owner: &str) -> String {
    say!(owner_can_let_you_open, owner)
}

pub(crate) fn not_let_in(who: &str, why: &str) -> String {
    say!(who_was_not_added_why, who, why)
}

pub(crate) fn not_taken_off(who: &str, why: &str) -> String {
    say!(who_was_not_taken_off, who, why)
}

pub(crate) fn take_off_named(who: &str) -> String {
    say!(take_who_off, who)
}

pub(crate) fn take_off_ask(who: &str) -> String {
    say!(ask_to_take_who_off, who)
}

pub(crate) fn take_off_said(who: &str) -> String {
    say!(who_cant_open_it, who)
}

pub(crate) fn let_in_ask(who: &str) -> String {
    say!(ask_to_let_who_in, who)
}

/// Who opens what `who`, an agent, may open; `manager` is null where whoever is asked manages it.
pub(crate) fn let_in_said(agent: &AgentPicked, who: &str, manager: Option<&str>) -> String {
    let computers = agent.on.join(", ");
    let on = match computers.is_empty() {
        true => say!(who_is_agent, who),
        false => say!(who_is_agent_on, who, computers),
    };
    match manager {
        Some(manager) => format!("{on} {}", say!(so_can_manager, manager, who)),
        None => on,
    }
}

/// Of one's own secret, or of one `from` somebody.
pub(crate) fn no_value(from: Option<&str>) -> String {
    match from {
        Some(owner) => say!(no_value_yet_it_comes, owner),
        None => say!(no_value_yet).to_owned(),
    }
}

pub(crate) fn no_copy(from: Option<&str>) -> String {
    match from {
        Some(owner) => say!(waiting_for_owners_device, owner),
        None => say!(you_have_no_copy).to_owned(),
    }
}

pub(crate) fn elsewhere(from: Option<&str>) -> [String; 2] {
    let none_left = match from {
        Some(owner) => say!(none_left_ask_owner, owner),
        None => say!(none_left_put_it_in).to_owned(),
    };
    [say!(open_secrets_on_another).to_owned(), none_left]
}

pub(crate) fn shut(why: &Shut, name: &str, from: Option<&str>) -> String {
    match why {
        Shut::NoSuchSecret => say!(you_have_no_secret_of).to_owned(),
        Shut::NotOffered => not_shared(name),
        Shut::NoValue => no_value(from),
        Shut::NoCopy => no_copy(from),
        Shut::OnAnotherDevice => say!(this_device_cant_open_it).to_owned(),
        Shut::Failed(error) => design::sentence(error),
    }
}

/// Why `owner` should change a value, each reason a sentence of its own, and what to do then.
pub(crate) fn to_change(why: &ToChange, owner: u64, named: impl Fn(u64) -> String) -> Vec<String> {
    let vault = (why.was_in_vault).then(|| say!(earlier_version_kept_it).to_owned());
    let left = why.key_left.iter().map(|account| match *account == owner {
        true => say!(key_left_your_account).to_owned(),
        false => say!(key_left_whos_account, who = named(*account)),
    });
    let taken_off =
        (why.taken_off.iter()).map(|account| say!(who_was_taken_off, who = named(*account)));
    let said = vault.into_iter().chain(left).chain(taken_off);
    said.chain([say!(then_put_new_one).to_owned()]).collect()
}

pub(crate) fn account(number: u64, name: Option<&str>) -> String {
    match name {
        Some(name) => name.to_owned(),
        None => say!(account_number, number),
    }
}
