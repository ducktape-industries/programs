//! A channel of a picture made smaller as its rows come, and turned as it is seen: each sample made is the average of
//! all it covers of the picture, so a row is never kept once it is counted. Eight samples are counted at once, as
//! lanes of one number, and what goes into a sample is told in parts of 256, so no lane runs over into the next.
//!
//! Only samples of one row stand side by side in such a number, so rows alone are averaged: the rows made are laid down
//! as the columns of a plane that lies on its side, and the rows of that, the columns of the picture, are averaged in
//! the same way.
use image::metadata::Orientation;

const EVERY_OTHER: u64 = 0x00FF_00FF_00FF_00FF;
const HALF: u64 = 0x0080_0080_0080_0080;
const WHOLE: usize = 256;

pub(crate) type Side = (usize, usize);

/// Samples in rows, eight in a number, the first of them its lowest byte. A row that ends within a number, and a
/// column that ends before the eighth row, goes on as its last sample is.
pub(crate) struct Plane {
    /// How many numbers a row has.
    pub(crate) across: usize,
    pub(crate) eights: Vec<u64>,
}

impl Plane {
    fn new((wide, tall): Side) -> Plane {
        let across = wide.div_ceil(8);
        Plane {
            across,
            eights: vec![0; across * tall],
        }
    }
}

#[cfg(test)]
impl Plane {
    pub(crate) fn samples(&self, (wide, tall): Side) -> Vec<u8> {
        let rows = self.eights.chunks(self.across).take(tall);
        let samples = rows.flat_map(|row| {
            let samples = row.iter().flat_map(|eight| eight.to_le_bytes());
            samples.take(wide)
        });
        samples.collect()
    }
}

/// What one made row covers: how much of each from `first` on, in parts of `WHOLE`.
pub(crate) struct Span {
    pub(crate) first: usize,
    pub(crate) parts: Vec<u64>,
}

pub(crate) fn spans(from: usize, to: usize) -> impl Iterator<Item = Span> {
    (0..to).map(move |at| {
        let (begins, ends) = (at * from, (at + 1) * from);
        let (first, last) = (begins / to, (ends - 1) / to);
        let mut counted = 0;
        let part = |of: usize| {
            let covered = ends.min((of + 1) * to) - begins;
            let before = std::mem::replace(&mut counted, (covered * WHOLE + from / 2) / from);
            (counted - before) as u64
        };
        Span {
            first,
            parts: (first..=last).map(part).collect(),
        }
    })
}

/// Rows averaged into fewer, or into more.
struct Averaged {
    spans: Vec<Span>,
    /// The samples of the row being made, those of even and of odd columns apart.
    sums: Vec<[u64; 2]>,
    row: Vec<u64>,
    /// How many rows came, and how many were made.
    came: usize,
    made: usize,
}

impl Averaged {
    fn new(from: usize, to: usize, wide: usize) -> Averaged {
        Averaged {
            spans: spans(from, to).collect(),
            sums: vec![[0; 2]; wide.div_ceil(8)],
            row: vec![0; wide.div_ceil(8)],
            came: 0,
            made: 0,
        }
    }

    /// Takes the next row, of which `add` adds a part, and gives `made` each row that is whole with it.
    fn row(&mut self, add: impl Fn(&mut [[u64; 2]], u64), mut made: impl FnMut(usize, &[u64])) {
        let came = self.came;
        self.came += 1;
        while let Some(span) = self.spans.get(self.made).filter(|span| span.first <= came) {
            add(&mut self.sums, span.parts[came - span.first]);
            if came + 1 < span.first + span.parts.len() {
                return;
            }
            for (eight, [even, odd]) in self.row.iter_mut().zip(&mut self.sums) {
                *eight = (*even + HALF) >> 8 & EVERY_OTHER | (*odd + HALF) & !EVERY_OTHER;
                (*even, *odd) = (0, 0);
            }
            made(self.made, &self.row);
            self.made += 1;
        }
    }
}

#[inline(always)]
fn add(sums: &mut [[u64; 2]], eights: impl Iterator<Item = u64>, part: u64) {
    for ([even, odd], eight) in sums.iter_mut().zip(eights) {
        *even += (eight & EVERY_OTHER) * part;
        *odd += (eight >> 8 & EVERY_OTHER) * part;
    }
}

/// Rows laid down as the columns of a plane, eight by eight, in any order that goes on to its next eight for good.
struct Laid {
    plane: Plane,
    columns: usize,
    /// Which eight columns come, and of each eight samples of a row what came.
    eight: usize,
    came: Vec<[u64; 8]>,
}

impl Laid {
    fn new(columns: usize, wide: usize) -> Laid {
        let eights = wide.div_ceil(8);
        Laid {
            plane: Plane::new((columns, eights * 8)),
            columns,
            eight: 0,
            came: vec![[0; 8]; eights],
        }
    }

    fn column(&mut self, at: usize, row: &[u64]) {
        if at / 8 != self.eight {
            self.lay();
            self.eight = at / 8;
        }
        for (came, eight) in self.came.iter_mut().zip(row) {
            came[at % 8] = *eight;
        }
    }

    fn lay(&mut self) {
        let last = (self.columns - 1 - self.eight * 8).min(7);
        let rows = self.plane.eights.chunks_exact_mut(self.plane.across * 8);
        for (rows, came) in rows.zip(&mut self.came) {
            let ends = came[last];
            came[last..].fill(ends);
            let rows = rows.chunks_exact_mut(self.plane.across);
            for (row, eight) in rows.zip(turned(*came)) {
                row[self.eight] = eight;
            }
        }
    }

    fn plane(mut self) -> Plane {
        self.lay();
        self.plane
    }
}

// eight rows of eight samples as their columns: fours of samples change places, then twos, then one and one
#[inline(always)]
fn turned(rows: [u64; 8]) -> [u64; 8] {
    #[inline(always)]
    fn change(rows: [u64; 8], apart: usize, lanes: u64) -> [u64; 8] {
        std::array::from_fn(|at| {
            let (upper, lower) = (rows[at & !apart], rows[at | apart]);
            match at & apart {
                0 => upper & lanes | (lower & lanes) << (apart * 8),
                _ => upper >> (apart * 8) & lanes | lower & !lanes,
            }
        })
    }
    let fours = change(rows, 4, 0x0000_0000_FFFF_FFFF);
    let twos = change(fours, 2, 0x0000_FFFF_0000_FFFF);
    change(twos, 1, EVERY_OTHER)
}

/// How a picture is seen, by which of its ends come first and whether its columns are the rows.
#[derive(Clone, Copy)]
pub(crate) struct Turn {
    pub(crate) is_mirrored: bool,
    pub(crate) is_upside_down: bool,
    pub(crate) is_on_its_side: bool,
}

impl Turn {
    pub(crate) fn of(orientation: Orientation) -> Turn {
        let exif = orientation.to_exif();
        Turn {
            is_mirrored: matches!(exif, 2 | 3 | 7 | 8),
            is_upside_down: matches!(exif, 3 | 4 | 6 | 7),
            is_on_its_side: exif > 4,
        }
    }
}

pub(crate) struct Smaller {
    from: Side,
    to: Side,
    turn: Turn,
    rows: Averaged,
    lying: Laid,
}

impl Smaller {
    pub(crate) fn new(from: Side, to: Side, orientation: Orientation) -> Smaller {
        Smaller {
            from,
            to,
            turn: Turn::of(orientation),
            rows: Averaged::new(from.1, to.1, from.0),
            lying: Laid::new(to.1, from.0),
        }
    }

    pub(crate) fn row(&mut self, samples: &[u8]) {
        let (eights, rest) = samples.as_chunks();
        let last = rest.last().copied().unwrap_or(0);
        let last = std::array::from_fn(|at| rest.get(at).copied().unwrap_or(last));
        let add = |sums: &mut [[u64; 2]], part: u64| {
            let (whole, last_one) = sums.split_at_mut(eights.len());
            let eights = eights.iter().map(|eight| u64::from_le_bytes(*eight));
            add(whole, eights, part);
            add(last_one, std::iter::once(u64::from_le_bytes(last)), part);
        };
        self.rows.row(add, |at, row| {
            let at = match self.turn.is_upside_down {
                true => self.to.1 - 1 - at,
                false => at,
            };
            self.lying.column(at, row);
        });
    }

    /// The channel made, its missing rows zero where fewer came than it has.
    pub(crate) fn made(self) -> Plane {
        let lying = self.lying.plane();
        let mut columns = Averaged::new(self.from.0, self.to.0, self.to.1);
        let mut made = Plane {
            across: lying.across,
            eights: Vec::with_capacity(lying.across * self.to.0),
        };
        for at in 0..self.from.0 {
            let at = match self.turn.is_mirrored {
                true => self.from.0 - 1 - at,
                false => at,
            };
            let column = &lying.eights[at * lying.across..][..lying.across];
            let add = |sums: &mut [[u64; 2]], part: u64| add(sums, column.iter().copied(), part);
            columns.row(add, |_, column| made.eights.extend_from_slice(column));
        }
        if self.turn.is_on_its_side {
            return made;
        }
        let mut upright = Laid::new(self.to.0, self.to.1);
        for (at, column) in made.eights.chunks_exact(made.across).enumerate() {
            upright.column(at, column);
        }
        upright.plane()
    }
}

#[cfg(test)]
mod tests {
    use super::{Orientation, Side, Smaller};

    fn made(from: Side, to: Side, samples: &[u8]) -> Vec<u8> {
        turned(from, to, Orientation::NoTransforms, samples)
    }

    fn turned(from: Side, to: Side, orientation: Orientation, samples: &[u8]) -> Vec<u8> {
        let mut smaller = Smaller::new(from, to, orientation);
        for row in samples.chunks(from.0) {
            smaller.row(row);
        }
        let seen = match orientation.to_exif() {
            5.. => (to.1, to.0),
            _ => to,
        };
        smaller.made().samples(seen)
    }

    #[test]
    fn a_sample_is_the_average_of_all_it_covers_in_part_too() {
        assert_eq!(made((3, 1), (2, 1), &[0, 90, 240]), [30, 190]);
        assert_eq!(made((1, 3), (1, 2), &[0, 90, 240]), [30, 190]);
        assert_eq!(made((4, 2), (1, 1), &[1, 2, 3, 4, 5, 6, 7, 8]), [5]);
        assert_eq!(made((2, 1), (2, 1), &[7, 9]), [7, 9]);
        let twelve: Vec<u8> = (0..12).map(|at| at * 20).collect();
        assert_eq!(made((12, 1), (2, 1), &twelve), [50, 170]);
        assert_eq!(made((1, 12), (1, 2), &twelve), [50, 170]);
        assert_eq!(made((12, 1), (4, 1), &twelve), [20, 80, 140, 200]);
    }

    #[test]
    fn half_a_colour_is_made_as_large_as_it_is_shown() {
        assert_eq!(made((2, 1), (4, 1), &[10, 30]), [10, 10, 30, 30]);
        assert_eq!(made((2, 1), (3, 1), &[10, 30]), [10, 20, 30]);
        assert_eq!(made((1, 2), (1, 3), &[10, 30]), [10, 20, 30]);
    }

    #[test]
    fn a_white_picture_of_any_sides_stays_white() {
        for (from, to) in [
            ((1000, 37), (157, 6)),
            ((16_384, 3), (1568, 1)),
            ((9, 9), (8, 8)),
        ] {
            let white = vec![255; from.0 * from.1];
            assert!(made(from, to, &white).iter().all(|sample| *sample == 255));
        }
    }

    #[test]
    fn a_picture_keeps_its_samples_where_they_are() {
        let side = (21, 19);
        let samples: Vec<u8> = (0..side.0 * side.1).map(|at| (at * 7) as u8).collect();
        assert_eq!(made(side, side, &samples), samples);
        let upside_down: Vec<u8> = samples.chunks(side.0).rev().flatten().copied().collect();
        let flipped = turned(side, side, Orientation::FlipVertical, &samples);
        assert_eq!(flipped, upside_down);
    }

    #[test]
    fn a_picture_is_turned_as_its_file_says() {
        let kept = [1, 2, 3, 4, 5, 6];
        let seen = [
            [1, 2, 3, 4, 5, 6],
            [3, 2, 1, 6, 5, 4],
            [6, 5, 4, 3, 2, 1],
            [4, 5, 6, 1, 2, 3],
            [1, 4, 2, 5, 3, 6],
            [4, 1, 5, 2, 6, 3],
            [6, 3, 5, 2, 4, 1],
            [3, 6, 2, 5, 1, 4],
        ];
        for (exif, seen) in (1..).zip(seen) {
            let orientation = Orientation::from_exif(exif).unwrap();
            assert_eq!(turned((3, 2), (3, 2), orientation, &kept), seen, "{exif}");
        }
    }
}
