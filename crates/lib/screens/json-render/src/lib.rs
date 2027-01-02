//! json-render (0.24.0) in GPUI: a spec, or the SpecStream patches that build one, hydrated as
//! it streams and drawn through the design kit, with its state model, directives, conditions,
//! checks and actions. Any view draws one through the [`Surfaces`] it keeps.

#[macro_use(say)]
extern crate view as _;

mod checks;
mod directives;
mod draw;
mod expr;
mod live;
mod send;
mod settled;
mod surface;
mod url;

use json_render_spec::{catalog, pointer, spec};

pub use draw::{Describe, Hooks, OpRequest, Setting, Stance, Submit, render};
pub use expr::Scope;
pub use json_render_spec::{
    CATALOG, Component, Element, FENCE, Hydrator, Issue, Prop, PropKind, Question, Spec, VERSION,
    check, component, is_fence, validate,
};
pub use settled::Settled;
pub use surface::{Effect, Pending, Shows, Surface, Surfaces};

#[cfg(test)]
mod tests;

view::sentences!();
