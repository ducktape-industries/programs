//! What a PNG's rows are packed in (RFC 1950 and 1951): blocks of codes, each of which stands for a byte, or for a run
//! of bytes that came before. Two codes of a byte that are short are looked up as one, and a run is put eight or
//! sixteen bytes at a time, past its end, since a picture's limits are counted in steps.

const BITS_LOOKED_UP: u32 = 11;
const LONGEST_CODE: u32 = 15;
const DIGITS_OF_A_LENGTH: u32 = 5;
const DIGITS_OF_A_DISTANCE: u32 = 13;

pub(super) const FARTHEST_BACK: usize = 32_768;
const LONGEST_RUN: usize = 258;
const MOST_PUT_PAST_A_RUN: usize = 16;
const LOOKUPS_IN_A_TURN: usize = 2;
const MOST_PUT_IN_A_TURN: usize = 2 * LOOKUPS_IN_A_TURN + LONGEST_RUN + MOST_PUT_PAST_A_RUN;

/// What a code stands for: the bytes or the least number from `VALUE_FROM` on, and below it what the constants name.
type Meaning = u32;

const BITS_WITH_DIGITS: Meaning = 63;
const ENDS_THE_BLOCK_OR_IS_NOT_HERE: Meaning = 64;
const BITS_OF_THE_CODE_FROM: u32 = 8;
const BYTES_FROM: u32 = 14;
const VALUE_FROM: u32 = 16;

const fn meanings_of_bytes_and_lengths() -> [Meaning; 286] {
    let mut meanings = [ENDS_THE_BLOCK_OR_IS_NOT_HERE; 286];
    let mut at = 0;
    while at < 256 {
        meanings[at] = (at as Meaning) << VALUE_FROM | 1 << BYTES_FROM;
        at += 1;
    }
    let mut length = 3;
    at = 257;
    while at < 285 {
        let digits = if at < 265 {
            0
        } else {
            (at as Meaning - 261) / 4
        };
        meanings[at] = length << VALUE_FROM | digits;
        length += 1 << digits;
        at += 1;
    }
    meanings[285] = (LONGEST_RUN as Meaning) << VALUE_FROM;
    meanings
}

const fn meanings_of_distances() -> [Meaning; 30] {
    let mut meanings = [0; 30];
    let mut distance = 1;
    let mut at = 0;
    while at < 30 {
        let digits = if at < 4 { 0 } else { at as Meaning / 2 - 1 };
        meanings[at] = distance << VALUE_FROM | digits;
        distance += 1 << digits;
        at += 1;
    }
    meanings
}

const fn meanings_of_lengths_of_codes() -> [Meaning; 19] {
    let mut meanings = [0; 19];
    let mut at = 0;
    while at < 19 {
        meanings[at] = (at as Meaning) << VALUE_FROM;
        at += 1;
    }
    meanings
}

const BYTES_AND_LENGTHS: [Meaning; 286] = meanings_of_bytes_and_lengths();
const DISTANCES: [Meaning; 30] = meanings_of_distances();
const LENGTHS_OF_CODES: [Meaning; 19] = meanings_of_lengths_of_codes();
const ORDER_OF_LENGTHS_OF_CODES: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

#[inline(always)]
fn bytes_meant(meaning: Meaning) -> usize {
    (meaning >> BYTES_FROM & 3) as usize
}

/// What each code stands for, by the bits that follow in the file.
struct Codes {
    by_first_bits: Box<[Meaning; 1 << BITS_LOOKED_UP]>,
    longer: Vec<Meaning>,
    bits_of_longer: usize,
}

impl Codes {
    fn none() -> Codes {
        Codes {
            by_first_bits: Box::new([ENDS_THE_BLOCK_OR_IS_NOT_HERE; 1 << BITS_LOOKED_UP]),
            longer: Vec::new(),
            bits_of_longer: 0,
        }
    }

    fn set(&mut self, lengths: &[u8], meanings: &[Meaning]) -> Option<()> {
        let mut counts = [0u32; LONGEST_CODE as usize + 1];
        for length in lengths {
            counts[usize::from(*length & 15)] += 1;
        }
        counts[0] = 0;
        let mut next_codes = [0u32; LONGEST_CODE as usize + 2];
        for length in 1..=LONGEST_CODE as usize {
            next_codes[length + 1] = (next_codes[length] + counts[length]) << 1;
        }
        let are_too_many = next_codes[LONGEST_CODE as usize + 1] > 2 << LONGEST_CODE;
        if are_too_many {
            return None;
        }
        let longest = counts.iter().rposition(|count| *count > 0).unwrap_or(0) as u32;
        let as_long = 1 << longest.saturating_sub(BITS_LOOKED_UP);
        self.bits_of_longer = as_long - 1;
        self.by_first_bits.fill(ENDS_THE_BLOCK_OR_IS_NOT_HERE);
        self.longer.clear();
        self.longer.resize(as_long, ENDS_THE_BLOCK_OR_IS_NOT_HERE);
        for (symbol, length) in lengths.iter().enumerate() {
            let length = u32::from(*length);
            if length == 0 {
                continue;
            }
            let code = next_codes[length as usize];
            next_codes[length as usize] += 1;
            let Some(meaning) = meanings.get(symbol) else {
                continue;
            };
            let code = (code.reverse_bits() >> (32 - length)) as usize;
            let meaning = meaning + (length << BITS_OF_THE_CODE_FROM | length);
            if length <= BITS_LOOKED_UP {
                let places = self.by_first_bits[code..].iter_mut();
                let places = places.step_by(1 << length);
                places.for_each(|place| *place = meaning);
                continue;
            }
            let begins = &mut self.by_first_bits[code % (1 << BITS_LOOKED_UP)];
            if *begins == ENDS_THE_BLOCK_OR_IS_NOT_HERE {
                *begins |= (self.longer.len() as Meaning) << VALUE_FROM;
                let size = self.longer.len() + as_long;
                self.longer.resize(size, ENDS_THE_BLOCK_OR_IS_NOT_HERE);
            }
            let from = (*begins >> VALUE_FROM) as usize + (code >> BITS_LOOKED_UP);
            let more_bits = length - BITS_LOOKED_UP;
            let places = self.longer[from..].iter_mut().step_by(1 << more_bits);
            let places = places.take(as_long >> more_bits);
            places.for_each(|place| *place = meaning);
        }
        Some(())
    }

    fn join_pairs_of_bytes(&mut self) {
        for at in (1..self.by_first_bits.len()).rev() {
            let first = self.by_first_bits[at];
            if bytes_meant(first) != 1 {
                continue;
            }
            let second = self.by_first_bits[at >> (first & BITS_WITH_DIGITS)];
            let bits = (first & BITS_WITH_DIGITS) + (second & BITS_WITH_DIGITS);
            let is_a_pair = bytes_meant(second) == 1 && bits <= BITS_LOOKED_UP;
            if is_a_pair {
                let bytes = first >> VALUE_FROM | second >> VALUE_FROM << 8;
                self.by_first_bits[at] = bytes << VALUE_FROM | 2 << BYTES_FROM | bits;
            }
        }
    }

    #[inline(always)]
    fn first(&self, held: u64) -> Meaning {
        self.by_first_bits[held as usize % (1 << BITS_LOOKED_UP)]
    }

    fn longer(&self, begins: Meaning, held: u64) -> Option<Meaning> {
        let more_bits = (held >> BITS_LOOKED_UP) as usize & self.bits_of_longer;
        let meaning = self
            .longer
            .get((begins >> VALUE_FROM) as usize + more_bits)?;
        (meaning & BITS_WITH_DIGITS > 0).then_some(*meaning)
    }
}

/// The bits of a file, lowest first, some of them held.
#[derive(Clone, Copy)]
struct Bits<'a> {
    bytes: &'a [u8],
    held: u64,
    count_in_its_lowest_six_bits: u64,
}

impl<'a> Bits<'a> {
    fn of(bytes: &'a [u8]) -> Bits<'a> {
        Bits {
            bytes,
            held: 0,
            count_in_its_lowest_six_bits: 0,
        }
    }

    #[inline(always)]
    fn hold_at_least(&mut self, count: u32) -> Option<()> {
        let held = self.count_in_its_lowest_six_bits & 63;
        if held >= u64::from(count) {
            return Some(());
        }
        let next = self.bytes.first_chunk()?;
        self.held |= u64::from_le_bytes(*next) << held;
        self.bytes = &self.bytes[7 - (held as usize >> 3)..];
        self.count_in_its_lowest_six_bits = held | 56;
        Some(())
    }

    #[inline(always)]
    fn pass(&mut self, meaning: Meaning) {
        self.held >>= meaning & BITS_WITH_DIGITS;
        let count = self.count_in_its_lowest_six_bits;
        self.count_in_its_lowest_six_bits = count.wrapping_sub(u64::from(meaning));
    }

    #[inline(always)]
    fn take(&mut self, count: u32) -> Option<usize> {
        self.hold_at_least(count)?;
        let taken = self.held & ((1 << count) - 1);
        self.pass(count);
        Some(taken as usize)
    }

    #[inline(always)]
    fn take_number(&mut self, meaning: Meaning) -> usize {
        let code_and_digits = self.held & !(u64::MAX << (meaning & BITS_WITH_DIGITS));
        let digits = code_and_digits >> (meaning >> BITS_OF_THE_CODE_FROM & 63);
        self.pass(meaning);
        usize::from((meaning >> VALUE_FROM) as u16 + digits as u16)
    }

    fn take_bytes(&mut self, most: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.bytes.split_at_checked(most.min(self.bytes.len()))?;
        self.bytes = rest;
        self.held = 0;
        (!taken.is_empty()).then_some(taken)
    }
}

/// What of a block is still to come.
enum Block {
    Nothing,
    BytesAsTheyAre(usize),
    Codes,
}

/// A PNG's rows while they are unpacked.
pub(super) struct Packed<'a> {
    bits: Bits<'a>,
    block: Block,
    is_last: bool,
    bytes_and_lengths: Codes,
    distances: Codes,
}

impl<'a> Packed<'a> {
    pub(super) const LEAST_ROOM: usize = MOST_PUT_IN_A_TURN;

    pub(super) fn and_nothing_behind_it<'b>(
        parts: impl Iterator<Item = &'b [u8]> + Clone,
    ) -> Vec<u8> {
        const NOTHING: [u8; 16] = [0; 16];
        let size: usize = parts.clone().map(<[u8]>::len).sum();
        let mut bytes = Vec::with_capacity(size + NOTHING.len());
        parts.for_each(|part| bytes.extend_from_slice(part));
        bytes.extend(NOTHING);
        bytes
    }

    pub(super) fn new(bytes: &'a [u8]) -> Option<Packed<'a>> {
        let ([way, more], codes) = bytes.split_first_chunk()?;
        let is_sound = u16::from_be_bytes([*way, *more]).is_multiple_of(31);
        let is_deflated = is_sound && way & 15 == 8 && more & 32 == 0;
        is_deflated.then(|| Packed {
            bits: Bits::of(codes),
            block: Block::Nothing,
            is_last: false,
            bytes_and_lengths: Codes::none(),
            distances: Codes::none(),
        })
    }

    pub(super) fn unpack_from(&mut self, mut at: usize, out: &mut [u8]) -> Option<usize> {
        while at + MOST_PUT_IN_A_TURN <= out.len() {
            match self.block {
                Block::Nothing if self.is_last => break,
                Block::Nothing => self.begin_a_block()?,
                Block::BytesAsTheyAre(0) => self.block = Block::Nothing,
                Block::BytesAsTheyAre(left) => {
                    let held = self.bits.count_in_its_lowest_six_bits & 63;
                    let put = if held > 0 {
                        out[at] = self.bits.take(8)? as u8;
                        1
                    } else {
                        let bytes = self.bits.take_bytes(left.min(out.len() - at))?;
                        out[at..at + bytes.len()].copy_from_slice(bytes);
                        bytes.len()
                    };
                    at += put;
                    self.block = Block::BytesAsTheyAre(left - put);
                }
                Block::Codes => at = self.unpack_codes_from(at, out)?,
            }
        }
        Some(at)
    }

    fn begin_a_block(&mut self) -> Option<()> {
        self.is_last = self.bits.take(1)? == 1;
        match self.bits.take(2)? {
            0 => {
                let rest_of_a_byte = self.bits.count_in_its_lowest_six_bits as u32 & 7;
                self.bits.pass(rest_of_a_byte);
                let (size, inverted) = (self.bits.take(16)?, self.bits.take(16)?);
                let is_sound = size ^ inverted == 0xFFFF;
                self.block = Block::BytesAsTheyAre(size);
                return is_sound.then_some(());
            }
            1 => {
                let mut lengths = [8; 288];
                lengths[144..256].fill(9);
                lengths[256..280].fill(7);
                self.bytes_and_lengths.set(&lengths, &BYTES_AND_LENGTHS)?;
                self.distances.set(&[5; 32], &DISTANCES)?;
            }
            2 => self.take_codes()?,
            _ => return None,
        }
        self.bytes_and_lengths.join_pairs_of_bytes();
        self.block = Block::Codes;
        Some(())
    }

    fn take_codes(&mut self) -> Option<()> {
        let bits = &mut self.bits;
        let (bytes_and_lengths, distances) = (bits.take(5)? + 257, bits.take(5)? + 1);
        let of_codes = bits.take(4)? + 4;
        let mut lengths_of_codes = [0; 19];
        for place in &ORDER_OF_LENGTHS_OF_CODES[..of_codes] {
            lengths_of_codes[*place] = bits.take(3)? as u8;
        }
        self.distances.set(&lengths_of_codes, &LENGTHS_OF_CODES)?;
        let count = bytes_and_lengths + distances;
        let mut lengths = [0; 320];
        let mut at = 0;
        while at < count {
            bits.hold_at_least(LONGEST_CODE)?;
            let meaning = self.distances.first(bits.held);
            if meaning == ENDS_THE_BLOCK_OR_IS_NOT_HERE {
                return None;
            }
            let (length, times) = match bits.take_number(meaning) {
                16 => (*lengths.get(at.checked_sub(1)?)?, 3 + bits.take(2)?),
                17 => (0, 3 + bits.take(3)?),
                18 => (0, 11 + bits.take(7)?),
                length => (length as u8, 1),
            };
            lengths.get_mut(at..at + times)?.fill(length);
            at += times;
        }
        let is_sound = at == count && bytes_and_lengths <= BYTES_AND_LENGTHS.len();
        if !is_sound {
            return None;
        }
        let (bytes_and_lengths, distances) = lengths[..at].split_at(bytes_and_lengths);
        self.bytes_and_lengths
            .set(bytes_and_lengths, &BYTES_AND_LENGTHS)?;
        self.distances.set(distances, &DISTANCES)
    }

    fn unpack_codes_from(&mut self, mut at: usize, out: &mut [u8]) -> Option<usize> {
        const FOR_A_TURN: u32 = LOOKUPS_IN_A_TURN as u32 * BITS_LOOKED_UP + DIGITS_OF_A_LENGTH;
        const FOR_A_DISTANCE: u32 = LONGEST_CODE + DIGITS_OF_A_DISTANCE;
        let mut bits = self.bits;
        bits.hold_at_least(FOR_A_TURN)?;
        while let Some(mut here) = out.get_mut(at..at + MOST_PUT_IN_A_TURN) {
            let mut look_up_and_put_bytes = || {
                let meaning = self.bytes_and_lengths.first(bits.held);
                let count = bytes_meant(meaning);
                if count == 0 {
                    return Some(meaning);
                }
                let bytes = ((meaning >> VALUE_FROM) as u16).to_le_bytes();
                here[..2].copy_from_slice(&bytes);
                here = &mut std::mem::take(&mut here)[count..];
                at += count;
                bits.pass(meaning);
                None
            };
            let no_bytes = (0..LOOKUPS_IN_A_TURN).find_map(|_| look_up_and_put_bytes());
            let Some(mut meaning) = no_bytes else {
                bits.hold_at_least(FOR_A_TURN)?;
                continue;
            };
            if meaning & ENDS_THE_BLOCK_OR_IS_NOT_HERE != 0 {
                if meaning & BITS_WITH_DIGITS == 0 {
                    bits.hold_at_least(LONGEST_CODE + DIGITS_OF_A_LENGTH)?;
                    meaning = self.bytes_and_lengths.longer(meaning, bits.held)?;
                }
                if bytes_meant(meaning) > 0 {
                    here[0] = (meaning >> VALUE_FROM) as u8;
                    at += 1;
                    bits.pass(meaning);
                    bits.hold_at_least(FOR_A_TURN)?;
                    continue;
                }
                if meaning & ENDS_THE_BLOCK_OR_IS_NOT_HERE != 0 {
                    bits.pass(meaning);
                    self.block = Block::Nothing;
                    break;
                }
            }
            let length = bits.take_number(meaning);
            bits.hold_at_least(FOR_A_DISTANCE + FOR_A_TURN)?;
            let mut meaning = self.distances.first(bits.held);
            if meaning & ENDS_THE_BLOCK_OR_IS_NOT_HERE != 0 {
                meaning = self.distances.longer(meaning, bits.held)?;
            }
            let distance = bits.take_number(meaning);
            put_again(distance, length, at, out)?;
            at += length;
        }
        self.bits = bits;
        Some(at)
    }
}

const fn repeats_of_so_many_bytes() -> [u64; 8] {
    let mut repeats = [0; 8];
    let mut count = 1;
    while count < 8 {
        let mut from = 0;
        while from < 8 {
            repeats[count] |= 1 << (from * 8);
            from += count;
        }
        count += 1;
    }
    repeats
}

const REPEATS: [u64; 8] = repeats_of_so_many_bytes();

#[inline(always)]
fn put_again(distance: usize, length: usize, at: usize, out: &mut [u8]) -> Option<()> {
    let from = at.checked_sub(distance)?;
    if length <= MOST_PUT_PAST_A_RUN {
        let run_and_here = out.get_mut(from..from + distance + 2 * 8)?;
        let first: [u8; 8] = *run_and_here.first_chunk()?;
        if distance >= 8 {
            *run_and_here[distance..].first_chunk_mut()? = first;
            let second: [u8; 8] = *run_and_here[8..].first_chunk()?;
            *run_and_here[distance + 8..].first_chunk_mut()? = second;
            return Some(());
        }
        let run = u64::from_le_bytes(first) & ((1 << (distance * 8)) - 1);
        let eight = run.wrapping_mul(REPEATS[distance]).to_le_bytes();
        let here = out.get_mut(at..at + MOST_PUT_PAST_A_RUN + 8)?;
        for put in (0..length).step_by(8 - 8 % distance) {
            *here.get_mut(put..)?.first_chunk_mut()? = eight;
        }
    } else if distance == 1 {
        let byte = *out.get(from)?;
        out.get_mut(at..at + length)?.fill(byte);
    } else {
        let mut put = 0;
        while put < length {
            let there = (distance + put).min(length - put);
            out.get_mut(from..at + put + there)?
                .copy_within(..there, distance + put);
            put += there;
        }
    }
    Some(())
}
