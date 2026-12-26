//! A mermaid source laid out with the label sizes the host measured, and turned into what the view
//! draws: a canvas per primitive, boxed to what it paints, and each label at its anchor.
use super::shapes::{self, Affine, Boxed, Shape, Stroke};
use gpui::Hsla;
use rusty_mermaid_core::{self as mermaid, FontWeight, Primitive, TextAnchor, TextMeasure};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use view::methods::{TextRun, TextSize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Run {
    text: String,
    size_bits: u32,
    bold: bool,
}

impl Run {
    fn of(text: &str, style: &mermaid::TextStyle) -> Self {
        Self {
            text: text.to_owned(),
            size_bits: (style.font_size as f32).to_bits(),
            bold: matches!(style.font_weight, FontWeight::Bold),
        }
    }

    pub fn asked(&self) -> TextRun {
        TextRun {
            text: self.text.clone(),
            family: String::new(),
            size: f32::from_bits(self.size_bits),
            weight: weight(self.bold),
        }
    }
}

pub type Sizes = HashMap<Run, TextSize>;

struct Measuring<'a> {
    sizes: &'a Sizes,
    missing: RefCell<BTreeSet<Run>>,
}

impl TextMeasure for Measuring<'_> {
    fn measure(&self, text: &str, style: &mermaid::TextStyle) -> mermaid::TextSize {
        self.measure_raw(&mermaid::strip_markup(text), style)
    }

    fn measure_raw(&self, text: &str, style: &mermaid::TextStyle) -> mermaid::TextSize {
        let run = Run::of(text, style);
        let measured = self.sizes.get(&run).copied().unwrap_or_else(|| {
            self.missing.borrow_mut().insert(run);
            TextSize::default()
        });
        mermaid::TextSize {
            width: f64::from(measured.width),
            height: f64::from(measured.height),
        }
    }
}

#[derive(Debug)]
pub enum Laid {
    Failed(String),
    Missing(Vec<Run>),
    Drawn(Drawing),
}

pub fn lay_out(source: &str, theme: &mermaid::Theme, sizes: &Sizes) -> Laid {
    let measuring = Measuring {
        sizes,
        missing: RefCell::default(),
    };
    let scene = match rusty_mermaid_diagrams::render_to_scene_with(source, theme, &measuring) {
        Ok(scene) => scene,
        Err(error) => return Laid::Failed(error.to_string()),
    };
    let missing = measuring.missing.into_inner();
    match missing.is_empty() {
        true => Laid::Drawn(Drawing::of(&scene, theme)),
        false => Laid::Missing(missing.into_iter().collect()),
    }
}

/// What a diagram draws and the frame it is shown in: its scene, and the half of a shape's outline
/// that lies past the scene's edge where the shape stands on it. `from` is where the frame begins,
/// as the pieces say where they stand.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    pub from: [f32; 2],
    pub width: f32,
    pub height: f32,
    pub pieces: Vec<Piece>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    Shape(Boxed),
    Label(Label),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub at: [f32; 2],
    pub anchor: TextAnchor,
    pub lines: Vec<String>,
    pub size: f32,
    pub weight: f32,
    pub color: Hsla,
}

impl Drawing {
    fn of(scene: &mermaid::Scene, theme: &mermaid::Theme) -> Self {
        let mut pieces = Vec::new();
        for element in scene.elements() {
            draw(&element.primitive, Affine::IDENTITY, theme, &mut pieces);
        }
        let [width, height] = [scene.width as f32, scene.height as f32];
        let outlines = pieces.iter().map(|piece| match piece {
            Piece::Shape(boxed) => boxed.outline_past([width, height]),
            Piece::Label(_) => 0.,
        });
        let past = outlines.fold(0., f32::max);
        Self {
            from: [-past, -past],
            width: width + 2. * past,
            height: height + 2. * past,
            pieces,
        }
    }
}

fn draw(primitive: &Primitive, t: Affine, theme: &mermaid::Theme, pieces: &mut Vec<Piece>) {
    let mut shape = Shape::default();
    match primitive {
        Primitive::Group {
            transform,
            children,
        } => {
            let inner = t.then(*transform);
            for child in children {
                draw(child, inner, theme, pieces);
            }
            return;
        }
        Primitive::Text {
            position,
            content,
            anchor,
            style,
        } => {
            let at = t.apply(*position);
            let lines = mermaid::strip_markup(content);
            pieces.push(Piece::Label(Label {
                at: [at.x as f32, at.y as f32],
                anchor: *anchor,
                lines: lines.split('\n').map(str::to_owned).collect(),
                size: style.font_size as f32,
                weight: weight(matches!(style.font_weight, FontWeight::Bold)),
                color: shapes::color(style.fill.unwrap_or(theme.node_text), None),
            }));
            return;
        }
        Primitive::Rect {
            bbox, rx, style, ..
        } => shape.rect(bbox, *rx, t, fill(style), outline(style, theme)),
        Primitive::Circle {
            center,
            radius,
            style,
        } => shape.circle(*center, *radius, t, fill(style), outline(style, theme)),
        Primitive::Ellipse {
            center,
            rx,
            ry,
            style,
        } => shape.ellipse(*center, [*rx, *ry], t, fill(style), outline(style, theme)),
        Primitive::Polygon { points, style } => {
            shape.polygon(points, t, fill(style), outline(style, theme))
        }
        Primitive::Arc {
            center,
            inner_r,
            outer_r,
            start_angle,
            end_angle,
            style,
        } => {
            let segments =
                mermaid::arc_sector_segments(*center, *inner_r, *outer_r, *start_angle, *end_angle);
            shape.path(&segments, t, fill(style), outline(style, theme))
        }
        Primitive::Path {
            segments,
            style,
            marker_start,
            marker_end,
        } => {
            let stroke = line(style, theme);
            shape.path(segments, t, fill(style), stroke.clone());
            let width = style.resolved_stroke_width(theme);
            let ends = [
                marker_start.zip(mermaid::path_start_tangent(segments)),
                marker_end.zip(mermaid::path_end_tangent(segments)),
            ];
            let marked = stroke.map_or(
                shapes::color(style.resolved_stroke(theme), style.opacity),
                |stroke| stroke.color,
            );
            let background = shapes::color(theme.background, None);
            for (marker, (tip, angle)) in ends.into_iter().flatten() {
                let path = mermaid::marker_path(marker, tip, angle, width);
                shape.marker(path, t, marked, background);
            }
        }
    }
    pieces.extend(shape.boxed().map(Piece::Shape));
}

fn fill(style: &mermaid::Style) -> Option<Hsla> {
    style.fill.map(|fill| shapes::color(fill, style.opacity))
}

fn outline(style: &mermaid::Style, theme: &mermaid::Theme) -> Option<Stroke> {
    let (color, width) = style.resolve_stroke_opt(theme)?;
    Some(stroke(style, color, width))
}

fn line(style: &mermaid::Style, theme: &mermaid::Theme) -> Option<Stroke> {
    let filled_alone = style.fill.is_some() && !style.has_explicit_stroke();
    match filled_alone {
        true => None,
        false => Some(stroke(
            style,
            style.resolved_stroke(theme),
            style.resolved_stroke_width(theme),
        )),
    }
}

fn stroke(style: &mermaid::Style, color: mermaid::Color, width: f64) -> Stroke {
    Stroke {
        color: shapes::color(color, style.opacity),
        width,
        dash: style.stroke_dasharray.clone().unwrap_or_default(),
    }
}

fn weight(bold: bool) -> f32 {
    match bold {
        true => 700.,
        false => 400.,
    }
}

#[cfg(test)]
#[path = "layout/tests.rs"]
mod tests;
