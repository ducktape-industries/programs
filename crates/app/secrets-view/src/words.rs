//! What the secrets view says.
pub(crate) const NAME: &str = "Secrets";
pub(crate) const YOURS: &str = "Your secrets";
pub(crate) const NONE_YET: &str = "No secrets yet";
pub(crate) const NONE_YET_HINT: &str =
    "Make one, then put its value in. The vault keeps it; agents use it without seeing it.";
pub(crate) const MORE: &str = "More secrets than this page shows";
pub(crate) const READING: &str = "Reading…";
pub(crate) const NEW: &str = "New secret";
pub(crate) const NEW_NAME: &str = "Name, like github";
pub(crate) const NEW_LABEL: &str = "What it is, in a few words";
pub(crate) const MAKE: &str = "Make secret";
pub(crate) const KEPT: &str = "Kept by the vault";
pub(crate) const NO_VALUE: &str = "No value in the vault";
pub(crate) const PUT_NEW: &str = "Put a new value";
pub(crate) const VALUE: &str = "Paste the value";
pub(crate) const PUT: &str = "Put value";
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const NO_VAULT: &str = "No node runs the vault yet, so there is nowhere to put a value.";
pub(crate) const USES: &str = "Where it may be used";
pub(crate) const NO_USES: &str = "Nowhere yet: add an egress service, a web origin or compute.";
pub(crate) const SERVICE: &str =
    "Egress service or web origin, like github-api or https://api.github.com";
pub(crate) const ADD_SERVICE: &str = "Add service";
pub(crate) const ADD_COMPUTE: &str = "Add compute";
pub(crate) const REMOVE: &str = "Remove";
pub(crate) const PINNED: &str = "endpoint as allowed";
pub(crate) const UNPINNED: &str = "a run's environment";
pub(crate) const TRUSTED: &str = "Only on slots labelled";
pub(crate) const NO_TRUSTED: &str = "No slot label yet, so no node may receive it.";
pub(crate) const LABEL: &str = "Slot label, like trusted";
pub(crate) const ADD_LABEL: &str = "Add label";
pub(crate) const WAITING: &str = "Waiting for you";
pub(crate) const ONCE: &str = "Allow once";
pub(crate) const DECLINE: &str = "Decline";
pub(crate) const LOST: &str = "The vault lost its value";
pub(crate) const HERE: &str = "On this device";
pub(crate) const ASK_HERE: &str = "Get it on this device";
pub(crate) const ASKED_HERE: &str = "Waiting for your approval on another device";
pub(crate) const DECLINED_HERE: &str = "Declined";
pub(crate) const SHOW: &str = "Show";
pub(crate) const COPY: &str = "Copy";
pub(crate) const DONE: &str = "Done";
pub(crate) const ONLY_HERE: &str =
    "Only this device can open it. Done closes the ask; asking again needs your approval again.";
pub(crate) const NO_ASK: &str = "This ask is answered or gone";
pub(crate) const NO_ASK_HINT: &str = "Its asker closed it, or the secret was removed.";

pub(crate) fn always(who: &str) -> String {
    format!("Always allow {who}")
}

pub(crate) fn asks(who: &str, name: &str) -> String {
    format!("{who} asks to use {name}")
}

pub(crate) fn asks_here(who: &str, name: &str) -> String {
    format!("{who} asks for {name} on a device")
}

pub(crate) fn at(dest: &str) -> String {
    format!("at {dest}")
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
