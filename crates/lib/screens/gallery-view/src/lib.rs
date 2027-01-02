//! Pictures seen whole over the view they stand in: opened out of their place on a ground of their own
//! colours, zoomed, and followed by a finger from one to the next (README).

#[macro_use(say)]
extern crate view as _;

mod gallery;
mod ground;
mod pictures;
mod place;
mod shortcuts;
mod ui;

pub use gallery::{Action, Direction, Gallery, Pages, Step};
pub use pictures::{Closed, Pictures, Still, pictures_over};
pub use place::{InPlace, PicturePlace, Up, opens_in_place};
pub use shortcuts::{FIT, ZOOM_IN, ZOOM_OUT};
pub use ui::{Around, Saving, Viewing, over, whole};

view::sentences!();
