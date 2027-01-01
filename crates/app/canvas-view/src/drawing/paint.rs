//! What a frame's nodes look like in gpui: a box is a `div`, words are text the app sets in its own
//! faces, an outline is a canvas's path. Every measure is the canvas's own times the scale the
//! frame is shown at. gpui rounds absolute sizes before layout. Only the paragraph's height is
//! absolute: equal shares keep the rounding of each line from moving all the lines below it.
use std::ops::Range;
use std::sync::Arc;

use gpui::{Background, Rgba, linear_color_stop, linear_gradient};
use grida::cg::CGColor;
use grida::cg::fe::{FeBlur, FilterShadowEffect, LayerEffects};
use grida::cg::stroke_width::StrokeWidth;
use grida::cg::types::{
    AttributedString, ImagePaint, ImagePaintFit, Paint, Paints, RectangularCornerRadius,
    StrokeAlign, StrokeCap, StrokeJoin, StrokeMarkerPreset as Mark, TextAlign, TextAlignVertical,
    TextDecorationLine, TextStyleRec,
};
use grida::math2::box_fit::BoxFit;
use grida::math2::rect::Rectangle;
use grida::math2::transform::AffineTransform;
use grida::node::schema::{Node, NodeId, NodeTrait, StrokeStyle};
use grida::painter::compile::build_shape;
use grida_editor::paint_session::gradient::ops::color_at;
use view::motion::{Follows, Motion, Pose, Scroll};
use view::prelude::*;
use view::wire::{
    CanvasCommand, CanvasLineCap, CanvasLineJoin, CanvasSegment, CanvasShape, CanvasStroke,
};
use view::{
    BoxShadow, Div, FontStyle, FontWeight, HighlightStyle, Img, Point, StrikethroughStyle,
    UnderlineStyle,
};

use super::{Laid, gradient, letters, outline};

mod afar;
#[cfg(test)]
mod tests;

/// The thickness gpui can put on the screen, and the fraction covered in ink.
fn ink(points: f32) -> (f32, f32) {
    match points > 0. {
        true => (points.max(1.), points.min(1.)),
        false => (0., 0.),
    }
}

/// How far an outline's corners may reach past its points, in stroke widths.
const REACH: f32 = 2.;

/// A box round whose corners what stands in it is cut, in the space of the node that draws.
#[derive(Clone, Copy)]
struct Cut {
    area: Rectangle,
    radii: [f32; 4],
}

/// A fill is sampled over `shown` in the original box. `printed` is the
/// space it takes on the screen, in the same coordinates, at `coverage`.
struct Fill {
    area: Rectangle,
    shown: Rectangle,
    radii: [f32; 4],
    printed: Rectangle,
    coverage: f32,
}

/// How a box looks.
struct Skin<'a> {
    fills: &'a Paints,
    strokes: &'a Paints,
    width: &'a StrokeWidth,
    style: &'a StrokeStyle,
    radii: [f32; 4],
    effects: &'a LayerEffects,
    opacity: f32,
}

impl<'a> Skin<'a> {
    /// How the box of `node` looks, where all of it is said in the node.
    fn of(node: &'a Node) -> Option<Self> {
        macro_rules! skin {
            ($rec:expr) => {
                Skin {
                    fills: &$rec.fills,
                    strokes: &$rec.strokes,
                    width: &$rec.stroke_width,
                    style: &$rec.stroke_style,
                    radii: corners(&$rec.corner_radius),
                    effects: &$rec.effects,
                    opacity: $rec.opacity,
                }
            };
        }
        Some(match node {
            Node::Container(rec) => skin!(rec),
            Node::Rectangle(rec) => skin!(rec),
            _ => return None,
        })
    }

    /// How wide the line round the box is at its top, right, bottom and left.
    fn sides(&self) -> [f32; 4] {
        match self.width {
            StrokeWidth::None => [0.; 4],
            StrokeWidth::Uniform(width) => [*width; 4],
            StrokeWidth::Rectangular(sides) => [
                sides.stroke_top_width,
                sides.stroke_right_width,
                sides.stroke_bottom_width,
                sides.stroke_left_width,
            ],
        }
    }

    /// The part of that line that stands outside the box.
    fn outside(&self) -> f32 {
        match self.style.stroke_align {
            StrokeAlign::Inside => 0.,
            StrokeAlign::Center => 0.5,
            StrokeAlign::Outside => 1.,
        }
    }

    fn dashes(&self) -> Vec<f32> {
        let dash = self.style.stroke_dash_array.as_ref();
        dash.map(|dash| dash.normalized()).unwrap_or_default()
    }
}

/// How a shape that is no box looks.
struct Line<'a> {
    fills: Option<&'a Paints>,
    strokes: &'a Paints,
    width: f32,
    align: StrokeAlign,
    cap: StrokeCap,
    join: StrokeJoin,
    dash: Vec<f32>,
    markers: [Mark; 2],
    opacity: f32,
}

/// Where a text stands and how it is set.
struct Lettering<'a> {
    width: Option<f32>,
    height: Option<f32>,
    align: TextAlign,
    upright: TextAlignVertical,
    lines: Option<usize>,
    style: &'a TextStyleRec,
    fills: &'a Paints,
    opacity: f32,
}

impl<'a> Lettering<'a> {
    fn of(node: &'a Node) -> Option<Self> {
        Some(match node {
            Node::TextSpan(rec) => Lettering {
                width: rec.width,
                height: rec.height,
                align: rec.text_align,
                upright: rec.text_align_vertical,
                lines: rec.max_lines,
                style: &rec.text_style,
                fills: &rec.fills,
                opacity: rec.opacity,
            },
            Node::AttributedText(rec) => Lettering {
                width: rec.width,
                height: rec.height,
                align: rec.text_align,
                upright: rec.text_align_vertical,
                lines: rec.max_lines,
                style: &rec.default_style,
                fills: &rec.fills,
                opacity: rec.opacity,
            },
            _ => return None,
        })
    }
}

impl Laid {
    /// The frame, `scale` screen pixels to one of the canvas's, without the node `hides` names.
    pub(super) fn paint(&self, scale: f32, hides: Option<&str>) -> Div {
        let painter = Painter {
            drawing: self,
            scale,
            hides: hides.and_then(|name| self.by_name.get(name).copied()),
            blur: None,
            is_level: true,
        };
        let bounds = self.geometry.get_world_bounds(&self.frame);
        let stands = bounds.zip(self.geometry.get_transform(&self.frame));
        let shown = stands.and_then(|(bounds, placed)| {
            let mut placed = placed;
            placed.matrix[0][2] -= bounds.x;
            placed.matrix[1][2] -= bounds.y;
            painter.node(self.frame, &placed, &[])
        });
        let [width, height] = bounds.map_or([0., 0.], |bounds| [bounds.width, bounds.height]);
        div()
            .relative()
            .flex_none()
            .w(painter.long(width))
            .h(painter.long(height))
            .children(shown)
    }
}

impl Laid {
    /// Where and as the text `name` stands in the frame, with what is typed in the place of its own.
    pub(super) fn lettered(&self, name: &str, scale: f32, typed: Typed<'_>) -> Option<Div> {
        let id = self.by_name.get(name)?;
        let node = self.scene.graph.get_node(id).ok()?;
        let placed = self.geometry.get_world_transform(id)?;
        let frame = self.geometry.get_world_bounds(&self.frame)?;
        let painter = Painter {
            drawing: self,
            scale,
            hides: None,
            blur: None,
            is_level: true,
        };
        let at = [placed.x() - frame.x, placed.y() - frame.y];
        painter.text(*id, node, at, Some(typed))
    }
}

/// The words of a text while they are typed, and the field they are typed in.
pub struct Typed<'a> {
    pub words: &'a str,
    pub field: AnyElement,
}

#[derive(Clone, Copy)]
struct Painter<'a> {
    drawing: &'a Laid,
    scale: f32,
    hides: Option<NodeId>,
    /// How far what is drawn melts into what is round it, on the canvas.
    blur: Option<f32>,
    /// Whether nothing round what is drawn is turned.
    is_level: bool,
}

impl Painter<'_> {
    fn long(&self, length: f32) -> Pixels {
        px(length * self.scale)
    }

    /// A node and all in it, `placed` where its own space begins in what it is drawn in.
    fn node(&self, id: NodeId, placed: &AffineTransform, cuts: &[Cut]) -> Option<Div> {
        let node = self.drawing.scene.graph.get_node(&id).ok()?;
        if !node.active() || self.hides == Some(id) {
            return None;
        }
        if let Some(line) = line_of(node) {
            return self.line(node, line, placed);
        }
        let turns = placed.rotation() / std::f32::consts::TAU;
        let is_turned = turns.abs() > 1e-5;
        let painter = Painter {
            blur: self.blur.or(node.effects().and_then(blur)),
            is_level: self.is_level && !is_turned,
            ..*self
        };
        let (at, cuts) = match is_turned {
            true => ([0., 0.], Vec::new()),
            false => ([placed.x(), placed.y()], cuts.to_vec()),
        };
        let laid = self.drawing.laid.get(&id);
        let area = Rectangle {
            x: at[0],
            y: at[1],
            width: laid.map_or(0., |laid| laid.width),
            height: laid.map_or(0., |laid| laid.height),
        };
        let shown = match node {
            Node::Container(rec) => {
                let skin = Skin::of(node)?;
                painter.boxed(area, &skin, &cuts).child(painter.children(
                    id,
                    area,
                    rec.clip.then_some(skin.radii),
                    &cuts,
                ))
            }
            Node::Tray(rec) => {
                let skin = Skin {
                    fills: &rec.fills,
                    strokes: &rec.strokes,
                    width: &rec.stroke_width,
                    style: &rec.stroke_style,
                    radii: corners(&rec.corner_radius),
                    effects: &LayerEffects::new(),
                    opacity: rec.opacity,
                };
                painter
                    .boxed(area, &skin, &cuts)
                    .child(painter.children(id, area, None, &cuts))
            }
            Node::Group(rec) => {
                let place = painter.place(area).opacity(rec.opacity);
                place.child(painter.children(id, area, None, &cuts))
            }
            Node::Rectangle(_) => painter.boxed(area, &Skin::of(node)?, &cuts),
            Node::Image(rec) => painter.boxed(
                area,
                &Skin {
                    fills: &Paints::new([Paint::Image(rec.fill.clone())]),
                    strokes: &rec.strokes,
                    width: &rec.stroke_width,
                    style: &rec.stroke_style,
                    radii: corners(&rec.corner_radius),
                    effects: &rec.effects,
                    opacity: rec.opacity,
                },
                &cuts,
            ),
            Node::TextSpan(_) | Node::AttributedText(_) => painter.text(id, node, at, None)?,
            _ => return None,
        };
        Some(match is_turned {
            true => {
                let at = [self.long(placed.x()), self.long(placed.y())];
                turned(("turned", id).into(), at, turns, shown)
            }
            false => shown,
        })
    }

    /// A text at `at`, with what is typed in the place of its own where somebody types.
    fn text(&self, id: NodeId, node: &Node, at: [f32; 2], typed: Option<Typed<'_>>) -> Option<Div> {
        let (field, typed) = typed
            .map(|typed| (div().child(typed.field), typed.words))
            .unzip();
        let lettering = Lettering::of(node)?;
        let own = match (field, node) {
            (Some(field), _) => field,
            (None, Node::AttributedText(rec)) => {
                let text = &rec.attributed_string;
                let lines = self.drawing.lines(id)?;
                self.rows(&lines, &text.text, |row, range| {
                    row.child(in_parts(text, range))
                })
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
                    return self.lettered(at, &lettering, own, typed);
                }
                let lines = self.drawing.lines(id)?;
                let spaced = letters::spacing(style) != 0.;
                self.rows(&lines, &text, |row, range| {
                    let words = &text[range];
                    match spaced {
                        true => self.spaced(row, words, &lettering),
                        false => row.child(words.to_owned()),
                    }
                })
            }
            _ => return None,
        };
        self.lettered(at, &lettering, own, typed)
    }

    fn rows(
        &self,
        lines: &letters::Lines,
        words: &str,
        fill: impl Fn(Div, Range<usize>) -> Div,
    ) -> Div {
        let high = self.long(lines.high);
        let row = |line| fill(div().line_height(high), lines.range(words, line));
        match lines.count {
            1 => row(0).h(high),
            n => {
                let share = view::relative(1. / n as f32);
                div()
                    .h(self.long(lines.size.height))
                    .children((0..n).map(|line| row(line).h(share)))
            }
        }
    }

    /// Words whose letters stand closer together or further apart than their face sets them, which
    /// gpui does for no text: each letter is one of its own, in the place it was measured to have.
    /// Left to its own width a letter would take whole pixels, and the line would grow long.
    fn spaced(&self, row: Div, words: &str, set: &Lettering<'_>) -> Div {
        let by = self.long(letters::spacing(set.style));
        let letter = |(letter, kern, wide): (char, f32, Option<f32>)| {
            let letter = letter.to_string();
            let place = div().flex_none().whitespace_nowrap().ml(self.long(kern));
            match wide {
                Some(wide) => place.w(self.long(wide)),
                None => place.mr(by),
            }
            .child(letter)
        };
        let row = row
            .flex()
            .children(letters::places(words, set.style).map(letter));
        aligned(row, set.align)
    }

    fn place(&self, area: Rectangle) -> Div {
        div()
            .absolute()
            .left(self.long(area.x))
            .top(self.long(area.y))
            .w(self.long(area.width))
            .h(self.long(area.height))
    }

    /// The nodes in `id`, whose box is `area`. `round` is given where the box cuts them, and how
    /// round it is there.
    fn children(
        &self,
        id: NodeId,
        area: Rectangle,
        round: Option<[f32; 4]>,
        cuts: &[Cut],
    ) -> AnyElement {
        let shifted = cuts.iter().map(|cut| Cut {
            area: Rectangle {
                x: cut.area.x - area.x,
                y: cut.area.y - area.y,
                ..cut.area
            },
            radii: cut.radii,
        });
        let own = round.map(|radii| Cut {
            area: Rectangle {
                x: 0.,
                y: 0.,
                ..area
            },
            radii,
        });
        // gpui itself cuts to a box without round corners, but the blurred edge of one it would cut
        // off sharp.
        let is_afar = self.is_afar();
        let cuts: Vec<Cut> = (shifted.chain(own))
            .filter(|cut| {
                let is_round = cut.radii.iter().any(|radius| *radius > 0.);
                is_afar || self.blur.is_some() || is_round
            })
            .collect();
        let children = self.drawing.scene.graph.get_children(&id);
        let children = children.into_iter().flatten();
        let below = div().absolute().inset_0();
        let below = match round {
            Some(_) if self.blur.is_none() => below.overflow_hidden(),
            _ => below,
        };
        if is_afar {
            let below = below.children(self.seen_afar(id, &cuts));
            return below.into_any_element();
        }
        let geometry = &self.drawing.geometry;
        let below = below.children(
            children.filter_map(|child| self.node(*child, &geometry.get_transform(child)?, &cuts)),
        );
        // With an id the app keeps the drawing of these by itself, so a frame that an edge cuts
        // otherwise at each step of a pan draws no more of itself again than what the edge is in.
        match self.drawing.parts.contains(&id) {
            true => below.id(("within", id)).into_any_element(),
            false => below.into_any_element(),
        }
    }

    fn footprint(&self, area: Rectangle) -> (Rectangle, f32) {
        let (across, x) = ink(area.width * self.scale);
        let (down, y) = ink(area.height * self.scale);
        let coverage = x * y;
        if matches!(coverage, 0. | 1.) {
            return (area, coverage);
        }
        let width = across / self.scale;
        let height = down / self.scale;
        let larger = Rectangle {
            x: area.x + (area.width - width) / 2.,
            y: area.y + (area.height - height) / 2.,
            width,
            height,
        };
        (larger, coverage)
    }

    /// A box with its shadows, its fills and the line round it.
    fn boxed(&self, area: Rectangle, skin: &Skin<'_>, cuts: &[Cut]) -> Div {
        let place = self.place(area).opacity(skin.opacity);
        let (shown, radii) = cut(area, skin.radii, cuts);
        let is_whole = shown == area;
        let shown = Rectangle {
            x: shown.x - area.x,
            y: shown.y - area.y,
            ..shown
        };
        let area = Rectangle {
            x: 0.,
            y: 0.,
            ..area
        };
        let (printed, coverage) = self.footprint(shown);
        if let Some(blur) = self.blur {
            let melted = skin
                .fills
                .iter()
                .filter_map(color_of)
                .map(|color| BoxShadow {
                    color: color.opacity(coverage),
                    offset: Point::default(),
                    blur_radius: self.long(blur),
                    spread_radius: px(0.),
                    inset: false,
                });
            let melted = self.place(printed).shadow(melted.collect());
            return place.child(self.rounded(melted, radii));
        }
        let shadows = self.shadows(skin.effects);
        let place = match shadows.is_empty() {
            true => place,
            false => self.rounded(place, skin.radii).shadow(shadows),
        };
        let mut fills = skin.fills.iter().filter(|paint| paint.visible()).peekable();
        let fills_box = is_whole && coverage == 1.;
        let ground = match fills.peek() {
            Some(first) if fills_box => ground(first, area, shown),
            _ => None,
        };
        let place = match ground {
            Some(ground) => {
                fills.next();
                self.rounded(place, radii).bg(ground)
            }
            None => place,
        };
        let fill = Fill {
            area,
            shown,
            radii,
            printed,
            coverage,
        };
        let layers = fills.filter_map(|paint| self.layer(paint, &fill));
        place
            .children(layers)
            .children(self.stroke(area, radii, skin))
    }

    fn rounded(&self, shown: Div, radii: [f32; 4]) -> Div {
        let [top_left, top_right, bottom_right, bottom_left] =
            radii.map(|radius| self.long(radius));
        shown
            .rounded_tl(top_left)
            .rounded_tr(top_right)
            .rounded_br(bottom_right)
            .rounded_bl(bottom_left)
    }

    fn layer(&self, paint: &Paint, fill: &Fill) -> Option<AnyElement> {
        let Fill {
            area,
            shown,
            radii,
            printed,
            coverage,
        } = *fill;
        if coverage == 0. {
            return None;
        }
        if let Paint::Image(paint) = paint {
            return self.photo(paint, fill);
        }
        if let Some(ground) = ground(paint, area, shown) {
            let place = self.rounded(self.place(printed), radii);
            return Some(place.bg(ground.opacity(coverage)).into_any_element());
        }
        let picture = self.drawing.gradient(paint, area, shown)?;
        Some(
            self.picture(picture, printed, radii)
                .opacity(coverage)
                .into_any_element(),
        )
    }

    fn picture(&self, picture: Arc<Image>, area: Rectangle, radii: [f32; 4]) -> Img {
        let radii = radii.map(|radius| self.long(radius));
        img(picture)
            .absolute()
            .left(self.long(area.x))
            .top(self.long(area.y))
            .w(self.long(area.width))
            .h(self.long(area.height))
            .rounded_tl(radii[0])
            .rounded_tr(radii[1])
            .rounded_br(radii[2])
            .rounded_bl(radii[3])
            .object_fit(ObjectFit::Fill)
    }

    fn photo(&self, paint: &ImagePaint, fill: &Fill) -> Option<AnyElement> {
        let Fill {
            area,
            shown,
            radii,
            printed,
            coverage,
        } = *fill;
        let picture = self.drawing.pictures.get(&paint.image)?;
        let fit = match &paint.fit {
            ImagePaintFit::Fit(BoxFit::Contain) => ObjectFit::Contain,
            ImagePaintFit::Fit(BoxFit::Fill) => ObjectFit::Fill,
            ImagePaintFit::Fit(BoxFit::None) => ObjectFit::None,
            _ => ObjectFit::Cover,
        };
        let whole = Rectangle {
            x: -shown.x,
            y: -shown.y,
            width: area.width.max(printed.width),
            height: area.height.max(printed.height),
        };
        let photo = self.picture(picture, whole, radii);
        let photo = photo.opacity(paint.opacity * coverage).object_fit(fit);
        let part = self.place(printed).overflow_hidden().child(photo);
        Some(part.into_any_element())
    }

    fn stroke(&self, area: Rectangle, radii: [f32; 4], skin: &Skin<'_>) -> Option<Div> {
        let color = seen(skin.strokes).and_then(color_of)?;
        let [top, right, bottom, left] = skin.sides();
        let widest = top.max(right).max(bottom).max(left);
        if widest <= 0. {
            return None;
        }
        let out = skin.outside();
        let radii = radii.map(|radius| match radius > 0. {
            true => radius + widest * out,
            false => 0.,
        });
        let round = Rectangle {
            x: -left * out,
            y: -top * out,
            width: area.width + (left + right) * out,
            height: area.height + (top + bottom) * out,
        };
        let sides = [top, right, bottom, left].map(|side| ink(side * self.scale));
        let dash = skin.dashes();
        let dashed = !dash.is_empty();
        let (round, _) = self.footprint(round);
        let uniform = [right, bottom, left].iter().all(|side| *side == top);
        let hue = seen(skin.strokes)
            .and_then(gradient::hues)
            .filter(|_| !dashed);
        let trace = uniform && (dashed || hue.is_some());
        if trace {
            let (width, alpha) = sides[0];
            let inset = width * 0.5;
            let size = [round.width, round.height].map(|side| (side * self.scale - width).max(0.));
            let limit = size[0].min(size[1]) * 0.5;
            let radius = radii.map(|r| (r * self.scale - inset).clamp(0., limit));
            let stroke = CanvasStroke {
                width,
                color: color.opacity(alpha),
                cap: cap(skin.style.stroke_cap),
                join: join(skin.style.stroke_join),
                dash: dash.iter().map(|n| n * self.scale).collect(),
                dash_offset: 0,
            };
            let shown = canvas().size_full();
            let shown = match hue {
                Some(hue) => {
                    let edge = outline::boxed([inset; 2], size, radius);
                    shown.draw(in_hues(&edge, &stroke, |[x, y]| {
                        let hue = hue([
                            (round.x + x / self.scale) / area.width,
                            (round.y + y / self.scale) / area.height,
                        ]);
                        self::color(hue).opacity(alpha)
                    }))
                }
                None => shown.draw([CanvasCommand::Draw {
                    shape: CanvasShape::Rectangle {
                        position: [inset; 2],
                        size,
                        radius,
                    },
                    fill: None,
                    even_odd: false,
                    stroke: Some(stroke),
                }]),
            };
            return Some(self.place(round).child(shown));
        }
        let layers = sides
            .iter()
            .enumerate()
            .filter_map(|(index, &(_, coverage))| {
                let drawn = sides[..index].iter().any(|side| side.1 == coverage);
                let skip = drawn || coverage == 0.;
                if skip {
                    return None;
                }
                let [top, right, bottom, left] =
                    sides.map(|(width, alpha)| px(if alpha == coverage { width } else { 0. }));
                let line = self
                    .rounded(self.place(round), radii)
                    .border_color(color.opacity(coverage))
                    .border_t(top)
                    .border_r(right)
                    .border_b(bottom)
                    .border_l(left);
                Some(match dashed {
                    true => line.border_dashed(),
                    false => line,
                })
            });
        let mut layers = layers.peekable();
        let first = layers.next()?;
        Some(match layers.peek() {
            None => first,
            Some(_) => div().absolute().inset_0().child(first).children(layers),
        })
    }

    fn shadows(&self, effects: &LayerEffects) -> Vec<BoxShadow> {
        (effects.shadows.iter())
            .map(|effect| {
                let (shadow, inset) = match effect {
                    FilterShadowEffect::DropShadow(shadow) => (shadow, false),
                    FilterShadowEffect::InnerShadow(shadow) => (shadow, true),
                };
                (shadow, inset)
            })
            .filter(|(shadow, _)| shadow.active)
            .map(|(shadow, inset)| BoxShadow {
                color: color(shadow.color),
                offset: Point {
                    x: self.long(shadow.dx),
                    y: self.long(shadow.dy),
                },
                blur_radius: self.long(shadow.blur),
                spread_radius: self.long(shadow.spread),
                inset,
            })
            .collect()
    }

    /// Words in the box Grida sets them in: as wide as they are where it gives no width, and moved
    /// down in it as they are aligned where it gives a height.
    fn lettered(
        &self,
        at: [f32; 2],
        set: &Lettering<'_>,
        words: Div,
        typed: Option<&str>,
    ) -> Option<Div> {
        let color = set.fills.iter().rev().find_map(color_of);
        // Words without a colour are not seen, except by whoever types them.
        let color = color.or_else(|| typed.map(|_| gpui::black()))?;
        let style = set.style;
        if self.blur.is_some_and(|blur| blur > style.font_size / 4.) {
            return None;
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "whoever draws on the canvas chooses how large its words are"
        )]
        let place = div()
            .absolute()
            .left(self.long(at[0]))
            .top(self.long(at[1]))
            .opacity(set.opacity)
            .font_family(SharedString::from(
                letters::face(&style.font_family).to_owned(),
            ))
            .font_weight(FontWeight(style.font_weight.0 as f32))
            .text_size(self.long(style.font_size))
            .text_color(color);
        let place = place.line_height(self.long(letters::line_height(style)));
        let place = match style.font_style_italic {
            true => place.italic(),
            false => place,
        };
        // Words that are measured with no pair moved closer are drawn so.
        let place = match style.font_kerning {
            true => place,
            false => unkerned(place),
        };
        let place = match style
            .text_decoration
            .as_ref()
            .map(|line| line.text_decoration_line)
        {
            Some(TextDecorationLine::Underline) => place.underline(),
            Some(TextDecorationLine::LineThrough) => place.line_through(),
            _ => place,
        };
        let place = match set.align {
            TextAlign::Center => place.text_center(),
            TextAlign::Right => place.text_right(),
            _ => place,
        };
        let words = words.w_full();
        let words = match (typed, set.lines) {
            (None, _) => words.whitespace_nowrap(),
            (Some(_), Some(lines)) => words.line_clamp(lines),
            (Some(_), None) => words,
        };
        let width = set.width.or_else(|| {
            // One letter more than was typed, for the next one.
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

    fn line(&self, node: &Node, line: Line<'_>, placed: &AffineTransform) -> Option<Div> {
        let bounds = Rectangle {
            x: 0.,
            y: 0.,
            width: 0.,
            height: 0.,
        };
        let path = build_shape(node, &bounds).to_path();
        // gpui draws a line half inside its outline and half outside.
        let out = match line.align {
            StrokeAlign::Inside => -0.5,
            StrokeAlign::Center => 0.,
            StrokeAlign::Outside => 0.5,
        };
        let placed = outline::grown(placed, &path, line.width * out);
        let traced = outline::of(&path, &placed, self.scale)?;
        let fills = line.fills.into_iter().flat_map(Paints::iter);
        let fill = fills.rev().find_map(color_of);
        let (width, coverage) = ink(line.width * self.scale);
        let paint = seen(line.strokes).filter(|_| line.width > 0.);
        let hue = paint.and_then(color_of);
        let stroke = hue.map(|color| CanvasStroke {
            color: color.opacity(coverage),
            width,
            cap: cap(line.cap),
            join: join(line.join),
            dash: line.dash.iter().map(|dash| dash * self.scale).collect(),
            dash_offset: 0,
        });
        let invisible = fill.is_none() && stroke.is_none();
        if invisible {
            return None;
        }
        let marked = line.markers.iter().any(Mark::has_marker);
        let reach = match marked {
            true => 3. * 0.85 * 2.,
            false => REACH,
        };
        let reach = stroke.as_ref().map_or(1., |s| 1. + s.width * reach);
        let from = traced.from.map(|edge| (edge - reach).floor());
        let to = traced.to.map(|edge| (edge + reach).ceil());
        let segments = outline::moved(traced.segments, from.map(|edge| -edge));
        let ends = match (marked, &stroke, hue) {
            (true, Some(stroke), Some(color)) => outline::marked(
                &segments,
                line.markers,
                line.width * self.scale,
                stroke,
                color,
            ),
            _ => None,
        };
        let draw = |segments, fill, stroke| CanvasCommand::Draw {
            shape: CanvasShape::Path(segments),
            fill,
            even_odd: path.fill_type() == skia_safe::PathFillType::EvenOdd,
            stroke,
        };
        let hues = paint.and_then(gradient::hues);
        let hues = hues.zip(placed.inverse()).filter(|_| line.dash.is_empty());
        let edge = hues.zip(stroke.as_ref()).map(|((hue, back), stroke)| {
            let bounds = path.bounds();
            in_hues(&segments, stroke, |[x, y]| {
                let at = [(x + from[0]) / self.scale, (y + from[1]) / self.scale];
                let at = gradient::put(&back, at);
                let of_the_box = [
                    (at[0] - bounds.left) / bounds.width().max(f32::MIN_POSITIVE),
                    (at[1] - bounds.top) / bounds.height().max(f32::MIN_POSITIVE),
                ];
                self::color(hue(of_the_box)).opacity(coverage)
            })
        });
        let shown = canvas().size_full();
        let shown = match (ends, edge) {
            (None, Some(edge)) => {
                let ground = fill.map(|color| draw(segments, Some(color), None));
                shown.draw(ground.into_iter().chain(edge))
            }
            (Some(ends), _) => {
                let ground = fill.map(|color| draw(segments, Some(color), None));
                let shaft = stroke.map(|mut stroke| {
                    stroke.cap = CanvasLineCap::Butt;
                    draw(ends.shaft, None, Some(stroke))
                });
                shown.draw(ground.into_iter().chain(shaft).chain(ends.marks))
            }
            (None, None) => shown.draw([draw(segments, fill, stroke)]),
        };
        let place = div()
            .absolute()
            .left(px(from[0]))
            .top(px(from[1]))
            .w(px(to[0] - from[0]))
            .h(px(to[1] - from[1]))
            .opacity(line.opacity);
        Some(place.child(shown))
    }
}

/// The paint a stroke is seen in, the one that lies over the others.
fn seen(strokes: &Paints) -> Option<&Paint> {
    (strokes.iter().rev()).find(|paint| color_of(paint).is_some())
}

/// A line in the colour `hue` gives each place of it, where gpui draws one in one colour alone.
fn in_hues(
    path: &[CanvasSegment],
    stroke: &CanvasStroke,
    hue: impl Fn([f32; 2]) -> Hsla,
) -> Vec<CanvasCommand> {
    /// How far along a line, in screen points, no change of colour is seen.
    const PIECE: f32 = 6.;
    let pieces = outline::pieces(path, PIECE).into_iter();
    let drawn = pieces.map(|(piece, middle)| CanvasCommand::Draw {
        shape: CanvasShape::Path(piece),
        fill: None,
        even_odd: false,
        stroke: Some(CanvasStroke {
            color: hue(middle),
            cap: CanvasLineCap::Butt,
            ..stroke.clone()
        }),
    });
    drawn.collect()
}

/// The motion that holds what it is given to in `pose`, for good.
pub fn posed(pose: Pose) -> Motion {
    Motion {
        follows: Some(Follows {
            pose,
            scroll: Some(Scroll {
                of: None,
                distance: Some(1e9),
                from_pose: true,
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// `shown` turned round the point `at`, where its own space begins: a box of no size stands there and
/// is turned round its middle, which is that point.
pub fn turned(id: ElementId, at: [Pixels; 2], turns: f32, shown: Div) -> Div {
    let pose = Pose {
        rotate_turns: Some(turns),
        ..Default::default()
    };
    let pin = div().id(id).size_0().motion(posed(pose));
    let place = div().absolute().size_0().left(at[0]).top(at[1]);
    place.child(pin.child(shown))
}

/// What a node that is an outline and no box is drawn with.
fn line_of(node: &Node) -> Option<Line<'_>> {
    let dashes = |dash: &Option<grida::cg::stroke_dasharray::StrokeDashArray>| {
        dash.as_ref()
            .map(|dash| dash.normalized())
            .unwrap_or_default()
    };
    macro_rules! styled {
        ($rec:expr, $align:expr) => {
            Line {
                fills: Some(&$rec.fills),
                strokes: &$rec.strokes,
                width: $rec.stroke_width.value_or_zero(),
                align: $align,
                cap: $rec.stroke_style.stroke_cap,
                join: $rec.stroke_style.stroke_join,
                dash: dashes(&$rec.stroke_style.stroke_dash_array),
                markers: [Mark::None; 2],
                opacity: $rec.opacity,
            }
        };
    }
    Some(match node {
        Node::Line(rec) => Line {
            fills: None,
            strokes: &rec.strokes,
            width: rec.stroke_width,
            align: StrokeAlign::Center,
            cap: rec.stroke_cap,
            join: StrokeJoin::Miter,
            dash: dashes(&rec.stroke_dash_array),
            markers: [rec.marker_start_shape, rec.marker_end_shape],
            opacity: rec.opacity,
        },
        Node::Vector(rec) => Line {
            fills: Some(&rec.fills),
            strokes: &rec.strokes,
            width: rec.stroke_width,
            align: StrokeAlign::Center,
            cap: rec.stroke_cap,
            join: rec.stroke_join,
            dash: dashes(&rec.stroke_dash_array),
            markers: [rec.marker_start_shape, rec.marker_end_shape],
            opacity: rec.opacity,
        },
        Node::Path(rec) => styled!(rec, StrokeAlign::Center),
        Node::Polygon(rec) => styled!(rec, rec.stroke_style.stroke_align),
        Node::RegularPolygon(rec) => styled!(rec, rec.stroke_style.stroke_align),
        Node::RegularStarPolygon(rec) => styled!(rec, rec.stroke_style.stroke_align),
        Node::Ellipse(rec) => styled!(rec, rec.stroke_style.stroke_align),
        _ => return None,
    })
}

fn aligned(row: Div, align: TextAlign) -> Div {
    match align {
        TextAlign::Center => row.justify_center(),
        TextAlign::Right => row.justify_end(),
        _ => row,
    }
}

fn cap(value: StrokeCap) -> CanvasLineCap {
    match value {
        StrokeCap::Butt => CanvasLineCap::Butt,
        StrokeCap::Round => CanvasLineCap::Round,
        StrokeCap::Square => CanvasLineCap::Square,
    }
}
fn join(value: StrokeJoin) -> CanvasLineJoin {
    match value {
        StrokeJoin::Miter => CanvasLineJoin::Miter,
        StrokeJoin::Round => CanvasLineJoin::Round,
        StrokeJoin::Bevel => CanvasLineJoin::Bevel,
    }
}

fn corners(radius: &RectangularCornerRadius) -> [f32; 4] {
    [radius.tl.rx, radius.tr.rx, radius.br.rx, radius.bl.rx]
}

/// The part of `area` that stands in every one of `cuts`, and how round its corners are for none to
/// stand out past theirs. gpui cuts what stands in a box to a rectangle alone.
fn cut(area: Rectangle, radii: [f32; 4], cuts: &[Cut]) -> (Rectangle, [f32; 4]) {
    let mut left = area.x;
    let mut top = area.y;
    let mut right = area.x + area.width;
    let mut bottom = area.y + area.height;
    for cut in cuts {
        left = left.max(cut.area.x);
        top = top.max(cut.area.y);
        right = right.min(cut.area.x + cut.area.width);
        bottom = bottom.min(cut.area.y + cut.area.height);
    }
    let mut round = radii;
    for cut in cuts {
        let cut_right = cut.area.x + cut.area.width;
        let cut_bottom = cut.area.y + cut.area.height;
        let from_edges = [
            [left - cut.area.x, top - cut.area.y],
            [cut_right - right, top - cut.area.y],
            [cut_right - right, cut_bottom - bottom],
            [left - cut.area.x, cut_bottom - bottom],
        ];
        for ((round, radius), [across, down]) in round.iter_mut().zip(cut.radii).zip(from_edges) {
            *round = round.max(radius - across.max(down));
        }
    }
    let cut = Rectangle {
        x: left,
        y: top,
        width: (right - left).max(0.),
        height: (bottom - top).max(0.),
    };
    (cut, round)
}

/// The canvas's colour as the screen takes one.
pub fn color(color: CGColor) -> Hsla {
    let part = |byte: u8| f32::from(byte) / 255.;
    Rgba {
        r: part(color.r),
        g: part(color.g),
        b: part(color.b),
        a: part(color.a),
    }
    .into()
}

fn blur(effects: &LayerEffects) -> Option<f32> {
    let blur = effects.blur.as_ref().filter(|blur| blur.active)?;
    Some(match &blur.blur {
        FeBlur::Gaussian(blur) => blur.radius,
        FeBlur::Progressive(blur) => blur.radius.max(blur.radius2),
    })
}

/// The one colour of a paint, for what gpui draws in one alone: a gradient's is the one in its
/// middle.
fn color_of(paint: &Paint) -> Option<Hsla> {
    if !paint.visible() {
        return None;
    }
    let (stops, opacity) = match paint {
        Paint::Solid(solid) => return Some(color(solid.color)),
        Paint::LinearGradient(paint) => (&paint.stops, paint.opacity),
        Paint::RadialGradient(paint) => (&paint.stops, paint.opacity),
        Paint::SweepGradient(paint) => (&paint.stops, paint.opacity),
        Paint::DiamondGradient(paint) => (&paint.stops, paint.opacity),
        Paint::Image(_) => return None,
    };
    Some(color(color_at(stops, 0.5)).opacity(opacity))
}

/// What gpui fills the part `shown` of the box `area` with for `paint`, where it can: a colour, or
/// a line between two.
fn ground(paint: &Paint, area: Rectangle, shown: Rectangle) -> Option<Background> {
    let paint = match paint {
        Paint::LinearGradient(paint) => paint,
        Paint::Solid(_) => return color_of(paint).map(Background::from),
        _ => return None,
    };
    let [first, last] = paint.stops.as_slice() else {
        return None;
    };
    let [[a, c, e], [b, d, f]] = paint.transform.matrix;
    let in_box = |x: f32, y: f32| {
        [
            (a * x + c * y + e) * area.width - shown.x,
            (b * x + d * y + f) * area.height - shown.y,
        ]
    };
    let unit = |edge: f32| (edge + 1.) / 2.;
    let from = in_box(unit(paint.xy1.x()), unit(paint.xy1.y()));
    let to = in_box(unit(paint.xy2.x()), unit(paint.xy2.y()));
    let way = [to[0] - from[0], to[1] - from[1]];
    let long = way[0].hypot(way[1]);
    if long <= 0. {
        return None;
    }
    let way = [way[0] / long, way[1] / long];
    let across = (shown.width * way[0]).abs() + (shown.height * way[1]).abs();
    let middle = [shown.width / 2., shown.height / 2.];
    let at = |point: [f32; 2], along: f32| {
        let point = [point[0] + way[0] * along, point[1] + way[1] * along];
        let from_middle = (point[0] - middle[0]) * way[0] + (point[1] - middle[1]) * way[1];
        from_middle / across + 0.5
    };
    let stop = |stop: &grida::cg::types::GradientStop| {
        let [r, g, b, a]: [f32; 4] = stop.color.into();
        let a = a * paint.opacity;
        linear_color_stop(Rgba { r, g, b, a }, at(from, stop.offset * long))
    };
    let angle = way[0].atan2(-way[1]).to_degrees().rem_euclid(360.);
    Some(linear_gradient(angle, stop(first), stop(last)))
}

fn unkerned(mut place: Div) -> Div {
    let features = vec![("kern".to_owned(), 0)];
    place.style().text.font_features = Some(gpui::FontFeatures(Arc::new(features)));
    place
}

/// Words whose parts are each set in a style of their own.
fn in_parts(words: &AttributedString, range: Range<usize>) -> StyledText {
    let part = |run: &grida::cg::types::StyledTextRun| {
        let start = (run.start as usize).max(range.start);
        let end = (run.end as usize).min(range.end);
        (start < end).then(|| start - range.start..end - range.start)
    };
    let drawn = |run: &grida::cg::types::StyledTextRun| {
        let line = run
            .style
            .text_decoration
            .as_ref()
            .map(|line| line.text_decoration_line);
        let painted = run.fills.iter().flatten().rev().find_map(color_of);
        HighlightStyle {
            color: painted,
            font_weight: Some(FontWeight(run.style.font_weight.0 as f32)),
            font_style: run.style.font_style_italic.then_some(FontStyle::Italic),
            underline: (line == Some(TextDecorationLine::Underline)).then(|| UnderlineStyle {
                thickness: px(1.),
                ..Default::default()
            }),
            strikethrough: (line == Some(TextDecorationLine::LineThrough)).then(|| {
                StrikethroughStyle {
                    thickness: px(1.),
                    ..Default::default()
                }
            }),
            ..Default::default()
        }
    };
    let styles: Vec<(Range<usize>, HighlightStyle)> = words
        .runs
        .iter()
        .filter_map(|run| Some((part(run)?, drawn(run))))
        .collect();
    let faces: Vec<(Range<usize>, SharedString)> = (words.runs.iter())
        .filter_map(|run| {
            let part = part(run)?;
            let face = letters::face(&run.style.font_family).to_owned();
            Some((part, face.into()))
        })
        .collect();
    StyledText::new(words.text[range].to_owned())
        .with_highlights(styles)
        .with_font_family_overrides(faces)
}
