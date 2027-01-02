//! A PNG read row by row. A row tells of each pixel how much it is more than those around it, so every one is made out
//! of the row before, averaged into the copy (`rows`) and let go. Many pixels are made at once where a file says that
//! they are no more than those around them, as most of a screen is, since a picture's limits are counted in steps.
mod packed;

use image::metadata::Orientation;

use crate::Seen;
use crate::copy::Colours;
use crate::rows::{COLOURS, GROUP, ONES, Pixel, Rows, grey, grey_through, rgb, rgb_through};
use crate::smaller::Side;
use packed::{FARTHEST_BACK, Packed};

const UNPACKED_AT_ONCE: usize = 1 << 20;
const SIGNATURE: usize = 8;
const CHECKSUM: usize = 4;

fn chunks(file: &[u8]) -> impl Iterator<Item = (&[u8; 4], &[u8])> + Clone {
    let mut rest = file.get(SIGNATURE..).unwrap_or_default();
    std::iter::from_fn(move || {
        let (size, after) = rest.split_first_chunk()?;
        let (kind, after) = after.split_first_chunk()?;
        let size = u32::from_be_bytes(*size) as usize;
        let chunk = after.get(..size)?;
        rest = after.get(size + CHECKSUM..).unwrap_or_default();
        Some((kind, chunk))
    })
}

/// The rows of a picture as they are unpacked, each behind the byte that names its filter.
struct FilteredRows<'a> {
    packed: Packed<'a>,
    unpacked: Vec<u8>,
    next_row: usize,
    unpacked_end: usize,
    size_with_filter: usize,
}

impl<'a> FilteredRows<'a> {
    fn new(packed: Packed<'a>, size: usize) -> FilteredRows<'a> {
        FilteredRows {
            packed,
            unpacked: vec![0; FARTHEST_BACK + UNPACKED_AT_ONCE + size + Packed::LEAST_ROOM],
            next_row: 0,
            unpacked_end: 0,
            size_with_filter: size + 1,
        }
    }

    fn next(&mut self) -> Option<(u8, &[u8])> {
        while self.unpacked_end - self.next_row < self.size_with_filter {
            let farthest_back = self.unpacked_end.saturating_sub(FARTHEST_BACK);
            let kept_from = self.next_row.min(farthest_back);
            self.unpacked.copy_within(kept_from..self.unpacked_end, 0);
            self.next_row -= kept_from;
            self.unpacked_end -= kept_from;
            let end = self
                .packed
                .unpack_from(self.unpacked_end, &mut self.unpacked)?;
            if end == self.unpacked_end {
                return None;
            }
            self.unpacked_end = end;
        }
        let row = self.unpacked.get(self.next_row..)?;
        let (filter, row) = row.get(..self.size_with_filter)?.split_first()?;
        self.next_row += self.size_with_filter;
        Some((*filter, row))
    }

    fn for_each_as_pixels<const BYTES: usize>(
        &mut self,
        count: usize,
        pixel_of: impl Fn([u8; BYTES]) -> Pixel + Copy,
        mut take: impl FnMut(&[Pixel]),
    ) -> Option<()> {
        let mut row = vec![0; (self.size_with_filter - 1) / BYTES];
        for _ in 0..count {
            let (filter, differences) = self.next()?;
            let (differences, _) = differences.as_chunks();
            make_next_row(&mut row, filter, differences, pixel_of)?;
            take(&row);
        }
        Some(())
    }
}

/// The pixel left of the next one, and the one above that.
#[derive(Clone, Copy, Default)]
struct Before {
    left: Pixel,
    above_left: Pixel,
}

#[inline(always)]
fn make_next_row<const BYTES: usize>(
    row: &mut [Pixel],
    filter: u8,
    differences: &[[u8; BYTES]],
    pixel_of: impl Fn([u8; BYTES]) -> Pixel,
) -> Option<()> {
    match filter {
        0 => make_each_pixel(
            row,
            differences,
            |_, _, difference| pixel_of(difference),
            |_, _| false,
        ),
        1 => make_each_pixel(
            row,
            differences,
            |before, _, difference| before.left + pixel_of(difference),
            |before, group| {
                group.fill(before.left);
                true
            },
        ),
        2 => make_each_pixel(
            row,
            differences,
            |_, above, difference| above + pixel_of(difference),
            |_, _| true,
        ),
        3 => make_each_pixel(
            row,
            differences,
            |before, above, difference| {
                ((before.left + above) >> 1 & COLOURS) + pixel_of(difference)
            },
            |_, _| false,
        ),
        4 => make_each_pixel(
            row,
            differences,
            |Before { left, above_left }, above, difference| {
                let predicted = match (above == above_left, left == above_left) {
                    (true, _) => left,
                    (_, true) => above,
                    _ => paeth(left, above, above_left),
                };
                predicted + pixel_of(difference)
            },
            |Before { left, above_left }, _| left == above_left,
        ),
        _ => return None,
    }
    Some(())
}

#[inline(always)]
fn make_each_pixel<const BYTES: usize>(
    row: &mut [Pixel],
    differences: &[[u8; BYTES]],
    make: impl Fn(Before, Pixel, [u8; BYTES]) -> Pixel,
    make_a_group_without_differences: impl Fn(Before, &mut [Pixel; GROUP]) -> bool,
) {
    let mut before = Before::default();
    let make_one = |before: &mut Before, pixel: &mut Pixel, difference: [u8; BYTES]| {
        let above = *pixel;
        *pixel = make(*before, above, difference) & COLOURS;
        *before = Before {
            left: *pixel,
            above_left: above,
        };
    };
    let (groups, rest) = row.as_chunks_mut::<GROUP>();
    let (differences_of_groups, differences_of_rest) = differences.as_chunks::<GROUP>();
    for (group, differences) in groups.iter_mut().zip(differences_of_groups) {
        let (eights, _) = differences.as_flattened().as_chunks();
        let any = eights.iter().map(|eight| u64::from_ne_bytes(*eight));
        let any = any.fold(0, |any, eight| any | eight);
        let last_above = group[GROUP - 1];
        let is_made = any == 0 && make_a_group_without_differences(before, group);
        if is_made {
            before = Before {
                left: group[GROUP - 1],
                above_left: last_above,
            };
            continue;
        }
        for (pixel, difference) in group.iter_mut().zip(differences) {
            make_one(&mut before, pixel, *difference);
        }
    }
    for (pixel, difference) in rest.iter_mut().zip(differences_of_rest) {
        make_one(&mut before, pixel, *difference);
    }
}

const TOP_BITS: Pixel = ONES << 15;

#[inline(always)]
fn whole_where_the_top_bit_is_set(pixel: Pixel) -> Pixel {
    ((pixel & TOP_BITS) >> 7) - ((pixel & TOP_BITS) >> 15)
}

#[inline(always)]
fn paeth(left: Pixel, above: Pixel, above_left: Pixel) -> Pixel {
    let is_left_more = whole_where_the_top_bit_is_set((left | TOP_BITS) - above);
    let to_order_both = (left ^ above) & is_left_more;
    let (least, most) = (left ^ to_order_both, above ^ to_order_both);
    let thrice_above_left_less_both = above_left * 3 + TOP_BITS - left - above;
    let is_least = whole_where_the_top_bit_is_set(thrice_above_left_less_both - most);
    let is_not_most = whole_where_the_top_bit_is_set(thrice_above_left_less_both - least - ONES);
    let least_or_above_left = above_left ^ ((above_left ^ least) & is_least);
    most ^ ((most ^ least_or_above_left) & is_not_most)
}

/// The colours a file lists, or the greys where there are so few that several pixels share a byte.
struct Listed {
    pixels: [Pixel; 256],
    bits_of_an_index: usize,
}

impl Listed {
    fn greys(bits_of_an_index: usize) -> Listed {
        let most = (1 << bits_of_an_index) - 1;
        let grey = |at: usize| grey_through([(at.min(most) * 255 / most) as u8, 255]);
        Listed {
            pixels: std::array::from_fn(grey),
            bits_of_an_index,
        }
    }

    fn colours(list: &[u8], through: &[u8], bits_of_an_index: usize) -> Listed {
        let (list, _) = list.as_chunks();
        let colour = |at: usize| {
            let [red, green, blue] = list.get(at).copied().unwrap_or_default();
            rgb_through([red, green, blue, through.get(at).copied().unwrap_or(255)])
        };
        Listed {
            pixels: std::array::from_fn(colour),
            bits_of_an_index,
        }
    }

    fn pixels_of(&self, bytes_with_indexes: &[Pixel], row: &mut [Pixel]) {
        let bits = self.bits_of_an_index;
        for (pixels, byte) in row.chunks_mut(8 / bits).zip(bytes_with_indexes) {
            for (place, pixel) in (1..).zip(pixels) {
                let index = *byte as usize >> (8 - place * bits) & ((1 << bits) - 1);
                *pixel = self.pixels[index % 256];
            }
        }
    }
}

pub(crate) fn read(file: &[u8], side: (u32, u32), shown: (u32, u32)) -> Option<Seen> {
    let of = |(width, height): (u32, u32)| (width as usize, height as usize);
    let chunk_before_the_rows = |wanted: &[u8; 4]| {
        let mut chunks = chunks(file).take_while(|(kind, _)| *kind != b"IDAT");
        chunks.find_map(|(kind, chunk)| (kind == wanted).then_some(chunk))
    };
    let header = chunk_before_the_rows(b"IHDR")?.first_chunk::<13>()?;
    let [sides @ .., bits, kind, 0, 0, 0] = header else {
        return None;
    };
    let (sides, _) = sides.as_chunks::<4>();
    if sides != [side.0, side.1].map(u32::to_be_bytes) {
        return None;
    }
    let (side, shown): (Side, Side) = (of(side), of(shown));
    let samples = match kind {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return None,
    };
    let through = chunk_before_the_rows(b"tRNS");
    let of_rows = chunks(file).filter(|(kind, _)| *kind == b"IDAT");
    let packed = Packed::and_nothing_behind_it(of_rows.map(|(_, chunk)| chunk));
    let size = (side.0 * samples * usize::from(*bits)).div_ceil(8);
    let mut filtered = FilteredRows::new(Packed::new(&packed)?, size);
    let mut rows = Rows::new(side, shown);
    match (kind, bits, through) {
        (0, 8, None) => filtered.for_each_as_pixels(side.1, grey, |row| rows.take(row)),
        (0, 16, None) => {
            let pixel_of = |[high, _]: [u8; 2]| grey([high]);
            filtered.for_each_as_pixels(side.1, pixel_of, |row| rows.take(row))
        }
        (2, 8, None) => filtered.for_each_as_pixels(side.1, rgb, |row| rows.take(row)),
        (2, 16, None) => {
            let pixel_of = |[red, _, green, _, blue, _]: [u8; 6]| rgb([red, green, blue]);
            filtered.for_each_as_pixels(side.1, pixel_of, |row| rows.take(row))
        }
        (4, 8, _) => {
            filtered.for_each_as_pixels(side.1, grey_through, |row| rows.take_through(row))
        }
        (4, 16, _) => {
            let pixel_of = |[high, _, shows, _]: [u8; 4]| grey_through([high, shows]);
            filtered.for_each_as_pixels(side.1, pixel_of, |row| rows.take_through(row))
        }
        (6, 8, _) => filtered.for_each_as_pixels(side.1, rgb_through, |row| rows.take_through(row)),
        (6, 16, _) => {
            let pixel_of = |[red, _, green, _, blue, _, shows, _]: [u8; 8]| {
                rgb_through([red, green, blue, shows])
            };
            filtered.for_each_as_pixels(side.1, pixel_of, |row| rows.take_through(row))
        }
        (0, 1 | 2 | 4, None) | (3, 1 | 2 | 4 | 8, _) => {
            let bits = usize::from(*bits);
            let listed = match kind {
                0 => Listed::greys(bits),
                _ => {
                    let list = chunk_before_the_rows(b"PLTE")?;
                    Listed::colours(list, through.unwrap_or_default(), bits)
                }
            };
            let mut pixels = vec![0; side.0];
            filtered.for_each_as_pixels(side.1, grey, |bytes| {
                listed.pixels_of(bytes, &mut pixels);
                rows.take_through(&pixels);
            })
        }
        _ => None,
    }?;
    let colours = match kind {
        0 | 4 => Colours::Grey,
        _ => Colours::Rgb,
    };
    let orientation = chunk_before_the_rows(b"eXIf").and_then(Orientation::from_exif_chunk);
    Some(rows.seen(colours, orientation.unwrap_or(Orientation::NoTransforms)))
}

#[cfg(test)]
mod tests;
