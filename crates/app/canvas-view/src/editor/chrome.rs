//! What is drawn over the canvas while it is edited: what is chosen and its knobs, the outline or
//! gradient being shaped, distances and guides, the grid of pixels and the rulers. Grida says what
//! there is and where on the canvas; here it is given its look, the same size at any zoom.
use grida::math2::transform::AffineTransform;
use grida::math2::vector2::{self, Axis};
use grida_editor::hud::{HudPrim, Role};
use grida_editor::paint_session::gradient::chrome::layout;
use grida_editor::vector::chrome::{self, NodeFrame};
use grida_editor::{measurement, pixel_grid, ruler};
use view::prelude::*;
use view::wire::{
    CanvasCommand, CanvasLineCap, CanvasLineJoin, CanvasSegment, CanvasShape, CanvasStroke,
};

use super::*;
use crate::drawing::turned;

/// How wide the rulers are.
pub const RULER: f32 = 20.;
const TICK: f32 = 6.;
const DOT: f32 = 3.;
/// Half the cross that marks a point.
const POINT: f32 = 4.;
const PILL: f32 = 16.;
const PILL_GAP: f32 = 6.;
const DASH: [f32; 2] = [4., 3.];

/// The pen what lies over the canvas is drawn with, in the paper's own pixels.
struct Pen<'a> {
    theme: &'a Theme,
    view: AffineTransform,
    size: [f32; 2],
    drawn: Vec<CanvasCommand>,
    pills: Vec<AnyElement>,
}

impl Editing {
    pub fn chrome(&mut self, stage: &Stage, theme: &Theme) -> Vec<AnyElement> {
        let mut pen = Pen {
            theme,
            view: stage.view(),
            size: stage.size(),
            drawn: Vec::new(),
            pills: Vec::new(),
        };
        let seen = stage.seen_area();
        let seen = Rectangle::from_xywh(seen.at[0], seen.at[1], seen.size[0], seen.size[1]);
        if let Some(lines) = pixel_grid::plan(self.has_pixel_grid, stage.scale(), &seen) {
            pen.grid(&lines);
        }
        for prim in self.prims(stage) {
            pen.prim(prim);
        }
        if self.has_ruler {
            let guides = self.editor.guides().to_vec();
            let chosen = self.editor.selection().iter();
            let chosen: Vec<_> = chosen
                .filter_map(|id| self.scene().world_bounds(id))
                .collect();
            pen.rulers(stage, &chosen, &guides);
        }
        let drawn = view::canvas().absolute().inset_0().draw(pen.drawn);
        let mut shown = vec![drawn.into_any_element()];
        shown.append(&mut pen.pills);
        shown
    }

    fn prims(&mut self, stage: &Stage) -> Vec<HudPrim> {
        let scene = Scene {
            sheet: &self.sheet,
            document: self.editor.document(),
        };
        match &self.mode {
            EditMode::Vector(mode) => {
                let node = mode.node();
                let network = self.editor.node_vector_network(node);
                let frame = NodeFrame::from(self.editor.node_world_transform(node));
                return (network.into_iter())
                    .flat_map(|network| chrome::build(mode, &network, frame).prims)
                    .collect();
            }
            EditMode::Gradient(session) => {
                let chrome = session.chrome(&self.editor, stage.scale());
                return chrome.map(|chrome| chrome.prims).unwrap_or_default();
            }
            EditMode::None | EditMode::Text { .. } => {}
        }
        self.hud.set_view(stage.view());
        let is_choosing = self.tools.tool() == Tool::Cursor && self.words.is_none();
        let mut prims = self.hud.chrome(&scene).prims;
        if !is_choosing {
            prims.retain(|prim| matches!(prim, HudPrim::Rule { .. }));
            return prims;
        }
        let union = |ids: &[Id]| {
            let boxes = ids.iter().filter_map(|id| scene.world_bounds(id));
            let boxes: Vec<_> = boxes.collect();
            (!boxes.is_empty()).then(|| rect::union(&boxes))
        };
        let hovered = self.hud.hover().cloned();
        let distance = measurement::readout(
            self.held.alt,
            !self.hud.gesture_active(),
            union(self.editor.selection()),
            hovered.and_then(|id| scene.world_bounds(&id)),
        );
        prims.extend(distance.iter().flat_map(measurement::chrome));
        prims.extend(self.interpreter.snap_guides());
        prims.extend(self.interpreter.drop_chrome());
        prims
    }
}

impl Pen<'_> {
    fn on_paper(&self, at: [f32; 2]) -> [f32; 2] {
        vector2::transform(at, &self.view)
    }

    /// The colour and the width of a role's lines.
    fn ink(&self, role: Role) -> (Hsla, f32) {
        let t = self.theme;
        match role {
            Role::Hover | Role::VectorHover => (t.highlight.opacity(0.6), 1.),
            Role::Selection
            | Role::Marquee
            | Role::VectorSelected
            | Role::VectorPreview
            | Role::VectorTangent
            | Role::GradientBadge => (t.highlight, 1.),
            Role::DropTarget | Role::GuideActive => (t.highlight, 2.),
            Role::VectorIdle | Role::GradientTrack => (t.muted, 1.),
            Role::Measurement | Role::Snap => (t.danger, 0.5),
            Role::Guide => (t.danger, 1.),
            Role::GuideHover => (t.danger, 2.),
        }
    }

    fn draw(&mut self, shape: CanvasShape, fill: Option<Hsla>, line: Option<(Hsla, f32, bool)>) {
        let stroke = line.map(|(color, width, is_dashed)| CanvasStroke {
            color,
            width,
            cap: CanvasLineCap::Butt,
            join: CanvasLineJoin::Miter,
            dash: if is_dashed { DASH.to_vec() } else { Vec::new() },
            dash_offset: 0,
        });
        self.drawn.push(CanvasCommand::Draw {
            shape,
            fill,
            even_odd: false,
            stroke,
        });
    }

    fn line(&mut self, from: [f32; 2], to: [f32; 2], ink: (Hsla, f32), is_dashed: bool) {
        let line = Some((ink.0, ink.1, is_dashed));
        self.draw(CanvasShape::Line { from, to }, None, line);
    }

    fn filled(&mut self, at: [f32; 2], size: [f32; 2], color: Hsla) {
        let shape = CanvasShape::Rectangle {
            position: at,
            size,
            radius: [0.; 4],
        };
        self.draw(shape, Some(color), None);
    }

    fn prim(&mut self, prim: HudPrim) {
        let t = self.theme;
        match prim {
            HudPrim::Outline { corners, role } => {
                let ink = self.ink(role);
                let corners = corners.map(|corner| self.on_paper(corner));
                self.outline(corners, ink);
            }
            HudPrim::Knob { anchor, size } => {
                let [x, y] = self.on_paper(anchor);
                let shape = CanvasShape::Rectangle {
                    position: [x - size / 2., y - size / 2.],
                    size: [size, size],
                    radius: [1.; 4],
                };
                self.draw(shape, Some(t.background), Some((t.highlight, 1., false)));
            }
            HudPrim::Region { rect, role } => {
                let (color, width) = self.ink(role);
                let from = self.on_paper([rect.x, rect.y]);
                let to = self.on_paper([rect.x + rect.width, rect.y + rect.height]);
                let shape = CanvasShape::Rectangle {
                    position: from,
                    size: [to[0] - from[0], to[1] - from[1]],
                    radius: [0.; 4],
                };
                let line = Some((color.opacity(0.5), width, false));
                self.draw(shape, Some(color.opacity(0.08)), line);
            }
            HudPrim::Pill { anchor, text, role } => {
                let is_on_it = matches!(role, Role::Measurement | Role::GradientBadge);
                let ground = self.ink(role).0;
                let at = self.on_paper(anchor);
                let down = if is_on_it { -PILL / 2. } else { PILL_GAP };
                self.pill([at[0], at[1] + down], text, ground);
            }
            HudPrim::Line { a, b, dashed, role } => {
                let ink = self.ink(role);
                let (from, to) = (self.on_paper(a), self.on_paper(b));
                self.line(from, to, ink, dashed);
            }
            HudPrim::Point { anchor, role } => {
                let ink = self.ink(role);
                let [x, y] = self.on_paper(anchor);
                self.line([x - POINT, y - POINT], [x + POINT, y + POINT], ink, false);
                self.line([x - POINT, y + POINT], [x + POINT, y - POINT], ink, false);
            }
            HudPrim::Rule { axis, offset, role } => {
                let ink = self.ink(role);
                let [x, y] = self.on_paper([offset, offset]);
                let [width, height] = self.size;
                match axis {
                    Axis::X => self.line([x, 0.], [x, height], ink, false),
                    Axis::Y => self.line([0., y], [width, y], ink, false),
                }
            }
            HudPrim::Curve {
                a,
                b,
                ta,
                tb,
                dashed,
                role,
            } => {
                let (color, width) = self.ink(role);
                let bend =
                    |at: [f32; 2], by: [f32; 2]| self.on_paper([at[0] + by[0], at[1] + by[1]]);
                let path = vec![
                    CanvasSegment::Move(self.on_paper(a)),
                    CanvasSegment::Bezier {
                        a: bend(a, ta),
                        b: bend(b, tb),
                        end: self.on_paper(b),
                    },
                ];
                self.draw(CanvasShape::Path(path), None, Some((color, width, dashed)));
            }
            HudPrim::Dot { anchor, role } => {
                let center = self.on_paper(anchor);
                let shape = CanvasShape::Circle {
                    center,
                    radius: DOT,
                };
                let (fill, ring) = match role {
                    Role::VectorSelected => (t.highlight, t.background),
                    _ => (t.background, t.highlight),
                };
                self.draw(shape, Some(fill), Some((ring, 1., false)));
            }
            HudPrim::GradientHandle { anchor, active } => {
                let shape = CanvasShape::Circle {
                    center: self.on_paper(anchor),
                    radius: layout::HANDLE_RADIUS,
                };
                let ring = match active {
                    true => (t.highlight, 2., false),
                    false => (t.muted, 1., false),
                };
                self.draw(shape, Some(t.background), Some(ring));
            }
            HudPrim::GradientChip {
                anchor,
                toward,
                color,
                selected,
                preview,
            } => self.chip(anchor, toward, color, selected, preview),
        }
    }

    fn outline(&mut self, corners: [[f32; 2]; 4], ink: (Hsla, f32)) {
        let line = Some((ink.0, ink.1, false));
        let [from, right, to, left] = corners;
        let is_upright = (from[1] - right[1]).abs() < 0.01 && (from[0] - left[0]).abs() < 0.01;
        let shape = match is_upright {
            true => CanvasShape::Rectangle {
                position: from,
                size: [to[0] - from[0], to[1] - from[1]],
                radius: [0.; 4],
            },
            false => polygon(&corners),
        };
        self.draw(shape, None, line);
    }

    /// A stop of a gradient: a square of its colour, turned to where it is on the gradient.
    fn chip(
        &mut self,
        anchor: [f32; 2],
        toward: [f32; 2],
        [red, green, blue, alpha]: [u8; 4],
        is_chosen: bool,
        is_preview: bool,
    ) {
        let t = self.theme;
        let part = |byte: u8| f32::from(byte) / 255.;
        let color = Hsla::from(gpui::Rgba {
            r: part(red),
            g: part(green),
            b: part(blue),
            a: part(alpha),
        });
        let [x, y] = self.on_paper(anchor);
        let to = self.on_paper(toward);
        let along = [to[0] - x, to[1] - y];
        let far = along[0].hypot(along[1]);
        // One that lies on the gradient itself points down.
        let [ux, uy] = match far > 0.01 {
            true => [along[0] / far, along[1] / far],
            false => [0., 1.],
        };
        let half = layout::CHIP / 2.;
        let at =
            |forth: f32, aside: f32| [x + ux * forth - uy * aside, y + uy * forth + ux * aside];
        let faded = if is_preview { 0.5 } else { 1. };
        let (ring, width) = match is_chosen {
            true => (t.highlight, 2.),
            false => (t.border_strong, 1.),
        };
        let line = Some((ring.opacity(faded), width, false));
        let body = polygon(&[
            at(-half, -half),
            at(half, -half),
            at(half, -layout::CARET_HALF),
            at(half + layout::CARET_TIP, 0.),
            at(half, layout::CARET_HALF),
            at(half, half),
            at(-half, half),
        ]);
        self.draw(body, Some(t.background.opacity(faded)), line);
        let inner = half - 3.;
        let swatch = polygon(&[
            at(-inner, -inner),
            at(inner, -inner),
            at(inner, inner),
            at(-inner, inner),
        ]);
        self.draw(swatch, Some(color.opacity(faded)), None);
    }

    /// Words on a ground of their own, in the middle over `at`.
    fn pill(&mut self, at: [f32; 2], words: String, ground: Hsla) {
        #[expect(
            clippy::disallowed_methods,
            reason = "a figure of the drawing's own chrome, as large as the mark it stands at"
        )]
        let shown = div()
            .flex_none()
            .h(px(PILL))
            .px(px(6.))
            .bg(ground)
            .text_size(px(10.))
            .line_height(px(PILL))
            .text_color(self.theme.background)
            .whitespace_nowrap()
            .child(words);
        let place = div()
            .absolute()
            .left(px(at[0]))
            .top(px(at[1]))
            .w(px(0.))
            .flex()
            .justify_center();
        self.pills.push(place.child(shown).into_any_element());
    }

    fn grid(&mut self, lines: &pixel_grid::Lines) {
        let ink = (self.theme.muted.opacity(0.15), 1.);
        let [width, height] = self.size;
        for x in &lines.xs {
            let [x, _] = self.on_paper([*x as f32, 0.]);
            self.line([x, 0.], [x, height], ink, false);
        }
        for y in &lines.ys {
            let [_, y] = self.on_paper([0., *y as f32]);
            self.line([0., y], [width, y], ink, false);
        }
    }

    fn rulers(
        &mut self,
        stage: &Stage,
        chosen: &[Rectangle],
        guides: &[grida::math2::snap::canvas::Guide],
    ) {
        for axis in [Axis::Y, Axis::X] {
            let ranges: Vec<[f32; 2]> = (chosen.iter())
                .map(|area| match axis {
                    Axis::X => [area.x, area.x + area.width],
                    Axis::Y => [area.y, area.y + area.height],
                })
                .collect();
            let guides = guides.iter().filter(|guide| guide.axis == axis);
            let guides: Vec<f32> = guides.map(|guide| guide.offset).collect();
            self.ruler(stage, axis, &ranges, &guides);
        }
        let ground = self.theme.background;
        self.filled([0., 0.], [RULER, RULER], ground);
    }

    /// The ruler along `axis`, with where the chosen nodes and the guides are on it.
    fn ruler(&mut self, stage: &Stage, axis: Axis, ranges: &[[f32; 2]], guides: &[f32]) {
        let t = self.theme;
        let along = if axis == Axis::X { 0 } else { 1 };
        let length = self.size[along];
        let offset = self.on_paper([0., 0.])[along];
        let zoom = stage.scale();
        let put = |at: f32, across: f32| match axis {
            Axis::X => [at, across],
            Axis::Y => [across, at],
        };
        self.filled([0., 0.], put(length, RULER), t.background);
        let edge = (t.border, 1.);
        self.line(put(0., RULER - 0.5), put(length, RULER - 0.5), edge, false);
        let is_on_it = |at: f32| (RULER..=length).contains(&at);
        let mut marked = Vec::new();
        for [from, to] in ruler::merge_ranges(ranges) {
            let ends = [from * zoom + offset, to * zoom + offset];
            let (start, end) = (ends[0].max(RULER), ends[1].min(length));
            if end > start {
                self.filled(put(start, 0.), put(end - start, RULER), t.highlight_soft);
            }
            for (at, unit) in ends.into_iter().zip([from, to]) {
                if is_on_it(at) {
                    self.line(put(at, 0.), put(at, RULER), (t.highlight, 1.), false);
                    self.unit(axis, at, unit, t.highlight);
                    marked.push(at);
                }
            }
        }
        for unit in guides {
            let at = unit * zoom + offset;
            if is_on_it(at) {
                self.line(put(at, 0.), put(at, RULER), (t.danger, 1.), false);
                self.unit(axis, at, *unit, t.danger);
                marked.push(at);
            }
        }
        for tick in ruler::ticks(zoom, offset, length) {
            if !is_on_it(tick.px) {
                continue;
            }
            let color = t.muted.opacity(ruler::fade(tick.px, &marked));
            let ink = (color, 1.);
            self.line(put(tick.px, RULER - TICK), put(tick.px, RULER), ink, false);
            self.unit(axis, tick.px, tick.unit, color);
        }
    }

    /// The number beside a mark of a ruler, read along the ruler.
    fn unit(&mut self, axis: Axis, at: f32, unit: f32, color: Hsla) {
        #[expect(
            clippy::disallowed_methods,
            reason = "a figure of the drawing's own chrome, as large as the mark it stands at"
        )]
        let words = div()
            .absolute()
            .left(px(3.))
            .top(px(2.))
            .text_size(px(9.))
            .line_height(px(11.))
            .text_color(color)
            .whitespace_nowrap()
            .child(ruler::label(unit));
        let shown = match axis {
            Axis::X => {
                let place = div().absolute().left(px(at)).top(px(0.)).size_0();
                place.child(words)
            }
            Axis::Y => {
                let id = ElementId::Name(format!("canvas/ruler:{}", self.pills.len()).into());
                turned(id, [px(0.), px(at)], -0.25, div().absolute().child(words))
            }
        };
        self.pills.push(shown.into_any_element());
    }
}

fn polygon(corners: &[[f32; 2]]) -> CanvasShape {
    let begins = corners.first().copied().map(CanvasSegment::Move);
    let goes_on = corners.iter().skip(1).copied().map(CanvasSegment::Line);
    let ends = [CanvasSegment::Close];
    CanvasShape::Path(begins.into_iter().chain(goes_on).chain(ends).collect())
}
