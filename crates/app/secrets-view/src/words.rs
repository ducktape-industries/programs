//! What the secrets view says.
use secrets_sealed::{Shut, ToChange};
use view::{Words, design};

use crate::open::AgentPicked;

pub(crate) const SHARED: Words = crate::sentences::shared_with_you;
pub(crate) const PUT_NEW: Words = crate::sentences::replace;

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
    say!(ask_owner_to_share, owner)
}

pub(crate) fn not_let_in(who: &str, why: &str) -> String {
    say!(could_not_share_with_who, who, why)
}

pub(crate) fn not_taken_off(who: &str, why: &str) -> String {
    say!(could_not_remove_whos_access, who, why)
}

pub(crate) fn take_off_named(who: &str) -> String {
    say!(remove_whos_access, who)
}

pub(crate) fn take_off_ask(who: &str) -> String {
    say!(ask_to_remove_whos_access, who)
}

pub(crate) fn take_off_said(who: &str) -> String {
    say!(who_loses_access, who)
}

pub(crate) fn delete_ask(name: &str) -> String {
    say!(ask_to_delete_name, name)
}

pub(crate) fn delete_said(is_shared: bool) -> String {
    let undone = say!(this_cant_be_undone);
    match is_shared {
        true => format!("{undone} {}", say!(everyone_shared_with_loses_it)),
        false => undone.to_owned(),
    }
}

pub(crate) fn deleted(name: &str) -> String {
    say!(name_deleted, name)
}

pub(crate) fn not_deleted(name: &str, why: &str) -> String {
    say!(could_not_delete_name, name, why)
}

pub(crate) fn let_in_ask(who: &str) -> String {
    say!(ask_to_share_with_who, who)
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
        Some(owner) => say!(owner_has_not_added_one, owner),
        None => say!(no_value_yet).to_owned(),
    }
}

pub(crate) fn no_copy(from: Option<&str>) -> String {
    match from {
        Some(owner) => say!(waiting_for_owners_device, owner),
        None => say!(your_devices_dont_have_it).to_owned(),
    }
}

pub(crate) fn elsewhere(from: Option<&str>) -> [String; 2] {
    let none_left = match from {
        Some(owner) => say!(no_other_device_ask_owner, owner),
        None => say!(no_other_device_save_it).to_owned(),
    };
    [say!(open_secrets_on_another).to_owned(), none_left]
}

pub(crate) fn shut(why: &Shut, name: &str, from: Option<&str>) -> String {
    match why {
        Shut::NoSuchSecret => say!(secret_not_found).to_owned(),
        Shut::NotOffered => not_shared(name),
        Shut::NoValue => no_value(from),
        Shut::NoCopy => no_copy(from),
        Shut::OnAnotherDevice => say!(this_device_cant_open_it).to_owned(),
        Shut::Failed(error) => design::sentence(error),
        Shut::Unlanded(ended) => ended.message.clone(),
    }
}

/// That a value is worth rotating, by the first reason there is; none where there is none.
pub(crate) fn to_rotate(why: &ToChange, named: impl Fn(u64) -> String) -> Option<String> {
    let left = !why.key_left.is_empty();
    let reason = match why.taken_off.first() {
        _ if why.was_in_vault => say!(it_was_stored_unencrypted).to_owned(),
        Some(account) => say!(who_no_longer_has_access, who = named(*account)),
        None if left => say!(a_device_or_words_were_removed).to_owned(),
        None => return None,
    };
    Some(say!(consider_rotating, reason))
}

pub(crate) fn account(number: u64, name: Option<&str>) -> String {
    match name {
        Some(name) => name.to_owned(),
        None => say!(account_number, number),
    }
}
