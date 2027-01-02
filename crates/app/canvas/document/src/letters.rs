//! Grida's paragraph measurements and line positions in the faces the app carries. Layout and
//! painting take advances and kerning from the same glyph stream, including joined letters.
//! `tools/kern-table.py` puts printable ASCII before `joined`, advances before pair adjustments;
//! `tools/letters-table.py` says which face has each letter past that, and how wide.
use std::borrow::Cow;
use std::ops::{Range, RangeInclusive};

use grida::cache::paragraph::{LayoutMeasurements, TextMeasure};
use grida::cg::types::{
    AttributedString, StyledTextRun, TextAlign, TextLetterSpacing, TextLineHeight, TextStyleRec,
    TextTransform, TextWordSpacing,
};
use unicode_normalization::char::{compose, is_combining_mark};

const PRINTABLE: usize = 95;
const N: usize = PRINTABLE + 7;
/// The four weights at the full width of the face, then at the narrowest it goes.
const METRICS: &[u8; 2 * 4 * (N + 1) * N * 2] = include_bytes!("kern.bin");
const NARROWEST: f32 = 75.;
const MONO: f32 = 0.6;
/// How wide a letter is taken to be that no face of the app has.
const OTHER: f32 = 0.6;

/// The letters past ASCII each face of the app has.
const CARRIED: &[u8] = include_bytes!("faces.bin");
/// The faces in there a letter is looked for in, the first that has it setting it: of the UI's words,
/// and of code.
const OF_UI: &[usize] = &[0, 1, 3];
const OF_CODE: &[usize] = &[2, 3];
/// How much closer letters of the face that helps the UI's out stand, past ASCII.
const PAIRS: &[u8] = include_bytes!("pairs.bin");
/// Hangul, which both look for in the next of theirs: a page of it is not to look up each letter.
const HANGUL: RangeInclusive<char> = '\u{ac00}'..='\u{d7a3}';
const HANGUL_OF_UI: f32 = 0.864;
const HANGUL_OF_CODE: f32 = 1.;

/// The app's face for code, all of whose letters are as wide.
const PLEX_MONO: &str = "IBM Plex Mono";
/// The app's own face, which stands for every family it does not carry: words drawn in another face
/// than they are measured in run over what stands beside them.
const UI: &str = "Instrument Sans";
const EMOJI: &str = "Noto Color Emoji";
/// The face of the app that has [`Held::Sign`].
pub const SIGNS: &str = "D2Coding";

/// The face of the app a canvas's words are set in.
pub fn face(family: &str) -> &str {
    match family {
        PLEX_MONO | "Geist Mono" | "JetBrains Mono" => PLEX_MONO,
        SYMBOLS | NOTO_SIGNS | NOTO_SIGNS_2 | NOTO_MATH | EMOJI => family,
        _ => UI,
    }
}

/// Whether words are set in the app's face for code.
pub fn is_code(style: &TextStyleRec) -> bool {
    face(&style.font_family) == PLEX_MONO
}

/// Standalone symbols without glyphs in the bundled faces. Only the named
/// faces are drawn as the app's Lucide outlines; prose stays text.
const SYMBOLS: &str = "Material Symbols Outlined";

const NOTO_SIGNS: &str = "Noto Sans Symbols";
const NOTO_SIGNS_2: &str = "Noto Sans Symbols 2";
const NOTO_MATH: &str = "Noto Sans Math";

pub fn symbol(family: &str, words: &str) -> Option<&'static str> {
    glyph(family, words.parse().ok()?)
}

fn glyph(family: &str, letter: char) -> Option<&'static str> {
    Some(match (family, letter) {
        (NOTO_SIGNS_2, '⑂') => "git-fork",
        (NOTO_SIGNS_2, '☰') => "menu",
        (NOTO_SIGNS_2, '🖧') => "network",
        (NOTO_SIGNS, '⤢') => "expand",
        (NOTO_MATH, '⧉') => "copy",
        (NOTO_MATH, '⤒') => "arrow-up-to-line",
        (SYMBOLS, '\u{e0e5}') => "rss",
        (SYMBOLS, '\u{e157}') => "link-2",
        (SYMBOLS, '\u{e30c}') => "monitor",
        (SYMBOLS, '\u{e322}') => "cpu",
        (SYMBOLS, '\u{e3c9}') => "pencil",
        (SYMBOLS, '\u{e3f4}') => "image",
        (SYMBOLS, '\u{e425}') => "timer",
        (SYMBOLS, '\u{e5ca}') => "check",
        (SYMBOLS, '\u{e5cb}') => "chevron-left",
        (SYMBOLS, '\u{e5cc}') => "chevron-right",
        (SYMBOLS, '\u{e5cd}') => "x",
        (SYMBOLS, '\u{e5cf}') => "chevron-down",
        (SYMBOLS, '\u{e5d3}') => "ellipsis",
        (SYMBOLS, '\u{e5d5}') => "rotate-cw",
        (SYMBOLS, '\u{e77c}') => "door-open",
        (SYMBOLS, '\u{e86c}') => "circle-check",
        (SYMBOLS, '\u{e894}') => "globe",
        (SYMBOLS, '\u{e8b6}') => "search",
        (SYMBOLS, '\u{e8ef}') => "table-properties",
        (SYMBOLS, '\u{e8f4}') => "eye",
        (SYMBOLS, '\u{e9e4}') => "gauge",
        (SYMBOLS, '\u{f114}') => "panel-right",
        _ => return None,
    })
}

/// The height of a line where a text says none, in letter sizes: what its face asks for.
fn natural(family: &str) -> f32 {
    match family {
        PLEX_MONO | "Geist Mono" | "JetBrains Mono" | "Geist" => 1.3,
        _ => 1.22,
    }
}

/// The longest joined glyph at the start, by its column after ASCII and its length in bytes.
fn joined(text: &str) -> Option<(usize, usize)> {
    match text.as_bytes() {
        [b'f', b'f', b'i', ..] => Some((0, 3)),
        [b'f', b'f', b'l', ..] => Some((1, 3)),
        [b'f', b'i', ..] => Some((2, 2)),
        [b'f', b'l', ..] => Some((3, 2)),
        [b'w', b'w', b'w', ..] => Some((4, 3)),
        [b'-', b'>', ..] => Some((5, 2)),
        [b'<', b'-', ..] => Some((6, 2)),
        _ => None,
    }
}

pub struct Letters;

/// A style as far as it decides how long words are.
struct Set<'a> {
    family: &'a str,
    mono: bool,
    /// The heaviest of the four weights that is no heavier than the one asked for, and how far
    /// towards the next that one is.
    weight: usize,
    heavier: f32,
    /// How wide the face is set: nought at its narrowest, one at its full width.
    width: f32,
    join: bool,
    size: f32,
    spacing: f32,
    between: f32,
    tabular: bool,
    /// Whether pairs are moved closer.
    kerns: bool,
}

impl Set<'_> {
    fn of(style: &TextStyleRec) -> Set<'_> {
        let feature = |tag: &str| {
            style
                .font_features
                .iter()
                .flatten()
                .rev()
                .find(|f| f.tag == tag)
                .map(|f| f.value)
        };
        let family = face(&style.font_family);
        let spacing = spacing(style);
        let weight = (weight(style) - 400.) / 100.;
        Set {
            family,
            mono: family == PLEX_MONO,
            width: (width(style) - NARROWEST) / (100. - NARROWEST),
            weight: weight as usize,
            heavier: weight.fract(),
            size: style.font_size,
            spacing,
            between: word_spacing(style),
            join: family == UI && feature("liga").unwrap_or(spacing <= 0.),
            tabular: family == UI && feature("tnum").unwrap_or(false),
            kerns: style.font_kerning,
        }
    }

    fn metric(&self, row: usize, glyph: usize) -> f32 {
        self.cut(|face| {
            let at = ((face * (N + 1) + row) * N + glyph) * 2;
            i16::from_be_bytes([METRICS[at], METRICS[at + 1]])
        })
    }

    /// A measure of the face as it is set, in ems, from that of each cut of it: the four weights at
    /// its full width, then at its narrowest. Between two it moves as far as the face does.
    fn cut(&self, of: impl Fn(usize) -> i16) -> f32 {
        let between = |from: f32, to: &dyn Fn() -> f32, by: f32| match by {
            0. => from,
            by => from + (to() - from) * by,
        };
        let said = |face: usize| f32::from(of(face));
        let at_width = |narrow: usize| {
            let face = narrow * 4 + self.weight;
            between(said(face), &|| said(face + 1), self.heavier)
        };
        between(at_width(0), &|| at_width(1), 1. - self.width) / 1000.
    }

    /// The letter `rest` begins with, told what stood before it where the two may be moved closer.
    fn next<'a>(&self, rest: &'a str, before: &mut Option<Before>) -> Option<Letter<'a>> {
        let first = Whole::of(rest)?;
        let Whole {
            letter, mut len, ..
        } = first;
        let mut kern = 0.;
        let prev = before.take();
        let (held, ems) = match letter {
            ' '..='~' if len > 1 || first.is_picture => self.held(rest, &first),
            ' '..='~' if self.mono => (Held::Face, Some(MONO)),
            '0'..='9' if self.tabular => (Held::Face, Some(0.6)),
            ' '..='~' => {
                let mut index = letter as usize - ' ' as usize;
                if let Some((i, bytes)) = self.join.then(|| joined(rest)).flatten() {
                    index = PRINTABLE + i;
                    len = bytes;
                }
                if let Some(Before::Face(left)) = prev.filter(|_| self.kerns) {
                    kern = self.metric(left + 1, index) * self.size;
                }
                *before = Some(Before::Face(index));
                (Held::Face, Some(self.metric(0, index)))
            }
            _ => {
                let (held, ems) = self.held(rest, &first);
                let is_paired = held == Held::Helper && first.is_one && !self.mono;
                if let Some(right) = is_paired.then(|| paired(letter)).flatten() {
                    if let Some(Before::Helper(left)) = prev.filter(|_| self.kerns) {
                        kern = moved(left, right) * self.size;
                    }
                    *before = Some(Before::Helper(right));
                }
                (held, ems)
            }
        };
        let space = if letter == ' ' { self.between } else { 0. };
        Some(Letter {
            words: &rest[..len],
            letter,
            kern,
            wide: ems.map(|ems| ems * self.size + self.spacing + space),
            held,
        })
    }

    /// Where the letter at the start of `words` is, and how wide that has it, in ems. One in no face
    /// of the app is as wide as letters of its kind are on every computer, where there is such a width.
    fn held(&self, words: &str, first: &Whole) -> (Held, Option<f32>) {
        let Whole { letter, len, .. } = *first;
        if first.is_picture {
            return (Held::Nowhere, Some(PICTURE));
        }
        let (held, wide) = match (HANGUL.contains(&letter), self.mono) {
            (true, true) => (Held::Helper, Some(HANGUL_OF_CODE)),
            (true, false) => (Held::Helper, Some(HANGUL_OF_UI)),
            (_, true) if (' '..='~').contains(&letter) => (Held::Face, Some(MONO)),
            _ if (' '..='~').contains(&letter) => (
                Held::Face,
                Some(self.metric(0, letter as usize - ' ' as usize)),
            ),
            _ if glyph(self.family, letter).is_some() => (Held::Face, Some(1.)),
            _ => self.carried(letter),
        };
        if first.is_one || held == Held::Nowhere {
            return (held, wide);
        }
        let marks = words[..len].chars().skip(1);
        match { marks }.all(|mark| self.carried(mark).0 != Held::Nowhere) {
            true => (Held::Helper, wide),
            false => (Held::Nowhere, None),
        }
    }

    fn carried(&self, letter: char) -> (Held, Option<f32>) {
        let faces = if self.mono { OF_CODE } else { OF_UI };
        let found = faces.iter().enumerate();
        let found = { found }.find_map(|(at, face)| Some((at, widths(*face, letter)?)));
        let Some((at, cuts)) = found else {
            let wide = match letter {
                '\u{1f000}'..='\u{1faff}' => Some(PICTURE),
                _ if is_square(letter) => Some(1.),
                // A tab, or one of the spaces a face seldom has: nothing is drawn of them.
                _ if letter.is_whitespace() => return (Held::Face, Some(self.metric(0, 0))),
                '\u{200b}' | '\u{200c}' | '\u{2060}' | '\u{feff}' => return (Held::Face, Some(0.)),
                _ => None,
            };
            return (Held::Nowhere, wide);
        };
        let of = |cut: usize| i16::from_be_bytes(cuts[cut]);
        let wide = match cuts.len() {
            8 => self.cut(of),
            4 => f32::from(of(self.weight + usize::from(self.heavier >= 0.5))) / 1000.,
            _ => f32::from(of(0)) / 1000.,
        };
        let held = match at {
            0 => Held::Face,
            2 if !is_square(letter) => Held::Sign,
            _ => Held::Helper,
        };
        (held, Some(wide))
    }
}

/// Whether a letter is as wide as it is high on every computer, as those of East Asia are.
fn is_square(letter: char) -> bool {
    matches!(
        letter,
        '\u{2e80}'..='\u{a4cf}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}'
    )
}

/// What a letter may be moved closer to: its place among those of its face that are.
enum Before {
    Face(usize),
    Helper(usize),
}

fn short(table: &[u8], at: usize) -> usize {
    usize::from(table[at]) << 8 | usize::from(table[at + 1])
}

/// The place of `letter` in [`PAIRS`], where it is one of a pair.
fn paired(letter: char) -> Option<usize> {
    let count = short(PAIRS, 0);
    let (letters, _) = PAIRS[2..2 + count * 2].as_chunks::<2>();
    let letter = u16::try_from(letter as u32).ok()?;
    { letters }
        .binary_search_by_key(&letter, |letter| u16::from_be_bytes(*letter))
        .ok()
}

/// How far the second of two letters in there is moved by the first, in ems.
fn moved(left: usize, right: usize) -> f32 {
    let count = short(PAIRS, 0);
    let kinds = &PAIRS[2 + count * 2..];
    let [left, right] = [left, count + right].map(|at| usize::from(kinds[at]));
    let rights = usize::from(kinds[count * 2]);
    let by = kinds[count * 2 + 1 + left * rights + right].cast_signed();
    f32::from(by) / 500.
}

/// How wide a face has a letter past ASCII in each of its cuts, in thousandths of the letter size.
fn widths(face: usize, letter: char) -> Option<&'static [[u8; 2]]> {
    let word = |at: usize| u32::from_be_bytes([0, 1, 2, 3].map(|by| CARRIED[at + by])) as usize;
    let [cuts, many, few] = [0, 1, 2].map(|by| usize::from(CARRIED[face * 7 + by]));
    let listed = word(face * 7 + 3);
    let (pages, _) = CARRIED[listed..listed + (many << 8 | few) * 6].as_chunks::<6>();
    let letter = letter as u32 as usize;
    let page = { pages }.binary_search_by_key(&(letter >> 8), |page| {
        usize::from(page[0]) << 8 | usize::from(page[1])
    });
    let at = word(listed + page.ok()? * 6 + 2);
    let (bits, rest) = CARRIED[at..].split_at(32);
    let (byte, bit) = ((letter & 255) >> 3, letter & 7);
    if bits[byte] >> bit & 1 == 0 {
        return None;
    }
    let (kinds, rest) = rest.split_first()?;
    let kinds = usize::from(*kinds);
    let (all, _) = rest.as_chunks::<2>();
    let kind = match kinds {
        1 => 0,
        _ => {
            let before = bits[..byte]
                .iter()
                .map(|bits| bits.count_ones())
                .sum::<u32>()
                + (bits[byte] & ((1 << bit) - 1)).count_ones();
            usize::from(rest[kinds * cuts * 2 + before as usize])
        }
    };
    Some(&all[kind * cuts..][..cuts])
}

/// The first letter of some words, with all that stands on it or is joined to it.
struct Whole {
    /// The one letter that is, where there is one, and else the one the rest stands on.
    letter: char,
    /// How many bytes of the words it is.
    len: usize,
    is_one: bool,
    /// Whether it asks to be drawn as a picture.
    is_picture: bool,
}

impl Whole {
    fn of(words: &str) -> Option<Whole> {
        let mut letters = words.chars();
        let letter = letters.next()?;
        let mut whole = Whole {
            letter,
            len: letter.len_utf8(),
            is_one: true,
            is_picture: false,
        };
        let is_flag = |letter: char| matches!(letter, '\u{1f1e6}'..='\u{1f1ff}');
        let mut is_joined = false;
        for (at, next) in letters.enumerate() {
            match next {
                ..'\u{300}' | '\u{3400}'..'\u{a000}' | '\u{ac00}'..='\u{d7a3}' => break,
                '\u{200d}' | '\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}' => whole.is_picture = true,
                // Says to draw the letter as one, as all are drawn that don't ask for a picture.
                '\u{fe0e}' => {}
                '\u{e0020}'..='\u{e007f}' if whole.is_picture || at > 0 => {}
                _ if is_joined => {}
                _ if at == 0 && is_flag(letter) && is_flag(next) => whole.is_picture = true,
                _ if is_combining_mark(next) || matches!(next, '\u{1160}'..='\u{11ff}') => {
                    let made = compose(whole.letter, next).filter(|_| whole.is_one);
                    whole.is_one = made.is_some();
                    whole.letter = made.unwrap_or(whole.letter);
                }
                _ => break,
            }
            is_joined = next == '\u{200d}';
            whole.len += next.len_utf8();
        }
        Some(whole)
    }
}

/// How wide a picture is that stands among letters.
const PICTURE: f32 = 1.25;

/// Where the app has a letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// In the face the words are set in.
    Face,
    /// In another it carries, or in several pieces.
    Helper,
    /// In [`SIGNS`] alone, such as an arrow or a box. Among the UI's words the app asks the computer for one
    /// first, which is as wide as it likes.
    Sign,
    /// In none: whoever reads the words sees it in a face of their computer.
    Nowhere,
}

/// A letter as it is set, or several that are drawn as one.
pub struct Letter<'a> {
    pub words: &'a str,
    pub letter: char,
    /// How much closer it stands to the one before.
    pub kern: f32,
    /// How much of the line it takes, where that is known before it is drawn.
    pub wide: Option<f32>,
    pub held: Held,
}

pub fn places<'a>(
    mut words: &'a str,
    style: &'a TextStyleRec,
) -> impl Iterator<Item = Letter<'a>> + 'a {
    let set = Set::of(style);
    let mut before = None;
    std::iter::from_fn(move || {
        let letter = set.next(words, &mut before)?;
        words = &words[letter.words.len()..];
        Some(letter)
    })
}

fn lengths<'a>(
    text: &'a str,
    style: &'a TextStyleRec,
    mut at: usize,
) -> impl Iterator<Item = (Range<usize>, char, f32)> + 'a {
    let other = OTHER * style.font_size + spacing(style);
    places(text, style).map(move |letter| {
        let start = at;
        at += letter.words.len();
        let wide = letter.wide.unwrap_or(other);
        (start..at, letter.letter, letter.kern + wide)
    })
}

/// Whether a style asks for what only the variable face has: a width, or another axis.
pub fn is_varied(style: &TextStyleRec) -> bool {
    let axes = style.font_variations.as_ref();
    style.font_width.is_some_and(|width| width != 100.) || axes.is_some_and(|all| !all.is_empty())
}

/// The weight words are set in. The app has the face in four, and a text it sets is in the one
/// nearest to what it asks for.
pub fn weight(style: &TextStyleRec) -> f32 {
    let asked = style.font_weight.0.clamp(400, 700) as f32;
    match is_varied(style) {
        true => asked,
        false => (asked / 100.).round() * 100.,
    }
}

/// How wide a style asks its face to be, in hundredths of its full width, as far as the face goes.
fn width(style: &TextStyleRec) -> f32 {
    let mut axes = style.font_variations.iter().flatten();
    let axis = axes.rfind(|axis| axis.axis == "wdth");
    let asked = axis.map(|axis| axis.value).or(style.font_width);
    asked.unwrap_or(100.).clamp(NARROWEST, 100.)
}

/// How much further apart letters stand than their face sets them.
pub fn spacing(style: &TextStyleRec) -> f32 {
    match style.letter_spacing {
        TextLetterSpacing::Fixed(by) => by,
        TextLetterSpacing::Factor(by) => by * style.font_size,
    }
}

pub fn word_spacing(style: &TextStyleRec) -> f32 {
    match style.word_spacing {
        TextWordSpacing::Fixed(by) => by,
        TextWordSpacing::Factor(by) => by * style.font_size,
    }
}

/// How far over its baseline the middle of a style's face stands, of its size.
fn middle(style: &TextStyleRec) -> f32 {
    match face(&style.font_family) {
        PLEX_MONO => (1.025 - 0.275) / 2.,
        _ => (0.970 - 0.250) / 2.,
    }
}

/// The same of the face that helps both out.
const MIDDLE_OF_HELPER: f32 = (0.952 - 0.241) / 2.;

pub fn baseline(style: &TextStyleRec) -> f32 {
    line_height(style) / 2. + middle(style) * style.font_size
}

/// Where Grida sets the letters of a line whose baseline is at `base`: on a whole unit, and where the
/// face of `style` has none of them, by the middle of the one that does.
pub fn stands_on(base: f32, letters: &str, style: &TextStyleRec) -> f32 {
    let is_helped = places(letters, style).all(|letter| letter.held == Held::Helper);
    let down = match is_helped {
        true => (middle(style) - MIDDLE_OF_HELPER) * style.font_size,
        false => 0.,
    };
    (base - down + 0.5).floor()
}

pub fn rules(style: &TextStyleRec) -> (f32, f32, f32, f32) {
    let size = style.font_size;
    match face(&style.font_family) {
        PLEX_MONO => (1.025 * size, 0.14 * size, 0.309 * size, 0.06 * size),
        _ => (0.97 * size, 0.18 * size, 0.301 * size, 0.038 * size),
    }
}

pub struct Piece {
    pub range: Range<usize>,
    pub kern: f32,
    pub wide: Option<f32>,
}

pub fn pieces<'a>(
    text: &'a str,
    style: &'a TextStyleRec,
    extra: f32,
) -> impl Iterator<Item = Piece> + 'a {
    let by = spacing(style);
    let mut letters = places(text, style).peekable();
    let mut end = 0;
    std::iter::from_fn(move || {
        let start = end;
        let first = letters.next()?;
        let (kern, mut wide) = (first.kern, first.wide);
        end += first.words.len();
        if first.words == " " {
            wide = wide.map(|w| w + extra);
        } else if by == 0. {
            while let Some(next) = letters.next_if(|next| next.words != " ") {
                end += next.words.len();
                wide = wide.zip(next.wide).map(|(w, own)| w + next.kern + own);
            }
        }
        Some(Piece {
            range: start..end,
            kern,
            wide,
        })
    })
}

pub fn line_height(style: &TextStyleRec) -> f32 {
    match style.line_height {
        TextLineHeight::Normal => natural(&style.font_family) * style.font_size,
        TextLineHeight::Fixed(height) => height,
        TextLineHeight::Factor(times) => times * style.font_size,
    }
}

/// Whether a line may end after `letter` with no space there: in the scripts of East and South East
/// Asia, and after a picture or a dash.
fn may_end_line(letter: char) -> bool {
    matches!(
        letter,
        '–' | '—'
            | '\u{e00}'..='\u{eff}'
            | '\u{1000}'..='\u{109f}'
            | '\u{1100}'..='\u{11ff}'
            | '\u{1780}'..='\u{17ff}'
            | '\u{2e80}'..='\u{d7ff}'
            | '\u{f900}'..='\u{faff}'
            | '\u{fe30}'..='\u{fe4f}'
            | '\u{ff00}'..='\u{ffef}'
            | '\u{1f000}'..='\u{3ffff}'
    )
}

/// Where each line but the first begins where `letters`, each with its place in the words, stand in
/// lines `width` long, and how long each is. A line is broken after a space, where a script puts
/// none between its words, and within a word longer than a line.
fn breaks(
    letters: impl Iterator<Item = (Range<usize>, char, f32)>,
    width: Option<f32>,
) -> (Vec<usize>, Vec<f32>) {
    let width = width.map_or(f32::INFINITY, |width| width + 0.01);
    let mut starts = Vec::new();
    let mut long_each = Vec::new();
    let mut line = 0.;
    let mut word = 0.;
    let mut word_at = 0;
    let mut spaces = 0.;
    for (range, letter, long) in letters {
        let at = range.start;
        let end = word != 0. && matches!(letter, ' ' | '\n');
        if end {
            line += std::mem::take(&mut spaces) + std::mem::take(&mut word);
        }
        if letter == '\n' {
            long_each.push(std::mem::take(&mut line));
            spaces = 0.;
            starts.push(at + 1);
            continue;
        }
        if letter == ' ' {
            spaces += long;
            continue;
        }
        if word == 0. {
            word_at = at;
        }
        let full = line > 0. && line + spaces + word + long > width;
        if full {
            long_each.push(std::mem::take(&mut line));
            starts.push(word_at);
            spaces = 0.;
        }
        let within = word > 0. && word + long > width;
        if within {
            long_each.push(std::mem::take(&mut word));
            word_at = at;
            starts.push(at);
            spaces = 0.;
        }
        word += long;
        if may_end_line(letter) {
            line += std::mem::take(&mut spaces) + std::mem::take(&mut word);
        }
    }
    if word != 0. {
        line += spaces + word;
    }
    long_each.push(line);
    (starts, long_each)
}

pub fn cased(words: &str, case: TextTransform) -> Cow<'_, str> {
    match case {
        TextTransform::Uppercase => words.to_uppercase(),
        TextTransform::Lowercase => words.to_lowercase(),
        TextTransform::Capitalize => {
            let mut starts = true;
            let letter = |letter: char| {
                let shown: String = match starts {
                    true => letter.to_uppercase().collect(),
                    false => letter.into(),
                };
                starts = letter.is_whitespace();
                shown
            };
            words.chars().map(letter).collect()
        }
        TextTransform::None => return Cow::Borrowed(words),
    }
    .into()
}

pub struct Lines {
    starts: Vec<usize>,
    /// How long each line is.
    pub long: Vec<f32>,
    pub count: usize,
    high: f32,
    mixed: Vec<(f32, f32)>,
    pub size: LayoutMeasurements,
}

impl Lines {
    fn of(
        letters: impl Iterator<Item = (Range<usize>, char, f32)>,
        high: f32,
        width: Option<f32>,
        limit: Option<usize>,
    ) -> Self {
        let (starts, long) = breaks(letters, width);
        let longest = long.iter().copied().fold(0., f32::max);
        let count = starts.len() + 1;
        let count = limit.map_or(count, |most| count.min(most.max(1)));
        Self {
            starts,
            long,
            high,
            mixed: Vec::new(),
            size: LayoutMeasurements {
                height: count as f32 * high,
                max_width: width.unwrap_or(longest.ceil()),
            },
            count,
        }
    }

    pub fn range(&self, words: &str, line: usize) -> Range<usize> {
        let start = match line {
            0 => 0,
            _ => self.starts[line - 1],
        };
        let end = self.starts.get(line).copied().unwrap_or(words.len());
        let shown = words[start..end].trim_end_matches(['\n', '\r', ' ']);
        start..start + shown.len()
    }
}

pub fn lines(words: &str, style: &TextStyleRec, width: Option<f32>, limit: Option<usize>) -> Lines {
    Lines::of(lengths(words, style, 0), line_height(style), width, limit)
}

pub fn attributed(words: &AttributedString, width: Option<f32>, limit: Option<usize>) -> Lines {
    let letters = parts(&words.text, &words.runs, 0..words.text.len())
        .flat_map(|(range, run)| lengths(&words.text[range.clone()], &run.style, range.start));
    let high = (words.runs.iter()).fold(0_f32, |high, run| high.max(line_height(&run.style)));
    let mut lines = Lines::of(letters, high, width, limit);
    let mut height = 0.;
    for at in 0..lines.count {
        let range = lines.range(&words.text, at);
        let mut above = 0_f32;
        let mut below = 0_f32;
        for (_, run) in parts(&words.text, &words.runs, range) {
            let base = baseline(&run.style);
            above = above.max(base);
            below = below.max(line_height(&run.style) - base);
        }
        let tall = match above + below {
            0. => high,
            tall => tall,
        };
        height += tall;
        lines.mixed.push((tall, above));
    }
    lines.size.height = height;
    lines
}

pub fn parts<'a>(
    text: &str,
    runs: &'a [StyledTextRun],
    range: Range<usize>,
) -> impl Iterator<Item = (Range<usize>, &'a StyledTextRun)> {
    let first = runs.partition_point(|run| run.end as usize <= range.start);
    let mut from = range.start;
    runs[first..]
        .iter()
        .take_while(move |run| (run.start as usize) < range.end)
        .filter_map(move |run| {
            let start = (run.start as usize).max(from);
            let end = (run.end as usize).min(range.end);
            text.get(start..end)
                .filter(|part| !part.is_empty())
                .map(|_| {
                    from = end;
                    (start..end, run)
                })
        })
}

/// The visible part of one line. `extra` adds to the width of each space on a justified line.
#[derive(Clone)]
pub struct Row<'a> {
    pub range: Range<usize>,
    pub suffix: &'a str,
    pub high: f32,
    pub baseline: f32,
    pub left: f32,
    pub wide: f32,
    pub extra: f32,
}

/// Text in the same case it was measured in, and its styles in byte order.
pub struct Paragraph<'a> {
    pub text: &'a str,
    pub runs: &'a [StyledTextRun],
    pub style: &'a TextStyleRec,
    pub ellipsis: Option<&'a str>,
    pub align: TextAlign,
}

pub fn advance(text: &str, style: &TextStyleRec) -> f32 {
    lengths(text, style, 0).map(|(_, _, width)| width).sum()
}

impl Lines {
    pub fn height(&self, line: usize) -> f32 {
        self.mixed.get(line).map_or(self.high, |&(high, _)| high)
    }

    pub fn row<'a>(&self, words: &Paragraph<'a>, line: usize) -> Row<'a> {
        let mut range = self.range(words.text, line);
        let mut wide = self.long[line];
        let mut suffix = "";
        let mut extra = 0.;
        let width = self.size.max_width;
        let clipped = line + 1 == self.count && self.count < self.long.len();
        let justify = words.align == TextAlign::Justify
            && line + 1 < self.count
            && !words.text[..self.starts[line]].ends_with('\n');
        if clipped {
            suffix = words.ellipsis.unwrap_or("...");
            if !suffix.is_empty() {
                let mut used = 0.;
                let mut fits = None;
                let mut measure = |part: Range<usize>, style: &TextStyleRec| {
                    let mark = advance(suffix, style);
                    let at = part.start;
                    for (range, _, width_used) in lengths(&words.text[part], style, at) {
                        used += width_used;
                        if used + mark <= width {
                            fits = Some((range.end, used + mark));
                        }
                    }
                };
                if words.runs.is_empty() {
                    measure(range.clone(), words.style);
                } else {
                    for (part, run) in parts(words.text, words.runs, range.clone()) {
                        measure(part, &run.style);
                    }
                }
                (range.end, wide) =
                    fits.unwrap_or_else(|| (range.start, advance(suffix, words.style)));
                if wide > width {
                    suffix = "";
                    wide = 0.;
                }
            }
        } else if justify {
            let spaces = words.text[range.clone()].matches(' ').count();
            if spaces > 0 {
                extra = (width - wide).max(0.) / spaces as f32;
                wide += extra * spaces as f32;
            }
        }
        let left = match words.align {
            TextAlign::Center => (width - wide) / 2.,
            TextAlign::Right => width - wide,
            _ => 0.,
        };
        Row {
            range,
            suffix,
            left,
            wide,
            extra,
            high: self.height(line),
            baseline: self
                .mixed
                .get(line)
                .map_or_else(|| baseline(words.style), |&(_, base)| base),
        }
    }
}

impl TextMeasure for Letters {
    fn measure(
        &mut self,
        text: &str,
        style: &TextStyleRec,
        _: &TextAlign,
        max_lines: Option<usize>,
        width: Option<f32>,
    ) -> LayoutMeasurements {
        let words = cased(text, style.text_transform);
        lines(&words, style, width, max_lines).size
    }

    fn measure_attributed(
        &mut self,
        words: &AttributedString,
        _: &TextAlign,
        max_lines: Option<usize>,
        width: Option<f32>,
    ) -> LayoutMeasurements {
        attributed(words, width, max_lines).size
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styled(size: f32) -> TextStyleRec {
        let mut style = TextStyleRec::from_font("Instrument Sans", size);
        style.line_height = TextLineHeight::Fixed(20.);
        style
    }

    fn high(words: &str, width: Option<f32>) -> f32 {
        let align = TextAlign::Left;
        Letters
            .measure(words, &styled(10.), &align, None, width)
            .height
    }

    #[test]
    fn words_break_where_a_line_is_full() {
        assert_eq!(high("one", None), 20.);
        assert_eq!(high("one\ntwo", None), 40.);
        assert_eq!(high("aaaa bbbb", Some(30.)), 40.);
        assert_eq!(high("aaaa bbbb", Some(300.)), 20.);
        assert_eq!(high("한국어가나다라", Some(30.)), 60.);
    }

    #[test]
    fn a_word_longer_than_a_line_is_broken_within() {
        assert_eq!(high("mmmmmm", Some(30.)), 40.);
    }

    #[test]
    fn the_lines_are_the_ones_that_were_counted() {
        let set = |words, width| {
            let lines = lines(words, &styled(10.), Some(width), None);
            (0..lines.count)
                .map(|line| &words[lines.range(words, line)])
                .collect::<Vec<_>>()
        };
        assert_eq!(set("aaaa bbbb", 30.), ["aaaa", "bbbb"]);
        assert_eq!(set("one\n\ntwo ", 300.), ["one", "", "two"]);
        assert_eq!(set("mmmmmm", 30.), ["mmm", "mmm"]);
        assert_eq!(set("한국어가나다라", 30.), ["한국어", "가나다", "라"]);
        assert_eq!(set("m", 1.), ["m"]);
    }

    #[test]
    fn word_spacing_changes_the_break_and_only_a_soft_break_is_justified() {
        let mut style = styled(24.);
        style.word_spacing = TextWordSpacing::Factor(0.6);
        let words = Paragraph {
            text: "one two three\nfour five\nsix",
            runs: &[],
            style: &style,
            ellipsis: None,
            align: TextAlign::Justify,
        };
        let lines = lines(words.text, &style, Some(160.), None);
        let row = lines.row(&words, 0);
        let shown = &words.text[row.range];
        assert_eq!(shown, "one two");
        assert!(row.extra > 0.);
        let drawn: f32 = pieces(shown, &style, row.extra)
            .map(|p| p.kern + p.wide.unwrap())
            .sum();
        assert!((drawn - 160.).abs() < 0.01);
        assert_eq!(lines.row(&words, 2).extra, 0.);
        assert_eq!(lines.row(&words, 3).extra, 0.);
    }

    #[test]
    fn tight_letters_place_and_break_at_the_joined_glyph() {
        let mut style = styled(20.);
        style.letter_spacing = TextLetterSpacing::Fixed(-1.);
        assert!((advance("ffi", &style) - 17.52).abs() < 0.01);
        assert_eq!(pieces("office", &style, 0.).nth(1).unwrap().range, 1..4);
        assert_eq!(lines("ffi", &style, Some(10.), None).count, 1);
        style.letter_spacing = TextLetterSpacing::Fixed(1.);
        assert_eq!(pieces("ffi", &style, 0.).count(), 3);
        style.letter_spacing = TextLetterSpacing::Fixed(-1.);
        style.font_features = Some(vec![grida::cg::types::FontFeature {
            tag: "liga".to_owned(),
            value: false,
        }]);
        assert_eq!(pieces("ffi", &style, 0.).count(), 3);
    }

    #[test]
    fn case_is_applied_before_a_line_is_measured() {
        let mut style = styled(10.);
        style.text_transform = TextTransform::Uppercase;
        let size = Letters.measure("aaaa", &style, &TextAlign::Left, None, Some(25.));
        assert_eq!(size.height, 40.);
    }

    #[test]
    fn a_line_is_as_long_as_its_letters() {
        let align = TextAlign::Left;
        let set = Letters.measure("AB", &styled(100.), &align, None, None);
        assert_eq!(set.max_width, 135.);
    }

    #[test]
    fn a_face_the_app_does_not_carry_is_drawn_in_the_one_it_is_measured_in() {
        assert_eq!(face("Newsreader"), UI);
        assert_eq!(face("Geist"), UI);
        assert_eq!(face("Geist Mono"), PLEX_MONO);
        assert_eq!(face(NOTO_SIGNS), NOTO_SIGNS);
    }

    #[test]
    fn letters_drawn_apart_take_as_much_as_their_line_was_measured_to() {
        let mut style = styled(100.);
        style.letter_spacing = TextLetterSpacing::Fixed(-1.);
        let taken: f32 = places("AVa", &style)
            .map(|letter| letter.kern + letter.wide.expect("a letter of the face"))
            .sum();
        // The line itself: the size measured is rounded up to a whole pixel.
        let measured = lines("AVa", &style, None, None).long[0];
        assert!((taken - measured).abs() < 0.01, "{taken} {measured}");
        assert!(places("AV", &style).nth(1).expect("the second").kern < 0.);
    }

    /// A box made for its words as the face sets them holds them on one line.
    #[test]
    fn words_are_as_long_as_their_pairs_leave_them() {
        let count = |style: &TextStyleRec| lines("AVAVAVAVAV", style, Some(65.), None).count;
        let mut style = styled(10.);
        assert_eq!(count(&style), 1);
        style.font_kerning = false;
        assert_eq!(count(&style), 2);
    }

    /// What stands at each letter of `words`: itself, where the app has it and how wide, in ems.
    fn held(words: &str, style: &TextStyleRec) -> Vec<(String, Held, Option<f32>)> {
        let ems = |wide: f32| (wide / style.font_size * 1000.).round() / 1000.;
        places(words, style)
            .map(|letter| (letter.words.to_owned(), letter.held, letter.wide.map(ems)))
            .collect()
    }

    #[test]
    fn a_letter_is_as_wide_as_the_face_of_the_app_that_has_it() {
        let said = |words: &str, family: &str| {
            let style = TextStyleRec::from_font(family, 100.);
            let all = held(words, &style);
            all.into_iter()
                .map(|(_, held, wide)| (held, wide))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            said("é가あ漢Д", UI),
            [
                (Held::Face, Some(0.564)),
                (Held::Helper, Some(0.864)),
                (Held::Helper, Some(0.938)),
                (Held::Helper, Some(1.)),
                (Held::Helper, Some(0.714)),
            ]
        );
        assert_eq!(
            said("éД가漢", PLEX_MONO),
            [
                (Held::Face, Some(0.6)),
                (Held::Face, Some(0.6)),
                (Held::Helper, Some(1.)),
                (Held::Helper, Some(1.)),
            ]
        );
        assert_eq!(said("▤", UI), [(Held::Sign, Some(0.5))]);
        assert_eq!(said("▤", PLEX_MONO), [(Held::Helper, Some(0.5))]);
        assert_eq!(said("א", UI), [(Held::Nowhere, None)]);
        assert_eq!(said("🎉", UI), [(Held::Nowhere, Some(1.25))]);
    }

    #[test]
    fn letters_of_another_face_stand_as_close_as_it_sets_them() {
        let mut style = styled(100.);
        let moved = |words: &str, style: &TextStyleRec| {
            let all: Vec<f32> = places(words, style).map(|letter| letter.kern).collect();
            all.iter().map(|by| by.round()).collect::<Vec<_>>()
        };
        assert_eq!(moved("Γειά", &style), [0., -13., 0., 0.]);
        assert_eq!(moved("Γ ε", &style), [0., 0., 0.]);
        assert_eq!(moved("가나", &style), [0., 0.]);
        style.font_kerning = false;
        assert_eq!(moved("Γε", &style), [0., 0.]);
    }

    #[test]
    fn what_stands_on_a_letter_is_set_with_it() {
        let style = styled(10.);
        let count = |words: &str| held(words, &style).len();
        let one = |words: &str| {
            let all = held(words, &style);
            assert_eq!(all.len(), 1, "{words}");
            (all[0].1, all[0].2)
        };
        assert_eq!(one("e\u{301}"), one("é"));
        assert_eq!(one("\u{1112}\u{1161}\u{11ab}"), one("한"));
        assert_eq!(one("x\u{304}").0, Held::Helper);
        assert_eq!(one("x\u{304}").1, one("x").1);
        for picture in ["👩\u{200d}💻", "👍🏽", "🇰🇷", "1\u{fe0f}\u{20e3}", "❤\u{fe0f}"]
        {
            assert_eq!(one(picture), (Held::Nowhere, Some(1.25)), "{picture}");
        }
        assert_eq!(count("👍👍"), 2);
        assert_eq!(count("🇰🇷🇰🇷"), 2);
        assert_eq!(count("한국"), 2);
    }

    /// A line once ended after every letter past ASCII, in the middle of a word with an accent.
    #[test]
    fn a_word_with_an_accent_stays_whole() {
        let style = styled(10.);
        let words = "a cafés";
        let lines = lines(words, &style, Some(advance("a caf", &style) + 7.), None);
        let rows: Vec<&str> = (0..lines.count)
            .map(|line| &words[lines.range(words, line)])
            .collect();
        assert_eq!(rows, ["a", "cafés"]);
    }
}
