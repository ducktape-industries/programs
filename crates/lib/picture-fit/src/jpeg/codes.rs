//! The numbers of a JPEG's blocks as its file has them: each a code, which says how many zeros stand before it and how
//! many digits it has, and its digits. A block's numbers that show nothing are most of a photograph, and only where
//! the next one begins has to be known of them, so several are stepped over at once (`Codes::strides`).
use std::cell::OnceCell;

use super::be16;
use crate::lanes::NUMBERS;

const QUICK: u32 = 10;
const LONGEST: u32 = 16;

/// The bits of a scan. Past its end they are zeros.
#[derive(Clone, Copy)]
pub(super) struct Bits<'a> {
    file: &'a [u8],
    at: usize,
    held: u64,
    /// How many of 63 bits held are spent, in the lowest `SPENT` bits. While a block is taken whole, how many of its
    /// numbers are told stands above those, so that one sum counts both.
    told: u32,
    /// How many of the bits held stand past the end.
    past: u32,
    /// How many of the blocks that follow tell nothing more in this round.
    ended: u32,
}

impl<'a> Bits<'a> {
    pub(super) fn new(file: &'a [u8], at: usize) -> Bits<'a> {
        Bits {
            file,
            at,
            held: 0,
            told: MOST_SPENT,
            past: 0,
            ended: 0,
        }
    }

    pub(super) fn at(&self) -> usize {
        self.at
    }

    #[inline(always)]
    fn spent(&self) -> u32 {
        self.told & MOST_SPENT
    }

    /// Whether bits past the end were taken.
    pub(super) fn are_over(&self) -> bool {
        self.past + self.spent() > MOST_SPENT
    }

    /// Goes on past the next restart marker, if one stands before any other.
    pub(super) fn restart(&mut self) {
        let mut at = self.at;
        while let Some(pair) = self.file.get(at..at + 2) {
            match pair {
                [0xFF, 0xD0..=0xD7] => {
                    at += 2;
                    break;
                }
                [0xFF, 0x01..=0xFE] => break,
                _ => at += 1,
            }
        }
        *self = Bits::new(self.file, at);
    }

    /// Holds `BITS` bits at least, of up to 48.
    #[inline(always)]
    pub(super) fn ready<const BITS: u32>(&mut self) {
        let spent = self.spent();
        if spent <= MOST_SPENT - BITS {
            return;
        }
        if let Some(next) = self.file.get(self.at..).and_then(|rest| rest.first_chunk()) {
            let next = u64::from_be_bytes(*next);
            let ones = u64::from_ne_bytes([1; 8]);
            let has_a_marker = (!next).wrapping_sub(ones) & next & (ones << 7) != 0;
            if !has_a_marker {
                self.held |= next >> (MOST_SPENT - spent);
                self.at += (spent / 8) as usize;
                self.told -= spent / 8 * 8;
                return;
            }
        }
        *self = self.by_the_byte();
    }

    #[cold]
    #[inline(never)]
    fn by_the_byte(mut self) -> Bits<'a> {
        while self.spent() >= 8 {
            let byte = match self.file.get(self.at) {
                Some(0xFF) if self.file.get(self.at + 1) == Some(&0) => {
                    self.at += 2;
                    0xFF
                }
                Some(0xFF) | None => {
                    self.past += 8;
                    0
                }
                Some(byte) => {
                    self.at += 1;
                    *byte
                }
            };
            self.held |= u64::from(byte) << (self.spent() - 7);
            self.told -= 8;
        }
        self
    }

    #[inline(always)]
    fn next(&self, count: u32) -> u32 {
        (self.held >> (64 - count)) as u32
    }

    #[inline(always)]
    fn pass(&mut self, count: u32) {
        self.held <<= count;
        self.told += count;
    }

    #[inline(always)]
    pub(super) fn take(&mut self, count: u32) -> i32 {
        let taken = (self.held >> 1) >> (63 - count);
        self.pass(count);
        taken as i32
    }

    #[inline(always)]
    fn number(&mut self, digits: u32) -> i32 {
        signed(self.take(digits), digits)
    }
}

// a number of `digits` digits as a file has it: a negative one is told by all it lacks to the least of as many
#[inline(always)]
fn signed(told: i32, digits: u32) -> i32 {
    let is_negative = told < (1 << digits) >> 1;
    told - if is_negative { (1 << digits) - 1 } else { 0 }
}

/// What a round of a file told in rounds has of each block: its numbers `first` to `last`, down to the digit `low`.
#[derive(Clone, Copy)]
pub(super) struct Round {
    pub(super) first: usize,
    pub(super) last: usize,
    pub(super) low: u32,
}

/// A table of codes, each of which stands for a byte.
pub(super) struct Codes {
    /// By the next bits, the code they begin with: its length and its byte. Zero: it is longer than that.
    quick: Box<[u16; 1 << QUICK]>,
    /// By length, where the codes of that length end among the next `LONGEST` bits, and what their place there is
    /// less than their place in `bytes`.
    ends: [u32; LONGEST as usize + 1],
    from: [i32; LONGEST as usize + 1],
    bytes: Vec<u8>,
    // the two tables below say what the next `LONGEST` bits alone tell of a block's numbers. Each is made once a scan
    // has the numbers whole
    /// Of the one number they begin with: how many bits it takes, above those how many numbers are told with it, the
    /// zeros before it and all, as `Bits::told` has both, and in the upper half the number. Where the block ends
    /// there, all of its numbers are told. Zero: the number takes more bits.
    one: OnceCell<Box<[u32; 1 << LONGEST]>>,
    /// Of as many as they tell whole, how many bits and how many numbers those are, with `ENDED` more where the block
    /// ends there. `NONE_WHOLE`: they tell none.
    strides: OnceCell<Box<[u16; 1 << LONGEST]>>,
}

const SPENT: u32 = 6;
const MOST_SPENT: u32 = (1 << SPENT) - 1;
const ALL_TOLD: u32 = (NUMBERS as u32) << SPENT;
const ENDED: usize = 4 * NUMBERS;
const NONE_WHOLE: u16 = ALL_TOLD as u16;

impl Codes {
    /// The table a file tells: how many codes there are of each length, and the bytes they stand for.
    fn new(counts: &[u8; LONGEST as usize], bytes: &[u8]) -> Option<Codes> {
        let mut quick = Box::new([0; 1 << QUICK]);
        let mut ends = [0; LONGEST as usize + 1];
        let mut from = [0; LONGEST as usize + 1];
        let (mut code, mut place) = (0usize, 0usize);
        for (length, count) in (1..).zip(counts) {
            code <<= 1;
            from[length] = place as i32 - code as i32;
            for _ in 0..*count {
                let byte = *bytes.get(place)?;
                if code >> length > 0 {
                    return None;
                }
                if let Some(free) = (QUICK as usize).checked_sub(length) {
                    let entry = (length << 8) as u16 | u16::from(byte);
                    quick[code << free..(code + 1) << free].fill(entry);
                }
                (code, place) = (code + 1, place + 1);
            }
            ends[length] = (code << (LONGEST as usize - length)) as u32;
        }
        Some(Codes {
            quick,
            ends,
            from,
            bytes: bytes[..place].to_vec(),
            one: OnceCell::new(),
            strides: OnceCell::new(),
        })
    }

    // the code that `LONGEST` bits begin with: its length and its byte
    #[inline(always)]
    fn code(&self, next: u32) -> Option<(u32, u32)> {
        let quick = u32::from(self.quick[(next >> (LONGEST - QUICK)) as usize % (1 << QUICK)]);
        match quick > 0 {
            true => Some((quick >> 8, quick & 0xFF)),
            false => self.long(next),
        }
    }

    #[cold]
    #[inline(never)]
    fn long(&self, next: u32) -> Option<(u32, u32)> {
        let length = (QUICK + 1..=LONGEST).find(|length| next < self.ends[*length as usize])?;
        let place = (next >> (LONGEST - length)) as i32 + self.from[length as usize];
        let byte = self.bytes.get(usize::try_from(place).ok()?)?;
        Some((length, u32::from(*byte)))
    }

    // the next code's byte in its two halves: how many zeros stand before a number, and how many digits it has
    #[inline(always)]
    fn halves(&self, bits: &mut Bits) -> Option<(usize, u32)> {
        let (length, byte) = self.code(bits.next(LONGEST))?;
        bits.pass(length);
        Some(((byte >> 4) as usize, byte & 0xF))
    }

    /// How much a block's first number is more than that of the block before it.
    #[inline(always)]
    pub(super) fn coarse(&self, bits: &mut Bits) -> Option<i32> {
        bits.ready::<LONGEST>();
        let one = self.one()[bits.next(LONGEST) as usize];
        if one > 0 {
            bits.pass(one & MOST_SPENT);
            return Some(one.cast_signed() >> 16);
        }
        bits.ready::<32>();
        let (zeros, digits) = self.halves(bits)?;
        (zeros == 0).then(|| bits.number(digits))
    }

    /// Takes a block's other numbers, and puts those that are kept into `block`.
    #[inline(always)]
    pub(super) fn fine(&self, bits: &mut Bits, block: &mut [i16]) -> Option<()> {
        let (one, strides) = (self.one(), self.strides());
        let kept = (block.len() as u32) << SPENT;
        bits.told += 1 << SPENT;
        while bits.told < kept {
            bits.ready::<LONGEST>();
            let one = one[bits.next(LONGEST) as usize];
            let mut number = (one.cast_signed() >> 16) as i16;
            match one {
                0 => (*bits, number) = self.next(*bits)?,
                _ => {
                    bits.held <<= one & MOST_SPENT;
                    bits.told += one & 0xFFFF;
                }
            }
            if let Some(kept) = block.get_mut((bits.told >> SPENT) as usize - 1) {
                *kept = number;
            }
        }
        // of the others only how many they are is taken
        while bits.told < ALL_TOLD {
            bits.ready::<LONGEST>();
            let stride = u32::from(strides[bits.next(LONGEST) as usize]);
            let told = bits.told + stride;
            let numbers = (told >> SPENT) as usize;
            let is_within = told < ALL_TOLD
                || numbers == NUMBERS
                || (ENDED..ENDED + NUMBERS).contains(&numbers);
            if is_within {
                bits.held <<= stride & MOST_SPENT;
                bits.told = told;
            } else {
                // it goes on past the block's last number, or none is told whole
                (*bits, _) = self.next(*bits)?;
            }
        }
        bits.told &= MOST_SPENT;
        Some(())
    }

    // takes the next number of a block and the zeros before it, or the block's end as all that it lacks
    #[inline(never)]
    fn next<'a>(&self, mut bits: Bits<'a>) -> Option<(Bits<'a>, i16)> {
        bits.ready::<32>();
        let (zeros, digits) = self.halves(&mut bits)?;
        let is_the_end = digits == 0 && zeros < 15;
        let numbers = if is_the_end { NUMBERS } else { zeros + 1 };
        bits.told += (numbers as u32) << SPENT;
        let number = bits.number(digits) as i16;
        Some((bits, number))
    }

    fn one(&self) -> &[u32; 1 << LONGEST] {
        let entry = |next| self.first(next).unwrap_or(0);
        self.one.get_or_init(|| by_the_next_bits(entry))
    }

    fn strides(&self) -> &[u16; 1 << LONGEST] {
        let entry = |next| self.stride(next).unwrap_or(NONE_WHOLE);
        self.strides.get_or_init(|| by_the_next_bits(entry))
    }

    /// Takes the first digits of some of a block's numbers. `told` are those that are not zero, kept or not.
    #[inline(always)]
    pub(super) fn first_digits(
        &self,
        bits: &mut Bits,
        Round { first, last, low }: Round,
        block: &mut [i16],
        told: &mut u64,
    ) -> Option<()> {
        if bits.ended > 0 {
            bits.ended -= 1;
            return Some(());
        }
        let mut at = first;
        while at <= last {
            bits.ready::<32>();
            let (zeros, digits) = self.halves(bits)?;
            if digits == 0 && zeros < 15 {
                bits.ended = (1 << zeros) - 1 + bits.take(zeros as u32) as u32;
                break;
            }
            at += zeros;
            let number = bits.number(digits);
            if digits > 0 && at < NUMBERS {
                *told |= 1 << at;
                keep(block, at, number << low);
            }
            at += 1;
        }
        Some(())
    }

    /// Takes a further digit of some of a block's numbers, and those that have none before it.
    #[inline(always)]
    pub(super) fn further_digit(
        &self,
        bits: &mut Bits,
        Round { first, last, low }: Round,
        block: &mut [i16],
        told: &mut u64,
    ) -> Option<()> {
        let further = |bits: &mut Bits, block: &mut [i16], at: usize| {
            bits.ready::<32>();
            let digit = bits.take(1);
            if let Some(kept) = block.get_mut(at) {
                *kept = kept.wrapping_add(kept.signum() * (digit << low) as i16);
            }
        };
        let mut at = first;
        while at <= last && bits.ended == 0 {
            bits.ready::<32>();
            let (mut zeros, digits) = self.halves(bits)?;
            if digits == 0 && zeros < 15 {
                bits.ended = (1 << zeros) + bits.take(zeros as u32) as u32;
                break;
            }
            let number = match digits {
                0 => 0,
                _ if bits.take(1) > 0 => 1 << low,
                _ => -1 << low,
            };
            while at <= last {
                if *told >> at & 1 > 0 {
                    further(bits, block, at);
                } else if zeros > 0 {
                    zeros -= 1;
                } else {
                    if number != 0 {
                        *told |= 1 << at;
                        keep(block, at, number);
                    }
                    at += 1;
                    break;
                }
                at += 1;
            }
        }
        if bits.ended > 0 {
            for at in at..=last {
                if *told >> at & 1 > 0 {
                    further(bits, block, at);
                }
            }
            bits.ended -= 1;
        }
        Some(())
    }
}

fn keep(block: &mut [i16], at: usize, number: i32) {
    if let Some(kept) = block.get_mut(at) {
        *kept = number as i16;
    }
}

fn by_the_next_bits<Entry: Copy + Default>(
    entry: impl Fn(u32) -> Entry,
) -> Box<[Entry; 1 << LONGEST]> {
    let mut table = Box::new([Entry::default(); 1 << LONGEST]);
    for (next, at) in (0..).zip(table.iter_mut()) {
        *at = entry(next);
    }
    table
}

impl Codes {
    // what `Codes::one` has for the next bits
    fn first(&self, next: u32) -> Option<u32> {
        let (length, byte) = self.code(next)?;
        let (zeros, digits) = (byte >> 4, byte & 0xF);
        let taken = length + digits;
        let left = LONGEST.checked_sub(taken)?;
        let told = next >> left & ((1 << digits) - 1);
        let number = signed(told as i32, digits) as i16;
        let is_the_end = digits == 0 && zeros < 15;
        let numbers = if is_the_end {
            NUMBERS as u32
        } else {
            zeros + 1
        };
        Some(u32::from(number.cast_unsigned()) << 16 | numbers << SPENT | taken)
    }

    // what `Codes::strides` has for the next bits
    fn stride(&self, next: u32) -> Option<u16> {
        let (mut taken, mut numbers) = (0, 0);
        while numbers < NUMBERS {
            let Some((length, byte)) = self.code(next << taken & 0xFFFF) else {
                break;
            };
            let (zeros, digits) = ((byte >> 4) as usize, byte & 0xF);
            if taken + length + digits > LONGEST {
                break;
            }
            taken += length + digits;
            if digits == 0 && zeros < 15 {
                numbers += ENDED;
                break;
            }
            numbers += zeros + 1;
        }
        (taken > 0).then_some((numbers << SPENT) as u16 | taken as u16)
    }
}

/// Takes the tables of codes a part of a file tells into those there are: `coarse` ones and `fine` ones.
pub(super) fn take_codes(
    mut part: &[u8],
    coarse: &mut [Option<Codes>; 4],
    fine: &mut [Option<Codes>; 4],
) -> Option<()> {
    while let Some((kind, rest)) = part.split_first() {
        let (counts, bytes) = rest.split_first_chunk()?;
        let tables = match kind >> 4 {
            0 => &mut *coarse,
            _ => &mut *fine,
        };
        let codes = Codes::new(counts, bytes)?;
        part = &bytes[codes.bytes.len()..];
        *tables.get_mut(usize::from(kind & 0xF))? = Some(codes);
    }
    Some(())
}

/// Takes the tables of steps a part of a file tells, by which the numbers of a block are multiplied.
pub(super) fn take_steps(mut part: &[u8], steps: &mut [Option<[i32; NUMBERS]>; 4]) -> Option<()> {
    while let Some((kind, rest)) = part.split_first() {
        let size = if kind >> 4 == 0 { 1 } else { 2 };
        let (told, rest) = rest.split_at_checked(NUMBERS * size)?;
        let mut table = [0; NUMBERS];
        for (at, step) in table.iter_mut().enumerate() {
            *step = match size {
                1 => i32::from(told[at]),
                _ => be16(told, at * 2)? as i32,
            };
        }
        *steps.get_mut(usize::from(kind & 0xF))? = Some(table);
        part = rest;
    }
    Some(())
}
