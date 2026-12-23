//! json-render (0.24.0)'s spec without drawing it: read from its text as it streams, the catalog
//! of what it may name, and the check of a whole spec against both, so a program judges a spec by
//! the same reading a view draws it with.
pub mod catalog;
mod extent;
mod partial;
pub mod pointer;
pub mod spec;

pub use catalog::{
    CATALOG, Component, EXTENDED, Issue, Prop, PropKind, check, component, validate,
};
pub use extent::{NESTING, overrun};
pub use spec::{Element, Hydrator, Repeat, Spec, read_whole};

pub const VERSION: &str = "0.24.0";

pub const FENCES: [&str; 2] = ["spec", "json-render"];

pub fn is_spec_fence(lang: &str) -> bool {
    FENCES.contains(&lang.trim())
}

#[cfg(test)]
mod tests;
