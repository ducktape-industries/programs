//! How a quickchat is named on screen, the route that opens one, and the view's other words.

pub const NONE_OPEN: &str = "No quickchat open";
pub const NONE_OPEN_HINT: &str = "Open one from the Quickchat list in the sidebar.";
pub const GONE: &str = "No such quickchat";
pub const GONE_HINT: &str = "This network holds no quickchat by that number.";
pub const READING: &str = "Reading…";
pub const RENAME: &str = "Rename this quickchat";
pub const CANCEL: &str = "Cancel";

pub fn route_of(route: &str) -> Option<u64> {
    route.trim_matches('/').parse().ok()
}

pub fn agent(account: u64, name: Option<&str>) -> String {
    match name {
        Some(name) => format!("with {name}"),
        None => format!("with account {account}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_is_a_quickchat_number_and_anything_else_opens_none() {
        assert_eq!(route_of("/7"), Some(7));
        assert_eq!(route_of("7"), Some(7));
        assert_eq!(route_of(""), None);
        assert_eq!(route_of("room/7"), None);
    }
}
