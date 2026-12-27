//! The small print: a sheet full of words for each kind, of which a cell shows what it covers.
use std::collections::BTreeMap;

use ab_glyph::{Font, FontRef, GlyphId, PxScale, ScaleFont, point};
use design::fonts::{UI_HANGUL_BOLD, UI_HANGUL_REGULAR};
use program::{Error, invalid};

use crate::kinds::{BARE, DEEP, EMPTY, FAINT, Kinds, MIDDLE};

pub(crate) const CELL: u32 = 2;

const LETTERS: f32 = 11.2;
const PLACES_BETWEEN_POINTS: f32 = 4.;

/// How a kind is set: its size, how far its lines are apart, and whether its letters are cut out
/// of ink.
struct Set {
    kind: u8,
    face: &'static [u8],
    size: f32,
    line: f32,
    cut_out: bool,
}

const SETS: [Set; 3] = [
    Set {
        kind: FAINT,
        face: UI_HANGUL_REGULAR,
        size: 0.74,
        line: 1.55,
        cut_out: false,
    },
    Set {
        kind: MIDDLE,
        face: UI_HANGUL_BOLD,
        size: 1.,
        line: 0.98,
        cut_out: false,
    },
    Set {
        kind: DEEP,
        face: UI_HANGUL_BOLD,
        size: 0.92,
        line: 1.16,
        cut_out: true,
    },
];

/// A row of numbers that is the same on every computer.
struct Dice(u32);

impl Dice {
    fn throw(&mut self) -> f32 {
        let next = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        self.0 = next & 0x7FFF_FFFF;
        (self.0 >> 8) as f32 / (0x7FFF_FFFF_u32 >> 8) as f32
    }

    fn pick<'a>(&mut self, words: &'a [String]) -> &'a str {
        &words[(self.throw() * words.len() as f32) as usize % words.len()]
    }
}

struct Lettering {
    wide: usize,
    ink: Vec<u8>,
}

/// One letter's ink about where it stands on its line.
struct Letter {
    from: [i32; 2],
    wide: usize,
    ink: Vec<u8>,
}

impl Lettering {
    fn put(&mut self, letter: &Letter, [x, y]: [i32; 2]) {
        for (at, ink) in letter.ink.iter().enumerate() {
            let column = x + letter.from[0] + (at % letter.wide) as i32;
            let row = y + letter.from[1] + (at / letter.wide) as i32;
            let is_on_it = (0..self.wide as i32).contains(&column) && row >= 0;
            if !is_on_it {
                continue;
            }
            if let Some(there) = self.ink.get_mut(row as usize * self.wide + column as usize) {
                *there = (*there).max(*ink);
            }
        }
    }
}

fn face(bytes: &'static [u8]) -> Result<FontRef<'static>, Error> {
    FontRef::try_from_slice(bytes).map_err(|_| invalid("mash's own typeface does not read"))
}

fn drawn(face: &FontRef, glyph: GlyphId, scale: PxScale, place: u8) -> Option<Letter> {
    let aside = point(f32::from(place) / PLACES_BETWEEN_POINTS, 0.);
    let outlined = face.outline_glyph(glyph.with_scale_and_position(scale, aside))?;
    let bounds = outlined.px_bounds();
    let (wide, high) = (bounds.width() as usize, bounds.height() as usize);
    let mut ink = vec![0; wide * high];
    outlined.draw(|column, row, cover| {
        if let Some(point) = ink.get_mut(row as usize * wide + column as usize) {
            *point = (cover.clamp(0., 1.) * 255.).round() as u8;
        }
    });
    Some(Letter {
        from: [bounds.min.x as i32, bounds.min.y as i32],
        wide,
        ink,
    })
}

fn lettering(set: &Set, words: &[String], [wide, high]: [usize; 2]) -> Result<Lettering, Error> {
    let face = face(set.face)?;
    let size = LETTERS * set.size;
    let em = face.units_per_em().unwrap_or(1000.);
    let scale = PxScale::from(size * face.height_unscaled() / em);
    let scaled = face.as_scaled(scale);
    let mut letters: BTreeMap<(GlyphId, u8), Option<Letter>> = BTreeMap::new();
    let mut filled = Lettering {
        wide,
        ink: vec![0; wide * high],
    };
    let mut dice = Dice(u32::from(set.kind) * 7919);
    let step = size * set.line;
    let mut line = 0.;
    while line < high as f32 + step {
        let stands = (line + step / 2. + size * 0.36).round() as i32;
        let mut x = dice.throw() * -80.;
        while x < wide as f32 {
            let word = dice.pick(words);
            let mut before: Option<GlyphId> = None;
            for letter in word.chars().chain("  ".chars()) {
                if x >= wide as f32 {
                    break;
                }
                let glyph = face.glyph_id(letter);
                x += before.map_or(0., |before| scaled.kern(before, glyph));
                let place = ((x - x.floor()) * PLACES_BETWEEN_POINTS) as u8;
                let known = (letters.entry((glyph, place)))
                    .or_insert_with(|| drawn(&face, glyph, scale, place));
                if let Some(known) = known {
                    filled.put(known, [x.floor() as i32, stands]);
                }
                x += scaled.h_advance(glyph);
                before = Some(glyph);
            }
        }
        line += step;
    }
    if set.cut_out {
        filled.ink.iter_mut().for_each(|ink| *ink = 255 - *ink);
    }
    Ok(filled)
}

pub(crate) fn printable(words: &[String]) -> Result<(), Error> {
    let faces = [face(UI_HANGUL_REGULAR)?, face(UI_HANGUL_BOLD)?];
    for word in words {
        if word.trim().is_empty() {
            return Err(invalid(format!(
                "{word:?} cannot be printed: it has no letter in it"
            )));
        }
        let lacks = |letter: &char| faces.iter().any(|face| face.glyph_id(*letter).0 == 0);
        if let Some(letter) = word.chars().find(lacks) {
            return Err(invalid(format!(
                "{word:?} cannot be printed: mash's typeface has no {letter:?}"
            )));
        }
    }
    Ok(())
}

pub(crate) fn printed(kinds: &Kinds, words: &[String]) -> Result<Vec<u8>, Error> {
    let points_a_cell = CELL as usize;
    let wide = kinds.wide * points_a_cell;
    let high = kinds.cells.len() / kinds.wide * points_a_cell;
    let mut letterings = Vec::with_capacity(SETS.len());
    for set in &SETS {
        letterings.push(lettering(set, words, [wide, high])?);
    }
    let ink = (0..wide * high).map(|at| {
        let cell = at / wide / points_a_cell * kinds.wide + at % wide / points_a_cell;
        match kinds.cells[cell] {
            EMPTY => 0,
            BARE => 255,
            kind => letterings[usize::from(kind) - 1].ink[at],
        }
    });
    Ok(ink.collect())
}
