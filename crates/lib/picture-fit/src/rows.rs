//! A picture read row by row, each on white where it is seen through and averaged into the copy as it comes: a PNG, of
//! which no more than a row is kept, and any other whose reader has it whole.
use std::io::Cursor;

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use model_wire::picture::Format;

use crate::copy::{Colours, Planes};
use crate::smaller::Smaller;
use crate::{Seen, limits, looked_at};

struct Rows {
    side: (u32, u32),
    orientation: Orientation,
    /// How many channels a row comes with, grey or three colours and how little shows through them.
    channels: usize,
    planes: Vec<Smaller>,
    /// The row that came, each of its colours apart.
    apart: [Vec<u8>; 3],
    is_seen_through: bool,
}

impl Rows {
    fn new(side: (u32, u32), channels: usize, orientation: Orientation) -> Rows {
        let of = |(width, height): (u32, u32)| (width as usize, height as usize);
        let smaller = || Smaller::new(of(side), of(looked_at(side)), orientation);
        let colours = if channels > 2 { 3 } else { 1 };
        Rows {
            side,
            orientation,
            channels,
            planes: std::iter::repeat_with(smaller).take(colours).collect(),
            apart: [(); 3].map(|()| vec![0; side.0 as usize]),
            is_seen_through: false,
        }
    }

    fn row(&mut self, pixels: &[u8]) {
        let [red, green, blue] = &mut self.apart;
        let mut least = u8::MAX;
        match self.channels {
            1 => red.copy_from_slice(pixels),
            2 => {
                let (pixels, _) = pixels.as_chunks();
                for ([grey, shows], red) in pixels.iter().zip(red) {
                    *red = on_white(*grey, *shows);
                    least = least.min(*shows);
                }
            }
            3 => {
                let (pixels, _) = pixels.as_chunks();
                let apart = red.iter_mut().zip(green).zip(blue);
                for ([r, g, b], ((red, green), blue)) in pixels.iter().zip(apart) {
                    (*red, *green, *blue) = (*r, *g, *b);
                }
            }
            _ => {
                let (pixels, _) = pixels.as_chunks();
                let apart = red.iter_mut().zip(green).zip(blue);
                for ([r, g, b, shows], ((red, green), blue)) in pixels.iter().zip(apart) {
                    *red = on_white(*r, *shows);
                    *green = on_white(*g, *shows);
                    *blue = on_white(*b, *shows);
                    least = least.min(*shows);
                }
            }
        }
        self.is_seen_through |= least < u8::MAX;
        for (plane, row) in self.planes.iter_mut().zip(&self.apart) {
            plane.row(row);
        }
    }

    fn seen(self) -> Seen {
        let colours = match self.planes.len() {
            1 => Colours::Grey,
            _ => Colours::Rgb,
        };
        Seen {
            side: self.side,
            planes: Planes {
                colours,
                planes: self.planes.into_iter().map(Smaller::made).collect(),
            },
            orientation: self.orientation,
            is_seen_through: self.is_seen_through,
        }
    }
}

#[inline(always)]
fn on_white(colour: u8, shows: u8) -> u8 {
    if shows == u8::MAX {
        return colour;
    }
    let shows = u16::from(shows);
    ((u16::from(colour) * shows + 255 * (255 - shows)) / 255) as u8
}

/// Reads a PNG. None where its rows don't come one after the other. Its checksums are passed over, since a file is
/// kept by its hash.
pub(crate) fn png(file: &[u8]) -> Result<Option<Seen>, png::DecodingError> {
    let mut decoder = png::Decoder::new(Cursor::new(file));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    decoder.ignore_checksums(true);
    let mut reader = decoder.read_info()?;
    let info = reader.info();
    if info.interlaced {
        return Ok(None);
    }
    let exif = info.exif_metadata.as_deref();
    let orientation = exif.and_then(Orientation::from_exif_chunk);
    let mut rows = Rows::new(
        (info.width, info.height),
        reader.output_color_type().0.samples(),
        orientation.unwrap_or(Orientation::NoTransforms),
    );
    while let Some(row) = reader.next_row()? {
        rows.row(row.data());
    }
    Ok(Some(rows.seen()))
}

/// Reads any picture there is a reader of, every pixel of it.
pub(crate) fn whole(file: &[u8], format: Format) -> Result<Seen, image::ImageError> {
    let codec = match format {
        Format::Png => ImageFormat::Png,
        Format::Jpeg => ImageFormat::Jpeg,
        Format::Gif => ImageFormat::Gif,
        Format::Webp => ImageFormat::WebP,
    };
    let mut reader = ImageReader::with_format(Cursor::new(file), codec);
    let mut limits = limits();
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder()?;
    // a file of a few bytes may say any sides, and `from_decoder` makes room for them unasked
    limits.reserve(decoder.total_bytes())?;
    decoder.set_limits(limits)?;
    let orientation = decoder.orientation()?;
    let decoded = DynamicImage::from_decoder(decoder)?;
    let side = (decoded.width(), decoded.height());
    let kind = decoded.color();
    let (channels, pixels) = match (kind.has_color(), kind.has_alpha()) {
        (false, false) => (1, decoded.into_luma8().into_raw()),
        (false, true) => (2, decoded.into_luma_alpha8().into_raw()),
        (true, false) => (3, decoded.into_rgb8().into_raw()),
        (true, true) => (4, decoded.into_rgba8().into_raw()),
    };
    let mut rows = Rows::new(side, channels, orientation);
    for row in pixels.chunks_exact(side.0 as usize * channels) {
        rows.row(row);
    }
    Ok(rows.seen())
}
