//! json-render (0.24.0) in GPUI: a spec, or the SpecStream patches that build one, hydrated as
//! it streams and drawn through the design kit, with its state model, directives, conditions,
//! checks and actions. Any view draws one through the [`Surfaces`] it keeps.
mod checks;
mod directives;
mod draw;
mod expr;
mod faces;
mod send;
mod settled;
mod surface;
mod url;

use json_render_spec::{catalog, pointer, spec};

pub use draw::{Hooks, OpRequest, Settle, Submit, render};
pub use expr::Scope;
pub use json_render_spec::{
    CATALOG, Component, Element, FENCES, Hydrator, Issue, Prop, PropKind, Spec, VERSION, check,
    component, is_spec_fence, validate,
};
pub use send::send_op;
pub use settled::Settled;
pub use surface::{Effect, Pending, Surface, Surfaces};

#[cfg(test)]
mod tests;
