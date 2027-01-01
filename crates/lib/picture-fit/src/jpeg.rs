//! A JPEG read at the size it is shown at. It keeps each block of eight by eight samples as waves, the coarse ones
//! first, and a picture shown at half its sides shows none of the finer half. So of each block only the waves that
//! show are kept and worked out (`waves`), and the numbers of the others are stepped over (`codes`): a photograph
//! of a phone is read at a fraction of what all of its pixels would take.
mod codes;
mod waves;

use image::metadata::Orientation;

use crate::copy::{Colours, Planes};
use crate::lanes::{NUMBERS, SAMPLES};
use crate::smaller::Side;
use codes::{Bits, Codes, Round};

/// A JPEG at the size it is shown at.
pub(crate) struct Read {
    /// Turned as it is seen.
    pub(crate) planes: Planes,
    pub(crate) orientation: Orientation,
}

struct Channel {
    id: u8,
    /// What its numbers are multiplied by, out of the table of this place as its first scan comes.
    steps_at: usize,
    steps: [i32; NUMBERS],
    is_begun: bool,
    /// Its blocks in one unit of the picture.
    in_a_unit: Side,
    side: Side,
    shown: Side,
    /// How many samples a side of a block is worked out to, and how many of its numbers that takes.
    points: usize,
    kept: usize,
    /// How many blocks stand in a row, those past its side with them.
    across: usize,
    /// The numbers kept of each block.
    numbers: Vec<i16>,
    /// Which numbers of a block are not zero, one bit each, those that are not kept too. A file told in rounds
    /// tells a further digit of these alone.
    told: Vec<u64>,
    before: i32,
}

struct Frame {
    in_rounds: bool,
    colours: Colours,
    units: Side,
    channels: Vec<Channel>,
}

struct Tables {
    steps: [Option<[i32; NUMBERS]>; 4],
    coarse: [Option<Codes>; 4],
    fine: [Option<Codes>; 4],
    restarts: usize,
}

struct Told<'a> {
    channel: usize,
    coarse: Option<&'a Codes>,
    fine: Option<&'a Codes>,
}

struct Scan<'a> {
    told: Vec<Told<'a>>,
    first: usize,
    last: usize,
    is_a_further_digit: bool,
    low: u32,
}

/// How many scans of a file are read. One that says next to nothing still goes to every block, so a small file could
/// keep a computer that counts no fuel for hours.
const MOST_SCANS: usize = 100;

fn be16(bytes: &[u8], at: usize) -> Option<usize> {
    let pair = bytes.get(at..at + 2)?;
    Some((usize::from(pair[0]) << 8) | usize::from(pair[1]))
}

// the next marker from `at` on that opens a part or ends the file, and where what follows it begins
fn marker(file: &[u8], mut at: usize) -> Option<(u8, usize)> {
    loop {
        at += file.get(at..)?.iter().position(|byte| *byte == 0xFF)?;
        match *file.get(at + 1)? {
            0xFF => at += 1,
            0x00 | 0x01 | 0xD0..=0xD8 => at += 2,
            marker => return Some((marker, at + 2)),
        }
    }
}

/// Reads a JPEG of the sides `side` as large as `shown`. A file cut short is grey from there on. None where this does
/// not read it: it is broken, says nothing of its picture or that it has other sides, or is of a rare kind, such as
/// one in the four colours of print.
pub(crate) fn read(file: &[u8], side: (u32, u32), shown: (u32, u32)) -> Option<Read> {
    let of = |(width, height): (u32, u32)| (width as usize, height as usize);
    let (side, shown) = (of(side), of(shown));
    let mut tables = Tables {
        steps: [None; 4],
        coarse: [const { None }; 4],
        fine: [const { None }; 4],
        restarts: 0,
    };
    let mut orientation = Orientation::NoTransforms;
    let mut transform = None;
    let mut frame: Option<Frame> = None;
    let mut scans = 0;
    let mut at = 0;
    while let Some((marker, begins)) = marker(file, at) {
        let len = be16(file, begins).filter(|_| marker != 0xD9);
        let Some(part) = len.and_then(|len| file.get(begins + 2..begins + len)) else {
            break;
        };
        at = begins + 2 + part.len();
        match marker {
            0xC0..=0xC2 if frame.is_none() => {
                // whoever let the picture in read its sides by a walk of its own, which a file made for it leads to
                // another frame, and all the room this takes goes by the sides
                let sides = framed(part).filter(|framed| framed.side == side)?;
                frame = Some(Frame::new(sides, marker == 0xC2, transform, shown)?);
            }
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return None,
            0xC4 => {
                let Tables { coarse, fine, .. } = &mut tables;
                codes::take_codes(part, coarse, fine)?;
            }
            0xDB => codes::take_steps(part, &mut tables.steps)?,
            0xDD => tables.restarts = be16(part, 0)?,
            0xDA => {
                scans += 1;
                if scans > MOST_SCANS {
                    return None;
                }
                let frame = frame.as_mut()?;
                let scan = frame.scan(part, &tables)?;
                at = frame.take(&scan, tables.restarts, file, at);
            }
            0xE1 => {
                let exif = part.strip_prefix(b"Exif\0\0".as_slice());
                let told = exif.and_then(Orientation::from_exif_chunk);
                orientation = told.unwrap_or(orientation);
            }
            0xEE if part.starts_with(b"Adobe") => transform = part.get(11).copied(),
            _ => {}
        }
    }
    let frame = frame.filter(|_| scans > 0)?;
    let planes = frame.channels.iter();
    let planes = planes.map(|channel| channel.shown(orientation));
    Some(Read {
        planes: Planes {
            colours: frame.colours,
            planes: planes.collect(),
        },
        orientation,
    })
}

struct Sides<'a> {
    side: Side,
    channels: &'a [[u8; 3]],
}

// what a frame says of eight bits a sample, in grey or three colours
fn framed(part: &[u8]) -> Option<Sides<'_>> {
    let is_read = part.first() == Some(&8) && matches!(part.get(5), Some(1 | 3));
    let (channels, _) = part.get(6..)?.as_chunks::<3>();
    is_read.then_some(Sides {
        side: (be16(part, 3)?, be16(part, 1)?),
        channels: channels.get(..usize::from(part[5]))?,
    })
}

impl Channel {
    #[inline(always)]
    fn block(&mut self, at: usize) -> &mut [i16] {
        &mut self.numbers[at * self.kept..][..self.kept]
    }
}

impl Frame {
    fn new(
        Sides { side, channels }: Sides,
        in_rounds: bool,
        transform: Option<u8>,
        whole: Side,
    ) -> Option<Frame> {
        let ids: Vec<u8> = channels.iter().map(|[id, ..]| *id).collect();
        let colours = match (channels.len(), transform) {
            (1, _) => Colours::Grey,
            (_, Some(0)) => Colours::Rgb,
            (_, None) if ids == b"RGB" => Colours::Rgb,
            _ => Colours::LightAndHalved,
        };
        let in_a_unit = |sampled: u8| match channels.len() {
            1 => (1, 1),
            _ => (usize::from(sampled >> 4), usize::from(sampled & 0xF)),
        };
        let sampled = channels.iter().map(|[_, sampled, _]| in_a_unit(*sampled));
        let most = sampled
            .clone()
            .reduce(|most, next| (most.0.max(next.0), most.1.max(next.1)))?;
        let is_sampled = sampled.clone().all(|(across, down)| across > 0 && down > 0);
        if side.0 == 0 || side.1 == 0 || !is_sampled || most.0 > 4 || most.1 > 4 {
            return None;
        }
        let units = (
            side.0.div_ceil(SAMPLES * most.0),
            side.1.div_ceil(SAMPLES * most.1),
        );
        let channel = |(at, [id, sampled, steps]): (usize, &[u8; 3])| {
            let in_a_unit = in_a_unit(*sampled);
            let side = (
                (side.0 * in_a_unit.0).div_ceil(most.0),
                (side.1 * in_a_unit.1).div_ceil(most.1),
            );
            let shown = match (colours, at) {
                (Colours::LightAndHalved, 1..) => (whole.0.div_ceil(2), whole.1.div_ceil(2)),
                _ => whole,
            };
            let points = waves::points(side, shown);
            let kept = waves::kept(points);
            let across = units.0 * in_a_unit.0;
            let blocks = across * units.1 * in_a_unit.1;
            Channel {
                id: *id,
                steps_at: usize::from(*steps),
                steps: [0; NUMBERS],
                is_begun: false,
                in_a_unit,
                side,
                shown,
                points,
                kept,
                across,
                numbers: vec![0; blocks * kept],
                told: vec![0; if in_rounds { blocks } else { 0 }],
                before: 0,
            }
        };
        Some(Frame {
            in_rounds,
            colours,
            units,
            channels: channels.iter().enumerate().map(channel).collect(),
        })
    }

    fn scan<'a>(&mut self, part: &[u8], tables: &'a Tables) -> Option<Scan<'a>> {
        let count = usize::from(*part.first()?);
        let (told, _) = part.get(1..)?.as_chunks::<2>();
        let of = |[id, places]: &[u8; 2]| {
            let channel = self.channels.iter().position(|channel| channel.id == *id)?;
            Some(Told {
                channel,
                coarse: tables.coarse.get(usize::from(places >> 4))?.as_ref(),
                fine: tables.fine.get(usize::from(places & 0xF))?.as_ref(),
            })
        };
        let told: Vec<Told> = told.get(..count)?.iter().map(of).collect::<Option<_>>()?;
        let [first, last, digits] = *part.get(1 + count * 2..)?.first_chunk()?;
        let (first, last, low) = match self.in_rounds {
            true => (
                usize::from(first),
                usize::from(last),
                u32::from(digits & 0xF),
            ),
            false => (0, NUMBERS - 1, 0),
        };
        let is_a_further_digit = self.in_rounds && digits >> 4 > 0;
        let is_told_whole = match (self.in_rounds, first) {
            (false, _) => told
                .iter()
                .all(|told| told.coarse.is_some() && told.fine.is_some()),
            (true, 0) => {
                last == 0
                    && told
                        .iter()
                        .all(|told| is_a_further_digit || told.coarse.is_some())
            }
            (true, _) => first <= last && last < NUMBERS && count == 1 && told[0].fine.is_some(),
        };
        if count == 0 || low >= 14 || !is_told_whole {
            return None;
        }
        for told in &told {
            let channel = &mut self.channels[told.channel];
            if !channel.is_begun {
                channel.steps = *tables.steps.get(channel.steps_at)?.as_ref()?;
                channel.is_begun = true;
            }
        }
        Some(Scan {
            told,
            first,
            last,
            is_a_further_digit,
            low,
        })
    }

    // takes the numbers a scan tells, and answers where in the file it ends
    fn take(&mut self, scan: &Scan, restarts: usize, file: &[u8], at: usize) -> usize {
        let Scan {
            first, last, low, ..
        } = *scan;
        let round = Round { first, last, low };
        match (self.in_rounds, first, scan.is_a_further_digit) {
            (false, ..) => self.each(scan, restarts, file, at, |bits, told, channel, at| {
                channel.before = channel.before.wrapping_add(told.coarse?.coarse(bits)?);
                let first = channel.before;
                let block = channel.block(at);
                block[0] = first as i16;
                told.fine?.fine(bits, block)
            }),
            (true, 0, false) => self.each(scan, restarts, file, at, |bits, told, channel, at| {
                channel.before = channel.before.wrapping_add(told.coarse?.coarse(bits)?);
                channel.block(at)[0] = (channel.before << low) as i16;
                Some(())
            }),
            (true, 0, true) => self.each(scan, restarts, file, at, |bits, _, channel, at| {
                bits.ready::<32>();
                channel.block(at)[0] |= (bits.take(1) << low) as i16;
                Some(())
            }),
            (true, _, false) => self.each(scan, restarts, file, at, |bits, told, channel, at| {
                let mut not_zero = channel.told[at];
                let block = channel.block(at);
                let taken = told.fine?.first_digits(bits, round, block, &mut not_zero);
                channel.told[at] = not_zero;
                taken
            }),
            (true, _, true) => self.each(scan, restarts, file, at, |bits, told, channel, at| {
                let mut not_zero = channel.told[at];
                let block = channel.block(at);
                let taken = told.fine?.further_digit(bits, round, block, &mut not_zero);
                channel.told[at] = not_zero;
                taken
            }),
        }
    }

    // goes to each block a scan tells, in its order: those of one channel row by row, those of several a unit of
    // the picture at a time. `block` takes one; where it can't, or the file has ended, what follows is left as it
    // is, up to where the scan starts anew
    #[inline(always)]
    fn each(
        &mut self,
        scan: &Scan,
        restarts: usize,
        file: &[u8],
        at: usize,
        mut block: impl FnMut(&mut Bits, &Told, &mut Channel, usize) -> Option<()>,
    ) -> usize {
        let mut bits = Bits::new(file, at);
        let alone = match &scan.told[..] {
            [told] => Some(self.channels[told.channel].side),
            _ => None,
        };
        let units = alone.map_or(self.units, |side| {
            (side.0.div_ceil(SAMPLES), side.1.div_ceil(SAMPLES))
        });
        let mut before_a_restart = restarts;
        let mut is_lost = false;
        self.begin_anew(scan);
        for at in 0..units.0 * units.1 {
            if restarts > 0 {
                if before_a_restart == 0 {
                    before_a_restart = restarts;
                    self.begin_anew(scan);
                    bits.restart();
                    is_lost = false;
                }
                before_a_restart -= 1;
            }
            if is_lost && restarts == 0 {
                break;
            }
            if is_lost {
                continue;
            }
            let (across, down) = (at % units.0, at / units.0);
            is_lost = 'unit: {
                for told in &scan.told {
                    let channel = &mut self.channels[told.channel];
                    let (wide, tall) = alone.map_or(channel.in_a_unit, |_| (1, 1));
                    for row in down * tall..(down + 1) * tall {
                        for column in across * wide..(across + 1) * wide {
                            let at = row * channel.across + column;
                            if block(&mut bits, told, channel, at).is_none() {
                                break 'unit true;
                            }
                        }
                    }
                }
                bits.are_over()
            };
        }
        bits.at()
    }

    fn begin_anew(&mut self, scan: &Scan) {
        for told in &scan.told {
            self.channels[told.channel].before = 0;
        }
    }
}
