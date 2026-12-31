//! Combat art in court space. One transform maps both heading and hit target;
//! effects sample the leader's hit marks, never predicted damage.

use super::*;
use arena_contract::game::{
    BEAT, COLUMNS, HEALTH, HEIGHT, HULL, Point, RADIUS, ROWS, SALVOS, SHIELD, UNIT, VALUE, WIDTH,
};
use arena_contract::relays::{PAD, Power, WALL_X, WALL_Y, WALLS};
use std::f32::consts::{PI, TAU};
use view::wire::{
    CanvasCommand as Draw, CanvasLineCap, CanvasLineJoin, CanvasSegment as Seg,
    CanvasShape as Shape, CanvasStroke,
};

type XY = [f32; 2];
const W: f32 = (WIDTH / UNIT) as f32;
const H: f32 = (HEIGHT / UNIT) as f32;
const RIM_FOR_A_WHOLE_SHIP: f32 = 32.;
const HEALTH_FROM_ITS_SHIP: f32 = 34.;
const LINE_TO_LETTERS: f32 = 1.3;

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Field {
    origin: XY,
    inset: XY,
    pane: XY,
    scale: f32,
}

/// Words over or under a thing on the court, clear of it by so much on either side.
pub(super) struct Label {
    words: String,
    ink: Hsla,
    at: XY,
    over: f32,
    under: f32,
    stands_over: bool,
}

/// Where a label stands in the pane.
#[derive(Clone, Copy, Debug)]
pub(super) struct Patch {
    pub at: XY,
    pub size: XY,
}

impl Patch {
    fn meets(&self, other: &Patch) -> bool {
        let across = |i: usize| {
            let (end, other_end) = (self.at[i] + self.size[i], other.at[i] + other.size[i]);
            self.at[i] < other_end && other.at[i] < end
        };
        across(0) && across(1)
    }
}

impl Label {
    fn placed(&self, field: Field, letters: f32, taken: &[Patch]) -> Patch {
        let [x, y] = field.screen(self.at);
        let [across, down] = field.pane;
        let line = LINE_TO_LETTERS * letters;
        let wide = (design::at_most_wide(&self.words) + 1.) * letters;
        let left = (x - wide / 2.).clamp(0., (across - wide).max(0.));
        let over = y - self.over * field.scale - line;
        let under = y + self.under * field.scale;
        let tops = match self.stands_over {
            true => [over, under],
            false => [under, over],
        };
        let patches = tops.map(|top| Patch {
            at: [left, top],
            size: [wide, line],
        });
        let is_seen = |patch: &&Patch| patch.at[1] >= 0. && patch.at[1] + line <= down;
        let is_free = |patch: &&Patch| !taken.iter().any(|other| patch.meets(other));
        let seen = || patches.iter().filter(is_seen);
        *(seen().find(is_free))
            .or(seen().next())
            .unwrap_or(&patches[0])
    }

    fn drawn(self, patch: Patch, t: &Theme) -> AnyElement {
        let mut behind = t.surface;
        behind.a = 0.8;
        div()
            .absolute()
            .left(px(patch.at[0]))
            .top(px(patch.at[1]))
            .w(px(patch.size[0]))
            .h(px(patch.size[1]))
            .bg(behind)
            .whitespace_nowrap()
            .text_center()
            .text_color(self.ink)
            .text_type(design::text::SECONDARY)
            .line_height(px(patch.size[1]))
            .child(self.words)
            .into_any_element()
    }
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

pub(super) fn animated(round: &Round) -> bool {
    let game = &round.game;
    game.moving()
        || round
            .rush
            .trail
            .is_some_and(|(step, ..)| age(game.step, step) < 2.)
        || round
            .rush
            .prize
            .is_some_and(|(step, ..)| age(game.step, step) < 3.)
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
        let scale =
            (width / (W + 2. * RIM_FOR_A_WHOLE_SHIP)).min(height / (H + 2. * RIM_FOR_A_WHOLE_SHIP));
        Self {
            origin: [bounds.origin.x.into(), bounds.origin.y.into()],
            inset: [(width - W * scale) / 2., (height - H * scale) / 2.],
            pane: [width, height],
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

    pub fn screen(self, [x, y]: XY) -> XY {
        [
            self.inset[0] + x * self.scale,
            self.inset[1] + y * self.scale,
        ]
    }

    pub fn set_down(self, labels: &[Label], letters: f32) -> Vec<Patch> {
        let mut taken = Vec::new();
        for label in labels {
            taken.push(label.placed(self, letters, &taken));
        }
        taken
    }

    pub fn paint(
        self,
        round: &Round,
        me: u64,
        names: &Names,
        rem: Pixels,
        t: &Theme,
    ) -> Vec<AnyElement> {
        if self.scale <= 0. {
            return Vec::new();
        }
        let mut art = Art::new(self);
        art.court(t);
        let game = &round.game;
        let rush = &round.rush;
        let open = round.relays.rail == Some(me);
        for wall in WALLS {
            art.barrier(xy(wall), open, t);
        }
        for (site, power, owner) in round.relays.stations() {
            let at = xy(site);
            art.relay(at, power, relay_ink(owner, me, t));
        }
        art.core(xy(rush.core), rush.armor, t);
        if let Some((step, from, to, owner)) = rush.trail {
            let fade = age(game.step, step) / 2.;
            if fade < 1. {
                let mut ink = if owner == me { t.success } else { t.danger };
                ink.a *= 1. - fade;
                art.line(xy(from), xy(to), ink, 12. * (1. - fade));
                art.ring(xy(to), 32. * fade, ink, 3.);
            }
        }
        if let Some((step, core, _)) = rush.prize {
            art.sparks(xy(core), age(game.step, step) / 3., t.warning, 120.);
        }
        for (&id, ship) in &game.pilots {
            let own = id == me;
            let ink = if own { t.success } else { t.danger };
            let at = xy(ship.pos);
            let target = xy(ship.control.target);
            let angle = (target[1] - at[1]).atan2(target[0] - at[0]);
            let kick = ship.fired.map_or(0., |s| (1. - age(game.step, s)).max(0.));
            if own {
                art.ring(at, 24. + 4. * kick, ink, 2.);
                if let Some(to) = round.landing(id) {
                    let exit = xy(to);
                    art.line(at, exit, t.warning, 2.);
                    art.ring(exit, 18., t.warning, 3.);
                    art.ring(at, 30., t.warning, 2.);
                } else if ship.remaining > 0 {
                    art.ring(target, 10., t.muted, 1.);
                    for i in 0..SALVOS - ship.remaining {
                        let a = angle + PI + (f32::from(i) - 2.) * PI / 8.;
                        art.line(polar(at, a, 26.), polar(at, a, 31.), t.warning, 4.);
                    }
                }
            }
            art.ship(at, angle, ink, kick, t);
            let side = if has_its_health_under(at) { 1. } else { -1. };
            for i in 0..HEALTH {
                let x = at[0].clamp(26., W - 26.) + (f32::from(i) - 2.) * 10.;
                let y = at[1] + side * HEALTH_FROM_ITS_SHIP;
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
        }
        for shot in &game.shots {
            let at = xy(shot.pos);
            let [dx, dy] = xy(shot.velocity);
            let a = dy.atan2(dx);
            let c = if shot.owner == me {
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
        let labels = labels(round, me, names, t);
        let patches = self.set_down(&labels, design::text::SECONDARY.size.0 * f32::from(rem));
        let labels = labels.into_iter().zip(patches);
        let labels = labels.map(|(label, patch)| label.drawn(patch, t));
        std::iter::once(layer.into_any_element())
            .chain(labels)
            .collect()
    }
}

pub(super) fn labels(round: &Round, me: u64, names: &Names, t: &Theme) -> Vec<Label> {
    let mut labels = Vec::new();
    for (site, power, owner) in round.relays.stations() {
        let name = screen::power_name(power);
        labels.push(Label {
            words: match owner {
                Some(id) => format!("{name} · {}", pilot_name(id, me, names)),
                None => name.to_owned(),
            },
            ink: relay_ink(owner, me, t),
            at: xy(site),
            over: 40.,
            under: 40.,
            stands_over: true,
        });
    }
    if round.rush.armor == 0 {
        labels.push(Label {
            words: say!(take_points, points = VALUE),
            ink: t.warning,
            at: xy(round.rush.core),
            over: 44.,
            under: 44.,
            stands_over: false,
        });
    }
    let pilots = &round.game.pilots;
    let own = pilots.get_key_value(&me).into_iter();
    for (&id, ship) in own.chain(pilots.iter().filter(|(id, _)| **id != me)) {
        let at = xy(ship.pos);
        let points = round.rush.points(id, ship);
        let past_the_dashes = HEALTH_FROM_ITS_SHIP + 6.;
        let (over, under) = match has_its_health_under(at) {
            true => (RIM_FOR_A_WHOLE_SHIP, past_the_dashes),
            false => (past_the_dashes, RIM_FOR_A_WHOLE_SHIP),
        };
        labels.push(Label {
            words: format!("{}  {points}", pilot_name(id, me, names)),
            ink: if id == me { t.success } else { t.danger },
            at,
            over,
            under,
            stands_over: false,
        });
    }
    labels
}

fn relay_ink(owner: Option<u64>, me: u64, t: &Theme) -> Hsla {
    match owner {
        Some(id) if id == me => t.success,
        Some(_) => t.danger,
        None => t.muted,
    }
}

fn has_its_health_under(at: XY) -> bool {
    at[1] < 40.
}

pub(super) fn crest(t: &Theme) -> impl IntoElement {
    let mut art = Art::new(Field {
        scale: 1.,
        ..Field::default()
    });
    let at = [48., 48.];
    art.ring(at, 26., t.success, 2.);
    art.ship(at, 0., t.success, 0., t);
    art.relay([160., 48.], Power::Twin, t.warning);
    for r in [56., 96.] {
        art.line(polar(at, 0., r - 14.), polar(at, 0., r), t.success, 5.);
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
        let wing = |a, r: f32| polar(at, angle + a, r * (HULL as f32 / UNIT as f32) / 14.);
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

    fn core(&mut self, at: XY, armor: u8, t: &Theme) {
        let r = RADIUS as f32 / UNIT as f32;
        let diamond = |size| [0., PI / 2., PI, -PI / 2.].map(|a| polar(at, a, size));
        self.polygon(diamond(r * 0.6), t.warning);
        self.polygon(diamond(r * 0.3), t.surface);
        if armor == 0 {
            for a in [0., PI] {
                let tip = polar(at, a, r * 0.7);
                for side in [-1., 1.] {
                    self.line(tip, polar(tip, a + side * PI / 4., 16.), t.warning, 5.);
                }
            }
            return;
        }
        self.ring(at, r, t.border_strong, 3.);
        for i in 0..armor {
            let arc = TAU / f32::from(SHIELD.max(armor));
            let a = i as f32 * arc - PI / 2.;
            let segment = Seg::Ellipse {
                center: self.field.screen(at),
                radius: [r * self.field.scale; 2],
                rotation: 0.,
                start: a,
                end: a + arc * 0.85,
            };
            self.path(vec![segment], t.warning, 6.);
        }
    }

    fn barrier(&mut self, [x, y]: XY, open: bool, t: &Theme) {
        let dx = WALL_X as f32 / UNIT as f32;
        let dy = WALL_Y as f32 / UNIT as f32;
        self.polygon(
            [
                [x - dx, y - dy],
                [x + dx, y - dy],
                [x + dx, y + dy],
                [x - dx, y + dy],
            ],
            t.muted,
        );
        if open {
            self.line([x, y - dy], [x, y + dy], t.surface, dx);
        }
    }

    fn relay(&mut self, at: XY, power: Power, ink: Hsla) {
        let r = PAD as f32 / UNIT as f32;
        self.ring(at, r, ink, 4.);
        let [x, y] = at;
        let d = r / 2.;
        match power {
            Power::Rail => self.line([x - d, y + d], [x + d, y - d], ink, 6.),
            Power::Twin => {
                for a in [x - d / 2., x + d / 2.] {
                    self.line([a, y - d], [a, y + d], ink, 5.);
                }
            }
            Power::Warp => {
                for a in [y - d, y + d] {
                    self.line([x - d / 2., a], [x + d / 2., y], ink, 5.);
                }
            }
        }
    }

    fn court(&mut self, t: &Theme) {
        self.polygon([[0., 0.], [W, 0.], [W, H], [0., H]], t.surface);
        let center = [W / 2., H / 2.];
        for column in 0..=COLUMNS {
            let x = W * column as f32 / COLUMNS as f32;
            self.line([x, 0.], [x, H], t.border, 1.);
        }
        for row in 0..=ROWS {
            let y = H * row as f32 / ROWS as f32;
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
                self.line(
                    [x, y],
                    [x + (center[0] - x) * 2. / COLUMNS as f32, y],
                    t.muted,
                    3.,
                );
                self.line(
                    [x, y],
                    [x, y + (center[1] - y) * 2. / ROWS as f32],
                    t.muted,
                    3.,
                );
            }
        }
    }
}
