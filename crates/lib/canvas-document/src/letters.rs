//! How long and how high words stand in the faces the app sets a canvas in: Grida's layout asks it
//! for what its Skia paragraphs would answer. The advances are the faces' own, in thousandths of
//! the letter size, from a space to a tilde and for the middle dot, the bullet, the curly quotes,
//! the ellipsis, the dashes and the arrows, and so is what a pair from a space to a tilde moves
//! closer, which `tools/kern-table.py` writes into `kern.bin`. A box is often made just wide
//! enough for its words, so a pair left out sends the last letter to a line of its own.
use std::borrow::Cow;
use std::ops::Range;

use grida::cache::paragraph::{LayoutMeasurements, TextMeasure};
use grida::cg::types::{
    AttributedString, TextAlign, TextLetterSpacing, TextLineHeight, TextStyleRec, TextTransform,
};

type Advances = [u16; 95];

#[rustfmt::skip]
const SANS: [Advances; 4] = [
    [200, 273, 384, 716, 608, 786, 755, 232, 406, 406, 408, 531, 255, 506, 255, 443, 666, 391, 545, 574, 600, 574, 599, 532, 582, 610, 255, 255, 531, 531, 531, 567, 853, 728, 636, 741, 752, 638, 602, 765, 736, 254, 455, 692, 588, 906, 736, 786, 656, 787, 656, 608, 648, 712, 728, 1089, 688, 676, 623, 406, 443, 406, 531, 426, 354, 533, 606, 533, 606, 564, 354, 606, 599, 240, 240, 535, 240, 922, 599, 584, 606, 606, 375, 473, 377, 589, 523, 767, 551, 523, 496, 406, 242, 406, 531],
    [197, 284, 417, 721, 623, 786, 761, 244, 423, 423, 419, 538, 265, 499, 265, 444, 671, 389, 551, 577, 607, 578, 607, 546, 590, 615, 265, 265, 538, 538, 538, 574, 860, 731, 640, 744, 753, 634, 598, 764, 731, 254, 441, 702, 589, 902, 731, 790, 661, 796, 660, 623, 656, 708, 731, 1088, 697, 688, 627, 423, 444, 423, 538, 446, 354, 546, 613, 543, 613, 567, 362, 613, 606, 250, 250, 546, 250, 931, 606, 591, 613, 613, 383, 483, 392, 596, 530, 783, 569, 530, 505, 423, 238, 423, 538],
    [193, 295, 449, 727, 637, 786, 768, 256, 439, 439, 430, 544, 275, 493, 275, 444, 677, 387, 557, 579, 615, 581, 615, 561, 598, 619, 275, 275, 544, 544, 544, 580, 867, 733, 645, 747, 755, 630, 594, 764, 725, 254, 427, 712, 589, 898, 725, 794, 667, 806, 664, 637, 664, 704, 733, 1087, 707, 700, 631, 439, 444, 439, 544, 466, 354, 558, 621, 552, 621, 571, 370, 621, 612, 260, 260, 558, 260, 941, 612, 597, 621, 621, 390, 494, 406, 604, 536, 800, 587, 536, 513, 439, 234, 439, 544],
    [190, 306, 482, 732, 652, 786, 774, 268, 456, 456, 441, 551, 285, 486, 285, 445, 682, 385, 563, 582, 622, 585, 623, 575, 606, 624, 285, 285, 551, 551, 551, 587, 874, 736, 649, 750, 756, 626, 590, 763, 720, 254, 413, 722, 590, 894, 720, 798, 672, 815, 668, 652, 672, 700, 736, 1086, 716, 712, 635, 456, 445, 456, 551, 486, 354, 571, 628, 562, 628, 574, 378, 628, 619, 270, 270, 569, 270, 950, 619, 604, 628, 628, 398, 504, 421, 611, 543, 816, 605, 543, 522, 456, 230, 456, 551],
];
/// What each pair from a space to a tilde moves its second letter by: a big-endian `i16` a pair,
/// the weights of `SANS` in turn and the left letter's row first.
const KERNS: &[u8; 4 * 95 * 95 * 2] = include_bytes!("kern.bin");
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

pub struct Letters;

/// A style as far as it decides how long words are.
struct Set<'a> {
    family: &'a str,
    weight: u32,
    size: f32,
    spacing: f32,
    /// Whether pairs are moved closer.
    kerns: bool,
}

impl Set<'_> {
    fn of(style: &TextStyleRec) -> Set<'_> {
        Set {
            family: face(&style.font_family),
            weight: style.font_weight.0,
            size: style.font_size,
            spacing: spacing(style),
            kerns: style.font_kerning,
        }
    }

    /// How far `letter` takes the line on, set after `before` in one run.
    fn long(&self, before: Option<char>, letter: char) -> f32 {
        let (kern, own) = self.apart(before, letter);
        kern + own.unwrap_or(OTHER * self.size + self.spacing)
    }

    /// How much closer to `before` the pair brings `letter`, and how far the letter itself takes
    /// the line on where its face's width is known.
    fn apart(&self, before: Option<char>, letter: char) -> (f32, Option<f32>) {
        let mut kern = 0.;
        let is_wide = matches!(letter, '\u{1100}'..='\u{11ff}' | '\u{2e80}'..='\u{d7ff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ff60}');
        let ems = match (self.family, letter) {
            _ if is_wide => Some(WIDE),
            (PLEX_MONO, _) => Some(MONO),
            (_, ' '..='~' | '·' | '•' | '’' | '‘' | '…' | '“' | '”' | '–' | '—' | '→' | '←') =>
            {
                let weight = match self.weight {
                    ..450 => 0,
                    450..550 => 1,
                    550..650 => 2,
                    _ => 3,
                };
                let advance = match letter {
                    '·' => [103, 124, 144, 165][weight],
                    '•' => [306, 321, 336, 351][weight],
                    '’' | '‘' => [255, 265, 275, 285][weight],
                    '…' => [655, 692, 728, 765][weight],
                    '“' | '”' => [409, 440, 471, 502][weight],
                    '–' => [586, 593, 599, 606][weight],
                    '—' => [886, 893, 899, 906][weight],
                    '→' | '←' => [850, 857, 863, 870][weight],
                    _ => SANS[weight][letter as usize - ' ' as usize],
                };
                kern = self.kern(weight, before, letter) * self.size;
                Some(f32::from(advance) / 1000.)
            }
            _ if glyph(self.family, letter).is_some() => Some(1.),
            _ => None,
        };
        (kern, ems.map(|ems| ems * self.size + self.spacing))
    }

    fn kern(&self, weight: usize, before: Option<char>, letter: char) -> f32 {
        let place =
            |letter: char| matches!(letter, ' '..='~').then(|| letter as usize - ' ' as usize);
        let pair = before.and_then(place).zip(place(letter));
        pair.filter(|_| self.kerns).map_or(0., |(left, right)| {
            let at = ((weight * 95 + left) * 95 + right) * 2;
            f32::from(i16::from_be_bytes([KERNS[at], KERNS[at + 1]])) / 1000.
        })
    }
}

/// Where the letters of `words` stand when each is drawn by itself: how much closer each is to the
/// one before it, and how wide its place is where the face says. A letter it says nothing of is as
/// wide as it is drawn.
pub fn places<'a>(
    words: &'a str,
    style: &'a TextStyleRec,
) -> impl Iterator<Item = (char, f32, Option<f32>)> + 'a {
    let set = Set::of(style);
    let mut before = None;
    words.chars().map(move |letter| {
        let (kern, own) = set.apart(before.replace(letter), letter);
        (letter, kern, own)
    })
}

/// How much further apart letters stand than their face sets them.
pub fn spacing(style: &TextStyleRec) -> f32 {
    match style.letter_spacing {
        TextLetterSpacing::Fixed(by) => by,
        TextLetterSpacing::Factor(by) => by * style.font_size,
    }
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
    letters: impl Iterator<Item = (usize, char, f32)>,
    width: Option<f32>,
) -> (Vec<usize>, Vec<f32>) {
    let width = width.map_or(f32::INFINITY, |width| width + 0.01);
    let mut starts = Vec::new();
    let mut long_each = Vec::new();
    // The line so far, the part of it since it may last be broken and where that begins, and the
    // spaces at its end.
    let mut line = 0.;
    let mut word = 0.;
    let mut word_at = 0;
    let mut spaces = 0.;
    for (at, letter, long) in letters {
        if letter == '\n' {
            long_each.push(line + word);
            (line, word, spaces) = (0., 0., 0.);
            starts.push(at + 1);
            continue;
        }
        if letter == ' ' {
            line += std::mem::take(&mut spaces) + std::mem::take(&mut word);
            spaces = long;
            continue;
        }
        if spaces > 0. {
            line += std::mem::take(&mut spaces);
        }
        if word == 0. {
            word_at = at;
        }
        let so_far = line + word;
        if so_far > 0. && so_far + long > width {
            match line > 0. {
                true => long_each.push(line),
                false => {
                    long_each.push(word);
                    word = 0.;
                    word_at = at;
                }
            }
            starts.push(word_at);
            line = 0.;
        }
        word += long;
        if long > 0. && !letter.is_ascii() {
            line += std::mem::take(&mut word);
        }
    }
    long_each.push(line + word);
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
    pub high: f32,
    pub size: LayoutMeasurements,
}

impl Lines {
    fn of(
        letters: impl Iterator<Item = (usize, char, f32)>,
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
    let set = Set::of(style);
    let mut before = None;
    let letters = words
        .char_indices()
        .map(|(at, letter)| (at, letter, set.long(before.replace(letter), letter)));
    Lines::of(letters, line_height(style), width, limit)
}

pub fn attributed(words: &AttributedString, width: Option<f32>, limit: Option<usize>) -> Lines {
    let mut runs = words.runs.iter().peekable();
    let mut before = None;
    let letters = words.text.char_indices().map(|(at, letter)| {
        // A run is shaped by itself.
        while runs.next_if(|run| run.end as usize <= at).is_some() {
            before = None;
        }
        let before = before.replace(letter);
        let long = runs
            .peek()
            .map_or(0., |run| Set::of(&run.style).long(before, letter));
        (at, letter, long)
    });
    let high = (words.runs.iter()).fold(0_f32, |high, run| high.max(line_height(&run.style)));
    Lines::of(letters, high, width, limit)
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
