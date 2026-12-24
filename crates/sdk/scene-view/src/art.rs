//! The drawings the scenes are put together from, one file of `art/` each, and the motions they
//! enter with.
use std::sync::{Arc, OnceLock};
use view::picture::format_of;
use view::prelude::*;
use view::{Div, ImageSource};

/// One drawing, decoded once however often it stands on a screen.
pub struct Art {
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

    /// The drawing, `wide` by `tall`, `x` and `y` in from the corner of what it stands in.
    pub fn at(&'static self, x: f32, y: f32, wide: f32, tall: f32) -> Div {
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

pub(crate) static CAMP: Art = Art::new(include_bytes!("../art/camp.webp"));
pub(crate) static LOGS: Art = Art::new(include_bytes!("../art/logs.webp"));
pub(crate) static FLAME: Art = Art::new(include_bytes!("../art/flame.webp"));
pub(crate) static GARDEN: Art = Art::new(include_bytes!("../art/garden.webp"));
pub(crate) static HAMMOCK: Art = Art::new(include_bytes!("../art/hammock.webp"));
pub(crate) static ZED: Art = Art::new(include_bytes!("../art/zed.webp"));
pub(crate) static ROOM: Art = Art::new(include_bytes!("../art/room.webp"));
pub(crate) static BOX: Art = Art::new(include_bytes!("../art/box.webp"));

/// The duck, one drawing a pose. Every pose is a square whose ground lies [`GROUND`](duck::GROUND)
/// down it, but the one that looks out, which has no feet.
pub mod duck {
    use super::Art;

    pub const GROUND: f32 = 122. / 128.;

    pub static SITS: Art = Art::new(include_bytes!("../art/duck-sits.webp"));
    pub static ASLEEP: Art = Art::new(include_bytes!("../art/duck-asleep.webp"));
    pub static LOOKS_OUT: Art = Art::new(include_bytes!("../art/duck-looks-out.webp"));
    pub static RUNS: [Art; 2] = [
        Art::new(include_bytes!("../art/duck-runs-a.webp")),
        Art::new(include_bytes!("../art/duck-runs-b.webp")),
    ];
    pub static JUMPS: Art = Art::new(include_bytes!("../art/duck-jumps.webp"));
    pub static FALLS: Art = Art::new(include_bytes!("../art/duck-falls.webp"));
}

pub(crate) mod moves {
    use view::StyleRefinement;
    use view::motion::{Enter, Motion, Pose};
    use view::wire::Timing;

    fn enters(pose: Pose, timing: Timing) -> Motion {
        Motion {
            enter: Some(Enter {
                pose,
                timing,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn unseen() -> Option<StyleRefinement> {
        Some(StyleRefinement {
            opacity: Some(0.),
            ..Default::default()
        })
    }

    pub(crate) fn fades(timing: Timing) -> Motion {
        let pose = Pose {
            style: unseen(),
            ..Default::default()
        };
        enters(pose, timing)
    }

    pub(crate) fn rises(from: [f32; 2], timing: Timing) -> Motion {
        let pose = Pose {
            style: unseen(),
            translate: Some(from),
            ..Default::default()
        };
        enters(pose, timing)
    }

    pub(crate) fn comes_from(from: [f32; 2], timing: Timing) -> Motion {
        let pose = Pose {
            translate: Some(from),
            ..Default::default()
        };
        enters(pose, timing)
    }

    pub(crate) fn grows(from: f32, timing: Timing) -> Motion {
        let pose = Pose {
            scale: Some(from),
            ..Default::default()
        };
        enters(pose, timing)
    }
}
