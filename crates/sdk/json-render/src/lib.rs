//! json-render (0.24.0) in GPUI: a spec, or the SpecStream patches that build one, hydrated as
//! it streams and drawn through the design kit, with its state model, directives, conditions,
//! checks and actions. Any view draws one with [`render`], keeping its [`Surfaces`].
mod catalog;
mod checks;
mod directives;
mod draw;
mod expr;
mod partial;
mod pointer;
mod send;
mod spec;
mod surface;
mod url;

pub use catalog::{CATALOG, Component, Issue, Prop, PropKind, component, validate};
pub use draw::{Hooks, OpRequest, Settle, Submit, render};
pub use expr::Scope;
pub use send::{send_op, sending};
pub use spec::{Element, Hydrator, Spec};
pub use surface::{Effect, KeptSettled, Pending, Settled, Surface, Surfaces};

pub const VERSION: &str = "0.24.0";

pub const FENCES: [&str; 2] = ["spec", "json-render"];

pub fn is_spec_fence(lang: &str) -> bool {
    FENCES.contains(&lang.trim())
}

#[cfg(test)]
mod tests;
