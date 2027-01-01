//! The drawings the scenes are put together from, one file of `art/` each.
use std::sync::{Arc, OnceLock};
use view::picture::format_of;
use view::prelude::*;
use view::{Div, ImageSource};

/// One drawing, decoded once however often it stands on a screen.
pub(crate) struct Art {
    drawn: &'static [u8],
    held: OnceLock<Arc<Image>>,
}

impl Art {
    const fn new(drawn: &'static [u8]) -> Self {
        Self {
            drawn,
            held: OnceLock::new(),
        }
    }

    pub(crate) fn at(&'static self, x: f32, y: f32, wide: f32, tall: f32) -> Div {
        let image = self.held.get_or_init(|| {
            let format = format_of(self.drawn).expect("a drawing is a picture");
            Arc::new(Image::from_bytes(format, self.drawn.to_vec()))
        });
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(wide))
            .h(px(tall))
            .child(img(ImageSource::Image(image.clone())).size_full())
    }
}

pub(crate) static HEARTH: Art = Art::new(include_bytes!("../art/hearth.webp"));
pub(crate) static FIRE: Art = Art::new(include_bytes!("../art/fire.webp"));
pub(crate) static REST: Art = Art::new(include_bytes!("../art/rest.webp"));
pub(crate) static CARTON: Art = Art::new(include_bytes!("../art/carton.webp"));
pub(crate) static PEEK: Art = Art::new(include_bytes!("../art/peek.webp"));
