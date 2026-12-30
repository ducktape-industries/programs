//! How what is in a thing is named: a resource of the thing's kind, whose id is the thing's, a slash and
//! the item's own name, which may hold more of them. So whoever reads one tells which key it is under and
//! by what name it opens, whatever program it belongs to.
use crate::Resource;

const WITHIN: char = '/';

/// What a text is named by: the thing whose key it is under, and its own name there. That one is empty
/// for a text bound to the whole thing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub thing: Resource,
    pub item: String,
}

impl Named {
    pub fn of(named: &Resource) -> Self {
        let (id, item) = named.id.split_once(WITHIN).unwrap_or((&named.id, ""));
        Named {
            thing: Resource::new(&named.program, &named.kind, id),
            item: item.to_owned(),
        }
    }
}

pub fn in_thing(thing: &Resource, item: &str) -> Resource {
    let id = format!("{}{WITHIN}{item}", thing.id);
    Resource::new(&thing.program, &thing.kind, &id)
}
