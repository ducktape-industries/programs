//! The drawing on the paper in runs of neighbours: shapes, then hover, selection and the gesture, then
//! words. A run is drawn anew once something in it changes, and a pan moves them all as they are.
use super::*;
use crate::{
    gesture::Bend,
    next::Goal,
    scene::{Rank, Scene, Selection, align, between, middle, minus},
};
use sketch_contract::Area;
use std::collections::BTreeSet;
use view::{Div, Memo, Stateful};

const READABLE: f32 = 0.5;
const DOT: f32 = 5.;
/// How far outside a box what marks it as chosen stands.
const CLEAR: f32 = spacing::XXS as f32;
const TICK: f32 = spacing::XXS as f32;

/// What a canvas shows of the board: the scale, and its corner on the board at that scale.
#[derive(Clone, Copy)]
struct Plot {
    corner: XY,
    scale: f32,
}
impl Plot {
    fn at(&self, p: Point) -> XY {
        sub(times([p.x as f32, p.y as f32], self.scale), self.corner)
    }
}

/// Which of a run's two drawings: all words lie over all shapes.
#[derive(Clone, Copy)]
enum Layer {
    Shapes,
    Words,
}
impl Layer {
    fn name(self) -> &'static str {
        match self {
            Layer::Shapes => "shapes",
            Layer::Words => "words",
        }
    }
}

/// What a run is drawn from: from the same again it stands as it is.
#[derive(Clone, PartialEq)]
struct Look {
    last_change: u64,
    scale: f32,
    bend: Option<Bend>,
    typed: Option<u64>,
    grown: Option<(u64, Area)>,
}

/// An object where the gesture under way has it.
struct Posed<'a> {
    obj: &'a Object,
    area: Area,
    turned: i32,
    line: Option<(Point, Point)>,
    fades: bool,
}
impl Posed<'_> {
    fn frame(&self, plot: &Plot) -> (XY, XY, Turn) {
        let (lo, hi) = (plot.at(self.area.origin), plot.at(self.area.corner()));
        (lo, hi, Turn::of(lo, hi, self.turned))
    }
    fn edges(&self, plot: &Plot) -> Vec<XY> {
        match self.line {
            Some((start, end)) => vec![plot.at(start), plot.at(end)],
            None => {
                let (lo, hi, turn) = self.frame(plot);
                corners(Kind::Rectangle, lo, hi, &turn)
            }
        }
    }
    fn pen(&self, t: &Theme) -> Hsla {
        let pen = ink(t, color(self.obj));
        match self.fades {
            true => faded(pen, 0.3),
            false => pen,
        }
    }
    fn outlined(&self, plot: &Plot, line: Stroke) -> Draw {
        let shape = match self.line {
            Some((start, end)) => Shape::Line {
                from: plot.at(start),
                to: plot.at(end),
            },
            None => {
                let (lo, hi, turn) = self.frame(plot);
                outline(self.obj.kind, lo, hi, &turn)
            }
        };
        draw(shape, Some(line), None)
    }
    fn picked(&self, plot: &Plot, has_handles: bool, t: &Theme) -> Vec<Draw> {
        let pick = ink(t, Color::Blue);
        let line = || Some(stroke(pick, 1.5, Dash::Solid));
        if self.line.is_some() {
            let ends = self.edges(plot).into_iter();
            return ends.map(|p| handle(t, pick, p)).collect();
        }
        let (lo, hi, turn) = self.frame(plot);
        let (lo, hi) = (sub(lo, [CLEAR; 2]), add(hi, [CLEAR; 2]));
        let mut drawn = vec![draw(outline(Kind::Rectangle, lo, hi, &turn), line(), None)];
        if !has_handles {
            return drawn;
        }
        let corners = corners(Kind::Rectangle, lo, hi, &turn).into_iter();
        drawn.extend(corners.map(|p| handle(t, pick, p)));
        let off = 2. * spacing::SM as f32 - CLEAR;
        let knob = Shape::Path(round_about(turn.at([hi[0] + off, lo[1] - off])));
        drawn.push(draw(knob, line(), None));
        drawn
    }
    fn shapes(&self, scene: &Scene, plot: &Plot, t: &Theme) -> Vec<Draw> {
        let obj = self.obj;
        let (lo, hi, turn) = self.frame(plot);
        let pen = self.pen(t);
        let width = stroke_width(obj) * plot.scale;
        let dash = obj.dash();
        let line = stroke(pen, width, dash);
        let shake = match dash {
            Dash::Draw => (width * 0.6).max(plot.scale * 1.5),
            _ => 0.,
        };
        if let Some((start, end)) = self.line {
            let (start, end) = (plot.at(start), plot.at(end));
            let mut path = between_ends(start, end, shake * 0.5, obj.id);
            if obj.kind == Kind::Arrow {
                path.extend(arrow_head(start, end, width));
            }
            return vec![draw(Shape::Path(path), Some(line), None)];
        }
        match obj.kind {
            Kind::Stroke => {
                let points = scene.stroke(obj.id, self.area).into_iter();
                let points = points.map(|p| turn.at(plot.at(p))).collect();
                vec![pencil(points, width, pen)]
            }
            Kind::Note => {
                let tone = match color(obj) {
                    Color::Ink => ink(t, Color::Ochre),
                    other => ink(t, other),
                };
                let paper = outline(Kind::Rectangle, lo, hi, &turn);
                vec![draw(paper, None, Some(faded(tone, 0.35)))]
            }
            Kind::Text => vec![],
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
                let patterned = fill.is_some() && shade == Shade::Pattern;
                let is_one_shape = !patterned && shake < STEADY;
                if is_one_shape {
                    return vec![draw(outline(kind, lo, hi, &turn), Some(line), fill)];
                }
                let mut shapes = vec![];
                if let Some(fill) = fill {
                    shapes.push(draw(outline(kind, lo, hi, &turn), None, Some(fill)));
                }
                if patterned {
                    shapes.push(draw(
                        hatch(kind, lo, hi, &turn, width),
                        Some(stroke(faded(pen, 0.5), width / 2., Dash::Solid)),
                        None,
                    ));
                }
                let edge = ink_line(kind, lo, hi, &turn, shake, obj.id);
                shapes.push(draw(edge, Some(line), None));
                shapes
            }
        }
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "whoever draws on the board chooses how large its words are"
    )]
    fn words(&self, plot: &Plot, t: &Theme) -> AnyElement {
        let (obj, s) = (self.obj, plot.scale);
        let size = text_size(obj) * s;
        let lines = div()
            .flex()
            .flex_col()
            .when(obj.kind != Kind::Text, Div::text_center)
            .font_family(text_family(obj))
            .text_size(px(size))
            .line_height(px(size * LINE))
            .text_color(words(t, obj, self.pen(t)))
            .children(obj.text().lines().map(|l| div().child(l.to_owned())));
        if self.line.is_none() {
            return text_box(obj.kind, plot.at(self.area.origin), self.area, s)
                .child(lines.items_center())
                .into_any_element();
        }
        let [x, y] = plot.at(middle(self.area));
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
    fn marks(&self, plot: &Plot, t: &Theme) -> Vec<Draw> {
        let obj = self.obj;
        let size = text_size(obj) * plot.scale;
        let line = size * LINE;
        let room = spacing::SM as f32 * plot.scale;
        let (lo, hi, _) = self.frame(plot);
        let (wide, high) = match self.line {
            Some(_) => (f32::MAX, f32::MAX),
            None => (hi[0] - lo[0] - 2. * room, hi[1] - lo[1] - 2. * room),
        };
        let wide = wide.max(size);
        let said = obj.text().lines().map(|l| rows(l, size * LETTER, wide));
        let mut rows: Vec<f32> = said.flatten().collect();
        rows.truncate((high / line).ceil().max(1.) as usize);
        let center = times(add(lo, hi), 0.5);
        let top = match obj.kind {
            Kind::Text | Kind::Note => lo[1] + room,
            _ => center[1] - rows.len() as f32 * line / 2.,
        };
        let pen = words(t, obj, self.pen(t));
        let pen = faded(pen, pen.a * size * INKED / MARK);
        let rows = rows.into_iter().enumerate();
        let marks = rows.map(|(i, long)| {
            let left = match obj.kind {
                Kind::Text => lo[0] + room,
                _ => center[0] - long / 2.,
            };
            let middle = top + line * (i as f32 + 0.5);
            let mark = Shape::Rectangle {
                position: [left, middle - MARK / 2.],
                size: [long, MARK],
                radius: [0.; 4],
            };
            draw(mark, None, Some(pen))
        });
        marks.collect()
    }
}

fn rows(said: &str, letter: f32, wide: f32) -> Vec<f32> {
    let mut rows = vec![0.];
    for word in said.split(' ') {
        let long = word.chars().count() as f32 * letter;
        let fits = |row: &&mut f32| **row == 0. || **row + letter + long <= wide;
        let row = rows.last_mut().filter(fits);
        match row {
            Some(row) if *row > 0. => *row += letter + long,
            Some(row) => *row = long.min(wide),
            None => rows.push(long.min(wide)),
        }
    }
    rows
}

impl Editor {
    pub fn paint(&self, t: &Theme, cx: &Context<Sketches>) -> [AnyElement; 3] {
        [
            self.panned(self.layer(Layer::Shapes, cx)),
            self.over(t),
            self.panned(self.layer(Layer::Words, cx)),
        ]
    }
    fn panned(&self, layer: Memo) -> AnyElement {
        let [x, y] = self.lens.camera.pan;
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .size_full()
            .child(layer)
            .into_any_element()
    }
    fn layer(&self, layer: Layer, cx: &Context<Sketches>) -> Memo {
        cx.memo(layer.name(), self.look(), move |v, _, cx| {
            v.editor.runs(layer, cx)
        })
    }
    fn typed_into(&self) -> Option<u64> {
        match self.panel.typing()?.label {
            Label::Object(id) => Some(id),
            Label::Title | Label::New(_) => None,
        }
    }
    fn look(&self) -> Look {
        Look {
            last_change: self.paper.scene.laid.last_change(),
            scale: self.lens.camera.scale,
            bend: self.hand.gesture.as_ref().and_then(Gesture::bend),
            typed: self.typed_into(),
            grown: self.grown(),
        }
    }
    fn bent_runs(&self) -> BTreeSet<Rank> {
        let scene = &self.paper.scene;
        let held = self.hand.gesture.iter().flat_map(Gesture::held);
        let held = held.chain(self.grown().map(|(id, _)| id));
        let moved = held.flat_map(|id| scene.bound_to(id).chain([id]));
        moved.filter_map(|id| scene.laid.run_of(id)).collect()
    }
    fn runs(&self, layer: Layer, cx: &Context<Sketches>) -> Stateful<Div> {
        let laid = &self.paper.scene.laid;
        let look = self.look();
        let bent = self.bent_runs();
        let typed = look.typed.and_then(|id| laid.run_of(id));
        let runs = laid.runs().map(|(first, last_change)| {
            let name = format!("{}-{}", layer.name(), first.1);
            let look = Look {
                last_change,
                scale: look.scale,
                bend: look.bend.filter(|_| bent.contains(&first)),
                typed: look.typed.filter(|_| typed == Some(first)),
                grown: look.grown.filter(|_| bent.contains(&first)),
            };
            cx.memo(name.clone(), look, move |v, _, cx| {
                let t = *cx.global::<Theme>();
                v.editor.run(layer, first, &t).id(name.clone())
            })
        });
        div()
            .id(layer.name())
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .children(runs)
    }
    fn run(&self, layer: Layer, first: Rank, t: &Theme) -> Div {
        let scene = &self.paper.scene;
        let scale = self.lens.camera.scale;
        let posed = scene.laid.run(first).filter_map(|id| self.posed(id));
        let posed: Vec<Posed> = posed.collect();
        let board = Plot {
            corner: [0.; 2],
            scale,
        };
        let edges = posed.iter().flat_map(|p| p.edges(&board));
        let span = edges.map(|p| (p, p)).reduce(|(lo, hi), (p, _)| {
            let lo = [lo[0].min(p[0]), lo[1].min(p[1])];
            (lo, [hi[0].max(p[0]), hi[1].max(p[1])])
        });
        let Some((lo, hi)) = span else {
            return div();
        };
        let room = 4. * sizes::STROKE[3] as f32 * scale + spacing::SM as f32;
        let corner = sub(lo, [room; 2]);
        let [width, height] = sub(add(hi, [room; 2]), corner);
        let plot = Plot { corner, scale };
        let run = div()
            .absolute()
            .left(px(corner[0]))
            .top(px(corner[1]))
            .w(px(width))
            .h(px(height));
        match layer {
            Layer::Shapes => {
                let shapes = posed.iter().flat_map(|p| p.shapes(scene, &plot, t));
                run.child(canvas().size_full().draw(shapes))
            }
            Layer::Words => {
                let typed = self.typed_into();
                let says = |p: &&Posed| !p.obj.text().is_empty() && typed != Some(p.obj.id);
                let is_read = |p: &&Posed| text_size(p.obj) * scale >= READABLE;
                let (read, marked): (Vec<_>, Vec<_>) = posed.iter().filter(says).partition(is_read);
                let marks: Vec<Draw> = marked.iter().flat_map(|p| p.marks(&plot, t)).collect();
                let marks = (!marks.is_empty()).then(|| canvas().size_full().draw(marks));
                run.children(marks)
                    .children(read.iter().map(|p| p.words(&plot, t)))
            }
        }
    }
    fn posed(&self, id: u64) -> Option<Posed<'_>> {
        let scene = &self.paper.scene;
        let obj = scene.objects.get(&id)?;
        let mut area = self.place(id)?;
        let mut turned = obj.rotation();
        let mut fades = false;
        if let Some((g, drag)) = self.bending() {
            match drag {
                Drag::Move(ids) if ids.contains(&id) => {
                    area.origin = area.origin.shift(minus(g.at, g.start))
                }
                Drag::Resize(key, fixed) if *key == id => area = between(*fixed, g.at),
                Drag::Rotate(key, from) if *key == id => {
                    turned = gesture::turned(area, *from, g.start, g.at)
                }
                Drag::Erase(ids) => fades = ids.contains(&id),
                _ => {}
            }
        }
        let line = self.preview_line(obj);
        if let Some((start, end)) = line {
            area = between(start, end);
        }
        Some(Posed {
            obj,
            area,
            turned,
            line,
            fades,
        })
    }
    fn bending(&self) -> Option<(&Gesture, &Drag)> {
        let g = self.hand.gesture.as_ref()?;
        Some((g, g.bending()?))
    }
    fn preview_line(&self, obj: &Object) -> Option<(Point, Point)> {
        let scene = &self.paper.scene;
        let mut ends = obj.ends();
        let on = |end: &sketch_contract::End, (id, area): (u64, Area)| {
            let turned = scene.objects.get(&id).map_or(0, Object::rotation);
            end.position(|_| Some((area, turned)))
        };
        let grown = self.grown();
        let endpoint = |end: &sketch_contract::End, field| {
            let p = scene.point(end)?;
            if let Some(grown) = grown.filter(|(id, _)| end.bound() == Some(*id)) {
                return on(end, grown);
            }
            if let Some((g, drag)) = self.bending() {
                match drag {
                    Drag::Move(ids) if ids.contains(&end.bound().unwrap_or(obj.id)) => {
                        return Some(p.shift(minus(g.at, g.start)));
                    }
                    Drag::Resize(id, fixed) if Some(*id) == end.bound() => {
                        return on(end, (*id, between(*fixed, g.at)));
                    }
                    Drag::Reconnect(id, f) if (*id, *f) == (obj.id, field) => {
                        return scene.point(&scene.reconnected(*id, *f, g.at));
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
    fn over(&self, t: &Theme) -> AnyElement {
        let scene = &self.paper.scene;
        let camera = self.lens.camera;
        let plot = Plot {
            corner: times(camera.pan, -1.),
            scale: camera.scale,
        };
        let pick = ink(t, Color::Blue);
        let hovered = self.hand.hover.filter(|id| !self.selected.contains(id));
        let hovered = hovered.and_then(|id| self.posed(id));
        let hover = hovered.map(|p| p.outlined(&plot, stroke(pick, 1.5, Dash::Solid)));
        let mut over: Vec<Draw> = hover.into_iter().collect();
        let shown = self.selected.iter().filter(|id| scene.laid.holds(**id));
        let is_at_rest = self.hand.is_still() & self.panel.typing().is_none();
        let has_handles =
            is_at_rest & (self.hand.tool == Tool::Select) & (self.selected.len() == 1);
        for p in shown.filter_map(|id| self.posed(*id)) {
            over.extend(p.picked(&plot, has_handles, t));
        }
        over.extend(self.dotted_sides(t));
        if let Some(g) = self.hand.gesture.as_ref().or(self.hand.join.as_ref()) {
            over.extend(self.gestured(g, &plot, t));
        }
        canvas()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .draw(over)
            .into_any_element()
    }
    fn gestured(&self, g: &Gesture, plot: &Plot, t: &Theme) -> Vec<Draw> {
        let scene = &self.paper.scene;
        let pick = ink(t, Color::Blue);
        let to = |p| plot.at(p);
        let area = between(g.start, g.at);
        let (lo, hi) = (to(area.origin), to(area.corner()));
        let flat = Turn::of(lo, hi, 0);
        let width = sizes::STROKE[0] as f32 * plot.scale;
        let pen = t.foreground;
        let led = |kind, (first, last)| {
            let (first, last) = (to(first), to(last));
            let mut path = vec![Seg::Move(first), Seg::Line(last)];
            if kind == Kind::Arrow {
                path.extend(arrow_head(first, last, width));
            }
            let line = stroke(pen, width, Dash::Solid);
            draw(Shape::Path(path), Some(line), None)
        };
        let mut drawn = vec![];
        match &g.drag {
            Drag::Ink(points) => {
                let points = points.iter().copied().map(to).collect();
                drawn.push(pencil(points, width, pen));
            }
            Drag::Move(held) => drawn.extend(self.guided(g, held, plot, pick)),
            Drag::Box(kind) if g.has_moved() => drawn.push(draw(
                outline(*kind, lo, hi, &flat),
                Some(stroke(pen, width, Dash::Solid)),
                None,
            )),
            Drag::Marquee(_) => drawn.push(draw(
                outline(Kind::Rectangle, lo, hi, &flat),
                Some(stroke(pick, 1., Dash::Solid)),
                Some(faded(pick, 0.08)),
            )),
            Drag::Join(kind, _) => {
                let ends = g.joins(scene);
                let ends = ends.and_then(|(a, b)| scene.point(&a).zip(scene.point(&b)));
                drawn.extend(ends.map(|line| led(*kind, line)));
            }
            Drag::Next(dot) => {
                let goal = self.goal(*dot, g);
                let line = goal.as_ref().and_then(|goal| self.led(*dot, g, goal));
                drawn.extend(line.map(|line| led(Kind::Arrow, line)));
                if let Some(Goal::Next(area)) = goal {
                    let kind = scene
                        .objects
                        .get(&dot.0)
                        .map_or(Kind::Rectangle, |o| o.kind);
                    let (lo, hi) = (to(area.origin), to(area.corner()));
                    let next = outline(kind, lo, hi, &Turn::of(lo, hi, 0));
                    drawn.push(draw(next, Some(stroke(pick, 1.5, Dash::Solid)), None));
                    if g.has_moved() {
                        drawn.extend(self.guides(area, &Selection::new(), plot, pick));
                    }
                }
            }
            _ => {}
        }
        if let Some(p) = self.ends_on(g).and_then(|id| self.posed(id)) {
            drawn.push(p.outlined(plot, stroke(pick, 2., Dash::Solid)));
        }
        drawn
    }
    /// The box that the line a gesture draws is about to end at.
    fn ends_on(&self, g: &Gesture) -> Option<u64> {
        match &g.drag {
            Drag::Join(..) | Drag::Reconnect(..) => self.paper.scene.end_at(g.at, g.at).bound(),
            Drag::Next(dot) => match self.goal(*dot, g)? {
                Goal::Stands(end) => end.bound(),
                Goal::Next(_) => None,
            },
            _ => None,
        }
    }
    fn guided(&self, g: &Gesture, held: &Selection, plot: &Plot, pick: Hsla) -> Vec<Draw> {
        let moved = self.held_boxes(held).filter(|_| g.has_moved());
        let Some(area) = moved else {
            return Vec::new();
        };
        let origin = area.origin.shift(minus(g.at, g.start));
        self.guides(Area { origin, ..area }, held, plot, pick)
    }
    fn guides(&self, area: Area, held: &Selection, plot: &Plot, pick: Hsla) -> Vec<Draw> {
        let past = (spacing::XL as f32 / plot.scale) as i32;
        let guides = align::guides(area, &self.others(held), past).into_iter();
        let line = |from, to| Shape::Line { from, to };
        let shapes = guides.flat_map(|guide| match guide {
            align::Guide::Line(from, to) => vec![line(plot.at(from), plot.at(to))],
            align::Guide::Gap(from, to) => {
                let (from, to) = (plot.at(from), plot.at(to));
                let along = sub(to, from);
                let tick = times([-along[1], along[0]], TICK / length(along).max(1.));
                let end = |p: XY| line(sub(p, tick), add(p, tick));
                vec![line(from, to), end(from), end(to)]
            }
        });
        let drawn = shapes.map(|shape| draw(shape, Some(stroke(pick, 1., Dash::Solid)), None));
        drawn.collect()
    }
    fn dotted_sides(&self, t: &Theme) -> Vec<Draw> {
        let pick = ink(t, Color::Blue);
        let dots = self.dots().into_iter().map(|(dot, center)| {
            let fill = match self.hand.dot == Some(dot) {
                true => pick,
                false => t.background,
            };
            let ring = Shape::Circle {
                center,
                radius: DOT,
            };
            draw(ring, Some(stroke(pick, 1.5, Dash::Solid)), Some(fill))
        });
        dots.collect()
    }
}
