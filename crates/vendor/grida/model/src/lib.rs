//! Grida's document model without Skia: its nodes, scene graph, layout, geometry and shape files as
//! they are upstream, beside stand-ins for what they ask of its renderer. `skia_safe` is the
//! geometry-only crate in `../skia`, and text is measured by whoever holds the model.
pub mod cache;
pub use cg;
pub mod htmlcss;
pub mod io;
#[path = "../../upstream/grida/src/layout/mod.rs"]
pub mod layout;
pub use math2;
#[path = "../../upstream/grida/src/node/mod.rs"]
pub mod node;
pub mod painter;
pub mod runtime;
pub mod shape;
pub mod sys;
pub mod vectornetwork;
