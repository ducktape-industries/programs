//! A conversation's link under this program: the resource it is about and its parts as
//! `resource-path` writes them, and a message's seq last when it names one.
//! Chat's older `at/` and `embed/` links put their form before the same path.
use resource_path::ResourcePath;

use crate::attributed::REPORT;
use crate::{Address, PROGRAM, Part, Resource};

pub const CHAT_AT: &str = "at";

pub const CHAT_EMBEDDED: &str = "embed";

// What was reported to whoever runs the network, all of it.
pub const REPORTS: &str = "reports";

pub fn path(at: &Address, seq: Option<u64>) -> Vec<String> {
    let Resource { program, kind, id } = at.resource.clone();
    let parts = (at.anchor.iter()).map(|part| (part.kind.clone(), part.id.clone()));
    let named = ResourcePath {
        program,
        kind,
        id,
        parts: parts.collect(),
        number: seq,
    };
    named.segments()
}

pub fn of(path: &[&str]) -> Option<(Address, Option<u64>)> {
    let named = ResourcePath::read(path)?;
    let anchor = (named.parts.iter()).map(|(kind, id)| Part::new(kind, id));
    let resource = Resource::new(&named.program, &named.kind, &named.id);
    let at = Address::at(resource, anchor.collect());
    at.check().is_ok().then_some((at, named.number))
}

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
