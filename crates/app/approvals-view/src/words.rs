//! The view's words: the route that opens a request, its link, and how its parts are named.
use view::schema::Unread;

pub const NONE_OPEN: &str = "No approval open";
pub const NONE_OPEN_HINT: &str = "An approval opens from its link.";
pub const GONE: &str = "No such approval";
pub const GONE_HINT: &str = "This network holds no approval request by that number.";
pub const READING: &str = "Reading…";
pub const COPY_LINK: &str = "Copy link";
pub const ARGUMENTS: &str = "Arguments";
pub const WAITS_FOR_YOU: &str = "waits for you";
pub const IN_DOUBT: &str = "Sent, but whether it applied is not known yet.";

pub fn route_of(route: &str) -> Option<u64> {
    route.trim_matches('/').parse().ok()
}

pub fn link(chain: &str, program: &str, n: u64) -> String {
    format!("duck://{chain}/@{program}/{n}")
}

pub fn caption(caption: &str, waits: bool) -> String {
    match waits {
        true => format!("{caption} · {WAITS_FOR_YOU}"),
        false => caption.to_owned(),
    }
}

pub fn op_of(program: &str, op: &str) -> String {
    format!("{op} on {program}")
}

pub fn as_vote(role: &str) -> String {
    format!("Sent as the validators' vote for the {role} role")
}

pub fn role_unbound(role: &str) -> String {
    format!("No program fills the {role} role on this network.")
}

pub fn account(number: u64) -> String {
    format!("account {number}")
}

pub fn bytes_of(len: u64, preview: &str) -> String {
    format!("{len} bytes: {preview}")
}

pub fn unread(unread: &Unread) -> String {
    match unread {
        Unread::Refused(refused) => view::design::sentence(refused),
        Unread::NoProgram => "No program runs under the name the op names.".to_owned(),
        Unread::NoCode => "The op's program's code is not held where this app reads.".to_owned(),
        Unread::NoSchema | Unread::BadSchema => {
            "The op's program does not say how its ops read.".to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_is_a_request_number_and_anything_else_opens_none() {
        assert_eq!(route_of("/7"), Some(7));
        assert_eq!(route_of("7"), Some(7));
        assert_eq!(route_of(""), None);
        assert_eq!(route_of("waiting/7"), None);
    }

    #[test]
    fn the_link_names_the_program_by_its_namespace() {
        assert_eq!(
            link("duckpond-725bcad1", "ducktape-industries/approvals", 7),
            "duck://duckpond-725bcad1/@ducktape-industries/approvals/7"
        );
    }
}
