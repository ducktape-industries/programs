//! A picture whose rows come one after the other, each averaged into the copy as it comes: those of a PNG (`png`), and
//! those of any other file whose reader has it whole. A pixel is one number, so what is done to it is done to all of its
//! colours at once.
use std::io::Cursor;

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use model_wire::picture::Format;

use crate::copy::{Colours, Planes};
use crate::smaller::{Plane, Side, Span, Turn, spans};
use crate::{Seen, limits, looked_at};

/// From its lowest bits on, sixteen for each: red or grey, blue, green, and how little shows through.
pub(crate) type Pixel = u64;

pub(crate) const COLOURS: Pixel = 0x00FF_00FF_00FF_00FF;
pub(crate) const ONES: Pixel = 0x0001_0001_0001_0001;
const HALF: Pixel = ONES << 7;
const SHOWS: u32 = 48;

#[inline(always)]
pub(crate) fn grey([grey]: [u8; 1]) -> Pixel {
    Pixel::from(grey)
}

#[inline(always)]
pub(crate) fn grey_through([grey, shows]: [u8; 2]) -> Pixel {
    Pixel::from(grey) | Pixel::from(shows) << SHOWS
}

#[inline(always)]
pub(crate) fn rgb([red, green, blue]: [u8; 3]) -> Pixel {
    rgb_through([red, green, blue, 0])
}

#[inline(always)]
pub(crate) fn rgb_through(four: [u8; 4]) -> Pixel {
    let four = Pixel::from(u32::from_le_bytes(four));
    four & 0x00FF_00FF | (four & 0xFF00_FF00) << 24
}

fn on_white(pixel: Pixel) -> Pixel {
    let shows = pixel >> SHOWS;
    let sums = (pixel & !(0xFF << SHOWS)) * shows + (255 - shows) * 255 * (ONES >> 16);
    (sums + ONES + (sums >> 8 & COLOURS)) >> 8 & COLOURS
}

pub(crate) const GROUP: usize = 16;
const MOST_COVERED_IN_A_TURN: usize = 6;

/// A picture as it is made smaller, a row of it after the other.
pub(crate) struct Rows {
    side: Side,
    shown: Side,
    down: Vec<Span>,
    across_in_whole_turns: Vec<Span>,
    covered_in_a_turn: usize,
    sums_of_columns: Vec<Pixel>,
    rows_taken: usize,
    rows_made: usize,
    made: Vec<Pixel>,
    is_seen_through: bool,
}

impl Rows {
    pub(crate) fn new(side: Side, shown: Side) -> Rows {
        let mut across: Vec<Span> = spans(side.0, shown.0).collect();
        let most_covered = across.iter().map(|span| span.parts.len()).max();
        let covered_in_a_turn = most_covered.unwrap_or(0).clamp(2, MOST_COVERED_IN_A_TURN);
        for Span { parts, .. } in &mut across {
            parts.resize(parts.len().next_multiple_of(covered_in_a_turn), 0);
        }
        Rows {
            side,
            shown,
            down: spans(side.1, shown.1).collect(),
            across_in_whole_turns: across,
            covered_in_a_turn,
            sums_of_columns: vec![0; side.0 + covered_in_a_turn],
            rows_taken: 0,
            rows_made: 0,
            made: Vec::with_capacity(shown.0 * shown.1),
            is_seen_through: false,
        }
    }

    pub(crate) fn take(&mut self, row: &[Pixel]) {
        self.take_as::<false>(row);
    }

    pub(crate) fn take_through(&mut self, row: &[Pixel]) {
        self.take_as::<true>(row);
    }

    fn take_as<const MAY_BE_SEEN_THROUGH: bool>(&mut self, row: &[Pixel]) {
        let taken = self.rows_taken;
        self.rows_taken += 1;
        let spans = |made: usize, down: &[Span]| {
            let span = down.get(made).filter(|span| span.first <= taken)?;
            let at = taken - span.first;
            Some((at, *span.parts.get(at)?, at + 1 == span.parts.len()))
        };
        while let Some((at, part, is_last)) = spans(self.rows_made, &self.down) {
            let sums = &mut self.sums_of_columns;
            self.is_seen_through |= match at {
                0 => to_each::<MAY_BE_SEEN_THROUGH>(sums, row, |_, pixel| pixel * part),
                _ => to_each::<MAY_BE_SEEN_THROUGH>(sums, row, |sum, pixel| sum + pixel * part),
            };
            if !is_last {
                return;
            }
            match self.covered_in_a_turn {
                2 => self.make_row::<2>(),
                3 => self.make_row::<3>(),
                4 => self.make_row::<4>(),
                5 => self.make_row::<5>(),
                _ => self.make_row::<MOST_COVERED_IN_A_TURN>(),
            }
        }
    }

    fn make_row<const COVERED: usize>(&mut self) {
        let sum_of = |sums: &[Pixel; COVERED], parts: &[Pixel; COVERED]| {
            let both = sums.iter().zip(parts);
            both.fold(0, |all, (sum, part)| {
                all + ((sum + HALF) >> 8 & COLOURS) * part
            })
        };
        let sums = &self.sums_of_columns;
        let spans = self.across_in_whole_turns.iter();
        self.made.extend(spans.map(|span| {
            let (sums, _) = sums[span.first..].as_chunks::<COVERED>();
            let (parts, _) = span.parts.as_chunks::<COVERED>();
            let mut sum = HALF + sum_of(&sums[0], &parts[0]);
            for (sums, parts) in sums.iter().zip(parts).skip(1) {
                sum += sum_of(sums, parts);
            }
            sum >> 8 & COLOURS
        }));
        self.rows_made += 1;
    }

    pub(crate) fn seen(self, colours: Colours, orientation: Orientation) -> Seen {
        let (width, height) = self.shown;
        let turn = Turn::of(orientation);
        let pixels = match orientation {
            Orientation::NoTransforms => self.made,
            _ => turned(&self.made, self.shown, turn),
        };
        let width = if turn.is_on_its_side { height } else { width };
        Seen {
            side: (self.side.0 as u32, self.side.1 as u32),
            planes: Planes {
                colours,
                planes: planes(&pixels, width, colours),
            },
            orientation,
            is_seen_through: self.is_seen_through,
        }
    }
}

#[inline(always)]
fn to_each<const MAY_BE_SEEN_THROUGH: bool>(
    sums: &mut [Pixel],
    row: &[Pixel],
    with: impl Fn(Pixel, Pixel) -> Pixel,
) -> bool {
    let mut is_seen_through = false;
    let mut to_each_of = |sums: &mut [Pixel], pixels: &[Pixel]| {
        let least_shown = || pixels.iter().fold(Pixel::MAX, |all, pixel| all & pixel) >> SHOWS;
        let is_through = MAY_BE_SEEN_THROUGH && least_shown() & 0xFF != 0xFF;
        is_seen_through |= is_through;
        let both = sums.iter_mut().zip(pixels);
        match is_through {
            true => both.for_each(|(sum, pixel)| *sum = with(*sum, on_white(*pixel))),
            false => both.for_each(|(sum, pixel)| *sum = with(*sum, *pixel)),
        }
    };
    let (groups, rest) = row.as_chunks::<GROUP>();
    let (sums_of_groups, sums_of_rest) = sums.split_at_mut(row.len() - rest.len());
    let (sums_of_groups, _) = sums_of_groups.as_chunks_mut::<GROUP>();
    for (sums, group) in sums_of_groups.iter_mut().zip(groups) {
        to_each_of(sums, group);
    }
    to_each_of(sums_of_rest, rest);
    is_seen_through
}

fn turned(pixels: &[Pixel], (width, height): Side, turn: Turn) -> Vec<Pixel> {
    let pixel = |x: usize, y: usize| {
        let x = if turn.is_mirrored { width - 1 - x } else { x };
        let y = if turn.is_upside_down {
            height - 1 - y
        } else {
            y
        };
        pixels[y * width + x]
    };
    let mut turned = Vec::with_capacity(pixels.len());
    match turn.is_on_its_side {
        true => (0..width).for_each(|x| turned.extend((0..height).map(|y| pixel(x, y)))),
        false => (0..height).for_each(|y| turned.extend((0..width).map(|x| pixel(x, y)))),
    }
    turned
}

fn planes(pixels: &[Pixel], width: usize, colours: Colours) -> Vec<Plane> {
    const RED_OR_GREY_FROM: u32 = 0;
    const GREEN_FROM: u32 = 32;
    const BLUE_FROM: u32 = 16;
    let colours_from: &[u32] = match colours {
        Colours::Grey => &[RED_OR_GREY_FROM],
        Colours::Rgb | Colours::LightAndHalved => &[RED_OR_GREY_FROM, GREEN_FROM, BLUE_FROM],
    };
    let across = width.div_ceil(8);
    let plane = |colour_from: &u32| {
        let samples_of = |eight: &[Pixel; 8]| {
            let (twos, _) = eight.as_chunks::<2>();
            let twos = twos.iter().map(|[one, other]| one | other << 8);
            let samples = twos.map(|two| two >> colour_from & 0xFFFF);
            (0..)
                .step_by(16)
                .zip(samples)
                .fold(0, |all, (from, samples)| all | samples << from)
        };
        let mut eights = Vec::with_capacity(across * pixels.len().div_ceil(width));
        for row in pixels.chunks_exact(width) {
            let (whole, rest) = row.as_chunks::<8>();
            eights.extend(whole.iter().map(samples_of));
            if let Some(last) = rest.last() {
                let rest = std::array::from_fn(|at| *rest.get(at).unwrap_or(last));
                eights.push(samples_of(&rest));
            }
        }
        Plane { across, eights }
    };
    colours_from.iter().map(plane).collect()
}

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
    let (side, kind) = ((decoded.width(), decoded.height()), decoded.color());
    let (wide, tall) = looked_at(side);
    let wide_row = side.0 as usize;
    let mut rows = Rows::new((wide_row, side.1 as usize), (wide as usize, tall as usize));
    let mut line = Vec::with_capacity(wide_row);
    macro_rules! each_row {
        ($samples:expr, $pixel:ident, $takes:ident) => {{
            let samples = $samples.into_raw();
            let (pixels, _) = samples.as_chunks();
            for row in pixels.chunks_exact(wide_row) {
                line.clear();
                line.extend(row.iter().map(|pixel| $pixel(*pixel)));
                rows.$takes(&line);
            }
        }};
    }
    match (kind.has_color(), kind.has_alpha()) {
        (false, false) => each_row!(decoded.into_luma8(), grey, take),
        (false, true) => each_row!(decoded.into_luma_alpha8(), grey_through, take_through),
        (true, false) => each_row!(decoded.into_rgb8(), rgb, take),
        (true, true) => each_row!(decoded.into_rgba8(), rgb_through, take_through),
    }
    let colours = match kind.has_color() {
        true => Colours::Rgb,
        false => Colours::Grey,
    };
    Ok(rows.seen(colours, orientation))
}

#[cfg(test)]
mod tests {
    use super::{on_white, rgb_through};

    #[test]
    fn a_colour_is_as_light_on_white_as_little_shows_through_it() {
        for shows in 0..=255 {
            for colour in 0..=255u8 {
                let sum = u32::from(colour) * u32::from(shows) + 255 * (255 - u32::from(shows));
                let is = (sum / 255) as u8;
                let other = 255 - colour;
                let sum = u32::from(other) * u32::from(shows) + 255 * (255 - u32::from(shows));
                let other_is = (sum / 255) as u8;
                let made = on_white(rgb_through([colour, other, colour, shows]));
                assert_eq!(made & !(0xFF << 48), rgb_through([is, other_is, is, 0]));
            }
        }
    }
}
