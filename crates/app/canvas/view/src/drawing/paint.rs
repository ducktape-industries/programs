//! What a frame's nodes look like in gpui: a box is a `div`, words are text the app sets in its own
//! faces, an outline is a canvas's path. Every measure is the canvas's own times the scale the
//! frame is shown at. gpui rounds absolute sizes before layout, each by itself, so a box that ends
//! where the one it stands in does is no longer than up to there (`Painter::place`). Only the
//! paragraph's height is absolute: proportional shares keep the rounding of each line from moving all
//! the lines below it.
use std::f32::consts::{FRAC_1_SQRT_2, SQRT_2};
use std::rc::Rc;
use std::sync::Arc;

use gpui::{Background, Rgba, linear_color_stop, linear_gradient};
use grida::cache::geometry::GeometryEntry;
use grida::cg::CGColor;
use grida::cg::fe::{FeBlur, FeLayerBlur, FilterShadowEffect, LayerEffects};
use grida::cg::stroke_width::StrokeWidth;
use grida::cg::types::{
    BlendMode, CornerSmoothing, ImagePaint, ImagePaintFit, Paint, Paints, RectangularCornerRadius,
    StrokeAlign, StrokeCap, StrokeJoin, StrokeMarkerPreset as Mark, TextAlign, TextAlignVertical,
    TextDecorationLine, TextStyleRec,
};
use grida::math2::box_fit::BoxFit;
use grida::math2::rect::Rectangle;
use grida::math2::transform::AffineTransform;
use grida::node::schema::{EllipseNodeRec, Node, NodeId, NodeTrait, StrokeStyle};
use grida::painter::compile::build_shape;
use grida_editor::paint_session::gradient::ops::color_at;
use view::motion::{Follows, Motion, Pose, Scroll};
use view::prelude::*;
use view::wire::{
    CanvasCommand, CanvasLineCap, CanvasLineJoin, CanvasSegment, CanvasShape, CanvasStroke,
};
use view::{BoxShadow, Div, FontStyle, FontWeight, HighlightStyle, Img, Point};

use super::{InSight, Laid, gradient, letters, outline};

mod afar;
mod lens;
mod path;
mod pictured;
mod print;
mod svg;
#[cfg(test)]
mod tests;
mod text;
mod under;

pub use lens::{Lens, lens};
use pictured::is_rounded_off;
pub(super) use pictured::{
    Part, Pictured, can_be_written, is_beyond, is_grainy, is_opaque, is_painted_past,
    is_told_but_for_a_few, loses_corner, loses_cut, masked, mixes_paint, photos, pictured, strokes,
};
pub(super) use print::{Kept, Print, Sight, is_small};
pub(super) use svg::{Reach, Written, is_surface, mix};
pub(super) use text::{Rule, rule};
pub use under::Beneath;
pub(super) use under::{hidden, sees};

/// The thickness gpui can put on the screen, and the fraction covered in ink.
fn ink(points: f32) -> (f32, f32) {
    match points > 0. {
        true => (points.max(1.), points.min(1.)),
        false => (0., 0.),
    }
}

/// How far past an outline's points its canvas reaches at least, in stroke widths.
const REACH: f32 = 2.;

/// A box round whose corners what stands in it is cut, in the space of the node that draws.
#[derive(Clone, Copy)]
pub struct Cut {
    area: Rectangle,
    radii: [f32; 4],
}

impl Cut {
    /// What a box cuts off round its corners, of which gpui lets none reach past the middle of a
    /// side: a pill is asked for with more.
    pub fn of(area: Rectangle, radii: [f32; 4]) -> Self {
        let most = area.width.min(area.height) / 2.;
        let radii = radii.map(|radius| radius.min(most));
        Cut { area, radii }
    }

    /// Its corners as the corners of `shown` lie to them, which stands in it.
    fn corners(&self, shown: Rectangle) -> [Corner; 4] {
        let left = shown.x - self.area.x;
        let top = shown.y - self.area.y;
        let right = self.area.x + self.area.width - (shown.x + shown.width);
        let bottom = self.area.y + self.area.height - (shown.y + shown.height);
        let [top_left, top_right, bottom_right, bottom_left] = self.radii;
        [
            (left, top, top_left),
            (right, top, top_right),
            (right, bottom, bottom_right),
            (left, bottom, bottom_left),
        ]
        .map(|(across, down, radius)| Corner {
            across,
            down,
            radius,
        })
    }
}

/// A round corner of a cut, and how far in from it the corner of a box lies that it may take away.
#[derive(Clone, Copy)]
struct Corner {
    across: f32,
    down: f32,
    radius: f32,
}

impl Corner {
    /// How round the box's own corner takes as much away half way between its sides.
    fn round(&self) -> f32 {
        match self.across == 0. && self.down == 0. {
            true => self.radius,
            false => self.taken([FRAC_1_SQRT_2; 2]) / (SQRT_2 - 1.),
        }
    }

    /// How much of the box it takes away, from the box's own corner on along `slope`, a way into
    /// the box of length 1.
    fn taken(&self, slope: [f32; 2]) -> f32 {
        let middle = [self.radius - self.across, self.radius - self.down];
        if middle.iter().any(|far| *far <= 0.) {
            return 0.;
        }
        let along = middle[0] * slope[0] + middle[1] * slope[1];
        let beyond = middle[0].hypot(middle[1]).powi(2) - self.radius.powi(2);
        if beyond <= 0. {
            return 0.;
        }
        // Past its middle, either way, the corner is over.
        let over = (middle[0] / slope[0]).min(middle[1] / slope[1]);
        let apart = along.powi(2) - beyond;
        match apart > 0. {
            true => over.min(along - apart.sqrt()),
            false => over,
        }
    }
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
    radius: RectangularCornerRadius,
    smoothing: CornerSmoothing,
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
                    radius: $rec.corner_radius,
                    smoothing: $rec.corner_smoothing,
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
    miter: f32,
    dash: Vec<f32>,
    markers: [Mark; 2],
    opacity: f32,
}

impl Line<'_> {
    /// How far past its path any of it is painted, in widths of its own: to the tips of its markers,
    /// of a corner that comes to a point and of an end cut square.
    fn spread(&self) -> f32 {
        if self.markers.iter().any(Mark::has_marker) {
            return 3. * 0.85 * 2.;
        }
        let point = match self.join {
            StrokeJoin::Miter => self.miter,
            _ => 1.,
        };
        let point = point.max(std::f32::consts::SQRT_2);
        match self.align {
            StrokeAlign::Outside => point,
            _ => point / 2.,
        }
    }

    /// The box round all that is painted of the `node` it is of, which stands `at` its place on the
    /// canvas.
    fn reach(&self, node: &Node, at: &GeometryEntry) -> Reach {
        let is_seen = self.strokes.iter().any(Paint::visible);
        // No line on the screen is thinner than a pixel (`ink`).
        let width = if is_seen {
            self.width.max(1. / afar::AFAR)
        } else {
            0.
        };
        match node {
            // A straight one has no corner, and ends where the file has it unless its cap is longer.
            Node::Line(rec) if !self.markers.iter().any(Mark::has_marker) => {
                let along = match self.cap {
                    StrokeCap::Butt => 0.,
                    _ => width / 2.,
                };
                let line = Rectangle {
                    x: -along,
                    y: -width / 2.,
                    width: rec.size.width + 2. * along,
                    height: width,
                };
                Reach::from(line).placed(&at.absolute_transform)
            }
            // How wide such a line gets is only known once it is traced.
            Node::Vector(rec) if rec.stroke_width_profile.is_some() => {
                Reach::from(at.absolute_bounding_box).out(f32::INFINITY)
            }
            _ => Reach::from(at.absolute_bounding_box).out(width * self.spread()),
        }
    }
}

/// Where a text stands and how it is set.
pub(super) struct Lettering<'a> {
    pub(super) width: Option<f32>,
    pub(super) height: Option<f32>,
    pub(super) align: TextAlign,
    pub(super) upright: TextAlignVertical,
    lines: Option<usize>,
    pub(super) style: &'a TextStyleRec,
    fills: &'a Paints,
    opacity: f32,
}

impl<'a> Lettering<'a> {
    pub(super) fn of(node: &'a Node) -> Option<Self> {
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
    /// The frame, `scale` screen pixels to one of the canvas's, without the node `hides` names, where
    /// `seen` of it is seen and it lies on `beneath`.
    pub(super) fn paint(
        &self,
        scale: f32,
        hides: Option<&str>,
        seen: Option<&InSight>,
        beneath: &Beneath,
    ) -> Div {
        let painter = Painter {
            drawing: self,
            scale,
            hides: hides.and_then(|name| self.by_name.get(name).copied()),
            seen,
            blur: None,
            faint: 1.,
            is_level: true,
            room: ENDLESS,
            beneath,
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
            seen: None,
            blur: None,
            faint: 1.,
            is_level: true,
            room: ENDLESS,
            beneath: &Beneath::default(),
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
    /// What is seen of where the frame is laid out, if that matters to its pictures.
    seen: Option<&'a InSight>,
    /// How far what is drawn melts into what is round it, on the canvas.
    blur: Option<f32>,
    /// How much is seen of any paint for what it stands in.
    faint: f32,
    /// What the frame lies on.
    beneath: &'a Beneath,
    /// Whether nothing round what is drawn is turned.
    is_level: bool,
    /// How wide and high the box is that what is drawn stands in, if that matters to where it ends.
    room: [f32; 2],
}

/// By how many screen pixels the place of a box, its length and the length of the one it stands in can
/// be off together, as the app rounds each to whole pixels by itself.
const OFF: Pixels = px(1.5);

/// The same on the canvas, from as far as a box of the app's is drawn for a node.
const OFF_AFAR: f32 = 1.5 / afar::AFAR;

/// The room of what is held to no end.
const ENDLESS: [f32; 2] = [f32::INFINITY; 2];

impl Painter<'_> {
    fn long(&self, length: f32) -> Pixels {
        px(length * self.scale)
    }

    /// The same for what stands in the box over `area`.
    fn inside(&self, area: Rectangle) -> Self {
        Painter {
            room: [area.width, area.height],
            ..*self
        }
    }

    /// A node and all in it, `placed` where its own space begins in what it is drawn in.
    fn node(&self, id: NodeId, placed: &AffineTransform, cuts: &[Cut]) -> Option<Div> {
        let node = self.drawing.scene.graph.get_node(&id).ok()?;
        if !node.active() || self.hides == Some(id) {
            return None;
        }
        let is_a_box = line_of(node).is_none() && Lettering::of(node).is_none();
        let turns = placed.rotation() / std::f32::consts::TAU;
        let is_turned = turns.abs() > 1e-5;
        let whole = self.drawing.pictured.get(&id) == Some(&Part::Whole)
            || (!cuts.is_empty() && (!is_a_box || is_turned) && {
                let lines = self.drawing.lines(id);
                let layout = &self.drawing.layout;
                loses_corner(layout, (id, node), lines.as_deref(), placed, cuts)
            });
        if whole && let Ok(print) = self.print(&[(id, *placed)], Part::Whole, cuts) {
            return print.map(|print| {
                let rest = self.rest((id, node), placed, print.rest());
                self.shown(print, [0., 0.]).children(rest)
            });
        }
        if let Some(line) = line_of(node) {
            let path = self.shape(id, node)?;
            let profile = path::profile(node, &path);
            let opacity = line.opacity * self.faint;
            return self
                .line(&path, line, placed, profile.as_ref())
                .map(|shown| shown.opacity(opacity));
        }
        let painter = Painter {
            blur: self.blur.or(node.effects().and_then(blur)),
            is_level: self.is_level && !is_turned,
            // What is turned stands on a point.
            room: if is_turned { ENDLESS } else { self.room },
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
            Node::Container(_) | Node::Tray(_) => with_skin(node, |skin| {
                let own = painter.box_of(id, area, skin, &cuts);
                let cuts_off = matches!(node, Node::Container(rec) if rec.clip);
                let round = cuts_off.then_some(corners(&skin.radius));
                let below = painter.faded(skin.opacity).children(id, area, round, &cuts);
                // What stands in it is as faint by itself, and not by standing in this.
                match skin.opacity * painter.faint < 1. {
                    true => painter.place(area).child(own.inset_0()).child(below),
                    false => own.child(below),
                }
            })?,
            Node::Group(rec) => {
                let painter = painter.faded(rec.opacity);
                let place = painter.place(area);
                place.child(painter.children(id, area, None, &cuts))
            }
            Node::Rectangle(_) | Node::Image(_) | Node::Ellipse(_) => {
                with_skin(node, |skin| painter.box_of(id, area, skin, &cuts))?
            }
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

    /// The same in something as faint as `opacity`.
    fn faded(&self, opacity: f32) -> Self {
        Painter {
            faint: self.faint * opacity,
            ..*self
        }
    }

    /// A box over `area` of the one it stands in. Where it ends about where that one does, it is as
    /// long as the app makes it and no longer than up to that end: what is in a box on the canvas is
    /// in it on the screen too, whether or not that box cuts.
    fn place(&self, area: Rectangle) -> Div {
        // What is shorter than the app can be off could be left with no length.
        let held = |from: f32, long: f32, room: f32| {
            let to = self.long(room - from - long);
            (to.abs() < OFF && self.long(long) >= OFF).then_some(to)
        };
        let [wide, high] = [area.width, area.height].map(|long| self.long(long));
        let place = div()
            .absolute()
            .left(self.long(area.x))
            .top(self.long(area.y));
        let place = match held(area.x, area.width, self.room[0]) {
            Some(to) => place.right(to).max_w(wide),
            None => place.w(wide),
        };
        match held(area.y, area.height, self.room[1]) {
            Some(to) => place.bottom(to).max_h(high),
            None => place.h(high),
        }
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
        let here = Rectangle {
            x: 0.,
            y: 0.,
            ..area
        };
        let own = round.map(|radii| Cut::of(here, radii));
        // gpui itself cuts to a box without round corners, but the blurred edge of one it would cut
        // off sharp.
        let is_afar = self.is_afar();
        let cuts: Vec<Cut> = (shifted.chain(own))
            .filter(|cut| {
                let is_round = cut.radii.iter().any(|radius| *radius > 0.);
                is_afar || self.blur.is_some() || is_round
            })
            .collect();
        let below = div().absolute().inset_0();
        // What an edge cuts the app draws again at each step of a pan, and in a box that cuts, all
        // that is larger than the strip of it in sight. So one that takes nothing away cuts nothing.
        let is_cut =
            round.is_some() && self.blur.is_none() && (is_afar || self.drawing.is_painted_past(id));
        let below = match is_cut {
            true => below.overflow_hidden(),
            false => below,
        };
        if is_afar {
            // These stand by what is asked of the whole box, and that box cuts.
            let free = Painter {
                room: ENDLESS,
                ..*self
            };
            let below = below.children(free.seen_afar(id, &cuts));
            return below.into_any_element();
        }
        let inside = self.inside(area);
        let geometry = &self.drawing.geometry;
        let children = self.drawing.scene.graph.get_children(&id);
        let children = children.map_or(&[][..], Vec::as_slice);
        let placed = |child: &NodeId| Some((*child, geometry.get_transform(child)?));
        let mut masked = self.masked(children).into_iter().peekable();
        let mut drawn = Vec::new();
        let mut at = 0;
        while let Some(child) = children.get(at) {
            if let Some((_, last)) = masked.next_if(|(from, _)| *from == at) {
                let run: Vec<_> = children[at..=last].iter().filter_map(placed).collect();
                if let Ok(run) = self.print(&run, Part::Masked, &cuts) {
                    drawn.extend(run.map(|run| self.shown(run, [0., 0.])));
                    at = last + 1;
                    continue;
                }
            }
            let node = placed(child).and_then(|(child, at)| inside.node(child, &at, &cuts));
            drawn.extend(node);
            at += 1;
        }
        let below = below.children(drawn);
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

    /// The box of a node, which may be a picture by itself.
    fn box_of(&self, id: NodeId, area: Rectangle, skin: &Skin<'_>, cuts: &[Cut]) -> Div {
        // Only the box's own print. Children may reach the window and another picture may still
        // see this box underneath it. A blur around it can carry its colour past its edges.
        if self.is_level
            && self.blur.is_none()
            && self.scale > afar::AFAR
            && self.seen.is_some_and(|seen| seen.away.contains(&id))
        {
            return self.place(area);
        }
        let is_stretched = |paint: &Paint| {
            !matches!(paint, Paint::Solid(_) | Paint::Image(_)) && !gradient::is_plain(paint)
        };
        let mut fills = skin.fills.iter().filter(|paint| paint.visible());
        let mut own = self.drawing.pictured.get(&id) == Some(&Part::Own)
            || (fills.any(is_stretched) && is_rounded_off(area, cuts));
        let rounding = rounding(area, corners(&skin.radius), cuts);
        if !own && self.blur.is_none() && !matches!(rounding, Rounding::Near) {
            if let Rounding::Of(round) = rounding
                && let Some(shown) = self.cut_box(area, skin, cuts, round)
            {
                return shown;
            }
            own = true;
        }
        let at = AffineTransform::new(area.x, area.y, 0.);
        let print = own.then(|| self.print(&[(id, at)], Part::Own, cuts));
        match print {
            Some(Ok(print)) => {
                let print = print.map(|print| self.shown(print, [area.x, area.y]));
                self.place(area).children(print)
            }
            _ => self.boxed(area, skin, cuts),
        }
    }

    /// A box of whose corners only those of `round` are to be seen, which is itself or one of `cuts`:
    /// gpui cuts what stands in a box to a rectangle, so it is that one in such a box.
    fn cut_box(&self, area: Rectangle, skin: &Skin<'_>, cuts: &[Cut], round: Cut) -> Option<Div> {
        let is_lined = !skin.strokes.is_empty() && skin.sides().iter().any(|side| *side > 0.);
        let stands_out = !self.shadows(skin.effects).is_empty() || is_lined && skin.outside() > 0.;
        if stands_out {
            return None;
        }
        let (shown, _) = cut(area, [0.; 4], cuts);
        let from = |to: Rectangle, at: Rectangle| Rectangle {
            x: at.x - to.x,
            y: at.y - to.y,
            ..at
        };
        let (window, within) = if round.area == area {
            let within = self.inside(shown).boxed(from(shown, area), skin, &[]);
            (shown, within)
        } else {
            if is_lined || !solid_stack(skin.fills) {
                return None;
            }
            let (printed, coverage) = self.footprint(shown);
            let disc = self.inside(printed).place(from(printed, round.area));
            let disc = self.rounded(disc, round.radii);
            let color = layered(skin.fills);
            let color = color.map(|color| color.opacity(coverage * skin.opacity * self.faint));
            (printed, disc.when_some(color, |disc, color| disc.bg(color)))
        };
        let window = self.inside(area).place(from(area, window));
        let window = window.overflow_hidden();
        Some(self.place(area).child(window.child(within)))
    }

    /// A box with its shadows, its fills and the line round it.
    fn boxed(&self, area: Rectangle, skin: &Skin<'_>, cuts: &[Cut]) -> Div {
        let place = self.place(area).opacity(skin.opacity * self.faint);
        let inside = self.inside(area);
        let own = corners(&skin.radius);
        let (shown, radii) = cut(area, own, cuts);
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
            let melted = inside.place(printed).shadow(melted.collect());
            return place.child(self.rounded(melted, radii));
        }
        let shadows = self.shadows(skin.effects);
        let place = match shadows.is_empty() {
            true => place,
            false => self.rounded(place, corners(&skin.radius)).shadow(shadows),
        };
        let special = is_whole && radii == own && coverage > 0. && skin.traced();
        if special {
            return inside.traced_box(place, area, skin);
        }
        let many_colors = skin.fills.len() > 1 && solid_stack(skin.fills);
        if let Some(color) = many_colors.then(|| layered(skin.fills)).flatten() {
            let fill = self
                .rounded(inside.place(printed), radii)
                .bg(color.opacity(coverage));
            return place.child(fill).children(inside.stroke(area, radii, skin));
        }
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
        let layers = fills.filter_map(|paint| inside.layer(paint, &fill));
        place
            .children(layers)
            .children(inside.stroke(area, radii, skin))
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
        // The screen mixes the outermost points of a picture with what lies beside it in the
        // app's memory, so the box shows none of them.
        let points = f32::from(gradient::side(paint)) - 2.;
        let wider = |area: Rectangle| Rectangle {
            x: area.x - area.width / points,
            y: area.y - area.height / points,
            width: area.width * (1. + 2. / points),
            height: area.height * (1. + 2. / points),
        };
        let picture = self.drawing.gradient(paint, area, wider(shown))?;
        let whole = Rectangle {
            x: 0.,
            y: 0.,
            ..printed
        };
        let picture = self.picture(picture, wider(whole), [0.; 4]);
        let part = self.place(printed).overflow_hidden();
        Some(part.child(picture.opacity(coverage)).into_any_element())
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
        let color = layered(skin.strokes)?;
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
        if uniform && dashed {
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
            let shown = canvas().size_full().draw([CanvasCommand::Draw {
                shape: CanvasShape::Rectangle {
                    position: [inset; 2],
                    size,
                    radius,
                },
                fill: None,
                even_odd: false,
                stroke: Some(stroke),
            }]);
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
}

fn solid_stack(paints: &Paints) -> bool {
    paints
        .iter()
        .filter(|p| p.visible())
        .all(|p| matches!(p, Paint::Solid(_)))
}

pub(super) fn shaped(r: RectangularCornerRadius, smoothing: CornerSmoothing) -> bool {
    !smoothing.is_zero() || [r.tl, r.tr, r.br, r.bl].iter().any(|r| r.rx != r.ry)
}

fn layered(paints: &Paints) -> Option<Hsla> {
    paints.iter().filter_map(color_of).reduce(over)
}

/// The one colour of letters that are no picture. Of a photo alone it is a grey that is seen on a
/// light ground and on a dark one: letters in it say more than none.
fn one_color<'p>(paints: impl Iterator<Item = &'p Paint> + Clone) -> Option<Hsla> {
    let photos = paints.clone().filter_map(|paint| match paint {
        Paint::Image(photo) if paint.visible() => Some(gpui::hsla(0., 0., 0.5, photo.opacity)),
        _ => None,
    });
    { paints.filter_map(color_of).reduce(over) }.or_else(|| photos.reduce(over))
}

fn over(under: Hsla, top: Hsla) -> Hsla {
    let (under, top) = (under.to_rgb(), top.to_rgb());
    let visible = under.a * (1. - top.a);
    let a = visible + top.a;
    if a == 0. {
        return top.into();
    }
    let mix = |back, front| (back * visible + front * top.a) / a;
    Rgba {
        r: mix(under.r, top.r),
        g: mix(under.g, top.g),
        b: mix(under.b, top.b),
        a,
    }
    .into()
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

/// Whether a round shape is a box with round corners, as gpui cuts a photo and a line between two
/// colours to one and to no other outline. One colour stays an outline.
fn is_a_disc(rec: &EllipseNodeRec) -> bool {
    let is_round = (rec.size.width - rec.size.height).abs() < 0.01;
    let is_full = rec.inner_radius.is_none_or(|radius| radius <= 0.)
        && rec.angle.is_none_or(|angle| angle.abs() >= 360.)
        && rec.corner_radius.is_none_or(|radius| radius <= 0.);
    let is_dashed = rec.stroke_style.stroke_dash_array.is_some();
    is_round && is_full && !is_dashed && !solid_stack(&rec.fills)
}

/// Whether gpui draws the node as a box.
pub(super) fn is_a_box(node: &Node) -> bool {
    match node {
        Node::Container(_) | Node::Rectangle(_) | Node::Image(_) | Node::Tray(_) => true,
        Node::Ellipse(rec) => is_a_disc(rec),
        _ => false,
    }
}

/// What a box, or what is drawn as one, looks like.
fn with_skin<R>(node: &Node, then: impl FnOnce(&Skin<'_>) -> R) -> Option<R> {
    let none = LayerEffects::new();
    Some(match node {
        Node::Container(_) | Node::Rectangle(_) => then(&Skin::of(node)?),
        Node::Tray(rec) => then(&Skin {
            fills: &rec.fills,
            strokes: &rec.strokes,
            width: &rec.stroke_width,
            style: &rec.stroke_style,
            radius: rec.corner_radius,
            smoothing: rec.corner_smoothing,
            effects: &none,
            opacity: rec.opacity,
        }),
        Node::Image(rec) => then(&Skin {
            fills: &Paints::new([Paint::Image(rec.fill.clone())]),
            strokes: &rec.strokes,
            width: &rec.stroke_width,
            style: &rec.stroke_style,
            radius: rec.corner_radius,
            smoothing: rec.corner_smoothing,
            effects: &rec.effects,
            opacity: rec.opacity,
        }),
        Node::Ellipse(rec) if is_a_disc(rec) => then(&Skin {
            fills: &rec.fills,
            strokes: &rec.strokes,
            width: &StrokeWidth::Uniform(rec.stroke_width.value_or_zero()),
            style: &rec.stroke_style,
            radius: RectangularCornerRadius::circular(rec.size.width / 2.),
            smoothing: CornerSmoothing::default(),
            effects: &rec.effects,
            opacity: rec.opacity,
        }),
        _ => return None,
    })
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
                miter: $rec.stroke_style.stroke_miter_limit.value(),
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
            miter: rec.stroke_miter_limit.value(),
            dash: dashes(&rec.stroke_dash_array),
            markers: [rec.marker_start_shape, rec.marker_end_shape],
            opacity: rec.opacity,
        },
        Node::Vector(rec) => Line {
            fills: Some(&rec.fills),
            strokes: &rec.strokes,
            width: rec.stroke_width,
            align: rec.stroke_align,
            cap: rec.stroke_cap,
            join: rec.stroke_join,
            miter: rec.stroke_miter_limit.value(),
            dash: dashes(&rec.stroke_dash_array),
            markers: [rec.marker_start_shape, rec.marker_end_shape],
            opacity: rec.opacity,
        },
        Node::Path(rec) => styled!(rec, rec.stroke_style.stroke_align),
        Node::BooleanOperation(rec) => styled!(rec, rec.stroke_style.stroke_align),
        Node::Polygon(rec) => styled!(rec, rec.stroke_style.stroke_align),
        Node::RegularPolygon(rec) => styled!(rec, rec.stroke_style.stroke_align),
        Node::RegularStarPolygon(rec) => styled!(rec, rec.stroke_style.stroke_align),
        Node::Ellipse(rec) if !is_a_disc(rec) => styled!(rec, rec.stroke_style.stroke_align),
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

pub fn corners(radius: &RectangularCornerRadius) -> [f32; 4] {
    [radius.tl.rx, radius.tr.rx, radius.br.rx, radius.bl.rx]
}

/// The part of `area` that stands in every one of `cuts`, and how round its corners are for none to
/// stand out past theirs, as near as gpui's own corners come to it: quarters of a circle that begin
/// where its sides meet. Where that is not near enough is for `rounding` to say.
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
    let shown = Rectangle {
        x: left,
        y: top,
        width: (right - left).max(0.),
        height: (bottom - top).max(0.),
    };
    let own = match shown == area {
        true => Cut { area, radii },
        false => Cut::of(area, radii),
    };
    let mut round = [0_f32; 4];
    for cut in cuts.iter().chain([&own]) {
        for (round, corner) in round.iter_mut().zip(cut.corners(shown)) {
            *round = round.max(corner.round());
        }
    }
    (shown, round)
}

/// Which round corners there are on what `cuts` leave of a box.
#[derive(Clone, Copy)]
enum Rounding {
    /// Those `cut` says, or so near them that nobody sees it.
    Near,
    /// Those of this one of them, or of the box itself, where the rest is cut straight: a line
    /// across a round picture ends in a slant, and a disc that stands out past its frame in a sharp
    /// corner.
    Of(Cut),
    /// Of several, none of which has all.
    Mixed,
}

fn rounding(area: Rectangle, radii: [f32; 4], cuts: &[Cut]) -> Rounding {
    /// By how much a corner may be off.
    const NEAR: f32 = 0.15;
    /// Ways into a box from its corner, of length 1.
    const STEEP: [[f32; 2]; 3] = [[0.894, 0.447], [FRAC_1_SQRT_2; 2], [0.447, 0.894]];
    let (shown, round) = cut(area, radii, cuts);
    if cuts.is_empty() || shown.width <= 0. || shown.height <= 0. {
        return Rounding::Near;
    }
    let taken = |cut: &Cut| {
        let corners = cut.corners(shown);
        let along = |corner: Corner| STEEP.map(|slope| corner.taken(slope));
        corners.map(along)
    };
    let own = Cut::of(area, radii);
    let each = cuts.iter().chain([&own]);
    let mut all = [[0_f32; 3]; 4];
    for cut in each.clone() {
        for (all, cut) in { all.iter_mut().flatten() }.zip(taken(cut).as_flattened()) {
            *all = all.max(*cut);
        }
    }
    let is_all = |cut: &Cut| {
        let taken = taken(cut);
        let mut pairs = all.as_flattened().iter().zip(taken.as_flattened());
        pairs.all(|(all, cut)| (all - cut).abs() <= NEAR)
    };
    if is_all(&Cut::of(shown, round)) {
        return Rounding::Near;
    }
    { each.copied() }
        .find(is_all)
        .map_or(Rounding::Mixed, Rounding::Of)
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
        Paint::LinearGradient(line) if gradient::is_plain(paint) => line,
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
