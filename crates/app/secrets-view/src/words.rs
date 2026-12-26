//! What the secrets view says.
pub(crate) const NAME: &str = "Secrets";
pub(crate) const YOURS: &str = "Your secrets";
pub(crate) const NONE_YET: &str = "No secrets yet";
pub(crate) const NONE_YET_HINT: &str =
    "Make one, then put its value in. The vault keeps it until you ask for it on a device.";
pub(crate) const PICK: &str = "Pick a secret";
pub(crate) const PICK_HINT: &str = "Its value and what asks for it show here.";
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
pub(crate) const NEW: &str = "New secret";
pub(crate) const NEW_NAME: &str = "Name, like github";
pub(crate) const NEW_LABEL: &str = "What it is, in a few words";
pub(crate) const MAKE: &str = "Make secret";
pub(crate) const KEPT: &str = "Kept by the vault";
pub(crate) const TAKING: &str = "Waiting for the vault to take it";
pub(crate) const NO_VALUE: &str = "No value in the vault";
pub(crate) const PUT_NEW: &str = "Put a new value";
pub(crate) const VALUE: &str = "Paste the value";
pub(crate) const PUT: &str = "Put value";
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const NO_VAULT: &str = "No node runs the vault yet, so there is nowhere to put a value.";
pub(crate) const WAITING: &str = "Waiting for you";
pub(crate) const ANSWER_IN_APPROVALS: &str = "Approve or decline it in Approvals";
pub(crate) const OPEN_APPROVALS: &str = "Open Approvals";
pub(crate) const LOST: &str = "The vault lost its value";
pub(crate) const HERE: &str = "On this device";
pub(crate) const ASK_HERE: &str = "Get it on this device";
pub(crate) const ASKED_HERE: &str = "Waiting for your approval on another device";
pub(crate) const DECLINED_HERE: &str = "Declined";
pub(crate) const APPROVED_HERE: &str = "Approved. Waiting for the vault";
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
    format!("The vault could not take the value you put in: {why}. Put it in again.")
}

pub(crate) fn failed_here(why: &str) -> String {
    format!("The vault could not answer: {why}")
}

pub(crate) fn put_again(name: &str) -> String {
    format!("Put {name} again")
}

pub(crate) fn account(number: u64, name: Option<&str>) -> String {
    match name {
        Some(name) => name.to_owned(),
        None => format!("account {number}"),
    }
}
