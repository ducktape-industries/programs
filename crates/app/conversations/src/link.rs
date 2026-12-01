//! A conversation's link under this program: the resource's program (`@owner` and name when it is
//! namespaced), kind and id, each part as `kind:id`, and a message's seq last when it names one.
//! Chat's older `at/` and `embed/` links put their form before the same path.
use crate::{Address, Part, Resource};

pub const CHAT_AT: &str = "at";

pub const CHAT_EMBEDDED: &str = "embed";

pub fn path(at: &Address, seq: Option<u64>) -> Vec<String> {
    let mut path = match at.resource.program.split_once('/') {
        Some((owner, name)) => vec![format!("@{owner}"), name.to_owned()],
        None => vec![at.resource.program.clone()],
    };
    path.extend([at.resource.kind.clone(), at.resource.id.clone()]);
    path.extend((at.anchor.iter()).map(|part| format!("{}:{}", part.kind, part.id)));
    path.extend(seq.map(|seq| seq.to_string()));
    path
}

pub fn of(path: &[&str]) -> Option<(Address, Option<u64>)> {
    let (program, rest) = match path {
        [owner, name, rest @ ..] if owner.starts_with('@') => {
            (format!("{}/{name}", &owner[1..]), rest)
        }
        [name, rest @ ..] => (name.to_string(), rest),
        [] => return None,
    };
    let [kind, id, rest @ ..] = rest else {
        return None;
    };
    let (parts, seq) = match rest.split_last() {
        Some((last, parts)) if !last.contains(':') => (parts, Some(last.parse().ok()?)),
        _ => (rest, None),
    };
    let part = |part: &&str| {
        let (kind, id) = part.split_once(':')?;
        Some(Part::new(kind, id))
    };
    let anchor = parts.iter().map(part).collect::<Option<Vec<_>>>()?;
    let at = Address::at(Resource::new(&program, kind, id), anchor);
    at.check().is_ok().then_some((at, seq))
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
