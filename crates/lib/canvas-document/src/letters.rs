//! Grida's paragraph measurements and line positions in the faces the app carries. Layout and
//! painting take advances and kerning from the same glyph stream, including joined letters.
//! `tools/kern-table.py` puts printable ASCII before `joined`, advances before pair adjustments.
use std::borrow::Cow;
use std::ops::Range;

use grida::cache::paragraph::{LayoutMeasurements, TextMeasure};
use grida::cg::types::{
    AttributedString, StyledTextRun, TextAlign, TextLetterSpacing, TextLineHeight, TextStyleRec,
    TextTransform, TextWordSpacing,
};

const PRINTABLE: usize = 95;
const N: usize = PRINTABLE + 7;
/// The four weights at the full width of the face, then at the narrowest it goes.
const METRICS: &[u8; 2 * 4 * (N + 1) * N * 2] = include_bytes!("kern.bin");
const NARROWEST: f32 = 75.;
const MONO: f32 = 0.6;
/// Hangul and the other letters of East Asia, which the app sets in Pretendard.
const WIDE: f32 = 0.864;
const OTHER: f32 = 0.6;

/// The app's face for code, all of whose letters are as wide.
const PLEX_MONO: &str = "IBM Plex Mono";
/// The app's own face, which stands for every family it does not carry: words drawn in another face
/// than they are measured in run over what stands beside them.
const UI: &str = "Instrument Sans";
const EMOJI: &str = "Noto Color Emoji";

/// The face of the app a canvas's words are set in.
pub fn face(family: &str) -> &str {
    match family {
        PLEX_MONO | "Geist Mono" | "JetBrains Mono" => PLEX_MONO,
        SYMBOLS | NOTO_SIGNS | NOTO_SIGNS_2 | NOTO_MATH | EMOJI => family,
        _ => UI,
    }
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

    fn next(
        &self,
        rest: &str,
        before: &mut Option<usize>,
    ) -> Option<(usize, char, f32, Option<f32>)> {
        let c = rest.chars().next()?;
        let mut len = c.len_utf8();
        let mut kern = 0.;
        let wide = matches!(c, '\u{1100}'..='\u{11ff}' | '\u{2e80}'..='\u{d7ff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ff60}');
        let prev = before.take();
        let ems = match (self.mono, c) {
            _ if wide => Some(WIDE),
            (true, _) => Some(MONO),
            (_, '0'..='9') if self.tabular => Some(0.6),
            (_, ' '..='~') => {
                let mut index = c as usize - ' ' as usize;
                if let Some((i, bytes)) = self.join.then(|| joined(rest)).flatten() {
                    index = PRINTABLE + i;
                    len = bytes;
                }
                if let Some(left) = prev.filter(|_| self.kerns) {
                    kern = self.metric(left + 1, index) * self.size;
                }
                *before = Some(index);
                Some(self.metric(0, index))
            }
            (_, '·' | '•' | '’' | '‘' | '…' | '“' | '”' | '–' | '—' | '→' | '←') =>
            {
                let advance: [i16; 8] = match c {
                    '·' => [103, 124, 144, 165, 91, 113, 136, 158],
                    '•' => [306, 321, 336, 351, 258, 274, 289, 305],
                    '’' | '‘' => [255, 265, 275, 285, 213, 223, 232, 242],
                    '…' => [655, 692, 728, 765, 533, 569, 606, 642],
                    '“' | '”' => [409, 440, 471, 502, 363, 389, 416, 442],
                    '–' => [586, 593, 599, 606, 444, 447, 451, 454],
                    '—' => [886, 893, 899, 906, 644, 647, 651, 654],
                    _ => [850, 857, 863, 870, 690, 699, 709, 718],
                };
                Some(self.cut(|face| advance[face]))
            }
            _ if glyph(self.family, c).is_some() => Some(1.),
            _ => None,
        };
        let space = if c == ' ' { self.between } else { 0. };
        Some((
            len,
            c,
            kern,
            ems.map(|ems| ems * self.size + self.spacing + space),
        ))
    }
}

pub fn places<'a>(
    mut words: &'a str,
    style: &'a TextStyleRec,
) -> impl Iterator<Item = (&'a str, f32, Option<f32>)> + 'a {
    let set = Set::of(style);
    let mut before = None;
    std::iter::from_fn(move || {
        let (len, _, kern, own) = set.next(words, &mut before)?;
        let (shown, rest) = words.split_at(len);
        words = rest;
        Some((shown, kern, own))
    })
}

fn lengths<'a>(
    text: &'a str,
    style: &'a TextStyleRec,
    mut at: usize,
) -> impl Iterator<Item = (Range<usize>, char, f32)> + 'a {
    let set = Set::of(style);
    let mut rest = text;
    let mut before = None;
    std::iter::from_fn(move || {
        let (len, c, kern, own) = set.next(rest, &mut before)?;
        let start = at;
        at += len;
        rest = &rest[len..];
        Some((
            start..at,
            c,
            kern + own.unwrap_or(OTHER * set.size + set.spacing),
        ))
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

pub fn baseline(style: &TextStyleRec) -> f32 {
    let middle = match face(&style.font_family) {
        PLEX_MONO => (1.025 - 0.275) / 2.,
        _ => (0.970 - 0.250) / 2.,
    };
    line_height(style) / 2. + middle * style.font_size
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
        let (c, kern, mut wide) = letters.next()?;
        end += c.len();
        if c == " " {
            wide = wide.map(|w| w + extra);
        } else if by == 0. {
            while let Some((c, kern, own)) = letters.next_if(|(c, _, _)| *c != " ") {
                end += c.len();
                wide = wide.zip(own).map(|(w, own)| w + kern + own);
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

/// Where each line but the first begins where `letters`, each with its place in the words, stand in
/// lines `width` long, and how long each is. A line is broken after a space, or between wide
/// letters, and within a word longer than a line.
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
        let wide = long > 0. && !letter.is_ascii();
        if wide {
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
            .map(|(_, kern, own)| kern + own.expect("a letter of the face"))
            .sum();
        // The line itself: the size measured is rounded up to a whole pixel.
        let measured = lines("AVa", &style, None, None).long[0];
        assert!((taken - measured).abs() < 0.01, "{taken} {measured}");
        assert!(places("AV", &style).nth(1).expect("the second").1 < 0.);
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
}
