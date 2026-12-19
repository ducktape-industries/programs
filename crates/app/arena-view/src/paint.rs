//! Combat art in court space. One transform maps both heading and hit target;
//! effects sample the leader's hit marks, never predicted damage.

use super::*;
use arena::game::{BEAT, HEALTH, HEIGHT, Point, UNIT, WIDTH};
use std::f32::consts::{PI, TAU};
use view::wire::{
    CanvasCommand as Draw, CanvasLineCap, CanvasLineJoin, CanvasSegment as Seg,
    CanvasShape as Shape, CanvasStroke,
};

type XY = [f32; 2];
const W: f32 = (WIDTH / UNIT) as f32;
const H: f32 = (HEIGHT / UNIT) as f32;

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Field {
    origin: XY,
    inset: XY,
    scale: f32,
}

fn xy(point: Point) -> XY {
    [point.x as f32 / UNIT as f32, point.y as f32 / UNIT as f32]
}

fn polar([x, y]: XY, a: f32, r: f32) -> XY {
    [x + r * a.cos(), y + r * a.sin()]
}

fn age(now: u64, at: u64) -> f32 {
    now.saturating_sub(at) as f32 / BEAT as f32
}

pub(super) fn animated(game: &Game) -> bool {
    game.moving()
        || game.pilots.values().any(|s| {
            s.fired.is_some_and(|step| age(game.step, step) < 1.)
                || s.impact.is_some_and(|(step, _)| age(game.step, step) < 1.)
                || s.knockout
                    .is_some_and(|(step, _)| age(game.step, step) < 3.)
        })
}

impl Field {
    pub fn fit(bounds: &Bounds<Pixels>) -> Self {
        let width = f32::from(bounds.size.width);
        let height = f32::from(bounds.size.height);
        let scale = (width / W).min(height / H);
        Self {
            origin: [bounds.origin.x.into(), bounds.origin.y.into()],
            inset: [(width - W * scale) / 2., (height - H * scale) / 2.],
            scale,
        }
    }

    pub fn aim(self, p: view::Point<Pixels>) -> Option<Point> {
        if self.scale <= 0. {
            return None;
        }
        let axis = |i: usize, v: Pixels| {
            ((f32::from(v) - self.origin[i] - self.inset[i]) / self.scale).round() as i32 * UNIT
        };
        let target = Point {
            x: axis(0, p.x),
            y: axis(1, p.y),
        };
        let inside = (0..=WIDTH).contains(&target.x) && (0..=HEIGHT).contains(&target.y);
        inside.then_some(target)
    }

    fn screen(self, [x, y]: XY) -> XY {
        [
            self.inset[0] + x * self.scale,
            self.inset[1] + y * self.scale,
        ]
    }

    pub fn paint(self, play: &Play, t: &Theme) -> Vec<AnyElement> {
        if self.scale <= 0. {
            return Vec::new();
        }
        let mut art = Art::new(self);
        art.court(t);
        let game = &play.picture;
        let mut labels = Vec::new();
        for (&id, ship) in &game.pilots {
            let own = id == play.me;
            let ink = if own { t.success } else { t.danger };
            let at = xy(ship.pos);
            let target = xy(ship.control.target);
            let angle = (target[1] - at[1]).atan2(target[0] - at[0]);
            let kick = ship.fired.map_or(0., |s| (1. - age(game.step, s)).max(0.));
            if own {
                art.ring(at, 24. + 4. * kick, ink, 2.);
                if ship.control.pressed {
                    art.ring(target, 10., t.muted, 1.);
                }
            }
            art.ship(at, angle, ink, kick, t);
            let side = if at[1] < 40. { 1. } else { -1. };
            for i in 0..HEALTH {
                let x = at[0].clamp(26., W - 26.) + (f32::from(i) - 2.) * 10.;
                let y = at[1] + side * 34.;
                let c = if i < ship.health {
                    ink
                } else {
                    t.border_strong
                };
                art.line([x - 2., y], [x + 2., y], c, 4.);
            }
            if let Some((step, pos)) = ship.impact {
                art.sparks(xy(pos), age(game.step, step), t.warning, 30.);
            }
            if let Some((step, pos)) = ship.knockout {
                art.sparks(xy(pos), age(game.step, step) / 3., ink, 86.);
            }
            let [x, y] = self.screen(at);
            let name = if own { "YOU".into() } else { format!("#{id}") };
            let below = at[1] < H - 72.;
            let offset = if below { 28. } else { -64. };
            labels.push(
                div()
                    .absolute()
                    .left(px(x - 24. * self.scale))
                    .top(px(y + offset * self.scale))
                    .text_color(ink)
                    .text_size(design::text::CAPTION)
                    .child(format!("{name}  {}", ship.score))
                    .into_any_element(),
            );
        }
        for shot in &game.shots {
            let at = xy(shot.pos);
            let [dx, dy] = xy(shot.velocity);
            let a = dy.atan2(dx);
            let c = if shot.owner == play.me {
                t.success
            } else {
                t.danger
            };
            let mut glow = c;
            glow.a = 0.25;
            art.line(polar(at, a, -22.), at, glow, 8.);
            art.line(polar(at, a, -12.), at, c, 5.);
            art.line(polar(at, a, -3.), at, t.foreground, 3.);
        }
        let layer = canvas()
            .absolute()
            .left_0()
            .top_0()
            .size_full()
            .draw(art.draw);
        labels.insert(0, layer.into_any_element());
        labels
    }
}

pub(super) fn crest(t: &Theme) -> impl IntoElement {
    let mut art = Art::new(Field {
        scale: 1.,
        ..Field::default()
    });
    let at = [48., 48.];
    art.ring(at, 26., t.success, 2.);
    art.ship(at, 0., t.success, 0., t);
    for i in -2..=2 {
        let angle = (i as f32 / 8.).atan();
        for r in [56., 96., 136.] {
            art.line(
                polar(at, angle, r - 14.),
                polar(at, angle, r),
                t.success,
                5.,
            );
        }
    }
    canvas().w(px(208.)).h(px(96.)).draw(art.draw)
}

struct Art {
    field: Field,
    draw: Vec<Draw>,
}

impl Art {
    fn new(field: Field) -> Self {
        Self {
            field,
            draw: Vec::new(),
        }
    }

    fn path(&mut self, path: Vec<Seg>, ink: Hsla, width: f32) {
        let fill = width == 0.;
        self.draw.push(Draw::Draw {
            shape: Shape::Path(path),
            fill: fill.then_some(ink),
            even_odd: false,
            stroke: (!fill).then_some(CanvasStroke {
                color: ink,
                width: width * self.field.scale,
                cap: CanvasLineCap::Round,
                join: CanvasLineJoin::Round,
                dash: vec![],
                dash_offset: 0,
            }),
        });
    }

    fn line(&mut self, a: XY, b: XY, ink: Hsla, width: f32) {
        let path = vec![
            Seg::Move(self.field.screen(a)),
            Seg::Line(self.field.screen(b)),
        ];
        self.path(path, ink, width);
    }

    fn polygon(&mut self, points: [XY; 4], ink: Hsla) {
        let [a, b, c, d] = points.map(|p| self.field.screen(p));
        let edges = vec![
            Seg::Move(a),
            Seg::Line(b),
            Seg::Line(c),
            Seg::Line(d),
            Seg::Close,
        ];
        self.path(edges, ink, 0.);
    }

    fn ring(&mut self, at: XY, radius: f32, ink: Hsla, width: f32) {
        let circle = Seg::Ellipse {
            center: self.field.screen(at),
            radius: [radius * self.field.scale; 2],
            rotation: 0.,
            start: 0.,
            end: TAU,
        };
        self.path(vec![circle], ink, width);
    }

    fn ship(&mut self, p: XY, angle: f32, ink: Hsla, kick: f32, t: &Theme) {
        let at = polar(p, angle, -4. * kick);
        let wing = |a, r| polar(at, angle + a, r);
        let tail = wing(PI, 8.);
        self.polygon([wing(0., 19.), wing(2.4, 20.), tail, wing(-2.4, 20.)], ink);
        self.line(wing(0., 12.), wing(0., 26.), ink, 6.);
        self.line(wing(0., 4.), tail, t.foreground, 7.);
        self.line(wing(0., 3.), wing(0., 1.), t.background, 4.);
        if kick > 0. {
            self.line(wing(0., 28.), wing(0., 28. + kick * 12.), t.warning, 5.);
        }
    }

    fn sparks(&mut self, at: XY, progress: f32, ink: Hsla, radius: f32) {
        if progress >= 1. {
            return;
        }
        let r = radius * progress.sqrt();
        for i in 0..12 {
            let a = i as f32 * TAU / 12.;
            let length = (1. - progress) * (10. + (i % 3) as f32 * 4.);
            self.line(polar(at, a, r), polar(at, a, r + length), ink, 3.);
        }
    }

    fn court(&mut self, t: &Theme) {
        self.polygon([[0., 0.], [W, 0.], [W, H], [0., H]], t.surface);
        let center = [W / 2., H / 2.];
        for column in 0..=12 {
            let x = W * column as f32 / 12.;
            self.line([x, 0.], [x, H], t.border, 1.);
        }
        for row in 0..=8 {
            let y = H * row as f32 / 8.;
            self.line([0., y], [W, y], t.border, 1.);
        }
        for i in 0..24 {
            let angle = i as f32 * TAU / 24.;
            self.line(
                polar(center, angle, 86.),
                polar(center, angle, 98.),
                t.border,
                4.,
            );
        }
        for x in [0., W] {
            for y in [0., H] {
                self.line([x, y], [x + (center[0] - x) / 12., y], t.muted, 3.);
                self.line([x, y], [x, y + (center[1] - y) / 8.], t.muted, 3.);
            }
        }
    }
}
