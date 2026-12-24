//! The duck's looks as pictures, each made once for every place that draws the duck.
use std::sync::{Arc, LazyLock};

use ::design::duck::{Look, picture};

use crate::{Image, ImageFormat};

pub(super) type Drawn = LazyLock<Arc<Image>>;

pub(super) static AWAKE: Drawn = LazyLock::new(|| held(const { picture(Look::Awake) }));
pub(super) static SHUT: Drawn = LazyLock::new(|| held(const { picture(Look::Shut) }));
pub(super) static STARTLED: Drawn = LazyLock::new(|| held(const { picture(Look::Startled) }));
pub(super) static ASLEEP: Drawn = LazyLock::new(|| held(const { picture(Look::Asleep) }));
pub(super) static NIGHT: Drawn = LazyLock::new(|| held(const { picture(Look::Night) }));
pub(super) static ASKING: Drawn = LazyLock::new(|| held(const { picture(Look::Asking) }));
pub(super) static GLAD: Drawn = LazyLock::new(|| held(const { picture(Look::Glad) }));
pub(super) static STUCK: Drawn = LazyLock::new(|| held(const { picture(Look::Stuck) }));

pub(super) fn held(bytes: &[u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Webp, bytes.to_vec()))
}
