//! How a quickchat is named on screen, the route that opens one, and the view's other words.

pub const LIST: &str = "Quickchats";
pub const ONE: &str = "Quickchat";
pub const NEW: &str = "New quickchat";
pub const NONE_YET: &str = "No quickchats yet";
pub const NONE_YET_HINT: &str = "Write to an agent to start one.";
pub const NO_ACCOUNT: &str = "No account on this network";
pub const NO_ACCOUNT_HINT: &str = "Your quickchats are listed here once you have one.";
pub const NO_ACCOUNT_ASKS: &str = "You need an account on this network to ask an agent.";
pub const LOCKED: &str = "This device's key is locked";
pub const LOCKED_HINT: &str = "Unlock it to see your quickchats.";
pub const LOCKED_ASKS: &str = "Unlock this device's key to ask an agent.";
pub const KEY_FAILED: &str = "This device's key could not be opened";
pub const GONE: &str = "No such quickchat";
pub const GONE_HINT: &str = "This network holds no quickchat by that number.";
pub const READING: &str = "Reading";
pub const RENAME: &str = "Rename this quickchat";
pub const NAMING: &str = "The quickchat’s name";
pub const CANCEL: &str = "Cancel";
pub const SEND: &str = "Send";
pub const SENT: &str = "Sent";
pub const DRAFT: &str = "Ask…";
pub const CHOOSE: &str = "Choose an agent";
pub const CHOOSING: &str = "The agent new quickchats open with";
pub const FIND: &str = "Find an agent";
pub const NOBODY_NAMED: &str = "No agent by that name";
pub const NO_AGENTS: &str = "No agent answers you here yet. Set one up in Agents.";
pub const OPEN_AGENTS: &str = "Open Agents";
pub const IN_DOUBT: &str =
    "Sent, but no answer came back. Send again to check: it won't open a second quickchat.";

pub fn route_of(route: &str) -> Option<u64> {
    let taken = view::wire::manifest::Taken::of_taken(
        route.trim_matches('/'),
        quickchat_contract::QUICKCHAT,
    )?;
    taken.id.parse().ok()
}

pub fn item_of(route: &str) -> String {
    route_of(route).map_or_else(String::new, |quickchat| quickchat.to_string())
}

pub fn agent(account: u64, name: Option<&str>) -> String {
    match name {
        Some(name) => format!("with {name}"),
        None => format!("with account {account}"),
    }
}

pub fn ask(name: &str) -> String {
    format!("Ask {name}…")
}

pub fn title(title: &str) -> String {
    format!("{title}, {RENAME}")
}

pub fn chooses(name: &str) -> String {
    format!("{name}, {CHOOSE}")
}

pub fn renamed(name: &str) -> String {
    format!("Renamed to {name}")
}

pub fn opens_with(name: &str) -> String {
    format!("Opens a new quickchat with {name}.")
}

pub fn not_asked(text: &str, why: &str) -> String {
    format!("Your question “{text}” was not sent: {why}")
}

pub fn not_renamed(name: &str, why: &str) -> String {
    format!("Renaming to “{name}”: {why}")
}

/// What the way to Account is called where the key is opened there. A reader with no account has
/// none: the host brings Account up only for one who has.
pub(crate) fn opens_account(nobody: &crate::Nobody) -> Option<&'static str> {
    match nobody {
        crate::Nobody::NoAccount => None,
        crate::Nobody::Locked => Some("Unlock"),
        crate::Nobody::KeyFailed(_) => Some("Open Account"),
    }
}

/// With nobody here: the list's title and its hint, and why nothing can be asked.
pub(crate) fn nobody(nobody: &crate::Nobody) -> [String; 3] {
    let said = match nobody {
        crate::Nobody::NoAccount => [NO_ACCOUNT, NO_ACCOUNT_HINT, NO_ACCOUNT_ASKS],
        crate::Nobody::Locked => [LOCKED, LOCKED_HINT, LOCKED_ASKS],
        crate::Nobody::KeyFailed(why) => {
            let asks = format!("{KEY_FAILED}: {why}");
            return [KEY_FAILED.to_owned(), why.clone(), asks];
        }
    };
    said.map(str::to_owned)
}

pub fn account(number: u64) -> String {
    format!("account {number}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_is_a_quickchat_number_and_anything_else_opens_none() {
        assert_eq!(route_of("/7"), Some(7));
        assert_eq!(route_of("7"), Some(7));
        assert_eq!(route_of("7/12"), Some(7));
        assert_eq!(route_of("quickchat:7/12"), Some(7));
        assert_eq!(route_of(""), None);
        assert_eq!(route_of("room/7"), None);
    }

    #[test]
    fn every_route_to_a_quickchat_names_its_number_as_the_item() {
        for route in ["7", "/7", "7/12", "quickchat:7/12"] {
            assert_eq!(item_of(route), "7", "{route}");
        }
    }

    #[test]
    fn a_route_to_no_quickchat_names_no_item() {
        for route in ["", "room/7", "channel-1"] {
            assert_eq!(item_of(route), "", "{route}");
        }
    }
}

#[cfg(test)]
mod taken_routes {
    #[test]
    fn quickchat_takes_its_quickchat_conversations() {
        let taken = view::wire::manifest::taken_type(quickchat::PROGRAM, quickchat::QUICKCHAT);
        assert_eq!(<crate::Quickchats as view::View>::TAKES, [taken.as_str()]);
    }
}
