//! What the secrets view says.
use view::Words;

pub(crate) const SHARED: Words = crate::sentences::shared_with_you;
pub(crate) const PUT_NEW: Words = crate::sentences::put_new_value;
pub(crate) fn already_yours(name: &str) -> String {
    say!(you_already_have_secret_named, name)
}

pub(crate) fn gets_it(who: &str) -> String {
    say!(who_asked_for_it_and, who)
}

pub(crate) fn asks_here(who: &str, name: &str) -> String {
    say!(who_asks_for_name_on, who, name)
}

pub(crate) fn asked_for(name: &str) -> String {
    say!(name_is_asked_for_on, name)
}

pub(crate) fn unread(what: &str, why: &str) -> String {
    format!("{what}: {why}")
}

pub(crate) fn refused_of(name: &str, said: &str) -> String {
    format!("{name}: {said}")
}

pub(crate) fn untaken(why: &str) -> String {
    let why = view::design::clause(why);
    say!(vault_does_not_have_value, why)
}

pub(crate) fn policy(id: u64, name: Option<&str>) -> String {
    match name {
        Some(name) => name.to_owned(),
        None => say!(permission_id, id),
    }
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

pub(crate) fn take_off_said(who: &str, policy: Option<&str>) -> String {
    match policy {
        Some(policy) => say!(who_can_open_it_only, who, policy),
        None => say!(who_cant_open_it, who),
    }
}

pub(crate) fn take_policy_off_said(name: &str) -> String {
    say!(from_now_on_name_lets, name)
}

pub(crate) fn waits_for(owner: Option<&str>) -> String {
    match owner {
        Some(owner) => say!(waiting_for_owner_to_approve, owner),
        None => say!(waiting_for_your_approval_on).to_owned(),
    }
}

pub(crate) fn no_value_yet(owner: Option<&str>) -> String {
    match owner {
        Some(owner) => {
            say!(no_value_in_vault_yet, owner)
        }
        None => say!(no_value_in_vault_yet_it).to_owned(),
    }
}

pub(crate) fn coming(owner: Option<&str>) -> &'static str {
    match owner {
        Some(_) => say!(waiting_for_vault_it_comes),
        None => say!(approved_waiting_for_vault),
    }
}

pub(crate) fn only_here(owner: Option<&str>) -> String {
    match owner {
        Some(owner) => say!(only_this_device_can_open_it, owner),
        None => say!(only_this_device_can_open).to_owned(),
    }
}

pub(crate) fn failed_here(why: &str) -> String {
    say!(vault_could_not_answer_why, why)
}

pub(crate) fn account(number: u64, name: Option<&str>) -> String {
    match name {
        Some(name) => name.to_owned(),
        None => say!(account_number, number),
    }
}
