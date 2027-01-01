//! Letters as outlines, for what the app's own text can't be: painted with more than one colour,
//! lined round, or set in a width the app carries no face of. They are read from the
//! variable file the app's own face was cut from, so they stand as its text does.
use std::borrow::Cow;
use std::fmt::Write;
use std::ops::Range;

use grida::cg::types::{StyledTextRun, TextAlignVertical, TextStyleRec};
use grida::math2::rect::Rectangle;
use grida::node::schema::{Node, NodeId};
use ttf_parser::gsub::{SingleSubstitution, SubstitutionSubtable};
use ttf_parser::{Face, GlyphId, OutlineBuilder, Tag};

use super::letters::{self, Lines, Paragraph, Row};
use super::paint::{Rule, rule};
use super::{Laid, Lettering};

const UPRIGHT: &[u8] = include_bytes!("fonts/InstrumentSans.ttf");
const ITALIC: &[u8] = include_bytes!("fonts/InstrumentSans-Italic.ttf");

/// Letters that are painted alike.
pub struct Written<'a> {
    /// The run of the text they are of, where it has runs.
    pub run: Option<&'a StyledTextRun>,
    /// Their outline, as an SVG path has it.
    pub steps: String,
    pub reach: [f32; 4],
    /// The lines drawn along them.
    pub rules: Vec<Rule>,
}

impl<'a> Written<'a> {
    fn of(run: Option<&'a StyledTextRun>) -> Self {
        let [none, all] = [f32::INFINITY, f32::NEG_INFINITY];
        Written {
            run,
            steps: String::new(),
            reach: [none, none, all, all],
            rules: Vec::new(),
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
            let [left, top, right, bottom] = &mut self.written.reach;
            *left = left.min(x);
            *top = top.min(y);
            *right = right.max(x);
            *bottom = bottom.max(y);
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
    let mut glyphs = letters.chars().map(|letter| match letter.is_whitespace() {
        true => face.glyph_index(' '),
        false => face.glyph_index(letter),
    });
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

/// Whether `node` is no text, or one whose every letter is in the faces carried here, and every one of
/// the mark it may end on.
pub fn can_be_written(node: &Node) -> bool {
    let has = |words: &str, mark: Option<&str>, style: &TextStyleRec| {
        face(style).is_some_and(|face| {
            let words = letters::cased(words, style.text_transform);
            { words.chars().chain(mark.unwrap_or_default().chars()) }
                .all(|letter| letter.is_whitespace() || face.glyph_index(letter).is_some())
        })
    };
    match node {
        Node::TextSpan(rec) => has(&rec.text, rec.ellipsis.as_deref(), &rec.text_style),
        Node::AttributedText(rec) => {
            let text = &rec.attributed_string;
            let mark = rec.ellipsis.as_deref();
            letters::parts(&text.text, &text.runs, 0..text.text.len())
                .all(|(range, run)| has(&text.text[range], mark, &run.style))
        }
        _ => true,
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
        let down = match self.set.upright {
            TextAlignVertical::Top => 0.,
            TextAlignVertical::Center => 0.5,
            TextAlignVertical::Bottom => 1.,
        };
        let room = { self.set.height }.map_or(0., |height| height - lines.size.height);
        let mut top = room * down;
        (0..lines.count).map(move |line| {
            let row = lines.row(&words, line);
            let from = top;
            top += row.high;
            (row, from)
        })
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

/// The letters of a text as they stand in its box, where each of them is in the faces carried here.
pub fn written<'a>(laid: &Laid, id: NodeId, node: &'a Node) -> Option<Vec<Written<'a>>> {
    let words = Words::of(node)?;
    let lines = laid.lines(id)?;
    let (text, runs) = (&words.text, words.runs);
    let mut all: Vec<Written<'a>> = Vec::new();
    for (row, top) in words.rows(&lines) {
        let base = top + row.baseline;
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
            let face = face(style)?;
            let scale = style.font_size / f32::from(face.units_per_em());
            let apart = letters::spacing(style);
            let goes_on = { all.last() }.is_some_and(|last| {
                last.run.map(std::ptr::from_ref) == run.map(std::ptr::from_ref)
            });
            if !goes_on {
                all.push(Written::of(run));
            }
            let written = all.last_mut()?;
            let from = at;
            let shown = text[range].to_owned() + suffix;
            for (letters, kern, own) in letters::places(&shown, style) {
                at += kern;
                let glyph = glyph(&face, letters, style)?;
                let mut pen = Pen {
                    at: [at + apart / 2., base],
                    scale,
                    written,
                };
                face.outline_glyph(glyph, &mut pen);
                let drawn = || f32::from(face.glyph_hor_advance(glyph).unwrap_or(0)) * scale;
                at += own.unwrap_or_else(|| drawn() + apart);
                if letters == " " {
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
    all.retain(|written| !written.steps.is_empty());
    Some(all)
}
