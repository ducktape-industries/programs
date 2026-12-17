//! Paint in layer order. Input and paint use the same camera, endpoints and stroke transform.
use crate::{
    scene::{between, middle, minus},
    *,
};
use design::{spacing, type_scale};
use sketch::{Color, Object};
use view::wire::{
    CanvasCommand as Draw, CanvasLineCap as Cap, CanvasLineJoin as Join, CanvasSegment as Seg,
    CanvasShape as Shape, CanvasStroke as Stroke,
};

type XY = [f32; 2];
fn pigment(t: &Theme, c: Color) -> Hsla {
    match c {
        Color::Ink => t.foreground,
        Color::Gray => t.muted,
        Color::Purple => t.agent,
        Color::Red => t.danger,
        Color::Green => t.success,
        Color::Ochre => t.warning,
    }
}
fn wash(t: &Theme, c: Color) -> Hsla {
    match c {
        Color::Ink => t.accent_soft,
        Color::Gray => t.surface_raised,
        Color::Purple => t.agent_soft,
        Color::Red => t.danger_soft,
        Color::Green => t.success_soft,
        Color::Ochre => t.warning_soft,
    }
}
fn draw(shape: Shape, ink: Hsla, width: f32, fill: Option<Hsla>) -> Draw {
    Draw::Draw {
        shape,
        fill,
        even_odd: false,
        stroke: (width > 0.).then_some(Stroke {
            color: ink,
            width,
            cap: Cap::Round,
            join: Join::Round,
            dash: vec![],
            dash_offset: 0,
        }),
    }
}
fn rect([x, y]: XY, high: XY) -> Shape {
    Shape::Rectangle {
        position: [x, y],
        size: [high[0] - x, high[1] - y],
        radius: [0.; 4],
    }
}
fn path(points: &[XY], rough: f32, close: bool) -> Shape {
    let mut parts = Vec::new();
    if let Some(&p) = points.first() {
        parts.push(Seg::Move(p));
    }
    for segment in points.windows(2) {
        let [x, y] = segment[0];
        let end = segment[1];
        if rough == 0. {
            parts.push(Seg::Line(end));
        } else {
            let dx = end[0] - x;
            let dy = end[1] - y;
            let bend = rough / dx.hypot(dy).max(1.);
            parts.push(Seg::Bezier {
                a: [x + dx / 3. + dy * bend, y + dy / 3. - dx * bend],
                b: [end[0] - dx / 3. - dy * bend, end[1] - dy / 3. + dx * bend],
                end,
            });
        }
    }
    if close {
        parts.push(Seg::Close);
    }
    Shape::Path(parts)
}
fn outline(kind: Kind, lo: XY, hi: XY, rough: f32) -> Shape {
    let [x, y] = lo;
    let [r, b] = hi;
    let u = x.midpoint(r);
    let v = y.midpoint(b);
    match kind {
        Kind::Diamond => path(&[[x, v], [u, y], [r, v], [u, b], [x, v]], rough, true),
        Kind::Ellipse => Shape::Path(vec![
            Seg::Ellipse {
                center: [u, v],
                radius: [u - x, b - v],
                rotation: 0.,
                start: 0.,
                end: std::f32::consts::TAU,
            },
            Seg::Close,
        ]),
        _ if rough != 0. => path(&[lo, [r, y], hi, [x, b], lo], rough, true),
        _ => rect(lo, hi),
    }
}
fn connector(a: XY, b: XY, arrow: bool, rough: f32, scale: f32) -> Shape {
    let mut points = vec![a, b];
    if arrow {
        let dx = a[0] - b[0];
        let dy = a[1] - b[1];
        let len = dx.hypot(dy);
        let k = (spacing::LG as f32 * scale).min(len / 2.) / len.max(1.);
        for sign in [-1., 1.] {
            points.push([
                b[0] + (dx - sign * dy / 2.) * k,
                b[1] + (dy + sign * dx / 2.) * k,
            ]);
            points.push(b);
        }
    }
    path(&points, rough, false)
}
fn pen(points: Vec<XY>, width: f32, ink: Hsla) -> Draw {
    if points.len() == 1 {
        return draw(
            Shape::Circle {
                center: points[0],
                radius: width / 2.,
            },
            ink,
            0.,
            Some(ink),
        );
    }
    draw(path(&points, 0., false), ink, width, None)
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

impl Editor {
    pub fn paint(&self, t: &Theme) -> Vec<AnyElement> {
        let mut pieces = vec![];
        let mut commands = vec![];
        let mut handles = vec![];
        let scene = &self.paper.scene;
        let c = self.camera;
        let s = c.scale;
        let to = |point| c.screen(point);
        let visible = between(c.paper([0.; 2]), c.paper(self.size));
        let drag = self.gesture.as_ref();
        for id in scene.within(visible) {
            let obj = &scene.objects[&id];
            let Some(mut a) = scene.area(id) else {
                continue;
            };
            let mut ink = match obj.value(Field::Color) {
                Some(Value::Color(k)) => pigment(t, *k),
                _ => t.foreground,
            };
            if let Some(g) = drag {
                match &g.drag {
                    Drag::Move(ids) if ids.contains(&id) => {
                        a.origin = a.origin.shift(minus(g.at, g.start))
                    }
                    Drag::Resize(key, fixed) if *key == id => a = between(*fixed, g.at),
                    Drag::Erase(ids) if ids.contains(&id) => ink = t.danger,
                    _ => {}
                }
            }
            let lo = to(a.origin);
            let hi = to(a.corner());
            let factor = |f| match obj.value(f) {
                Some(Value::Size(n) | Value::Weight(n)) => *n as f32,
                _ => 1.,
            };
            let width = s * factor(Field::Weight) * spacing::HAIR as f32;
            let rough = if obj.value(Field::Rough) == Some(&Value::Rough(false)) {
                0.
            } else {
                s * spacing::XXS as f32
            };
            let selected = self.selected.contains(&id);
            let mut corners = vec![lo, hi, [lo[0], hi[1]], [hi[0], lo[1]]];
            if let Some((start, end)) = self.preview_line(obj) {
                let (start, end) = (to(start), to(end));
                commands.push(draw(
                    connector(start, end, obj.kind == Kind::Arrow, rough, s),
                    ink,
                    width,
                    None,
                ));
                corners = vec![start, end];
            } else if obj.kind == Kind::Stroke {
                commands.push(pen(
                    scene.stroke(id, a).into_iter().map(to).collect(),
                    width,
                    ink,
                ));
            } else if obj.kind != Kind::Text {
                let fill = match obj.value(Field::Fill) {
                    Some(Value::Fill(Some(k))) => Some(wash(t, *k)),
                    _ if obj.kind == Kind::Note => Some(t.surface_raised),
                    _ => None,
                };
                let unfilled =
                    obj.kind == Kind::Note && obj.value(Field::Fill) == Some(&Value::Fill(None));
                let border = if unfilled { t.border_strong } else { ink };
                commands.push(draw(outline(obj.kind, lo, hi, rough), border, width, fill));
            }
            if selected {
                if !obj.kind.connector() {
                    handles.push(draw(rect(lo, hi), t.agent, 1., None));
                }
                if self.selected.len() == 1 {
                    for p in corners {
                        let r = spacing::SM as f32 / 2.;
                        handles.push(draw(
                            rect(p.map(|v| v - r), p.map(|v| v + r)),
                            t.agent,
                            1.,
                            Some(t.background),
                        ));
                    }
                }
            }
            if !obj.text().is_empty() {
                if !commands.is_empty() {
                    pieces.push(layer(std::mem::take(&mut commands)));
                }
                let [x, y] = to(middle(a));
                let label = div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(0.))
                    .h(px(0.))
                    .flex()
                    .items_center()
                    .justify_center();
                let lines = div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_center()
                    .whitespace_nowrap()
                    .text_size(px(type_scale::TITLE as f32 * s * factor(Field::Size)))
                    .text_color(ink)
                    .children(obj.text().lines().map(|l| div().child(l.to_owned())));
                let lines = if obj.kind.connector() {
                    lines.bg(t.background)
                } else {
                    lines
                };
                pieces.push(label.child(lines).into_any_element());
            }
        }
        if let Some(g) = drag.or(self.join.as_ref()) {
            let at = to(g.at);
            let start = to(g.start);
            let a = between(g.start, g.at);
            match &g.drag {
                Drag::Ink(points) => handles.push(pen(
                    points.iter().copied().map(to).collect(),
                    spacing::HAIR as f32 * s,
                    t.foreground,
                )),
                Drag::Box(kind) => handles.push(draw(
                    outline(*kind, to(a.origin), to(a.corner()), spacing::XXS as f32 * s),
                    t.foreground,
                    spacing::HAIR as f32 * s,
                    None,
                )),
                Drag::Marquee(_) => handles.push(draw(
                    rect(to(a.origin), to(a.corner())),
                    t.agent,
                    1.,
                    Some(t.agent_soft),
                )),
                Drag::Join(kind, end) => {
                    let first = scene.point(end).map(to).unwrap_or(start);
                    let last = scene.point(&scene.anchor(g.at)).map(to).unwrap_or(at);
                    handles.push(draw(
                        connector(first, last, *kind == Kind::Arrow, 0., s),
                        t.agent,
                        spacing::HAIR as f32,
                        None,
                    ));
                    handles.push(draw(
                        Shape::Circle {
                            center: first,
                            radius: spacing::XXS as f32,
                        },
                        t.agent,
                        0.,
                        Some(t.agent),
                    ));
                }
                _ => {}
            }
            let anchor = matches!(g.drag, Drag::Join(..) | Drag::Reconnect(..))
                .then(|| scene.anchor(g.at).bound())
                .flatten()
                .and_then(|id| scene.area(id).map(|a| (id, a)));
            if let Some((id, area)) = anchor {
                handles.push(draw(
                    outline(
                        scene.objects[&id].kind,
                        to(area.origin),
                        to(area.corner()),
                        0.,
                    ),
                    t.agent,
                    spacing::HAIR as f32,
                    None,
                ));
            }
        }
        commands.extend(handles);
        if !commands.is_empty() {
            pieces.push(layer(commands));
        }
        pieces
    }
    fn preview_line(&self, obj: &Object) -> Option<(Point, Point)> {
        let scene = &self.paper.scene;
        let mut ends = obj.ends();
        let endpoint = |end: &sketch::End, field| {
            let p = scene.point(end)?;
            if let Some(g) = &self.gesture {
                match &g.drag {
                    Drag::Move(ids) if ids.contains(&end.bound().unwrap_or(obj.id)) => {
                        return Some(p.shift(minus(g.at, g.start)));
                    }
                    Drag::Resize(id, fixed) if Some(*id) == end.bound() => {
                        return end.position(|_| Some(between(*fixed, g.at)));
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
