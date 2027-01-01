//! Letters in a picture, for what the app's own text can't be: painted with more than one colour,
//! lined round, or set in a width the app carries no face of. Those of the face a text is set in
//! are outlines, read from the variable file the app's own was cut from, so they stand as its text
//! does. Those of its other faces are too many to carry: the app sets them in the picture itself
//! ([`Pictures::sets_letters`](super::Pictures)).
use std::borrow::Cow;
use std::fmt::Write;
use std::ops::Range;

use grida::cg::types::{StyledTextRun, TextAlignVertical, TextStyleRec};
use grida::math2::rect::Rectangle;
use grida::node::schema::{Node, NodeId};
use ttf_parser::gsub::{SingleSubstitution, SubstitutionSubtable};
use ttf_parser::{Face, GlyphId, OutlineBuilder, Tag};

use super::letters::{self, Held, Letter, Lines, Paragraph, Row};
use super::paint::{Rule, rule};
use super::{Laid, Lettering};

const UPRIGHT: &[u8] = include_bytes!("fonts/InstrumentSans.ttf");
const ITALIC: &[u8] = include_bytes!("fonts/InstrumentSans-Italic.ttf");

/// Letters that are painted alike.
pub struct Written<'a> {
    /// The run of the text they are of, where it has runs.
    pub run: Option<&'a StyledTextRun>,
    style: &'a TextStyleRec,
    /// Their outline, as an SVG path has it.
    pub steps: String,
    /// Those the app is to set.
    words: Vec<Stretch>,
    /// Those no face of the app has.
    pub rest: Vec<Stretch>,
    pub reach: [f32; 4],
    /// The lines drawn along them.
    pub rules: Vec<Rule>,
}

impl<'a> Written<'a> {
    fn of(run: Option<&'a StyledTextRun>, style: &'a TextStyleRec) -> Self {
        let [none, all] = [f32::INFINITY, f32::NEG_INFINITY];
        Written {
            run,
            style,
            steps: String::new(),
            words: Vec::new(),
            rest: Vec::new(),
            reach: [none, none, all, all],
            rules: Vec::new(),
        }
    }

    fn reaches(&mut self, [x, y]: [f32; 2]) {
        let [left, top, right, bottom] = &mut self.reach;
        *left = left.min(x);
        *top = top.min(y);
        *right = right.max(x);
        *bottom = bottom.max(y);
    }

    /// Has the app set `letters` at `at`, where they are `wide`, in the `face` it is to take for them where
    /// that is not for it to find.
    fn set(&mut self, letters: &str, at: [f32; 2], wide: f32, face: Option<&'static str>) {
        // No letter goes further from its line, and the picture is made a little larger than it is.
        let size = self.style.font_size;
        self.reaches([at[0], at[1] - size]);
        self.reaches([at[0] + wide, at[1] + size * 0.3]);
        Stretch::add(&mut self.words, letters, at, wide, face);
    }

    /// Those the app is to set, as an SVG has them. They stand as they were measured, which no pair
    /// moved closer does.
    pub fn markup(&self) -> String {
        if self.words.is_empty() {
            return String::new();
        }
        let style = self.style;
        let slant = match style.font_style_italic {
            true => r#" font-style="italic""#,
            false => "",
        };
        let set = { self.words.iter() }.map(|stretch| {
            let [x, y] = stretch.at.map(super::short);
            let letters =
                { stretch.letters.replace('&', "&amp;").replace('<', "&lt;") }.replace('>', "&gt;");
            let face = { stretch.face }.map(|face| format!(r#" font-family="{face}""#));
            let face = face.unwrap_or_default();
            format!(r#"<tspan x="{x}" y="{y}"{face}>{letters}</tspan>"#)
        });
        let set: String = set.collect();
        as_is!(
            r#"<text font-family="{face}" font-size="{size}" font-weight="{weight}" style="font-kerning:none"{slant}>{set}</text>"#,
            face = letters::face(&style.font_family),
            size = style.font_size,
            weight = letters::weight(style),
            slant = slant,
            set = set
        )
    }
}

/// Letters that stand beside each other, for the app to set.
#[derive(Clone, Debug, PartialEq)]
pub struct Stretch {
    pub letters: String,
    /// Where the first begins, on its line.
    pub at: [f32; 2],
    ends: f32,
    face: Option<&'static str>,
}

impl Stretch {
    fn add(
        all: &mut Vec<Stretch>,
        letters: &str,
        at: [f32; 2],
        wide: f32,
        face: Option<&'static str>,
    ) {
        let ends = at[0] + wide;
        let goes_on = |last: &Stretch| {
            last.at[1] == at[1] && (last.ends - at[0]).abs() < 1e-3 && last.face == face
        };
        match all.last_mut() {
            Some(last) if goes_on(last) => {
                last.letters.push_str(letters);
                last.ends = ends;
            }
            _ => all.push(Stretch {
                letters: letters.to_owned(),
                at,
                ends,
                face,
            }),
        }
    }
}

struct Pen<'a, 'of> {
    written: &'a mut Written<'of>,
    at: [f32; 2],
    scale: f32,
}

impl Pen<'_, '_> {
    fn put(&mut self, step: char, points: &[[f32; 2]]) {
        self.written.steps.push(step);
        for [x, y] in points {
            let (x, y) = (self.at[0] + x * self.scale, self.at[1] - y * self.scale);
            self.written.reaches([x, y]);
            let _ = write!(
                self.written.steps,
                "{} {} ",
                super::short(x),
                super::short(y)
            );
        }
    }
}

impl OutlineBuilder for Pen<'_, '_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.put('M', &[[x, y]]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.put('L', &[[x, y]]);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.put('Q', &[[x1, y1], [x, y]]);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.put('C', &[[x1, y1], [x2, y2], [x, y]]);
    }
    fn close(&mut self) {
        self.put('Z', &[]);
    }
}

fn face(style: &TextStyleRec) -> Option<Face<'static>> {
    if letters::face(&style.font_family) != "Instrument Sans" {
        return None;
    }
    let file = match style.font_style_italic {
        true => ITALIC,
        false => UPRIGHT,
    };
    let mut face = Face::parse(file, 0).ok()?;
    face.set_variation(Tag::from_bytes(b"wght"), letters::weight(style));
    if let Some(width) = style.font_width {
        face.set_variation(Tag::from_bytes(b"wdth"), width);
    }
    for axis in style.font_variations.iter().flatten() {
        let name: Option<&[u8; 4]> = axis.axis.as_bytes().try_into().ok();
        if let Some(name) = name {
            face.set_variation(Tag::from_bytes(name), axis.value);
        }
    }
    Some(face)
}

/// The one glyph `letters` are drawn as: several join, and a style may ask for another of one.
fn glyph(face: &Face<'_>, letters: &str, style: &TextStyleRec) -> Option<GlyphId> {
    let mut glyphs = letters.chars().map(|letter| face.glyph_index(letter));
    let mut glyph = glyphs.next()??;
    let after: Vec<GlyphId> = glyphs.collect::<Option<_>>()?;
    let asked = |tag: Tag| {
        let asked = style.font_features.iter().flatten().rev();
        let asked = { asked }.find(|feature| feature.tag.as_bytes() == tag.to_bytes());
        match &tag.to_bytes() {
            b"liga" => !after.is_empty(),
            _ => asked.is_some_and(|feature| feature.value),
        }
    };
    let Some(table) = face.tables().gsub else {
        return after.is_empty().then_some(glyph);
    };
    let features = table.features.into_iter();
    let lookups = features
        .filter(|feature| asked(feature.tag))
        .flat_map(|feature| feature.lookup_indices)
        .filter_map(|at| table.lookups.get(at));
    let changes = lookups.flat_map(|lookup| lookup.subtables.into_iter::<SubstitutionSubtable>());
    let mut is_joined = after.is_empty();
    for change in changes {
        match change {
            SubstitutionSubtable::Single(SingleSubstitution::Format1 { coverage, delta })
                if coverage.contains(glyph) =>
            {
                glyph = GlyphId(glyph.0.wrapping_add_signed(delta));
            }
            SubstitutionSubtable::Single(SingleSubstitution::Format2 {
                coverage,
                substitutes,
            }) => {
                let other = coverage.get(glyph).and_then(|at| substitutes.get(at));
                glyph = other.unwrap_or(glyph);
            }
            SubstitutionSubtable::Ligature(joined) if !is_joined => {
                let sets = joined.coverage.get(glyph);
                let set = sets.and_then(|at| joined.ligature_sets.get(at));
                let found = { set.into_iter().flatten() }
                    .find(|joined| joined.components.into_iter().eq(after.iter().copied()));
                if let Some(found) = found {
                    (glyph, is_joined) = (found.glyph, true);
                }
            }
            _ => {}
        }
    }
    is_joined.then_some(glyph)
}

/// How much of a node can be told in a picture, by the letters in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Told {
    /// It is a text that stays the app's own.
    Nothing,
    /// All but letters that are in no face of the app. Each is as wide on every computer, so they can
    /// be set over the picture of the others.
    Most,
    All,
}

/// How much of `node` is told where the app sets the letters of a picture in its faces, or not.
pub fn told(node: &Node, sets_letters: bool) -> Told {
    let of = |words: &str, mark: Option<&str>, style: &TextStyleRec| {
        let is_outlined = face(style).is_some();
        let has_features = { style.font_features.iter().flatten() }.any(|f| f.tag != "kern");
        let is_set =
            sets_letters && letters::is_code(style) && !has_features && !letters::is_varied(style);
        if !is_outlined && !is_set {
            return Told::Nothing;
        }
        let words = letters::cased(words, style.text_transform);
        let mark = mark.unwrap_or_default();
        let all = letters::places(&words, style).chain(letters::places(mark, style));
        let all = { all }.filter(|letter| !letter.letter.is_whitespace());
        let (mut most, mut is_some) = (Told::All, false);
        for letter in all {
            match letter.held {
                Held::Face => is_some = true,
                Held::Helper | Held::Sign if sets_letters => is_some = true,
                Held::Nowhere if letter.wide.is_some() => most = Told::Most,
                _ => return Told::Nothing,
            }
        }
        match is_some || most == Told::All {
            true => most,
            false => Told::Nothing,
        }
    };
    match node {
        Node::TextSpan(rec) => of(&rec.text, rec.ellipsis.as_deref(), &rec.text_style),
        Node::AttributedText(rec) => {
            let text = &rec.attributed_string;
            let mark = rec.ellipsis.as_deref();
            letters::parts(&text.text, &text.runs, 0..text.text.len())
                .map(|(range, run)| of(&text.text[range], mark, &run.style))
                .min()
                .unwrap_or(Told::All)
        }
        _ => Told::All,
    }
}

/// The words of a text as they are set in its box.
struct Words<'a> {
    text: Cow<'a, str>,
    runs: &'a [StyledTextRun],
    ellipsis: Option<&'a str>,
    set: Lettering<'a>,
}

impl<'a> Words<'a> {
    fn of(node: &'a Node) -> Option<Self> {
        let (text, runs, ellipsis): (Cow<'_, str>, &[StyledTextRun], _) = match node {
            Node::TextSpan(rec) => {
                let text = letters::cased(&rec.text, rec.text_style.text_transform);
                (text, &[], rec.ellipsis.as_deref())
            }
            Node::AttributedText(rec) => {
                let text = &rec.attributed_string;
                ((&text.text).into(), &text.runs, rec.ellipsis.as_deref())
            }
            _ => return None,
        };
        Some(Words {
            text,
            runs,
            ellipsis,
            set: Lettering::of(node)?,
        })
    }

    /// Each line, and how far down the box it begins.
    fn rows<'b>(&'b self, lines: &'b Lines) -> impl Iterator<Item = (Row<'b>, f32)> {
        let words = Paragraph {
            text: &self.text,
            runs: self.runs,
            style: self.set.style,
            ellipsis: self.ellipsis,
            align: self.set.align,
        };
        let mut top = down(lines, &self.set);
        (0..lines.count).map(move |line| {
            let row = lines.row(&words, line);
            let from = top;
            top += row.high;
            (row, from)
        })
    }
}

/// How far down the box of a text its first line begins.
pub fn down(lines: &Lines, set: &Lettering<'_>) -> f32 {
    let room = { set.height }.map_or(0., |height| height - lines.size.height);
    room * match set.upright {
        TextAlignVertical::Top => 0.,
        TextAlignVertical::Center => 0.5,
        TextAlignVertical::Bottom => 1.,
    }
}

/// Where each of the `lines` of a text stands in its box.
pub fn stand(lines: &Lines, node: &Node) -> impl Iterator<Item = Rectangle> {
    let words = Words::of(node);
    let rows = words.iter().flat_map(|words| words.rows(lines));
    let areas = rows.map(|(row, top)| Rectangle {
        x: row.left,
        y: top,
        width: row.wide,
        height: row.high,
    });
    areas.collect::<Vec<_>>().into_iter()
}

/// The letters of a text as they stand in its box, where more than nothing of it can be [`told`].
pub fn written<'a>(laid: &Laid, id: NodeId, node: &'a Node) -> Option<Vec<Written<'a>>> {
    let words = Words::of(node)?;
    let lines = laid.lines(id)?;
    let (text, runs) = (&words.text, words.runs);
    let mut all: Vec<Written<'a>> = Vec::new();
    for (row, top) in words.rows(&lines) {
        let base = top + row.baseline;
        let stand =
            top + letters::stands_on(row.baseline, &text[row.range.clone()], words.set.style);
        let mut at = row.left;
        let mut parts: Vec<(Range<usize>, Option<&'a StyledTextRun>)> = match runs {
            [] => vec![(row.range.clone(), None)],
            runs => letters::parts(text, runs, row.range.clone())
                .map(|(range, run)| (range, Some(run)))
                .collect(),
        };
        let last = parts.pop();
        let suffixed = last.map(|(range, run)| (range, run, row.suffix));
        let parts = { parts.into_iter() }.map(|(range, run)| (range, run, ""));
        for (range, run, suffix) in parts.chain(suffixed) {
            let style = run.map_or(words.set.style, |run| &run.style);
            let face = face(style);
            let apart = letters::spacing(style);
            let goes_on = { all.last() }.is_some_and(|last| {
                last.run.map(std::ptr::from_ref) == run.map(std::ptr::from_ref)
            });
            if !goes_on {
                all.push(Written::of(run, style));
            }
            let written = all.last_mut()?;
            let from = at;
            let shown = text[range].to_owned() + suffix;
            for letter in letters::places(&shown, style) {
                at += letter.kern;
                let from = [at + apart / 2., stand];
                let wide = letter.wide?;
                match (letter.held, &face) {
                    _ if letter.letter.is_whitespace() => {}
                    (Held::Face, Some(face)) => outline(face, &letter, style, from, written),
                    (Held::Nowhere, _) => {
                        Stretch::add(&mut written.rest, letter.words, from, wide - apart, None);
                    }
                    (Held::Sign, _) => {
                        written.set(letter.words, from, wide - apart, Some(letters::SIGNS));
                    }
                    _ => written.set(letter.words, from, wide - apart, None),
                }
                at += wide;
                if letter.words == " " {
                    at += row.extra;
                }
            }
            let along = Row {
                left: from,
                baseline: base,
                wide: at - from,
                ..row.clone()
            };
            written
                .rules
                .extend(rule(style, &along, 1., |width| (width, 1.)));
        }
    }
    all.retain(|written| {
        !written.steps.is_empty() || !written.words.is_empty() || !written.rest.is_empty()
    });
    Some(all)
}

/// Draws the outline of a letter `face` has, `at` the start of it.
fn outline(
    face: &Face<'_>,
    letter: &Letter<'_>,
    style: &TextStyleRec,
    at: [f32; 2],
    written: &mut Written<'_>,
) {
    let mut one = [0; 4];
    // What is made of several is one letter of the face, or letters of its that join.
    let letters = match letter.words.is_ascii() {
        true => letter.words,
        false => letter.letter.encode_utf8(&mut one),
    };
    if let Some(glyph) = glyph(face, letters, style) {
        let scale = style.font_size / f32::from(face.units_per_em());
        face.outline_glyph(glyph, &mut Pen { written, at, scale });
    }
}
