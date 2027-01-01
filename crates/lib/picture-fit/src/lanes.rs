//! Two waves side by side in one number, the second of them 32 bits up, as both ways between samples and waves have
//! them (`jpeg::waves`, `copy`): a sum of such pairs is that of each wave, and so is a product by one factor. The
//! second wave is short by one, the least there is of it, where the first one is below zero, which shows nowhere.
use std::num::Wrapping;

/// How many samples a block has a side, and how many numbers that makes.
pub(crate) const SAMPLES: usize = 8;
pub(crate) const NUMBERS: usize = SAMPLES * SAMPLES;

/// Where a file has the number of a block's wave of each row and column.
pub(crate) const PLACES: [[usize; SAMPLES]; SAMPLES] = [
    [0, 1, 5, 6, 14, 15, 27, 28],
    [2, 4, 7, 13, 16, 26, 29, 42],
    [3, 8, 12, 17, 25, 30, 41, 43],
    [9, 11, 18, 24, 31, 40, 44, 53],
    [10, 19, 23, 32, 39, 45, 52, 54],
    [20, 22, 33, 38, 46, 51, 55, 60],
    [21, 34, 37, 47, 50, 56, 59, 61],
    [35, 36, 48, 49, 57, 58, 62, 63],
];

pub(crate) type Pair = Wrapping<i64>;

const FIRST: Pair = Wrapping(0xFFFF_FFFF);
const SECOND: Pair = Wrapping(!0xFFFF_FFFF);

/// The digits after the point of the factors both ways use, and so those that a wave has more after each of its two
/// steps, down the columns and along the rows: 16 of them leave room for all a sample may be.
pub(crate) const FACTOR: usize = 8;

pub(crate) const fn factor(by: f64) -> Pair {
    let half = if by < 0.0 { -0.5 } else { 0.5 };
    Wrapping((by * (1 << FACTOR) as f64 + half) as i64)
}

#[inline(always)]
pub(crate) const fn pair(first: i64, second: i64) -> Pair {
    Wrapping(first.wrapping_add(second << 32))
}

#[inline(always)]
pub(crate) fn firsts(one: Pair, other: Pair) -> Pair {
    one & FIRST | other << 32
}

#[inline(always)]
pub(crate) fn seconds(one: Pair, other: Pair) -> Pair {
    one >> 32 & FIRST | other & SECOND
}

/// What `$made` is for each `$at`, written out one after the other: a loop would look up again for each block of a
/// picture where each of its waves stands.
macro_rules! each {
    ($at:ident in $($number:literal)* => $made:expr) => {
        [$({
            let $at: usize = $number;
            $made
        }),*]
    };
}
pub(crate) use each;
