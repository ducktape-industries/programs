//! A conversation's link under the program that keeps the conversations: the resource it is about and
//! its parts as `resource-path` writes them, and a message's seq last when it names one.
use resource_path::ResourcePath;
use resource_trait::{Address, Part, Resource};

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
