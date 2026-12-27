//! What the secrets view says.
pub(crate) const NAME: &str = "Secrets";
pub(crate) const YOURS: &str = "Your secrets";
pub(crate) const NONE_YET: &str = "No secrets yet";
pub(crate) const NONE_YET_HINT: &str =
    "Make one, then put its value in. The vault keeps it until you ask for it on a device.";
pub(crate) const PICK: &str = "Pick a secret";
pub(crate) const PICK_HINT: &str = "Its value and who can open it show here.";
pub(crate) const SHARED: &str = "Shared with you";
pub(crate) const SHARED_UNREAD: &str = "What others share with you did not read";
pub(crate) const MORE: &str = "More secrets";
pub(crate) const READING_MORE: &str = "Reading more secrets";
pub(crate) const MORE_UNREAD: &str = "More secrets did not read";
pub(crate) const READING: &str = "Reading";
pub(crate) const UNREAD: &str = "Your secrets did not read";
pub(crate) const SECRET_UNREAD: &str = "This secret did not read";
pub(crate) const SIGNED_OUT: &str = "Sign in to keep secrets";
pub(crate) const SIGNED_OUT_HINT: &str = "A secret belongs to the account that makes it.";
pub(crate) const NO_SECRET: &str = "You have no secret of this name";
pub(crate) const NO_SECRET_HINT: &str = "It was removed, or never made.";
pub(crate) const VALUE_UNREAD: &str = "Where its value stands did not read";
pub(crate) const WAITING_UNREAD: &str = "What waits for you did not read";
pub(crate) const HERE_UNREAD: &str = "What this device asked for did not read";
pub(crate) const MAY_UNREAD: &str = "Whether you can open this secret did not read";
pub(crate) const WHO: &str = "Who can open it";
pub(crate) const WHO_UNREAD: &str = "Who can open it did not read";
pub(crate) const ONLY_YOU: &str = "Only you";
pub(crate) const LET_IN: &str = "Let someone open it";
pub(crate) const LETTING_IN: &str = "Working";
pub(crate) const SEARCH: &str = "Search people and agents";
pub(crate) const HOW: &str =
    "They find it on this page, under Shared with you, and open it on their own device.";
pub(crate) const AGENT: &str = "Agent, has no device";
pub(crate) const AFAR: &str = "Another network, has no device here";
pub(crate) const AGENT_READS: &str = "Agent. It has no device to open it on";
pub(crate) const AFAR_READS: &str = "From another network. It has no device here to open it on";
pub(crate) const POLICY_READS: &str = "A permission you made earlier";
pub(crate) const POLICY_OPEN: &str = "See who";
pub(crate) const TAKE_OFF: &str = "Take off";
pub(crate) const NEW: &str = "New secret";
pub(crate) const NEW_NAME: &str = "Name, like github";
pub(crate) const NEW_LABEL: &str = "What it is, in a few words";
pub(crate) const MAKE: &str = "Make secret";
pub(crate) const KEPT: &str = "Kept by the vault";
pub(crate) const TAKING: &str = "Waiting for the vault to take it";
pub(crate) const NO_VALUE: &str = "No value in the vault";
pub(crate) const PUT_NEW: &str = "Put a new value";
pub(crate) const PUT_FIRST: &str = "Put a value";
pub(crate) const VALUE: &str = "Paste the value";
pub(crate) const PUT: &str = "Put value";
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const NO_VAULT: &str = "No node runs the vault yet, so there is nowhere to put a value.";
pub(crate) fn already_yours(name: &str) -> String {
    format!("You already have a secret named {name}.")
}
pub(crate) const WAITING: &str = "Waiting for you";
pub(crate) const ANSWER_IN_APPROVALS: &str = "Approve or decline it in Approvals";
pub(crate) const OPEN_APPROVALS: &str = "Open Approvals";
pub(crate) const HERE: &str = "On this device";
pub(crate) const ASK_HERE: &str = "Get it on this device";
pub(crate) const VALUE_FIRST: &str = "Put its value in first. Then you can get it here.";
pub(crate) const ASKED_HERE: &str = "Waiting for your approval on another device";
pub(crate) const DECLINED_HERE: &str = "Declined";
pub(crate) const APPROVED_HERE: &str = "Approved. Waiting for the vault";
pub(crate) const COMING_HERE: &str = "Waiting for the vault. It comes here by itself.";
pub(crate) const CAME_HERE: &str = "Its value came to this device";
pub(crate) const MASKED: &str = "The value, not shown";
pub(crate) const SHOWN: &str = "The value is shown";
pub(crate) const COPIED: &str = "Copied";
pub(crate) const SHOW: &str = "Show";
pub(crate) const HIDE: &str = "Hide";
pub(crate) const COPY: &str = "Copy";
pub(crate) const DONE: &str = "Done";
pub(crate) const ONLY_HERE: &str =
    "Only this device can open it. Done closes the ask; asking again needs your approval again.";
pub(crate) const NO_ASK: &str = "This ask is answered or gone";
pub(crate) const NO_ASK_HINT: &str = "Its asker closed it, or the secret was removed.";

pub(crate) fn gets_it(who: &str) -> String {
    format!("{who} asked for it and gets it once you put a value in")
}

pub(crate) fn asks_here(who: &str, name: &str) -> String {
    format!("{who} asks for {name} on a device")
}

pub(crate) fn asked_for(name: &str) -> String {
    format!("{name} is asked for on a device")
}

pub(crate) fn unread(what: &str, why: &str) -> String {
    format!("{what}: {why}")
}

pub(crate) fn refused_of(name: &str, said: &str) -> String {
    format!("{name}: {said}")
}

pub(crate) fn untaken(why: &str) -> String {
    let why = view::design::clause(why);
    format!("The vault does not have the value you put in: {why}. Put it in again.")
}

pub(crate) fn policy(id: u64, name: Option<&str>) -> String {
    match name {
        Some(name) => name.to_owned(),
        None => format!("Permission {id}"),
    }
}

pub(crate) fn from(owner: &str) -> String {
    format!("From {owner}")
}

pub(crate) fn from_with(owner: &str, label: &str) -> String {
    match label.is_empty() {
        true => from(owner),
        false => format!("From {owner}. {label}"),
    }
}

pub(crate) fn not_shared(name: &str) -> String {
    format!("{name} isn't shared with you")
}

pub(crate) fn not_shared_hint(owner: &str) -> String {
    format!("{owner} can let you open it.")
}

pub(crate) fn not_let_in(who: &str, why: &str) -> String {
    format!("{who} was not added: {why}")
}

pub(crate) fn not_taken_off(who: &str, why: &str) -> String {
    format!("{who} was not taken off: {why}")
}

pub(crate) fn take_off_named(who: &str) -> String {
    format!("Take {who} off")
}

pub(crate) fn take_off_ask(who: &str) -> String {
    format!("Take {who} off?")
}

pub(crate) fn take_off_said(who: &str, policy: Option<&str>) -> String {
    let ends = match policy {
        Some(policy) => format!("{who} can open it only if {policy} lets them"),
        None => format!("{who} can't open it"),
    };
    format!(
        "From now on {ends}. If {who} opened it before, {who} may still have the \
         value. To end that, change it where it is used, then put the new value here."
    )
}

pub(crate) fn take_policy_off_said(name: &str) -> String {
    format!(
        "From now on {name} lets nobody open it. Whoever opened it before may still have the \
         value. To end that, change it where it is used, then put the new value here."
    )
}

pub(crate) fn waits_for(owner: Option<&str>) -> String {
    match owner {
        Some(owner) => format!("Waiting for {owner} to approve"),
        None => ASKED_HERE.to_owned(),
    }
}

pub(crate) fn no_value_yet(owner: Option<&str>) -> String {
    match owner {
        Some(owner) => {
            format!("No value in the vault yet. It comes here once {owner} puts one in.")
        }
        None => "No value in the vault yet. It comes here once you put one in.".to_owned(),
    }
}

pub(crate) fn coming(owner: Option<&str>) -> &'static str {
    match owner {
        Some(_) => COMING_HERE,
        None => APPROVED_HERE,
    }
}

pub(crate) fn only_here(owner: Option<&str>) -> String {
    match owner {
        Some(owner) => format!(
            "Only this device can open it. If {owner} puts in a new value, press Done and get it again."
        ),
        None => ONLY_HERE.to_owned(),
    }
}

pub(crate) fn failed_here(why: &str) -> String {
    format!("The vault could not answer: {why}")
}

pub(crate) fn account(number: u64, name: Option<&str>) -> String {
    match name {
        Some(name) => name.to_owned(),
        None => format!("account {number}"),
    }
}
