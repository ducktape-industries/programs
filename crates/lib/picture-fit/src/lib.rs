//! A picture as a model is sent it: the file itself where the model looks at every pixel of it and its
//! provider takes it, else a JPEG copy scaled to what the model looks at. harness fits what a conversation
//! shows in the open, and the computer that answers an encrypted one the files attached there, whose
//! bytes the person's app opens for it.
//!
//! harness does it in one run of the chain, which a network's limits hold to little work, and a picture has far
//! more pixels than a model looks at. So no pixel is worked out or kept that the copy doesn't have: a JPEG is read
//! at the size of its copy (`jpeg`), a PNG by rows that are averaged as they come (`rows`), and the copy is written
//! out of the light and the colours a photograph is kept in (`copy`). What is done to every sample is done to several
//! at once, as lanes of one number.
use heard_text::amount;
use image::Limits;
use image::metadata::Orientation;
use model_wire::picture::{Format, dimensions, format, plain_jpeg};

mod copy;
mod jpeg;
mod lanes;
mod rows;
mod smaller;
#[cfg(test)]
mod tests;

use copy::Planes;

// The least that any provider asked so far takes of one image, so that a conversation can move between them.
const MOST_BASE64: u64 = 5 * 1024 * 1024;

/// The longest side of a picture that is read: more than any phone's, and all that the coordinates of a WebP hold.
const LONGEST_SIDE: u32 = 16_384;

/// How many pixels of its longest side a model looks at.
pub const LONGEST_SIDE_LOOKED_AT: u32 = 1568;

/// An image read: what it is, and the copy sent in its place where it does not go as it is.
pub struct Fitted {
    pub format: Format,
    /// Its sides as it is seen.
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

fn fits_a_request(size: u64) -> Result<(), String> {
    match size.div_ceil(3).saturating_mul(4) <= MOST_BASE64 {
        true => Ok(()),
        false => Err("too large to show: an image may be at most 5 MB as base64".to_owned()),
    }
}

fn fits_a_side((width, height): (u32, u32)) -> Result<(), String> {
    match (width.min(height), width.max(height)) {
        (0, _) => Err(format!("{width}×{height} px, so there is nothing to show")),
        (_, ..=LONGEST_SIDE) => Ok(()),
        _ => Err(format!(
            "{width}×{height} px, too large to show: an image may be at most {LONGEST_SIDE} px on a side"
        )),
    }
}

/// Whether a model looks at every pixel of an image and its provider takes a file of that size. Such a
/// JPEG goes as it is where every reader takes it (model-wire's `plain_jpeg`), since a copy would be a second loss
/// on it, and an image of another format does too unless a copy of it is under half the file.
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

/// The sides of a picture as a model looks at it: its own, or as much smaller as its longest side is too long.
fn looked_at((width, height): (u32, u32)) -> (u32, u32) {
    let longest = u64::from(width.max(height));
    let most = u64::from(LONGEST_SIDE_LOOKED_AT);
    if longest <= most {
        return (width, height);
    }
    let scaled = |side: u32| (u64::from(side) * most + longest / 2) / longest;
    (scaled(width).max(1) as u32, scaled(height).max(1) as u32)
}

/// A picture read, at the size a model looks at.
struct Seen {
    /// The sides its file has it in, before it is turned to be seen.
    side: (u32, u32),
    /// Turned as it is seen.
    planes: Planes,
    orientation: Orientation,
    is_seen_through: bool,
}

fn seen(file: &[u8], format: Format, side: Option<(u32, u32)>) -> Result<Seen, String> {
    let read = match (format, side) {
        (Format::Jpeg, Some(side)) => jpeg::read(file, side, looked_at(side)).map(|read| Seen {
            side,
            planes: read.planes,
            orientation: read.orientation,
            is_seen_through: false,
        }),
        (Format::Png, _) => rows::png(file).map_err(|error| error.to_string())?,
        _ => None,
    };
    match read {
        Some(seen) => Ok(seen),
        None => rows::whole(file, format).map_err(|error| error.to_string()),
    }
}

pub fn fitted(file: &[u8]) -> Result<Fitted, String> {
    let size = file.len() as u64;
    let format = format(file).ok_or("it is not a png, jpeg, gif or webp image")?;
    let side = dimensions(file, format);
    if let Some(side) = side {
        fits_a_side(side)?;
        if is_taken_whole(side, size) && plain_jpeg(file) {
            return Ok(Fitted {
                format,
                side,
                copy: None,
            });
        }
    }
    let seen = seen(file, format, side).map_err(|error| {
        format!(
            "{}, it could not be read as an image: {error}",
            amount(size)
        )
    })?;
    let side = match seen.orientation.to_exif() {
        // its rows are seen as columns
        5.. => (seen.side.1, seen.side.0),
        _ => seen.side,
    };
    let shown = looked_at(side);
    let bytes = copy::jpeg(&seen.planes, (shown.0 as usize, shown.1 as usize));
    let copied = bytes.len() as u64;
    let is_upright = seen.orientation == Orientation::NoTransforms;
    let goes_as_it_is = format != Format::Jpeg && is_upright && is_taken_whole(side, size);
    let copy = (!goes_as_it_is || copied < size / 2).then_some(Copied {
        bytes,
        side: shown,
        transparency_on_white: seen.is_seen_through,
    });
    let sent = if copy.is_some() { copied } else { size };
    fits_a_request(sent).map_err(|why| format!("{}, {why}", amount(sent)))?;
    Ok(Fitted { format, side, copy })
}

pub fn described(media: &str, size: u64, (width, height): (u32, u32)) -> String {
    format!("{media}, {}, {width}×{height} px", amount(size))
}
