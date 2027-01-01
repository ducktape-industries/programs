//! What stands in a box seen from afar. There a frame has more in it than a screen can tell apart, so
//! its plain boxes are the rectangles of a few canvases and no elements of their own, words too low
//! to be read are a bar as long as each line is, a small outline is a spot, and what is smaller than
//! the screen shows is left out. All else is drawn as it is from near, in its place among them.
use super::*;

/// The scale up to which a frame is drawn so.
pub(super) const AFAR: f32 = 0.35;

/// Words set lower than this, in points of the screen, are not read.
const READ: f32 = 3.;

/// An outline that is not longer than this either way shows no shape.
const SPOT: f32 = 6.;

/// A shadow that reaches no further than this is not seen.
const NEAR: f32 = 1.;

/// Anything smaller than this both ways is not seen.
const SPECK: f32 = 0.25;

/// How much of a bar the letters it stands for would cover.
const INK: f32 = 0.45;

/// How much of a spot the lines it stands for would cover.
const LINED: f32 = 0.4;

/// A canvas and the elements over it.
#[derive(Default)]
struct Layer {
    plain: Vec<CanvasCommand>,
    /// The box round what is on the canvas, from its left and top to its right and bottom.
    reach: Option<[f32; 4]>,
    over: Vec<Div>,
    /// Where those elements stand.
    covered: Vec<Rectangle>,
}

/// What stands on one ground, in the order it is drawn.
struct Seen {
    /// Where the ground begins on the canvas.
    from: [f32; 2],
    scale: f32,
    layers: Vec<Layer>,
}

impl Layer {
    fn canvas(&mut self) -> Option<Div> {
        let [left, top, right, bottom] = self.reach?;
        let (left, top) = (left.floor(), top.floor());
        for command in &mut self.plain {
            if let CanvasCommand::Draw {
                shape: CanvasShape::Rectangle { position, .. },
                ..
            } = command
            {
                *position = [position[0] - left, position[1] - top];
            }
        }
        let place = div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px((right - left).ceil()))
            .h(px((bottom - top).ceil()));
        Some(place.child(canvas().size_full().draw(std::mem::take(&mut self.plain))))
    }
}

impl Seen {
    fn layer(&mut self) -> &mut Layer {
        if self.layers.is_empty() {
            self.layers.push(Layer::default());
        }
        let last = self.layers.len() - 1;
        &mut self.layers[last]
    }

    fn element(&mut self, element: Div, area: Rectangle) {
        let layer = self.layer();
        layer.over.push(element);
        layer.covered.push(area);
    }

    /// Draws a rectangle under the elements it does not touch, and over those it does.
    fn rectangle(
        &mut self,
        area: Rectangle,
        radii: [f32; 4],
        fill: Option<Hsla>,
        line: Option<(f32, Hsla)>,
    ) {
        let covered = &self.layer().covered;
        if covered.iter().any(|over| over.intersects(&area)) {
            self.layers.push(Layer::default());
        }
        let scale = self.scale;
        let [x, y, width, height] =
            [area.x, area.y, area.width, area.height].map(|long| long * scale);
        let stroke = line.map(|(width, color)| CanvasStroke {
            width,
            color,
            cap: CanvasLineCap::Butt,
            join: CanvasLineJoin::Miter,
            dash: Vec::new(),
            dash_offset: 0,
        });
        let out = stroke.as_ref().map_or(0., |stroke| stroke.width / 2.);
        let most = width.min(height) / 2.;
        let layer = self.layer();
        let reach = [x - out, y - out, x + width + out, y + height + out];
        layer.reach = Some(layer.reach.map_or(reach, |[left, top, right, bottom]| {
            [
                left.min(reach[0]),
                top.min(reach[1]),
                right.max(reach[2]),
                bottom.max(reach[3]),
            ]
        }));
        layer.plain.push(CanvasCommand::Draw {
            shape: CanvasShape::Rectangle {
                position: [x, y],
                size: [width, height],
                radius: radii.map(|radius| (radius * scale).clamp(0., most)),
            },
            fill,
            even_odd: false,
            stroke,
        });
    }

    fn drawn(self) -> impl Iterator<Item = Div> {
        self.layers
            .into_iter()
            .flat_map(|mut layer| layer.canvas().into_iter().chain(layer.over))
    }
}

/// Whether nothing is left of `area` where all of `shown` of it is seen.
fn is_cut_away(area: Rectangle, shown: Rectangle) -> bool {
    (area.width > 0. && shown.width <= 0.) || (area.height > 0. && shown.height <= 0.)
}

impl Painter<'_> {
    pub(super) fn is_afar(&self) -> bool {
        self.scale <= AFAR && self.is_level && self.blur.is_none()
    }

    /// What stands in `id`, cut by `cuts`, which are told from where that begins.
    pub(super) fn seen_afar(&self, id: NodeId, cuts: &[Cut]) -> impl Iterator<Item = Div> {
        let own = self.drawing.geometry.get_world_transform(&id);
        let mut seen = Seen {
            from: own.map_or([0., 0.], |own| [own.x(), own.y()]),
            scale: self.scale,
            layers: Vec::new(),
        };
        self.within(id, cuts, &mut seen);
        seen.drawn()
    }

    fn within(&self, id: NodeId, cuts: &[Cut], seen: &mut Seen) {
        let (graph, geometry) = (&self.drawing.scene.graph, &self.drawing.geometry);
        let children = graph.get_children(&id).map_or(&[][..], Vec::as_slice);
        let [left, top] = seen.from;
        let placed = |child: &NodeId| {
            let mut placed = geometry.get_world_transform(child)?;
            placed.matrix[0][2] -= left;
            placed.matrix[1][2] -= top;
            Some((*child, placed))
        };
        let mut at = 0;
        for (from, last) in self.masked(children) {
            let run: Vec<_> = children[from..=last].iter().filter_map(placed).collect();
            let Ok(run) = self.print(&run, Part::Masked, cuts) else {
                continue;
            };
            for child in &children[at..from] {
                self.adds(*child, cuts, seen);
            }
            if let Some(run) = run {
                let area = run.area();
                seen.element(self.shown(run, [0., 0.]), area);
            }
            at = last + 1;
        }
        for child in &children[at..] {
            self.adds(*child, cuts, seen);
        }
    }

    /// Adds a node and all in it.
    fn adds(&self, id: NodeId, cuts: &[Cut], seen: &mut Seen) {
        let (scene, geometry) = (&self.drawing.scene, &self.drawing.geometry);
        let Ok(node) = scene.graph.get_node(&id) else {
            return;
        };
        let Some(at) = geometry.get_entry(&id) else {
            return;
        };
        let mut placed = at.absolute_transform;
        let mut bounds = at.absolute_bounding_box;
        if !node.active() || self.hides == Some(id) {
            return;
        }
        let [left, top] = seen.from;
        placed.matrix[0][2] -= left;
        placed.matrix[1][2] -= top;
        bounds.x -= left;
        bounds.y -= top;
        let (shown, _) = cut(bounds, [0.; 4], cuts);
        let children = scene.graph.get_children(&id);
        let is_alone = children.is_none_or(|children| children.is_empty());
        let holds_all = is_alone || matches!(node, Node::Container(rec) if rec.clip);
        let is_speck = is_alone && shown.width.max(shown.height) * self.scale < SPECK;
        if holds_all && (is_cut_away(bounds, shown) || is_speck) {
            return;
        }
        let is_level = placed.rotation().abs() < 1e-5;
        let is_whole = self.drawing.pictured.get(&id) == Some(&Part::Whole);
        let is_plain = is_level && !is_whole && node.effects().and_then(blur).is_none();
        let is_drawn = match node {
            Node::Container(rec) if is_plain && (is_alone || rec.opacity >= 1.) => {
                self.container(id, node, &placed, cuts, seen)
            }
            Node::Rectangle(_) if is_plain => self.container(id, node, &placed, cuts, seen),
            Node::Group(rec) if is_plain && rec.opacity >= 1. => {
                self.within(id, cuts, seen);
                true
            }
            Node::TextSpan(_) | Node::AttributedText(_) if is_plain => {
                self.bars(id, node, &placed, cuts, seen)
            }
            Node::BooleanOperation(_) => false,
            _ => self.spot(node, bounds, cuts, seen),
        };
        if !is_drawn && let Some(element) = self.node(id, &placed, cuts) {
            seen.element(self.cut_to(element, bounds, cuts), shown);
        }
    }

    /// A box and what is in it. One that is more than its colour is an element under those.
    fn container(
        &self,
        id: NodeId,
        node: &Node,
        placed: &AffineTransform,
        cuts: &[Cut],
        seen: &mut Seen,
    ) -> bool {
        let Some((skin, laid)) = Skin::of(node).zip(self.drawing.laid.get(&id)) else {
            return false;
        };
        let area = Rectangle {
            x: placed.x(),
            y: placed.y(),
            width: laid.width,
            height: laid.height,
        };
        let is_own = self.drawing.pictured.get(&id) == Some(&Part::Own);
        let is_small = area.width.max(area.height) * self.scale < SPOT;
        let has_children = { self.drawing.scene.graph.get_children(&id) }
            .is_some_and(|children| !children.is_empty());
        let shows_more = is_own && (sees(node, has_children).is_some() || is_grainy(node));
        let is_otherwise = || {
            let rounding = rounding(area, corners(&skin.radius), cuts);
            !matches!(rounding, Rounding::Near)
        };
        let is_picture = !is_small && (shows_more || is_otherwise());
        if is_picture || !self.plain(&skin, area, cuts, seen) {
            let element = self.box_of(id, area, &skin, cuts);
            seen.element(self.cut_to(element, area, cuts), area);
        }
        match node {
            Node::Container(rec) if rec.clip => {
                let radii = corners(&skin.radius);
                let own = std::iter::once(Cut::of(area, radii));
                let cuts: Vec<Cut> = cuts.iter().copied().chain(own).collect();
                self.within(id, &cuts, seen);
            }
            _ => self.within(id, cuts, seen),
        }
        true
    }

    /// A box that is one colour, or several over each other, with a line round it. Answers whether it
    /// is no more than that.
    fn plain(&self, skin: &Skin<'_>, area: Rectangle, cuts: &[Cut], seen: &mut Seen) -> bool {
        let is_small = area.width.max(area.height) * self.scale < SPOT;
        if skin.traced() {
            return false;
        }
        let casts = self.shadows(skin.effects).iter().any(|shadow| {
            let reach = shadow.blur_radius + shadow.spread_radius.abs();
            let off = shadow.offset.x.abs().max(shadow.offset.y.abs());
            shadow.color.a > 0. && f32::from(reach + off) > NEAR
        });
        let fills = || skin.fills.iter().filter(|paint| paint.visible());
        let is_even = fills().all(|paint| match paint {
            Paint::Solid(_) => true,
            Paint::Image(_) => false,
            _ => is_small,
        });
        let (shown, radii) = cut(area, corners(&skin.radius), cuts);
        let line = layered(skin.strokes);
        let line = line.filter(|_| skin.sides().iter().any(|side| *side > 0.));
        let line_is_cut = line.is_some() && shown != area;
        if !is_even || (casts && !is_small) || (line_is_cut && !is_small) {
            return false;
        }
        let (printed, coverage) = self.footprint(shown);
        let coverage = coverage * skin.opacity * self.faint;
        if coverage == 0. {
            return true;
        }
        if let Some(color) = layered(skin.fills).filter(|color| color.a > 0.) {
            seen.rectangle(printed, radii, Some(color.opacity(coverage)), None);
        }
        let Some(color) = line else {
            return true;
        };
        if is_small {
            seen.rectangle(printed, radii, Some(color.opacity(coverage * LINED)), None);
            return true;
        }
        self.edge(skin, area, radii, color, seen);
        true
    }

    /// The line round a box.
    fn edge(
        &self,
        skin: &Skin<'_>,
        area: Rectangle,
        radii: [f32; 4],
        color: Hsla,
        seen: &mut Seen,
    ) {
        let sides = skin.sides();
        let [top, right, bottom, left] = sides;
        let out = skin.outside();
        let outer = Rectangle {
            x: area.x - left * out,
            y: area.y - top * out,
            width: area.width + (left + right) * out,
            height: area.height + (top + bottom) * out,
        };
        // Of a line in dashes, what lies between them is as much paler all along.
        let dashes = skin.dashes();
        let (drawn, all) = dashes.iter().enumerate().fold((0., 0.), |sum, (at, long)| {
            let drawn = if at % 2 == 0 { *long } else { 0. };
            (sum.0 + drawn, sum.1 + *long)
        });
        let share = if all > 0. { drawn / all } else { 1. };
        let color = color.opacity(skin.opacity * self.faint * share);
        if sides.iter().all(|side| *side == top) {
            let (width, coverage) = ink(top * self.scale);
            let inset = width / 2. / self.scale;
            let middle = Rectangle {
                x: outer.x + inset,
                y: outer.y + inset,
                width: (outer.width - inset * 2.).max(0.),
                height: (outer.height - inset * 2.).max(0.),
            };
            let radii = radii.map(|radius| match radius > 0. {
                true => (radius + top * out - inset).max(0.),
                false => 0.,
            });
            let line = Some((width, color.opacity(coverage)));
            seen.rectangle(middle, radii, None, line);
            return;
        }
        let across = |y: f32, height: f32| Rectangle { y, height, ..outer };
        let down = |x: f32, width: f32| Rectangle { x, width, ..outer };
        let lines = [
            across(outer.y, top),
            down(outer.x + outer.width - right, right),
            across(outer.y + outer.height - bottom, bottom),
            down(outer.x, left),
        ];
        for (line, _) in lines.into_iter().zip(sides).filter(|(_, side)| *side > 0.) {
            let (printed, coverage) = self.footprint(line);
            seen.rectangle(printed, [0.; 4], Some(color.opacity(coverage)), None);
        }
    }

    /// The lines of a text as a bar each, where nobody could read them.
    fn bars(
        &self,
        id: NodeId,
        node: &Node,
        placed: &AffineTransform,
        cuts: &[Cut],
        seen: &mut Seen,
    ) -> bool {
        let Some(set) = Lettering::of(node) else {
            return false;
        };
        let size = set.style.font_size;
        if size * self.scale >= READ {
            return false;
        }
        let Some(color) = one_color(set.fills.iter()) else {
            return true;
        };
        let color = color.opacity(set.opacity * self.faint * INK);
        let mut bar = |area: Rectangle| {
            let (shown, radii) = cut(area, [0.; 4], cuts);
            let (printed, coverage) = self.footprint(shown);
            if coverage > 0. {
                seen.rectangle(printed, radii, Some(color.opacity(coverage)), None);
            }
        };
        if let Node::TextSpan(rec) = node
            && letters::symbol(&set.style.font_family, &rec.text).is_some()
        {
            bar(Rectangle {
                x: placed.x(),
                y: placed.y(),
                width: size,
                height: size,
            });
            return true;
        }
        let Some(lines) = self.drawing.lines(id) else {
            return false;
        };
        let wide = set.width.unwrap_or(lines.size.max_width);
        let across = match set.align {
            TextAlign::Center => 0.5,
            TextAlign::Right => 1.,
            _ => 0.,
        };
        let down = match set.upright {
            TextAlignVertical::Top => 0.,
            TextAlignVertical::Center => 0.5,
            TextAlignVertical::Bottom => 1.,
        };
        let room = set.height.map_or(0., |height| height - lines.size.height);
        let mut top = placed.y() + room * down;
        // As high as a letter that rises no higher than an x.
        let high = size / 2.;
        for (line, long) in lines.long.iter().take(lines.count).enumerate() {
            bar(Rectangle {
                x: placed.x() + (wide - long) * across,
                y: top + (lines.height(line) - high) / 2.,
                width: *long,
                height: high,
            });
            top += lines.height(line);
        }
        true
    }

    /// An outline too small to show its shape, or one that is a straight line across or down.
    fn spot(&self, node: &Node, bounds: Rectangle, cuts: &[Cut], seen: &mut Seen) -> bool {
        let Some(line) = line_of(node) else {
            return false;
        };
        let has_none = |long: f32| long < 0.01;
        let is_straight = has_none(bounds.width) || has_none(bounds.height);
        let is_small = bounds.width.max(bounds.height) * self.scale < SPOT;
        let is_marked = line.markers.iter().any(Mark::has_marker) || sees(node, false).is_some();
        if !is_small && (!is_straight || is_marked || !line.dash.is_empty()) {
            return false;
        }
        let fills = line.fills.into_iter().flat_map(Paints::iter);
        if { fills }.any(|paint| paint.visible() && matches!(paint, Paint::Image(_))) {
            return false;
        }
        let stroke = layered(line.strokes).filter(|_| line.width > 0.);
        let fill = line.fills.and_then(layered);
        let (area, color) = match (is_straight, fill, stroke) {
            (true, _, Some(color)) => {
                let wide = |long: f32| if has_none(long) { line.width } else { long };
                let (width, height) = (wide(bounds.width), wide(bounds.height));
                let area = Rectangle {
                    x: bounds.x - (width - bounds.width) / 2.,
                    y: bounds.y - (height - bounds.height) / 2.,
                    width,
                    height,
                };
                (area, color)
            }
            (false, Some(color), _) => (bounds, color),
            (false, None, Some(color)) => (bounds, color.opacity(LINED)),
            (true, _, None) | (false, None, None) => return true,
        };
        let is_round = matches!(node, Node::Ellipse(_)) && !is_straight;
        let radii = match is_round {
            true => [area.width.min(area.height) / 2.; 4],
            false => [0.; 4],
        };
        let (shown, radii) = cut(area, radii, cuts);
        let (printed, coverage) = self.footprint(shown);
        if coverage > 0. {
            let color = color.opacity(coverage * line.opacity * self.faint);
            seen.rectangle(printed, radii, Some(color), None);
        }
        true
    }

    /// `element`, which stands at `area`, and no more of it than all of `cuts` let through.
    fn cut_to(&self, element: Div, area: Rectangle, cuts: &[Cut]) -> Div {
        const ALL: f32 = 1e6;
        let (shown, _) = cut(area, [0.; 4], cuts);
        if shown == area {
            return element;
        }
        let all = Rectangle {
            x: -ALL,
            y: -ALL,
            width: ALL * 2.,
            height: ALL * 2.,
        };
        let (room, _) = cut(all, [0.; 4], cuts);
        let whole = div()
            .absolute()
            .left(self.long(-room.x))
            .top(self.long(-room.y));
        self.place(room)
            .overflow_hidden()
            .child(whole.child(element))
    }
}
