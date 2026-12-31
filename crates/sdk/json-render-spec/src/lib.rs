//! json-render (0.24.0)'s spec without drawing it: read from its text as it streams, the catalog
//! of what it may name, and the check of a whole spec against both, so a program judges a spec by
//! the same reading a view draws it with.
pub mod catalog;
mod extent;
mod flow;
mod judge;
mod partial;
pub mod pointer;
pub mod queries;
pub mod spec;

pub use catalog::{
    CATALOG, Component, EXTENDED, Issue, Prop, PropKind, check, component, validate,
};
pub use extent::{NESTING, overrun};
pub use flow::{Withheld, paths_meet, reads, value_reads};
pub use judge::judge;
pub use queries::{Question, Questions, misfit};
pub use spec::{Element, Hydrator, Repeat, Spec, read_whole};

pub const VERSION: &str = "0.24.0";

pub const FENCE: &str = "json-render";

const EARLIER_FENCE: &str = "spec";

pub fn is_fence(lang: &str) -> bool {
    [FENCE, EARLIER_FENCE].contains(&lang.trim())
}

#[cfg(test)]
mod tests;
