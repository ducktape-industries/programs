//! A page's blocks as markdown and back: the one reader and writer pages, its view and every
//! client share, over pages' own kinds, marks and block tree.
mod inline;
mod read;
mod write;
use crate::{AccountNumber, Kind, Marked};
pub use inline::{bare_links, mentioned, read_inline, write_inline};
pub use read::read;
use std::collections::BTreeMap;
pub use typed_link::{address, mail};
pub use write::{is_list, write};

pub type Names = BTreeMap<AccountNumber, String>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub kind: Kind,
    pub text: String,
    pub marks: Vec<Marked>,
    pub checked: bool,
    pub children: Vec<Node>,
}

impl Node {
    pub fn new(kind: Kind, (text, marks): (String, Vec<Marked>)) -> Self {
        Self {
            kind,
            text,
            marks,
            checked: false,
            children: Vec::new(),
        }
    }

    pub fn empty(kind: Kind) -> Self {
        Self::new(kind, (String::new(), Vec::new()))
    }
}
