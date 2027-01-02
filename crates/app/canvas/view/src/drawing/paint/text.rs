//! Keep a word together for the host to shape. Only where Grida specifies the position of a
//! word, run or individual letter does it need a place of its own.
use super::svg::Rest;
use super::*;
use grida::cg::types::{StyledTextRun, TextDecorationStyle};
use letters::{Paragraph, Row};
use std::ops::Range;

impl Painter<'_> {
    pub(super) fn text(
        &self,
        id: NodeId,
        node: &Node,
        at: [f32; 2],
        typed: Option<Typed<'_>>,
    ) -> Option<Div> {
        let (field, typed) = typed
            .map(|typed| (div().child(typed.field), typed.words))
            .unzip();
        let lettering = Lettering::of(node)?;
        let color = one_color(lettering.fills.iter())
            .or_else(|| typed.map(|_| gpui::black()))
            .or_else(|| match node {
                Node::AttributedText(rec)
                    if rec
                        .attributed_string
                        .runs
                        .iter()
                        .any(|r| painted(r).is_some()) =>
                {
                    Some(gpui::black().opacity(0.))
                }
                _ => None,
            })?;
        let own = match (field, node) {
            (Some(field), _) => field,
            (None, Node::AttributedText(rec)) => {
                let text = &rec.attributed_string;
                let lines = self.drawing.lines(id)?;
                self.rows(
                    &lines,
                    letters::Paragraph {
                        text: &text.text,
                        style: lettering.style,
                        runs: &text.runs,
                        ellipsis: rec.ellipsis.as_deref(),
                        align: lettering.align,
                    },
                    color,
                )
            }
            (None, Node::TextSpan(rec)) => {
                let text = letters::cased(&rec.text, rec.text_style.text_transform);
                let style = lettering.style;
                if let Some(name) = letters::symbol(&style.font_family, &text) {
                    let size = self.long(style.font_size);
                    let glyph = view::svg()
                        .path(format!("icons/{name}.svg"))
                        .size(size)
                        .flex_none();
                    let line = div()
                        .flex()
                        .items_center()
                        .h(self.long(letters::line_height(style)));
                    let own = aligned(line, lettering.align).child(glyph);
                    return self.lettered(at, &lettering, color, own, typed);
                }
                let lines = self.drawing.lines(id)?;
                self.rows(
                    &lines,
                    letters::Paragraph {
                        text: &text,
                        style,
                        runs: &[],
                        ellipsis: rec.ellipsis.as_deref(),
                        align: lettering.align,
                    },
                    color,
                )
            }
            _ => return None,
        };
        self.lettered(at, &lettering, color, own, typed)
    }

    fn lettered(
        &self,
        at: [f32; 2],
        set: &Lettering<'_>,
        color: Hsla,
        words: Div,
        typed: Option<&str>,
    ) -> Option<Div> {
        let style = set.style;
        if self.blur.is_some_and(|blur| blur > style.font_size / 4.) {
            return None;
        }
        let place = div()
            .absolute()
            .left(self.long(at[0]))
            .top(self.long(at[1]))
            .opacity(set.opacity * self.faint);
        let place = self.styled(place, style, color);
        let place = match typed
            .and(style.text_decoration.as_ref())
            .map(|d| d.text_decoration_line)
        {
            Some(TextDecorationLine::Underline) => place.underline(),
            Some(TextDecorationLine::LineThrough) => place.line_through(),
            _ => place,
        };
        let place = alignment(place, set.align);
        let words = words.w_full();
        let words = match (typed, set.lines) {
            (None, _) => words.whitespace_nowrap(),
            (Some(_), Some(lines)) => words.line_clamp(lines),
            (Some(_), None) => words,
        };
        let width = set.width.or_else(|| {
            let typed = letters::lines(typed?, style, None, None).size.max_width;
            Some(typed + style.font_size)
        });
        let place = match width {
            Some(width) => place.w(self.long(width)),
            None => place.whitespace_nowrap(),
        };
        let Some(height) = set.height else {
            return Some(place.child(words));
        };
        let place = place.h(self.long(height)).flex().flex_col();
        let place = match set.upright {
            TextAlignVertical::Top => place,
            TextAlignVertical::Center => place.justify_center(),
            TextAlignVertical::Bottom => place.justify_end(),
        };
        Some(place.child(words.flex_none()))
    }

    /// The letters a text has in no face of the app, over the picture of its others: each computer
    /// has a face of its own for them.
    pub(super) fn rest(
        &self,
        (id, node): (NodeId, &Node),
        placed: &AffineTransform,
        rest: &[Rest],
    ) -> Option<Div> {
        let set = Lettering::of(node).filter(|_| !rest.is_empty())?;
        let runs = match node {
            Node::AttributedText(rec) => &rec.attributed_string.runs[..],
            _ => &[],
        };
        let letters = rest.iter().filter_map(|Rest { run, letters }| {
            let run = run.and_then(|run| runs.get(run));
            let style = run.map_or(set.style, |run| &run.style);
            let color = run.and_then(painted);
            let color = color.or_else(|| one_color(set.fills.iter()))?;
            let [x, base] = letters.at;
            let place = div()
                .absolute()
                .left(self.long(x))
                .top(self.long(base - letters::baseline(style)))
                .whitespace_nowrap();
            let place = self.styled(place, style, color);
            Some(place.child(letters.letters.clone()))
        });
        let over = div().absolute().opacity(set.opacity * self.faint);
        let over = over.children(letters);
        let at = [self.long(placed.x()), self.long(placed.y())];
        let turns = placed.rotation() / std::f32::consts::TAU;
        Some(match turns.abs() > 1e-5 {
            true => turned(("rest", id).into(), at, turns, over),
            false => over.left(at[0]).top(at[1]),
        })
    }

    fn styled(&self, place: Div, style: &TextStyleRec, color: Hsla) -> Div {
        #[expect(
            clippy::disallowed_methods,
            reason = "whoever draws on the canvas chooses how large its words are"
        )]
        let mut place = place
            .font_family(SharedString::from(
                letters::face(&style.font_family).to_owned(),
            ))
            .font_weight(FontWeight(style.font_weight.0 as f32))
            .text_size(self.long(style.font_size))
            .text_color(color)
            .line_height(self.long(letters::line_height(style)));
        if style.font_style_italic {
            place = place.italic();
        }
        let features = style
            .font_features
            .iter()
            .flatten()
            .filter(|feature| feature.tag != "kern");
        let mut features: Vec<_> = features
            .map(|f| (f.tag.clone(), u32::from(f.value)))
            .collect();
        let specified = !style.font_kerning || !features.is_empty();
        if specified {
            features.push(("kern".to_owned(), u32::from(style.font_kerning)));
            place.style().text.font_features = Some(gpui::FontFeatures(Arc::new(features)));
        }
        place
    }

    fn rows(&self, lines: &letters::Lines, words: Paragraph<'_>, ink: Hsla) -> Div {
        let row = |line| {
            let row = lines.row(&words, line);
            let place = div().line_height(self.long(row.high));
            let plain = words.runs.is_empty() || row.range.is_empty();
            if plain {
                let mut text = words.text[row.range.clone()].to_owned();
                text.push_str(row.suffix);
                let place = self.spaced(place, text, words.style, row.extra, words.align);
                return self.decorated(place, words.style, ink, &row);
            }
            let parts = || letters::parts(words.text, words.runs, row.range.clone());
            let together = row.extra == 0.
                && row.suffix.is_empty()
                && parts().all(|(_, run)| uniform(&run.style, words.style));
            if together {
                let text = in_parts(&words, row.range);
                return place.child(text);
            }
            let mut place = aligned(place.flex(), words.align);
            let mut pieces = parts().peekable();
            while let Some((range, run)) = pieces.next() {
                let mut text = words.text[range].to_owned();
                if pieces.peek().is_none() {
                    text.push_str(row.suffix);
                }
                let style = &run.style;
                let ink = painted(run).unwrap_or(ink);
                let wide =
                    letters::advance(&text, style) + row.extra * text.matches(' ').count() as f32;
                let top = letters::baseline(style);
                let part = div()
                    .flex_none()
                    .w(self.long(wide))
                    .mt(self.long(row.baseline - top));
                let mut part = self.styled(part, style, ink);
                let upright = words.style.font_style_italic && !style.font_style_italic;
                if upright {
                    part.style().text.font_style = Some(FontStyle::Normal);
                }
                let reset = (words.style.font_features.is_some() || !words.style.font_kerning)
                    && style.font_features.is_none()
                    && style.font_kerning;
                if reset {
                    part.style().text.font_features = Some(gpui::FontFeatures::default());
                }
                let part = self.spaced(part, text, style, row.extra, TextAlign::Left);
                let part = self.decorated(
                    part,
                    style,
                    ink,
                    &Row {
                        left: 0.,
                        baseline: top,
                        wide,
                        ..row.clone()
                    },
                );
                place = place.child(part);
            }
            place
        };
        let high = self.long(lines.size.height);
        match lines.count {
            1 => row(0).h(high),
            n => div().h(high).children((0..n).map(|line| {
                let share = if lines.size.height > 0. {
                    lines.height(line) / lines.size.height
                } else {
                    1. / n as f32
                };
                row(line).h(view::relative(share))
            })),
        }
    }

    fn spaced(
        &self,
        row: Div,
        words: String,
        style: &TextStyleRec,
        extra: f32,
        align: TextAlign,
    ) -> Div {
        let by = letters::spacing(style);
        let together = by == 0. && letters::word_spacing(style) + extra == 0.;
        if together {
            return row.child(words);
        }
        let pieces = letters::pieces(&words, style, extra).map(|piece| {
            let place = div()
                .flex_none()
                .whitespace_nowrap()
                .ml(self.long(piece.kern))
                .left(self.long(by / 2.));
            let place = match piece.wide {
                Some(wide) => place.w(self.long(wide)),
                None => place.mr(self.long(by)),
            };
            place.child(words[piece.range].to_owned())
        });
        aligned(row.flex().children(pieces), align)
    }

    fn decorated(&self, place: Div, style: &TextStyleRec, color: Hsla, row: &Row<'_>) -> Div {
        let Some(rule) = rule(style, row, self.scale, ink) else {
            return place;
        };
        let stroke = CanvasStroke {
            width: rule.width,
            color: rule.color.unwrap_or(color).opacity(rule.coverage),
            cap: CanvasLineCap::Butt,
            join: CanvasLineJoin::Round,
            dash: rule.dash,
            dash_offset: 0,
        };
        let line = CanvasCommand::Draw {
            shape: CanvasShape::Path(rule.path),
            fill: None,
            even_odd: false,
            stroke: Some(stroke),
        };
        place.child(
            canvas()
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .size_full()
                .draw([line]),
        )
    }
}

/// A line drawn along words: under, over or through them.
pub struct Rule {
    pub path: Vec<CanvasSegment>,
    pub width: f32,
    /// How much of its colour is seen.
    pub coverage: f32,
    pub dash: Vec<f32>,
    /// Its own, where it has not that of the words.
    pub color: Option<Hsla>,
}

/// The line `style` draws along `row`, at `scale`. `ink` says how thick a line that should be as
/// thick as it is asked can be drawn, and how much of its colour is seen.
pub fn rule(
    style: &TextStyleRec,
    row: &Row<'_>,
    scale: f32,
    ink: impl Fn(f32) -> (f32, f32),
) -> Option<Rule> {
    let rec = style.text_decoration.as_ref()?;
    let (ascent, under, strike, thick) = letters::rules(style);
    let offset = match rec.text_decoration_line {
        TextDecorationLine::None => return None,
        TextDecorationLine::Overline => -ascent,
        TextDecorationLine::Underline => under,
        TextDecorationLine::LineThrough => -strike,
    };
    let width = thick * rec.text_decoration_thickness.unwrap_or(1.) * scale;
    let long = row.wide * scale;
    let visible = width.is_finite() && width > 0. && long.is_finite() && long > 0.;
    if !visible {
        return None;
    }
    let (width, coverage) = ink(width);
    let at = (row.baseline + offset) * scale;
    let start = row.left * scale;
    let kind = rec.text_decoration_style.unwrap_or_default();
    let interval = style.font_size * scale / 14.;
    let dash = match kind {
        TextDecorationStyle::Dotted => vec![interval, interval * 1.5],
        TextDecorationStyle::Dashed => vec![interval * 4., interval * 2.],
        _ => Vec::new(),
    };
    let mut path = vec![CanvasSegment::Move([start, at])];
    if kind == TextDecorationStyle::Wavy {
        let ems = (row.range.len() + row.suffix.len()).max(1) as f32;
        let em = (long / ems).max(style.font_size * scale);
        let step = (2. * width).max(2. * em * (thick / style.font_size));
        let mut direction = -1.;
        for i in 0..(long / step).ceil() as usize {
            let x = i as f32 * step;
            let next = (x + step).min(long);
            let t = (next - x) / step;
            let rise = direction * width * t;
            path.push(CanvasSegment::Quadratic {
                control: [start + (x + next) / 2., at + rise],
                end: [start + next, at + 2. * rise * (1. - t)],
            });
            direction = -direction;
        }
    } else {
        path.push(CanvasSegment::Line([start + long, at]));
        if kind == TextDecorationStyle::Double {
            let y = at + scale * 3.;
            path.extend([
                CanvasSegment::Move([start, y]),
                CanvasSegment::Line([start + long, y]),
            ]);
        }
    }
    let own = rec.text_decoration_color;
    let own = own.filter(|ink| ink.r != 0 || ink.g != 0 || ink.b != 0 || ink.a != 0);
    Some(Rule {
        path,
        width,
        coverage,
        dash,
        color: own.map(color),
    })
}

fn alignment(place: Div, align: TextAlign) -> Div {
    match align {
        TextAlign::Center => place.text_center(),
        TextAlign::Right => place.text_right(),
        _ => place,
    }
}

fn uniform(style: &TextStyleRec, default: &TextStyleRec) -> bool {
    style.font_size == default.font_size
        && letters::spacing(style) == 0.
        && letters::word_spacing(style) == 0.
        && style.font_features == default.font_features
        && style.font_kerning == default.font_kerning
        && style
            .text_decoration
            .as_ref()
            .is_none_or(|d| d.text_decoration_line == TextDecorationLine::None)
}

fn painted(run: &StyledTextRun) -> Option<Hsla> {
    one_color(run.fills.iter().flatten())
}

fn in_parts(words: &Paragraph<'_>, range: Range<usize>) -> StyledText {
    let mut styles = Vec::new();
    let mut faces = Vec::new();
    for (part, run) in letters::parts(words.text, words.runs, range.clone()) {
        let part = part.start - range.start..part.end - range.start;
        let face = letters::face(&run.style.font_family).to_owned();
        faces.push((part.clone(), face.into()));
        styles.push((
            part,
            HighlightStyle {
                color: painted(run),
                font_weight: Some(FontWeight(run.style.font_weight.0 as f32)),
                font_style: match (run.style.font_style_italic, words.style.font_style_italic) {
                    (true, _) => Some(FontStyle::Italic),
                    (false, true) => Some(FontStyle::Normal),
                    _ => None,
                },
                ..Default::default()
            },
        ));
    }
    StyledText::new(words.text[range].to_owned())
        .with_highlights(styles)
        .with_font_family_overrides(faces)
}
