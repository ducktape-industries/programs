//! The small print: one text set in order on a grid of fixed-width letters. Only a place with light
//! behind most of it holds a letter, so the text runs on from thing to thing and no letter is cut.
use ab_glyph::{Font, FontRef, OutlinedGlyph, PxScale, ScaleFont, point};
use design::fonts::{MONO_BOLD, MONO_REGULAR, UI_HANGUL_BOLD, UI_HANGUL_REGULAR};
use program::{Error, invalid};

use crate::kinds::{BARE, DEEP, FAINT, Kinds, MIDDLE, runs};

pub(crate) const CELL: u32 = 2;

const SIZE: f32 = 16.2;
const PLACE_WIDE: f32 = SIZE * 0.6;
const PLACE_HIGH: f32 = SIZE * 1.16;
const BASELINE: f32 = PLACE_HIGH / 2. + SIZE * 0.36;

const LEAST_SHARE_LIT: f32 = 0.7;
const LEAST_FAINT_LETTERS: usize = 4;
const FAINT_INK: f32 = 0.9;

/// The code face, and the one whose letters take two places, for what the code face lacks.
struct Faces {
    regular: [FontRef<'static>; 2],
    bold: [FontRef<'static>; 2],
}

/// A letter of the text, and how many places of the grid it takes.
#[derive(Clone, Copy)]
pub(crate) struct Letter {
    pub(crate) letter: char,
    places: usize,
}

/// A letter where it stands, by the upper left corner of its first place.
pub(crate) struct Stood {
    pub(crate) letter: Letter,
    pub(crate) at: [f32; 2],
}

/// What a place of the grid has room for.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// No letter: too little of it is lit.
    Dark,
    /// A letter of something dim.
    Faint,
    /// A letter of something that stands out.
    Strong,
}

impl Faces {
    fn read() -> Result<Self, Error> {
        let face = |bytes: &'static [u8]| {
            FontRef::try_from_slice(bytes).map_err(|_| invalid("mash's own typeface does not read"))
        };
        Ok(Self {
            regular: [face(MONO_REGULAR)?, face(UI_HANGUL_REGULAR)?],
            bold: [face(MONO_BOLD)?, face(UI_HANGUL_BOLD)?],
        })
    }

    fn letter(&self, letter: char) -> Option<Letter> {
        let holds = |face: &FontRef| face.glyph_id(letter).0 != 0;
        let places = (1..=2_usize)
            .find(|places| holds(&self.regular[places - 1]) && holds(&self.bold[places - 1]))?;
        Some(Letter { letter, places })
    }
}

pub(crate) fn text(words: &[String]) -> Result<Vec<Letter>, Error> {
    let faces = Faces::read()?;
    let mut text = Vec::new();
    for words in words {
        if words.trim().is_empty() {
            return Err(invalid(format!(
                "{words:?} cannot be printed: it has no letter in it, so leave it out"
            )));
        }
        for word in words.split_whitespace() {
            for letter in word.chars().chain([' ']) {
                let known = faces.letter(letter).ok_or_else(|| {
                    invalid(format!(
                        "{word:?} cannot be printed: mash's typefaces have no {letter:?}, so leave it out"
                    ))
                })?;
                text.push(known);
            }
        }
    }
    Ok(text)
}

fn place(kinds: &Kinds, [x, y]: [f32; 2]) -> Place {
    let cells = |from: f32, side: f32, end: usize| {
        let to = ((from + side) / CELL as f32).ceil() as usize;
        (from / CELL as f32) as usize..to.min(end)
    };
    let columns = cells(x, PLACE_WIDE, kinds.wide);
    let rows = cells(y, PLACE_HIGH, kinds.cells.len() / kinds.wide);
    let all = columns.len() * rows.len();
    let (mut lit, mut faint) = (0, 0);
    for row in rows {
        let start = row * kinds.wide;
        for kind in &kinds.cells[start + columns.start..start + columns.end] {
            lit += usize::from(matches!(*kind, FAINT | MIDDLE | DEEP));
            faint += usize::from(*kind == FAINT);
        }
    }
    if (lit as f32) < LEAST_SHARE_LIT * all as f32 {
        Place::Dark
    } else if faint * 2 > lit {
        Place::Faint
    } else {
        Place::Strong
    }
}

pub(crate) fn set(kinds: &Kinds, text: &[Letter]) -> Vec<Stood> {
    let points = |cells: usize| (cells * CELL as usize) as f32;
    let places = (points(kinds.wide) / PLACE_WIDE) as usize;
    let lines = (points(kinds.cells.len() / kinds.wide) / PLACE_HIGH) as usize;
    let mut said = text.iter().copied().cycle().peekable();
    let mut stood = Vec::new();
    for line in 0..lines {
        let corner = |place: usize| [place as f32 * PLACE_WIDE, line as f32 * PLACE_HIGH];
        let row: Vec<Place> = (0..places).map(|at| place(kinds, corner(at))).collect();
        for run in runs(places, |at| row[at] != Place::Dark) {
            let is_faint = row[run.clone()].iter().all(|place| *place == Place::Faint);
            let is_litter = is_faint && run.len() < LEAST_FAINT_LETTERS;
            if is_litter {
                continue;
            }
            said.next_if(|next| next.letter == ' ');
            let mut at = run.start;
            while let Some(letter) = said.next_if(|next| at + next.places <= run.end) {
                stood.push(Stood {
                    letter,
                    at: corner(at),
                });
                at += letter.places;
            }
        }
    }
    stood
}

fn outlined(faces: &[FontRef; 2], stood: &Stood) -> Option<OutlinedGlyph> {
    let Letter { letter, places } = stood.letter;
    let face = &faces[places - 1];
    let scale = PxScale::from(SIZE * face.height_unscaled() / face.units_per_em()?);
    let glyph = face.glyph_id(letter);
    let spare = places as f32 * PLACE_WIDE - face.as_scaled(scale).h_advance(glyph);
    let [x, y] = stood.at;
    let at = point(x + spare / 2., y + BASELINE);
    face.outline_glyph(glyph.with_scale_and_position(scale, at))
}

fn lettering(faces: &[FontRef; 2], stood: &[Stood], [wide, high]: [usize; 2]) -> Vec<u8> {
    let mut sheet = vec![0_u8; wide * high];
    for letter in stood.iter().filter_map(|stood| outlined(faces, stood)) {
        let from = letter.px_bounds().min;
        letter.draw(|column, row, cover| {
            let x = from.x as i64 + i64::from(column);
            let y = from.y as i64 + i64::from(row);
            let is_on_it = (0..wide as i64).contains(&x) && (0..high as i64).contains(&y);
            if is_on_it {
                let point = &mut sheet[y as usize * wide + x as usize];
                *point = (*point).max((cover.clamp(0., 1.) * 255.).round() as u8);
            }
        });
    }
    sheet
}

pub(crate) fn printed(kinds: &Kinds, text: &[Letter]) -> Result<Vec<u8>, Error> {
    let faces = Faces::read()?;
    let points_a_cell = CELL as usize;
    let wide = kinds.wide * points_a_cell;
    let high = kinds.cells.len() / kinds.wide * points_a_cell;
    let stood = set(kinds, text);
    let regular = lettering(&faces.regular, &stood, [wide, high]);
    let bold = lettering(&faces.bold, &stood, [wide, high]);
    let ink = (0..wide * high).map(|at| {
        let cell = at / wide / points_a_cell * kinds.wide + at % wide / points_a_cell;
        match kinds.cells[cell] {
            FAINT => (f32::from(regular[at]) * FAINT_INK).round() as u8,
            MIDDLE => bold[at],
            DEEP => 255 - bold[at],
            BARE => 255,
            _ => 0,
        }
    });
    Ok(ink.collect())
}
