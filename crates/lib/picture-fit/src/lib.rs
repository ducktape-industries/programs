//! A picture as a model is sent it: the file itself where the model looks at every pixel of it and its
//! provider takes it, else a JPEG copy scaled to what the model looks at. harness fits what a conversation
//! shows in the open, and the computer that answers an encrypted one the files attached there, whose
//! bytes the person's app opens for it.
use std::borrow::Cow;
use std::io::Cursor;

use heard_text::amount;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageFormat, ImageReader, Limits, Rgb, RgbImage};
use model_wire::picture::{Format, dimensions, format};

#[cfg(test)]
mod tests;

// The least that any provider asked so far takes of one image, so that a conversation can move between them.
const MOST_BASE64: u64 = 5 * 1024 * 1024;
const LONGEST_SIDE: u32 = 8000;

/// How many pixels of its longest side a model looks at.
pub const LONGEST_SIDE_LOOKED_AT: u32 = 1568;

/// An image read: what it is, and the copy sent in its place where it does not go as it is.
pub struct Fitted {
    pub format: Format,
    pub side: (u32, u32),
    pub copy: Option<Copied>,
}

pub struct Copied {
    pub bytes: Vec<u8>,
    pub side: (u32, u32),
    pub transparency_on_white: bool,
}

impl Copied {
    /// What the copy is, as it is told after the image it was made of.
    pub fn told(&self) -> String {
        let transparency = match self.transparency_on_white {
            true => ", its transparency shown on white",
            false => "",
        };
        let copy = described(Format::Jpeg.media(), self.bytes.len() as u64, self.side);
        format!("shown as {copy}{transparency}")
    }
}

fn codec(format: Format) -> ImageFormat {
    match format {
        Format::Png => ImageFormat::Png,
        Format::Jpeg => ImageFormat::Jpeg,
        Format::Gif => ImageFormat::Gif,
        Format::Webp => ImageFormat::WebP,
    }
}

fn fits_a_request(size: u64) -> Result<(), String> {
    match size.div_ceil(3).saturating_mul(4) <= MOST_BASE64 {
        true => Ok(()),
        false => Err("too large to show: an image may be at most 5 MB as base64".to_owned()),
    }
}

fn fits_a_side((width, height): (u32, u32)) -> Result<(), String> {
    match width.max(height) <= LONGEST_SIDE {
        true => Ok(()),
        false => Err(format!(
            "{width}×{height} px, too large to show: an image may be at most {LONGEST_SIDE} px on a side"
        )),
    }
}

/// Whether a model looks at every pixel of an image and its provider takes a file of that size. Such a
/// JPEG goes as it is, since a copy would be a second loss on it, and an image of another format does
/// too unless a copy of it is under half the file.
pub fn is_taken_whole((width, height): (u32, u32), size: u64) -> bool {
    let looked_at = width.max(height) <= LONGEST_SIDE_LOOKED_AT;
    looked_at && fits_a_request(size).is_ok()
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(LONGEST_SIDE);
    limits.max_image_height = Some(LONGEST_SIDE);
    limits
}

/// Whether an image file of `size` bytes can be read here at all, else why not.
pub fn readable(size: u64) -> Result<(), String> {
    match limits().max_alloc.filter(|most| size > *most) {
        Some(most) => Err(format!(
            "{}, too large to read: the image decoder allocates at most {}",
            amount(size),
            amount(most)
        )),
        None => Ok(()),
    }
}

pub fn fitted(file: &[u8]) -> Result<Fitted, String> {
    let size = file.len() as u64;
    let format = format(file).ok_or("it is not a png, jpeg, gif or webp image")?;
    if let Some(sides) = dimensions(file, format) {
        fits_a_side(sides)?;
    }
    let mut reader = ImageReader::with_format(Cursor::new(file), codec(format));
    reader.limits(limits());
    let decoded = reader.decode().map_err(|error| {
        format!(
            "{}, it could not be read as an image: {error}",
            amount(size)
        )
    })?;
    let side = (decoded.width(), decoded.height());
    let copy = match (format, is_taken_whole(side, size)) {
        (Format::Jpeg, true) => None,
        (_, as_it_is) => {
            let copy = copied(&decoded)?;
            let spares_much = (copy.bytes.len() as u64) < size / 2;
            (!as_it_is || spares_much).then_some(copy)
        }
    };
    let sent = copy.as_ref().map_or(size, |copy| copy.bytes.len() as u64);
    fits_a_request(sent).map_err(|why| format!("{}, {why}", amount(sent)))?;
    Ok(Fitted { format, side, copy })
}

fn copied(decoded: &DynamicImage) -> Result<Copied, String> {
    let longest = LONGEST_SIDE_LOOKED_AT;
    let fits = decoded.width().max(decoded.height()) <= longest;
    let scaled = match fits {
        true => Cow::Borrowed(decoded),
        false => Cow::Owned(decoded.thumbnail(longest, longest)),
    };
    let (flattened, transparency_on_white) = on_white(&scaled);
    let mut bytes = Vec::new();
    flattened
        .write_with_encoder(JpegEncoder::new(&mut bytes))
        .map_err(|error| format!("it could not be made a JPEG: {error}"))?;
    let side = flattened.dimensions();
    Ok(Copied {
        bytes,
        side,
        transparency_on_white,
    })
}

fn on_white(image: &DynamicImage) -> (RgbImage, bool) {
    match image.color().has_alpha() {
        false => (image.to_rgb8(), false),
        true => {
            let rgba = image.to_rgba8();
            let transparent = rgba.pixels().any(|pixel| pixel.0[3] < u8::MAX);
            let flattened = RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
                let [red, green, blue, alpha] = rgba.get_pixel(x, y).0;
                let opaque = u16::from(alpha);
                let over_white = |channel: u8| {
                    let blended = (u16::from(channel) * opaque + 255 * (255 - opaque)) / 255;
                    u8::try_from(blended).unwrap_or(u8::MAX)
                };
                Rgb([over_white(red), over_white(green), over_white(blue)])
            });
            (flattened, transparent)
        }
    }
}

pub fn described(media: &str, size: u64, (width, height): (u32, u32)) -> String {
    format!("{media}, {}, {width}×{height} px", amount(size))
}
