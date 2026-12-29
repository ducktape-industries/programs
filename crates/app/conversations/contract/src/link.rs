//! A conversation's link under this program: the resource it is about and its parts as
//! `resource-path` writes them, and a message's seq last when it names one.
//! Chat's older `at/` and `embed/` links put their form before the same path.
use crate::attributed::REPORT;
use crate::{Address, PROGRAM, Resource};
pub use messaging_trait::link::{of, path};

pub const CHAT_AT: &str = "at";

pub const CHAT_EMBEDDED: &str = "embed";

// What was reported to whoever runs the network, all of it.
pub const REPORTS: &str = "reports";

// The report `path` names, or none of them where it names them all.
pub fn reported(path: &[&str]) -> Option<Option<u64>> {
    if path == [REPORTS] {
        return Some(None);
    }
    let Resource { program, kind, id } = of(path)?.0.resource;
    let names_a_report = program == PROGRAM && kind == REPORT;
    names_a_report.then(|| id.parse().ok())
}

pub fn chat_path(form: &str, at: &Address, seq: u64) -> Vec<String> {
    let mut chat_path = vec![form.to_owned()];
    chat_path.extend(path(at, Some(seq)));
    chat_path
}

pub fn of_chat(form: &str, path: &[&str]) -> Option<(Address, u64)> {
    let (first, rest) = path.split_first()?;
    if *first != form {
        return None;
    }
    let (at, seq) = of(rest)?;
    Some((at, seq?))
}
