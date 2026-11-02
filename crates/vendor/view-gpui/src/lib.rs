//! gpui-pre 0.3.10's data types without its runtime: the names a view builds styles, text and
//! input events from, with gpui's own serde shapes.
extern crate self as gpui;

mod color;
mod elements;
mod geometry;
mod ids;
mod images;
mod interactive;
mod items;
mod platform;
mod style;
mod styled;
mod text_system;

pub use accesskit;
pub use accesskit::Action as AccessibleAction;
pub use accesskit::{Orientation, Role, Toggled};
pub use color::*;
pub use elements::*;
pub use geometry::*;
pub use ids::*;
pub use gpui_shared_string::SharedString;
pub use images::*;
pub use interactive::*;
pub use items::*;
pub use platform::*;
pub use refineable::*;
pub use style::*;
pub use styled::*;
pub use text_system::*;

pub mod prelude {
    pub use crate::FluentBuilder;
}
