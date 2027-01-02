//! The JPEG a model is sent of a picture: its light and its two colours, each in blocks of eight by eight samples told
//! as waves, and of those only what shows (ITU-T T.81, by its own tables of steps and codes in Annex K).
use std::f64::consts::FRAC_1_SQRT_2;
use std::num::Wrapping;

use crate::lanes::{FACTOR, NUMBERS, PLACES, Pair, each, factor, firsts, pair, seconds};
use crate::smaller::{Plane, Side};

const QUALITY: u32 = 75;

/// What the channels of a picture are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Colours {
    Grey,
    Rgb,
    /// Its light, and how blue and how red it is at half the sides, which is how cameras keep it.
    LightAndHalved,
}

/// A picture as it is seen, each of its channels apart.
pub(crate) struct Planes {
    pub(crate) colours: Colours,
    pub(crate) planes: Vec<Plane>,
}

const LIGHT_STEPS: [[u32; 8]; 8] = [
    [16, 11, 10, 16, 24, 40, 51, 61],
    [12, 12, 14, 19, 26, 58, 60, 55],
    [14, 13, 16, 24, 40, 57, 69, 56],
    [14, 17, 22, 29, 51, 87, 80, 62],
    [18, 22, 37, 56, 68, 109, 103, 77],
    [24, 35, 55, 64, 81, 104, 113, 92],
    [49, 64, 78, 87, 103, 121, 120, 101],
    [72, 92, 95, 98, 112, 100, 103, 99],
];
const COLOUR_STEPS: [[u32; 8]; 8] = [
    [17, 18, 24, 47, 99, 99, 99, 99],
    [18, 21, 26, 66, 99, 99, 99, 99],
    [24, 26, 56, 99, 99, 99, 99, 99],
    [47, 66, 99, 99, 99, 99, 99, 99],
    [99; 8],
    [99; 8],
    [99; 8],
    [99; 8],
];

/// How many codes there are of each length, and what they stand for.
type Told = ([u8; 16], &'static [u8]);

const COARSE: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const LIGHT_COARSE: Told = ([0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0], &COARSE);
const COLOUR_COARSE: Told = ([0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0], &COARSE);
const LIGHT_FINE: Told = (
    [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125],
    &[
        0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61,
        0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xA1, 0x08, 0x23, 0x42, 0xB1, 0xC1, 0x15, 0x52,
        0xD1, 0xF0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0A, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x25,
        0x26, 0x27, 0x28, 0x29, 0x2A, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44, 0x45,
        0x46, 0x47, 0x48, 0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64,
        0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x83,
        0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99,
        0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6,
        0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3,
        0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xE1, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8,
        0xE9, 0xEA, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0xFA,
    ],
);
const COLOUR_FINE: Told = (
    [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119],
    &[
        0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61,
        0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xA1, 0xB1, 0xC1, 0x09, 0x23, 0x33,
        0x52, 0xF0, 0x15, 0x62, 0x72, 0xD1, 0x0A, 0x16, 0x24, 0x34, 0xE1, 0x25, 0xF1, 0x17, 0x18,
        0x19, 0x1A, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44,
        0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63,
        0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A,
        0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97,
        0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4,
        0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA,
        0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7,
        0xE8, 0xE9, 0xEA, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0xFA,
    ],
);

/// How much larger the waves of each row and column are worked out than they are: the way below leaves that to the
/// steps they are divided by.
const LARGER: [f64; 8] = [
    1.0,
    1.387_039_845,
    1.306_562_965,
    1.175_875_602,
    1.0,
    0.785_694_958,
    0.541_196_100,
    0.275_899_379,
];

// the way of Arai, Agui and Nakajima, which has five products for eight waves
#[inline(always)]
fn waves([a, b, c, d, e, f, g, h]: [Pair; 8]) -> [Pair; 8] {
    let (ah, bg, cf, de) = (a + h, b + g, c + f, d + e);
    let (outer, inner) = (ah + de, bg + cf);
    let across = ah - de;
    let turned = (bg - cf + across) * factor(FRAC_1_SQRT_2);
    let across = across << FACTOR;

    let (ah, bg, cf, de) = (a - h, b - g, c - f, d - e);
    let (low, middle, high) = (de + cf, cf + bg, bg + ah);
    let both = (low - high) * factor(0.382_683_433);
    let low = low * factor(0.541_196_100) + both;
    let high = high * factor(1.306_562_965) + both;
    let middle = middle * factor(FRAC_1_SQRT_2);
    let ah = ah << FACTOR;
    let (sum, difference) = (ah + middle, ah - middle);
    [
        (outer + inner) << FACTOR,
        sum + high,
        across + turned,
        difference - low,
        (outer - inner) << FACTOR,
        difference + low,
        across - turned,
        sum - high,
    ]
}

/// The coarsest wave of a block in which every sample is 128, which stands for none.
const GREY: Pair = pair((128 * 64) << (2 * FACTOR), 0);

const SIGNS: Pair = pair(1 << 31, 1 << 31);

/// The digits after the point of what waves are multiplied by in place of being divided by their steps.
const PART: usize = 44;

/// Bits as they go into a file, above how many they are.
type Bits = u64;

const COUNT: usize = 6;

/// What a channel's waves are told by.
struct Channel {
    /// The steps, in the file's order, and what part of a step a wave as it is worked out has in each.
    steps: [u8; NUMBERS],
    parts: [i64; NUMBERS],
    /// For two rows side by side and each column, the most a wave is that is told as zero, and twice that.
    most: [[Pair; 8]; 4],
    twice: [[Pair; 8]; 4],
    coarse: [Bits; 256],
    fine: [Bits; 256],
    /// By the zeros before it and by itself, what a small number behind the coarsest one is told as.
    small: Vec<Bits>,
}

/// The numbers `Channel::small` has: as many below zero as there are from zero on.
const SMALL: i32 = 32;

// by each byte its code
fn codes((counts, bytes): &Told) -> [Bits; 256] {
    let mut codes = [0; 256];
    let mut code = 0;
    let mut bytes = bytes.iter();
    for (length, count) in (1..).zip(counts) {
        for byte in bytes.by_ref().take(usize::from(*count)) {
            codes[usize::from(*byte)] = code << COUNT | length;
            code += 1;
        }
        code <<= 1;
    }
    codes
}

// a number behind the zeros before it: a negative one is told by all it lacks to the least of as many digits
fn bits_of(codes: &[Bits; 256], zeros: usize, number: i32) -> Bits {
    let digits = 32 - number.unsigned_abs().leading_zeros();
    let told = if number < 0 { number - 1 } else { number } as u32 & ((1 << digits) - 1);
    let code = codes[(zeros << 4 | digits as usize) & 0xFF];
    let count = code & ((1 << COUNT) - 1);
    let bits = code >> COUNT << digits | Bits::from(told);
    bits << COUNT | (count + Bits::from(digits))
}

impl Channel {
    fn new(whole_steps: &[[u32; 8]; 8], coarse: &Told, fine: &Told) -> Channel {
        let mut steps = [0; NUMBERS];
        let mut parts = [0; NUMBERS];
        let mut most = [[0; 8]; 8];
        for (row, places) in PLACES.iter().enumerate() {
            for (column, place) in places.iter().enumerate() {
                let step = (whole_steps[row][column] * (200 - 2 * QUALITY) + 50) / 100;
                let larger = LARGER[row] * LARGER[column] * f64::from(8 << (2 * FACTOR));
                let step_of_a_wave = f64::from(step) * larger;
                steps[*place] = step as u8;
                parts[*place] = ((1u64 << PART) as f64 / step_of_a_wave) as i64;
                most[row][column] = (step_of_a_wave / 2.0) as i64;
            }
        }
        let two_rows = |by: i64| {
            std::array::from_fn(|two| {
                std::array::from_fn(|column| {
                    let (upper, lower) = (most[two * 2][column], most[two * 2 + 1][column]);
                    pair(upper * by, lower * by)
                })
            })
        };
        let fine = codes(fine);
        let numbers = -SMALL / 2..SMALL / 2;
        let small = (0..16).flat_map(|zeros| numbers.clone().map(move |number| (zeros, number)));
        let small = small.map(|(zeros, number)| bits_of(&fine, zeros, number));
        Channel {
            steps,
            parts,
            most: two_rows(1),
            twice: two_rows(2),
            coarse: codes(coarse),
            fine,
            small: small.collect(),
        }
    }

    // Works out the waves of a block of eight rows of samples, and puts those that are more than nothing into
    // `waves`, each in the place a file has it. Which ones those are is answered, one bit each
    #[inline(always)]
    fn worked_out(&self, rows: [u64; 8], told: &mut [i32; NUMBERS]) -> u64 {
        // the columns 0 and 4 side by side, then 1 and 5, and so on
        let columns = each!(column in 0 1 2 3 => {
            let two = |row: u64| Wrapping((row >> (column * 8) & 0x0000_00FF_0000_00FF) as i64);
            waves(each!(row in 0 1 2 3 4 5 6 7 => two(rows[row])))
        });
        let [ab, cd, ef, gh] = each!(row in 0 2 4 6 => {
            let [ae, bf, cg, dh] = each!(column in 0 1 2 3 => {
                let (upper, lower) = (columns[column][row], columns[column][row + 1]);
                (firsts(upper, lower), seconds(upper, lower))
            });
            let mut made = waves([ae.0, bf.0, cg.0, dh.0, ae.1, bf.1, cg.1, dh.1]);
            if row == 0 {
                made[0] -= GREY;
            }
            let [a, b, c, d, e, f, g, h] = each!(column in 0 1 2 3 4 5 6 7 => {
                self.more_than_nothing(row, column, made[column], told)
            });
            a | b | c | d | e | f | g | h
        });
        ab | cd | ef | gh
    }

    #[inline(always)]
    fn more_than_nothing(
        &self,
        row: usize,
        column: usize,
        two: Pair,
        told: &mut [i32; NUMBERS],
    ) -> u64 {
        // neither is below zero, nor more than what it is taken from, where both are told as zero
        let above = two + self.most[row / 2][column];
        let signs = (above | (self.twice[row / 2][column] - above)) & SIGNS;
        if signs == Wrapping(0) {
            return 0;
        }
        let (upper, lower) = (PLACES[row][column], PLACES[row + 1][column]);
        told[upper] = two.0 as i32;
        told[lower] = (two.0 >> 32) as i32;
        let signs = signs.0.cast_unsigned();
        (signs >> 31 & 1) << upper | (signs >> 63) << lower
    }

    // how many steps a wave has, rounded
    #[inline(always)]
    fn steps_of(&self, at: usize, wave: i32) -> i32 {
        ((i64::from(wave) * self.parts[at] + (1 << (PART - 1))) >> PART) as i32
    }
}

/// A file as its bits are written, the last of them held until there are enough for four bytes.
struct File {
    bytes: Vec<u8>,
    held: u64,
    count: u32,
}

impl File {
    #[inline(always)]
    fn put(&mut self, bits: Bits) {
        let count = bits as u32 & ((1 << COUNT) - 1);
        self.held = self.held << count | bits >> COUNT;
        self.count += count;
        if self.count >= 32 {
            self.write();
        }
    }

    #[inline(never)]
    fn write(&mut self) {
        self.count -= 32;
        let four = ((self.held >> self.count) as u32).to_be_bytes();
        if four.iter().all(|byte| *byte != u8::MAX) {
            self.bytes.extend_from_slice(&four);
        } else {
            four.into_iter().for_each(|byte| self.byte(byte));
        }
    }

    // a byte of ones opens a marker, unless a zero follows it
    fn byte(&mut self, byte: u8) {
        self.bytes.push(byte);
        if byte == u8::MAX {
            self.bytes.push(0);
        }
    }

    // a block, its coarsest wave by how much it is more than that of the block before it
    #[inline(always)]
    fn block(&mut self, channel: &Channel, rows: [u64; 8], before: &mut i32) {
        let mut waves = [0; NUMBERS];
        let mut left = channel.worked_out(rows, &mut waves);
        let coarse = channel.steps_of(0, waves[0]);
        self.put(bits_of(&channel.coarse, 0, coarse - *before));
        *before = coarse;
        left &= !1;
        let mut next = 1;
        while left > 0 {
            let at = left.trailing_zeros() as usize % NUMBERS;
            left &= left - 1;
            let number = channel.steps_of(at, waves[at]);
            // it is as good as nothing by the last digit of a factor
            if number == 0 {
                continue;
            }
            let mut zeros = at - next;
            next = at + 1;
            while zeros > 15 {
                self.put(channel.fine[0xF0]);
                zeros -= 16;
            }
            let small = number + SMALL / 2;
            self.put(match (0..SMALL).contains(&small) {
                true => channel.small[zeros * SMALL as usize + small as usize],
                false => bits_of(&channel.fine, zeros, number),
            });
        }
        if next < NUMBERS {
            self.put(channel.fine[0]);
        }
    }

    fn part(&mut self, marker: u8, told: &[&[u8]]) {
        let told = told.concat();
        self.bytes.extend([0xFF, marker]);
        self.bytes.extend((told.len() as u16 + 2).to_be_bytes());
        self.bytes.extend(told);
    }

    fn end(mut self) -> Vec<u8> {
        self.put(0x7F << COUNT | 7);
        while self.count >= 8 {
            self.count -= 8;
            self.byte((self.held >> self.count) as u8);
        }
        self.bytes.extend([0xFF, 0xD9]);
        self.bytes
    }
}

// the light and the two colours of eight samples at once, in every other lane of one number: each is a sum of parts
// that are 256 together, so that no lane runs over
fn light_and_colours(rgb: &[Plane]) -> Vec<Plane> {
    const LANES: u64 = 0x00FF_00FF_00FF_00FF;
    const HALF: u64 = LANES / 255 * 127;
    const GREY: u64 = LANES / 255 * (128 * 256) + HALF;
    let [red, green, blue] = rgb else {
        return Vec::new();
    };
    let mut made = [(); 3].map(|()| Plane {
        across: red.across,
        eights: Vec::with_capacity(red.eights.len()),
    });
    for ((red, green), blue) in red.eights.iter().zip(&green.eights).zip(&blue.eights) {
        let of = |lanes: u32| {
            let [red, green, blue] = [red, green, blue].map(|eight| eight >> lanes & LANES);
            [
                red * 77 + green * 150 + blue * 29 + HALF,
                GREY + blue * 128 - red * 43 - green * 85,
                GREY + red * 128 - green * 107 - blue * 21,
            ]
        };
        for (made, (even, odd)) in made.iter_mut().zip(of(0).into_iter().zip(of(8))) {
            made.eights.push(even >> 8 & LANES | odd & !LANES);
        }
    }
    made.into()
}

/// A JPEG of a picture whose channels have rows of `side`, those told at half the sides half as many.
pub(crate) fn jpeg(Planes { colours, planes }: &Planes, side: Side) -> Vec<u8> {
    let turned;
    let planes = match colours {
        Colours::Rgb => {
            turned = light_and_colours(planes);
            &turned
        }
        Colours::Grey | Colours::LightAndHalved => planes,
    };
    let in_a_unit = if *colours == Colours::LightAndHalved {
        2
    } else {
        1
    };
    let kinds = [
        Channel::new(&LIGHT_STEPS, &LIGHT_COARSE, &LIGHT_FINE),
        Channel::new(&COLOUR_STEPS, &COLOUR_COARSE, &COLOUR_FINE),
    ];
    let tables = [
        [(0x00, LIGHT_COARSE), (0x10, LIGHT_FINE)],
        [(0x01, COLOUR_COARSE), (0x11, COLOUR_FINE)],
    ];

    let mut file = File {
        bytes: vec![0xFF, 0xD8],
        held: 0,
        count: 0,
    };
    file.part(0xE0, &[b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0"]);
    let used = planes.len().min(2);
    for (at, (kind, tables)) in (0u8..).zip(kinds.iter().zip(&tables)).take(used) {
        file.part(0xDB, &[&[at], &kind.steps]);
        for (class, (counts, bytes)) in tables {
            file.part(0xC4, &[&[*class], counts, bytes]);
        }
    }
    let channels = || (0u8..).zip(planes);
    let sampled = |at: u8| {
        if at == 0 {
            in_a_unit as u8 * 0x11
        } else {
            0x11
        }
    };
    let of_a_frame = channels().flat_map(|(at, _)| [at + 1, sampled(at), at.min(1)]);
    let sides = [(side.1 as u16).to_be_bytes(), (side.0 as u16).to_be_bytes()];
    let count = planes.len() as u8;
    let of_a_frame: Vec<u8> = of_a_frame.collect();
    file.part(0xC0, &[&[8], sides.as_flattened(), &[count], &of_a_frame]);
    let of_a_scan = channels().flat_map(|(at, _)| [at + 1, at.min(1) * 0x11]);
    let of_a_scan: Vec<u8> = of_a_scan.collect();
    file.part(0xDA, &[&[count], &of_a_scan, &[0, 63, 0]]);

    let mut before = [0; 3];
    for down in 0..side.1.div_ceil(8 * in_a_unit) {
        for across in 0..side.0.div_ceil(8 * in_a_unit) {
            for ((at, plane), before) in planes.iter().enumerate().zip(&mut before) {
                let (blocks, kind) = match at {
                    0 => (in_a_unit, &kinds[0]),
                    _ => (1, &kinds[1]),
                };
                for of in 0..blocks * blocks {
                    let (column, row) =
                        (across * blocks + of % blocks, down * blocks + of / blocks);
                    file.block(kind, plane.block(column, row), before);
                }
            }
        }
    }
    file.end()
}

impl Plane {
    // the rows of a block, past the plane's end its last ones again
    #[inline(always)]
    fn block(&self, column: usize, row: usize) -> [u64; 8] {
        let column = column.min(self.across - 1);
        let last = self.eights.len() - self.across;
        std::array::from_fn(|at| {
            let row = ((row * 8 + at) * self.across).min(last);
            self.eights[row + column]
        })
    }
}
