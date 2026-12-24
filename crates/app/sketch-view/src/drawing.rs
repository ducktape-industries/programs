//! Paint a board as tldraw does: every shape on one canvas in layer order, the text above it, then
//! hover, selection and the gesture. Input and paint share the camera and the shape geometry.
use crate::{
    scene::{between, middle, minus},
    *,
};
use design::{fonts, ink as sizes, spacing};
use sketch_contract::{Color, Dash, Font, Object, Shade};
use view::wire::{
    CanvasCommand as Draw, CanvasLineCap as Cap, CanvasLineJoin as Join, CanvasSegment as Seg,
    CanvasShape as Shape, CanvasStroke as Stroke,
};

type XY = [f32; 2];

pub fn ink(t: &Theme, c: Color) -> Hsla {
    let inks = if t.dark { sizes::DARK } else { sizes::LIGHT };
    let [r, g, b, a] = inks[c as usize];
    let mut rgba = view::rgb(0);
    (rgba.r, rgba.g, rgba.b, rgba.a) = (r, g, b, a);
    Hsla::from(rgba)
}
fn faded(mut c: Hsla, a: f32) -> Hsla {
    c.a = a;
    c
}
fn step(obj: &Object, field: Field) -> usize {
    match obj.value(field) {
        Some(Value::Weight(n) | Value::Size(n)) => (*n as usize).clamp(1, 4) - 1,
        _ => 0,
    }
}
pub fn stroke_width(obj: &Object) -> f32 {
    sizes::STROKE[step(obj, Field::Weight)] as f32
}
pub fn text_size(obj: &Object) -> f32 {
    sizes::TEXT[step(obj, Field::Size)] as f32
}
fn color(obj: &Object) -> Color {
    match obj.value(Field::Color) {
        Some(Value::Color(c)) => *c,
        _ => Color::Ink,
    }
}
fn stroke(ink: Hsla, width: f32, dash: Dash) -> Stroke {
    let dash = match dash {
        Dash::Dashed => vec![width * 2., width * 2.],
        Dash::Dotted => vec![width * 0.25, width * 2.],
        Dash::Draw | Dash::Solid => vec![],
    };
    Stroke {
        color: ink,
        width,
        cap: Cap::Round,
        join: Join::Round,
        dash,
        dash_offset: 0,
    }
}
fn draw(shape: Shape, stroke: Option<Stroke>, fill: Option<Hsla>) -> Draw {
    Draw::Draw {
        shape,
        fill,
        even_odd: false,
        stroke,
    }
}
fn add(a: XY, b: XY) -> XY {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: XY, b: XY) -> XY {
    [a[0] - b[0], a[1] - b[1]]
}
fn times(a: XY, k: f32) -> XY {
    [a[0] * k, a[1] * k]
}
fn length(a: XY) -> f32 {
    a[0].hypot(a[1])
}

#[derive(Clone, Copy)]
pub struct Turn {
    center: XY,
    cos: f32,
    sin: f32,
    pub radians: f32,
}
impl Turn {
    pub fn of(lo: XY, hi: XY, millidegrees: i32) -> Self {
        let radians = (millidegrees as f32 / 1000.).to_radians();
        Self {
            center: [lo[0].midpoint(hi[0]), lo[1].midpoint(hi[1])],
            cos: radians.cos(),
            sin: radians.sin(),
            radians,
        }
    }
    pub fn at(&self, p: XY) -> XY {
        let [x, y] = sub(p, self.center);
        add(
            self.center,
            [x * self.cos - y * self.sin, x * self.sin + y * self.cos],
        )
    }
}

fn wobble(seed: &mut u64, amount: f32) -> f32 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    ((*seed >> 40) as f32 / (1u64 << 24) as f32 * 2. - 1.) * amount
}
fn sketched(corners: &[XY], amount: f32, mut seed: u64, close: bool) -> Shape {
    let points: Vec<XY> = corners
        .iter()
        .map(|&p| add(p, [wobble(&mut seed, amount), wobble(&mut seed, amount)]))
        .collect();
    let Some(&first) = points.first() else {
        return Shape::Path(vec![]);
    };
    let mut parts = vec![Seg::Move(first)];
    let edges = if close {
        points.len()
    } else {
        points.len() - 1
    };
    for i in 0..edges {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        let d = sub(b, a);
        let normal = times([-d[1], d[0]], 1. / length(d).max(1.));
        let bend = |k: f32, s: &mut u64| add(add(a, times(d, k)), times(normal, wobble(s, amount)));
        let (c1, c2) = (bend(1. / 3., &mut seed), bend(2. / 3., &mut seed));
        parts.push(Seg::Bezier {
            a: c1,
            b: c2,
            end: b,
        });
    }
    Shape::Path(parts)
}
fn polygon(corners: &[XY]) -> Shape {
    let mut parts: Vec<Seg> = corners.iter().map(|&p| Seg::Line(p)).collect();
    if let Some(first) = corners.first() {
        parts[0] = Seg::Move(*first);
    }
    parts.push(Seg::Close);
    Shape::Path(parts)
}
fn ellipse(turn: &Turn, radius: XY, start: f32) -> Shape {
    Shape::Path(vec![Seg::Ellipse {
        center: turn.center,
        radius,
        rotation: turn.radians,
        start,
        end: start + std::f32::consts::TAU,
    }])
}
fn corners(kind: Kind, lo: XY, hi: XY, turn: &Turn) -> Vec<XY> {
    let [x, y] = lo;
    let [r, b] = hi;
    let (u, v) = (x.midpoint(r), y.midpoint(b));
    let points = match kind {
        Kind::Diamond => vec![[u, y], [r, v], [u, b], [x, v]],
        _ => vec![[x, y], [r, y], [r, b], [x, b]],
    };
    points.into_iter().map(|p| turn.at(p)).collect()
}
fn outline(kind: Kind, lo: XY, hi: XY, turn: &Turn) -> Shape {
    match kind {
        Kind::Ellipse => ellipse(turn, times(sub(hi, lo), 0.5), 0.),
        _ => polygon(&corners(kind, lo, hi, turn)),
    }
}
fn ink_line(kind: Kind, lo: XY, hi: XY, turn: &Turn, dash: Dash, amount: f32, seed: u64) -> Shape {
    if dash != Dash::Draw {
        return outline(kind, lo, hi, turn);
    }
    match kind {
        Kind::Ellipse => {
            let mut seed = seed;
            let radius = times(sub(hi, lo), 0.5);
            let r = add(
                radius,
                [wobble(&mut seed, amount), wobble(&mut seed, amount)],
            );
            ellipse(turn, r, wobble(&mut seed, 0.6))
        }
        _ => sketched(&corners(kind, lo, hi, turn), amount, seed, true),
    }
}
pub fn freehand(points: &[XY], size: f32) -> Shape {
    let mut smooth: Vec<XY> = Vec::with_capacity(points.len());
    for &p in points {
        let next = smooth.last().map_or(p, |&q| add(q, times(sub(p, q), 0.5)));
        smooth.push(next);
    }
    if let Some(&last) = points.last() {
        smooth.push(last);
    }
    if smooth.len() < 2 {
        let c = smooth.first().copied().unwrap_or_default();
        return Shape::Circle {
            center: c,
            radius: size / 2.,
        };
    }
    let mut left = vec![];
    let mut right = vec![];
    for i in 0..smooth.len() {
        let before = smooth[i.saturating_sub(1)];
        let after = smooth[(i + 1).min(smooth.len() - 1)];
        let d = sub(after, before);
        let speed = (length(d) / (size * 4.)).min(1.);
        let r = size / 2. * (1.2 - 0.6 * speed);
        let n = times([-d[1], d[0]], r / length(d).max(0.001));
        left.push(add(smooth[i], n));
        right.push(sub(smooth[i], n));
    }
    let mut parts = vec![Seg::Move(left[0])];
    parts.extend(left[1..].iter().map(|&p| Seg::Line(p)));
    let end = smooth[smooth.len() - 1];
    let tail = sub(end, smooth[smooth.len() - 2]);
    let cap = size / 2. * 0.6;
    let reach = times(tail, cap / length(tail).max(0.001));
    parts.push(Seg::Quadratic {
        control: add(end, times(reach, 2.)),
        end: right[right.len() - 1],
    });
    parts.extend(right.iter().rev().skip(1).map(|&p| Seg::Line(p)));
    let head = sub(smooth[0], smooth[1]);
    let reach = times(head, cap / length(head).max(0.001));
    parts.push(Seg::Quadratic {
        control: add(smooth[0], times(reach, 2.)),
        end: left[0],
    });
    parts.push(Seg::Close);
    Shape::Path(parts)
}
fn arrow_head(a: XY, b: XY, width: f32) -> Vec<Seg> {
    let d = sub(a, b);
    let len = length(d).max(1.);
    let size = (width * 4. + spacing::SM as f32).min(len / 2.);
    let unit = times(d, 1. / len);
    let side = |sign: f32| {
        let (c, s) = (0.5_f32.cos(), sign * 0.5_f32.sin());
        add(
            b,
            times([unit[0] * c - unit[1] * s, unit[0] * s + unit[1] * c], size),
        )
    };
    vec![Seg::Move(side(1.)), Seg::Line(b), Seg::Line(side(-1.))]
}

impl Editor {
    pub fn paint(&self, t: &Theme) -> Vec<AnyElement> {
        let mut shapes = vec![];
        let mut over = vec![];
        let mut labels = vec![];
        let scene = &self.paper.scene;
        let c = self.lens.camera;
        let s = c.scale;
        let to = |point| c.screen(point);
        let visible = between(c.paper([0.; 2]), c.paper(self.lens.sheet.size));
        let drag = self.hand.gesture.as_ref();
        let pick = ink(t, Color::Blue);
        let editing = match self.panel.typing().map(|typing| typing.label) {
            Some(Label::Object(id)) => Some(id),
            _ => None,
        };
        for id in scene.within(visible) {
            let obj = &scene.objects[&id];
            let Some(mut a) = scene.area(id) else {
                continue;
            };
            let mut turned = obj.rotation();
            let mut pen = ink(t, color(obj));
            if let Some(g) = drag {
                match &g.drag {
                    Drag::Move(ids) if ids.contains(&id) => {
                        a.origin = a.origin.shift(minus(g.at, g.start))
                    }
                    Drag::Resize(key, fixed) if *key == id => a = between(*fixed, g.at),
                    Drag::Rotate(key, from) if *key == id => {
                        turned = gesture::turned(a, *from, g.start, g.at)
                    }
                    Drag::Erase(ids) if ids.contains(&id) => pen = faded(pen, 0.3),
                    _ => {}
                }
            }
            let (lo, hi) = (to(a.origin), to(a.corner()));
            let turn = Turn::of(lo, hi, turned);
            let width = stroke_width(obj) * s;
            let dash = obj.dash();
            let line = stroke(pen, width, dash);
            let wobble = (width * 0.6).max(s * 1.5);
            if let Some((start, end)) = self.preview_line(obj) {
                let (start, end) = (to(start), to(end));
                let mut path = match dash {
                    Dash::Draw => match sketched(&[start, end], wobble * 0.5, id, false) {
                        Shape::Path(parts) => parts,
                        _ => vec![],
                    },
                    _ => vec![Seg::Move(start), Seg::Line(end)],
                };
                if obj.kind == Kind::Arrow {
                    path.extend(arrow_head(start, end, width));
                }
                shapes.push(draw(Shape::Path(path), Some(line), None));
                if !obj.text().is_empty() {
                    labels.push(self.label(obj, t, words(t, obj, pen), middle(a), None));
                }
                if self.hand.hover == Some(id) && !self.selected.contains(&id) {
                    over.push(draw(
                        Shape::Line {
                            from: start,
                            to: end,
                        },
                        Some(stroke(pick, 1.5, Dash::Solid)),
                        None,
                    ));
                }
                if self.selected.contains(&id) {
                    for p in [start, end] {
                        over.push(handle(t, pick, p));
                    }
                }
                continue;
            }
            match obj.kind {
                Kind::Stroke => {
                    let points: Vec<XY> = scene
                        .stroke(id, a)
                        .into_iter()
                        .map(|p| turn.at(to(p)))
                        .collect();
                    shapes.push(draw(freehand(&points, width), None, Some(pen)));
                }
                Kind::Note => {
                    let tone = match color(obj) {
                        Color::Ink => ink(t, Color::Ochre),
                        other => ink(t, other),
                    };
                    shapes.push(draw(
                        outline(Kind::Rectangle, lo, hi, &turn),
                        None,
                        Some(faded(tone, 0.35)),
                    ));
                }
                Kind::Text => {}
                kind => {
                    let shade = match obj.value(Field::Shade) {
                        Some(Value::Shade(shade)) => *shade,
                        _ => Shade::Semi,
                    };
                    let fill = match (obj.value(Field::Fill), shade) {
                        (Some(Value::Fill(Some(c))), Shade::Solid) => Some(faded(ink(t, *c), 0.6)),
                        (Some(Value::Fill(Some(c))), _) => Some(faded(ink(t, *c), 0.15)),
                        _ => None,
                    };
                    if let Some(fill) = fill {
                        shapes.push(draw(outline(kind, lo, hi, &turn), None, Some(fill)));
                    }
                    let patterned = fill.is_some() && shade == Shade::Pattern;
                    if patterned {
                        shapes.push(draw(
                            hatch(kind, lo, hi, &turn, width),
                            Some(stroke(faded(pen, 0.5), width / 2., Dash::Solid)),
                            None,
                        ));
                    }
                    shapes.push(draw(
                        ink_line(kind, lo, hi, &turn, dash, wobble, id),
                        Some(line),
                        None,
                    ));
                }
            }
            let shown = !obj.text().is_empty() && editing != Some(id);
            if shown {
                labels.push(self.label(obj, t, words(t, obj, pen), middle(a), Some(a)));
            }
            let hovered = self.hand.hover == Some(id) && !self.selected.contains(&id);
            if hovered {
                over.push(draw(
                    outline(obj.kind, lo, hi, &turn),
                    Some(stroke(pick, 1.5, Dash::Solid)),
                    None,
                ));
            }
            if self.selected.contains(&id) {
                over.push(draw(
                    polygon(&corners(Kind::Rectangle, lo, hi, &turn)),
                    Some(stroke(pick, 1.5, Dash::Solid)),
                    None,
                ));
                if self.selected.len() == 1 {
                    for p in corners(Kind::Rectangle, lo, hi, &turn) {
                        over.push(handle(t, pick, p));
                    }
                    let knob = 3. * spacing::SM as f32;
                    let top = turn.at([lo[0].midpoint(hi[0]), lo[1] - knob]);
                    over.push(draw(
                        Shape::Circle {
                            center: top,
                            radius: spacing::SM as f32 / 2.,
                        },
                        Some(stroke(pick, 1.5, Dash::Solid)),
                        Some(t.background),
                    ));
                }
            }
        }
        if let Some(g) = drag.or(self.hand.join.as_ref()) {
            let at = to(g.at);
            let start = to(g.start);
            let a = between(g.start, g.at);
            let width = sizes::STROKE[0] as f32 * s;
            let pen = t.foreground;
            let flat = Turn::of([0.; 2], [0.; 2], 0);
            match &g.drag {
                Drag::Ink(points) => {
                    let points: Vec<XY> = points.iter().copied().map(to).collect();
                    over.push(draw(freehand(&points, width), None, Some(pen)));
                }
                Drag::Box(kind) => over.push(draw(
                    ink_line(
                        *kind,
                        to(a.origin),
                        to(a.corner()),
                        &flat,
                        Dash::Solid,
                        0.,
                        0,
                    ),
                    Some(stroke(pen, width, Dash::Solid)),
                    None,
                )),
                Drag::Marquee(_) => over.push(draw(
                    polygon(&corners(
                        Kind::Rectangle,
                        to(a.origin),
                        to(a.corner()),
                        &flat,
                    )),
                    Some(stroke(pick, 1., Dash::Solid)),
                    Some(faded(pick, 0.08)),
                )),
                Drag::Join(kind, end) => {
                    let first = scene.point(end).map(to).unwrap_or(start);
                    let last = scene.point(&scene.anchor(g.at)).map(to).unwrap_or(at);
                    let mut path = vec![Seg::Move(first), Seg::Line(last)];
                    if *kind == Kind::Arrow {
                        path.extend(arrow_head(first, last, width));
                    }
                    over.push(draw(
                        Shape::Path(path),
                        Some(stroke(pen, width, Dash::Solid)),
                        None,
                    ));
                }
                _ => {}
            }
            let anchor = matches!(g.drag, Drag::Join(..) | Drag::Reconnect(..))
                .then(|| scene.anchor(g.at).bound())
                .flatten()
                .and_then(|id| scene.area(id).map(|a| (id, a)));
            if let Some((id, area)) = anchor {
                let obj = &scene.objects[&id];
                let (lo, hi) = (to(area.origin), to(area.corner()));
                over.push(draw(
                    outline(obj.kind, lo, hi, &Turn::of(lo, hi, obj.rotation())),
                    Some(stroke(pick, 2., Dash::Solid)),
                    None,
                ));
            }
        }
        shapes.extend(over);
        let mut pieces = vec![layer(shapes)];
        pieces.extend(labels);
        pieces
    }
    fn label(
        &self,
        obj: &Object,
        t: &Theme,
        pen: Hsla,
        at: Point,
        area: Option<sketch_contract::Area>,
    ) -> AnyElement {
        let s = self.lens.camera.scale;
        let size = text_size(obj) * s;
        let family = match obj.value(Field::Font) {
            Some(Value::Font(Font::Mono)) => fonts::FAMILY_MONO,
            _ => fonts::FAMILY_UI,
        };
        let lines = div()
            .flex()
            .flex_col()
            .font_family(family)
            .text_size(px(size))
            .line_height(px(size * 1.35))
            .text_color(pen)
            .children(obj.text().lines().map(|l| div().child(l.to_owned())));
        match area.filter(|_| !obj.kind.connector()) {
            Some(area) => self
                .text_box(obj.kind, area)
                .child(lines.items_center())
                .into_any_element(),
            None => {
                let [x, y] = self.lens.camera.screen(at);
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(0.))
                    .h(px(0.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        lines
                            .whitespace_nowrap()
                            .bg(t.background)
                            .px(px(spacing::XXS as f32 * s)),
                    )
                    .into_any_element()
            }
        }
    }
    pub fn text_box(&self, kind: Kind, area: sketch_contract::Area) -> view::Div {
        let s = self.lens.camera.scale;
        let [x, y] = self.lens.camera.screen(area.origin);
        let boxed = div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(area.width as f32 * s))
            .h(px(area.height as f32 * s))
            .p(px(spacing::SM as f32 * s))
            .flex()
            .flex_col()
            .overflow_hidden();
        match kind {
            Kind::Text => boxed.items_start(),
            Kind::Note => boxed.items_center().justify_start(),
            _ => boxed.items_center().justify_center(),
        }
    }
    fn preview_line(&self, obj: &Object) -> Option<(Point, Point)> {
        let scene = &self.paper.scene;
        let mut ends = obj.ends();
        let endpoint = |end: &sketch_contract::End, field| {
            let p = scene.point(end)?;
            if let Some(g) = &self.hand.gesture {
                match &g.drag {
                    Drag::Move(ids) if ids.contains(&end.bound().unwrap_or(obj.id)) => {
                        return Some(p.shift(minus(g.at, g.start)));
                    }
                    Drag::Resize(id, fixed) if Some(*id) == end.bound() => {
                        let turned = scene.objects.get(id).map_or(0, Object::rotation);
                        return end.position(|_| Some((between(*fixed, g.at), turned)));
                    }
                    Drag::Reconnect(id, f) if (*id, *f) == (obj.id, field) => {
                        return scene.point(&scene.anchor(g.at));
                    }
                    _ => {}
                }
            }
            Some(p)
        };
        Some((
            endpoint(ends.next()?, Field::Start)?,
            endpoint(ends.next()?, Field::End)?,
        ))
    }
}
pub fn fill_glyph(t: &Theme, pen: Hsla, shade: Option<Shade>) -> AnyElement {
    let n = spacing::SM as f32 * 2.;
    let (lo, hi) = ([1.5; 2], [n - 1.5; 2]);
    let flat = Turn::of(lo, hi, 0);
    let square = outline(Kind::Rectangle, lo, hi, &flat);
    let line = Some(stroke(t.foreground, 1.5, Dash::Solid));
    let mut commands = match shade {
        None => vec![],
        Some(Shade::Solid) => vec![draw(square.clone(), None, Some(faded(pen, 0.6)))],
        Some(_) => vec![draw(square.clone(), None, Some(faded(pen, 0.15)))],
    };
    if shade == Some(Shade::Pattern) {
        commands.push(draw(
            hatch(Kind::Rectangle, lo, hi, &flat, 1.),
            Some(stroke(pen, 1., Dash::Solid)),
            None,
        ));
    }
    commands.push(draw(square, line, None));
    glyph(n, commands)
}
pub fn dash_glyph(pen: Hsla, dash: Dash) -> AnyElement {
    let n = spacing::SM as f32 * 2.;
    let (a, b) = ([2., n / 2.], [n - 2., n / 2.]);
    let shape = match dash {
        Dash::Draw => Shape::Path(vec![
            Seg::Move(a),
            Seg::Bezier {
                a: [n / 3., n / 2. - 3.],
                b: [2. * n / 3., n / 2. + 3.],
                end: b,
            },
        ]),
        _ => Shape::Path(vec![Seg::Move(a), Seg::Line(b)]),
    };
    glyph(n, vec![draw(shape, Some(stroke(pen, 1.5, dash)), None)])
}
fn glyph(n: f32, commands: Vec<Draw>) -> AnyElement {
    canvas()
        .w(px(n))
        .h(px(n))
        .flex_none()
        .draw(commands)
        .into_any_element()
}
pub fn words(t: &Theme, obj: &Object, pen: Hsla) -> Hsla {
    match obj.kind {
        Kind::Text => pen,
        _ => faded(ink(t, Color::Ink), pen.a),
    }
}
fn dot(a: XY, b: XY) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}
fn clip(a: XY, b: XY, hull: &[XY]) -> Option<(XY, XY)> {
    let d = sub(b, a);
    let mid = times(
        hull.iter().fold([0.; 2], |s, &p| add(s, p)),
        1. / hull.len().max(1) as f32,
    );
    let (mut t0, mut t1) = (0f32, 1f32);
    for (i, &p) in hull.iter().enumerate() {
        let e = sub(hull[(i + 1) % hull.len()], p);
        let mut n = [-e[1], e[0]];
        if dot(n, sub(mid, p)) < 0. {
            n = times(n, -1.);
        }
        let (start, rate) = (dot(n, sub(a, p)), dot(n, d));
        if rate == 0. {
            if start < 0. {
                return None;
            }
            continue;
        }
        let t = -start / rate;
        if rate > 0. {
            t0 = t0.max(t);
        } else {
            t1 = t1.min(t);
        }
        if t0 > t1 {
            return None;
        }
    }
    Some((add(a, times(d, t0)), add(a, times(d, t1))))
}
fn hatch(kind: Kind, lo: XY, hi: XY, turn: &Turn, width: f32) -> Shape {
    let flat = Turn::of(lo, hi, 0);
    let hull: Vec<XY> = match kind {
        Kind::Ellipse => {
            let r = times(sub(hi, lo), 0.5);
            (0..48)
                .map(|i| {
                    let a = i as f32 * std::f32::consts::TAU / 48.;
                    [
                        flat.center[0] + r[0] * a.cos(),
                        flat.center[1] + r[1] * a.sin(),
                    ]
                })
                .collect()
        }
        _ => corners(kind, lo, hi, &flat),
    };
    let gap = (width * 4.).max(spacing::SM as f32);
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    let mut parts = vec![];
    let mut k = gap;
    while k < w + h {
        let a = [lo[0] + k.min(w), lo[1] + (k - w).max(0.)];
        let b = [lo[0] + (k - h).max(0.), lo[1] + k.min(h)];
        if let Some((a, b)) = clip(a, b, &hull) {
            parts.push(Seg::Move(turn.at(a)));
            parts.push(Seg::Line(turn.at(b)));
        }
        k += gap;
    }
    Shape::Path(parts)
}
fn handle(t: &Theme, pick: Hsla, p: XY) -> Draw {
    let r = spacing::SM as f32 / 2.;
    draw(
        Shape::Rectangle {
            position: [p[0] - r, p[1] - r],
            size: [2. * r, 2. * r],
            radius: [0.; 4],
        },
        Some(stroke(pick, 1.5, Dash::Solid)),
        Some(t.background),
    )
}
fn layer(commands: Vec<Draw>) -> AnyElement {
    canvas()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .draw(commands)
        .into_any_element()
}
