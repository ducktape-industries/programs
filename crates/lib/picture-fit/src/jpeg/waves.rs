//! Samples of a block out of its waves, at the size they are shown at: one sample stands for the whole block, or two,
//! three or four a side for it, worked out of as many of its coarsest waves a side, or all eight are. Two columns or
//! two rows are worked out at once (`lanes`).
use std::num::Wrapping;

use image::metadata::Orientation;

use super::Channel;
use crate::lanes::{FACTOR, NUMBERS, PLACES, Pair, SAMPLES, each, factor, firsts, pair, seconds};
use crate::smaller::{Plane, Side, Smaller};

/// How many samples a side a block is worked out to for a picture of `side` shown as `shown`: the fewest that are as
/// many as are shown. Between four and eight none are spared, since those take as long as all eight.
pub(super) fn points(side: Side, shown: Side) -> usize {
    let are_enough = |points: &usize| {
        side.0 * points >= shown.0 * SAMPLES && side.1 * points >= shown.1 * SAMPLES
    };
    (1..=4).find(are_enough).unwrap_or(SAMPLES)
}

/// How many of a block's numbers, in the file's order, have all that its samples are worked out of.
pub(super) fn kept(points: usize) -> usize {
    match points {
        1 => 1,
        2 => 5,
        3 => 13,
        4 => 25,
        _ => NUMBERS,
    }
}

const ROOT_OF_A_HALF: Pair = factor(std::f64::consts::FRAC_1_SQRT_2);
const ROOT_OF_ONE_AND_A_HALF: Pair = factor(1.224_744_871);
const COSINE_OF_AN_EIGHTH: Pair = factor(1.306_562_965);
const SINE_OF_AN_EIGHTH: Pair = factor(0.541_196_100);

#[inline(always)]
fn three([a, b, c]: [Pair; 3]) -> [Pair; 3] {
    let (a, b, c) = (a << FACTOR, b * ROOT_OF_ONE_AND_A_HALF, c * ROOT_OF_A_HALF);
    [a + c + b, a - c - c, a + c - b]
}

#[inline(always)]
fn four([a, b, c, d]: [Pair; 4]) -> [Pair; 4] {
    let (even, odd) = ((a + c) << FACTOR, (a - c) << FACTOR);
    let outer = b * COSINE_OF_AN_EIGHTH + d * SINE_OF_AN_EIGHTH;
    let inner = b * SINE_OF_AN_EIGHTH - d * COSINE_OF_AN_EIGHTH;
    [even + outer, odd + inner, odd - inner, even - outer]
}

// the way of Loeffler, Ligtenberg and Moschytz, with the fewest products there are for eight
#[inline(always)]
fn eight([a, b, c, d, e, f, g, h]: [Pair; 8]) -> [Pair; 8] {
    let turned = (c + g) * factor(0.541_196_100);
    let (low, high) = (
        turned - g * factor(1.847_759_065),
        turned + c * factor(0.765_366_865),
    );
    let (sum, difference) = ((a + e) << FACTOR, (a - e) << FACTOR);
    let even = [sum + high, difference + low, difference - low, sum - high];

    let (hd, fb) = (h + d, f + b);
    let all = (hd + fb) * factor(1.175_875_602);
    let hb = all - (h + b) * factor(0.899_976_223);
    let fd = all - (f + d) * factor(2.562_915_447);
    let hd = hd * factor(-1.961_570_560);
    let fb = fb * factor(-0.390_180_644);
    let odd = [
        b * factor(1.501_321_110) + hb + fb,
        d * factor(3.072_711_026) + fd + hd,
        f * factor(2.053_119_869) + fd + fb,
        h * factor(0.298_631_336) + hb + hd,
    ];
    [
        even[0] + odd[0],
        even[1] + odd[1],
        even[2] + odd[2],
        even[3] + odd[3],
        even[3] - odd[3],
        even[2] - odd[2],
        even[1] - odd[1],
        even[0] - odd[0],
    ]
}

/// The digits after the point that a sample has at the end, with the eighth part that both ways leave it.
const LAST: usize = 2 * FACTOR + 3;
/// What the coarsest wave has more where 128 is grey, with half a sample to round by.
const GREY: i64 = 128 * 8 + 4;
/// What no two samples side by side have, unless one of them is below zero or above 255.
const OUTSIDE: Pair = pair(-1 << (LAST + 8), -1 << (LAST + 8));

/// The numbers of a block as they were told, and what each is multiplied by.
struct Told<'a, const KEPT: usize> {
    numbers: &'a [i16; KEPT],
    steps: &'a [i32; NUMBERS],
}

impl<const KEPT: usize> Told<'_, KEPT> {
    #[inline(always)]
    fn wave(&self, row: usize, column: usize) -> i64 {
        let at = PLACES[row][column];
        let grey = if at == 0 { GREY } else { 0 };
        i64::from(self.numbers[at]) * i64::from(self.steps[at]) + grey
    }

    // the waves of two columns side by side
    #[inline(always)]
    fn two(&self, row: usize, column: usize) -> Pair {
        pair(self.wave(row, column), self.wave(row, column + 1))
    }
}

// puts two rows of samples where they stand among those of the blocks beside
#[inline(always)]
fn put<'a, const POINTS: usize>(
    made: [Pair; POINTS],
    rows: &mut impl Iterator<Item = &'a mut [u8]>,
) {
    let mut put = |samples: [u8; POINTS]| {
        let row = rows.next().and_then(|row| row.first_chunk_mut());
        if let Some(row) = row {
            *row = samples;
        }
    };
    let all = made.iter().fold(Wrapping(0), |all, two| all | *two);
    if all & OUTSIDE == Wrapping(0) {
        put(made.map(|two| (two.0 >> LAST) as u8));
        put(made.map(|two| (two.0 >> (32 + LAST)) as u8));
    } else {
        put(made.map(|two| (two.0 as i32 >> LAST).clamp(0, 255) as u8));
        put(made.map(|two| (two.0 >> (32 + LAST)).clamp(0, 255) as u8));
    }
}

#[inline(always)]
fn three_a_side(told: Told<13>, samples: &mut [u8], wide: usize) {
    const NONE: Pair = Wrapping(0);
    let left = three(each!(row in 0 1 2 => told.two(row, 0)));
    let right = three(each!(row in 0 1 2 => pair(told.wave(row, 2), 0)));
    let rows_of = |left: [Pair; 2], right: [Pair; 2]| {
        three([
            firsts(left[0], left[1]),
            seconds(left[0], left[1]),
            firsts(right[0], right[1]),
        ])
    };
    let mut rows = samples.chunks_mut(wide);
    put(rows_of([left[0], left[1]], [right[0], right[1]]), &mut rows);
    put(rows_of([left[2], NONE], [right[2], NONE]), &mut rows);
}

#[inline(always)]
fn four_a_side(told: Told<25>, samples: &mut [u8], wide: usize) {
    let left = four(each!(row in 0 1 2 3 => told.two(row, 0)));
    let right = four(each!(row in 0 1 2 3 => told.two(row, 2)));
    let [upper, lower] = each!(row in 0 2 => four([
        firsts(left[row], left[row + 1]),
        seconds(left[row], left[row + 1]),
        firsts(right[row], right[row + 1]),
        seconds(right[row], right[row + 1]),
    ]));
    let mut rows = samples.chunks_mut(wide);
    put(upper, &mut rows);
    put(lower, &mut rows);
}

#[inline(always)]
fn eight_a_side(told: Told<NUMBERS>, samples: &mut [u8], wide: usize) {
    let [ab, cd, ef, gh] = each!(column in 0 2 4 6 => {
        eight(each!(row in 0 1 2 3 4 5 6 7 => told.two(row, column)))
    });
    let made = each!(row in 0 2 4 6 => eight([
        firsts(ab[row], ab[row + 1]),
        seconds(ab[row], ab[row + 1]),
        firsts(cd[row], cd[row + 1]),
        seconds(cd[row], cd[row + 1]),
        firsts(ef[row], ef[row + 1]),
        seconds(ef[row], ef[row + 1]),
        firsts(gh[row], gh[row + 1]),
        seconds(gh[row], gh[row + 1]),
    ]));
    let mut rows = samples.chunks_mut(wide);
    for two in made {
        put(two, &mut rows);
    }
}

/// Four samples side by side in one number, 16 bits apart, which is room for what the four coarsest waves make.
type Four = Wrapping<i64>;

const fn all_four([a, b, c, d]: [i64; 4]) -> Four {
    Wrapping(a + (b << 16) + (c << 32) + (d << 48))
}

/// How each of those waves goes into the two samples of the upper row and the two of the lower one.
const FLAT: Four = all_four([1, 1, 1, 1]);
const ACROSS: Four = all_four([1, -1, 1, -1]);
const DOWN: Four = all_four([1, 1, -1, -1]);
const BOTH: Four = all_four([1, -1, -1, 1]);

#[inline(always)]
fn two_a_side(told: Told<5>) -> [[u8; 2]; 2] {
    let wave = |row, column| Wrapping(told.wave(row, column));
    let four = wave(0, 0) * FLAT + wave(0, 1) * ACROSS + wave(1, 0) * DOWN + wave(1, 1) * BOTH;
    // with the eighth part that both ways leave them, 255 is the last one of 11 bits
    let are_inside = four & all_four([!0x7FF & 0xFFFF; 4]) == Wrapping(0);
    let sample = |at: usize| (four.0 >> (at * 16)) as i16 >> 3;
    let [a, b, c, d] = match are_inside {
        true => each!(at in 0 1 2 3 => sample(at) as u8),
        false => each!(at in 0 1 2 3 => sample(at).clamp(0, 255) as u8),
    };
    [[a, b], [c, d]]
}

impl Channel {
    /// Its samples at the size they are shown at, turned as they are seen.
    pub(super) fn shown(&self, orientation: Orientation) -> Plane {
        let points = self.points;
        let worked_out_to = |side: usize| (side * points).div_ceil(SAMPLES);
        let side = (worked_out_to(self.side.0), worked_out_to(self.side.1));
        let across = self.side.0.div_ceil(SAMPLES);
        let wide = across * points;
        let mut samples = vec![0; wide * points];
        let mut smaller = Smaller::new(side, self.shown, orientation);
        let mut left = side.1;
        for row in self.numbers.chunks(self.across * self.kept) {
            self.work_out(&row[..across * self.kept], &mut samples, wide);
            for samples in samples.chunks(wide).take(left) {
                smaller.row(&samples[..side.0]);
            }
            left = left.saturating_sub(points);
        }
        smaller.made()
    }

    // the samples of blocks side by side, in rows of `wide`
    fn work_out(&self, numbers: &[i16], samples: &mut [u8], wide: usize) {
        let steps = &self.steps;
        match self.points {
            1 => {
                for (sample, number) in samples.iter_mut().zip(numbers) {
                    let numbers = std::array::from_ref(number);
                    let grey = Told { numbers, steps }.wave(0, 0) >> 3;
                    *sample = grey.clamp(0, 255) as u8;
                }
            }
            2 => {
                let (upper, lower) = samples.split_at_mut(wide);
                let rows = upper.as_chunks_mut().0.iter_mut();
                let rows = rows.zip(lower.as_chunks_mut().0);
                for ((upper, lower), numbers) in rows.zip(numbers.as_chunks().0) {
                    [*upper, *lower] = two_a_side(Told { numbers, steps });
                }
            }
            3 => {
                for (at, numbers) in numbers.as_chunks().0.iter().enumerate() {
                    three_a_side(Told { numbers, steps }, &mut samples[at * 3..], wide);
                }
            }
            4 => {
                for (at, numbers) in numbers.as_chunks().0.iter().enumerate() {
                    four_a_side(Told { numbers, steps }, &mut samples[at * 4..], wide);
                }
            }
            _ => {
                for (at, numbers) in numbers.as_chunks().0.iter().enumerate() {
                    eight_a_side(Told { numbers, steps }, &mut samples[at * 8..], wide);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::points;
    use crate::looked_at;

    // a network's limit on one run holds a phone's photograph only while its samples that show nothing are not made
    #[test]
    fn of_a_phone_s_photograph_little_is_worked_out_that_does_not_show() {
        for (wide, tall) in [
            (4032, 3024),
            (5712, 4284),
            (8064, 6048),
            (16_320, 12_240),
            (16_382, 3800),
        ] {
            let shown = looked_at((wide, tall));
            let of = |(wide, tall): (u32, u32)| (wide as usize, tall as usize);
            let points = points(of((wide, tall)), of(shown)) as u32;
            let made = (wide * points / 8) * (tall * points / 8);
            assert!(made <= 4 * shown.0 * shown.1, "{wide}×{tall}: {made}");
        }
    }
}
