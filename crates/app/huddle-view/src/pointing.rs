//! Pointing at a shared screen together: a pointer with a name follows each person over the
//! picture, and a line drawn with it circles what they mean, then fades. The other side of
//! `huddle_contract::pointing`: what your hand does goes out on your `point/` track, what the
//! others' do is drawn over the picture, where it lies in its box as you see it (`closer`).
use std::collections::{BTreeMap, BTreeSet};

use huddle_contract::pointing::{Mark, Pointed, Spot};
use view::closer::InRoom;
use view::live::{Received, Track};
use view::motion::{Exit, Motion, Pose, Timing};
use view::prelude::*;
use view::wire::{
    CanvasCommand, CanvasLineCap, CanvasLineJoin, CanvasSegment, CanvasShape, CanvasStroke, Curve,
};
use view::{Div, FontWeight, Keystroke, Point, Stateful, StyleRefinement, relative};

use crate::Huddle;
use crate::call::Call;
use crate::closer::{Look, twice};
use crate::look::white;
use crate::shortcuts::{FIT, ZOOM_IN, ZOOM_OUT};
use crate::{talk, words};

const INKS: [u32; 5] = [0xD2450F, 0x3679B8, 0x7A4FD0, 0x2E7D32, 0xB5327C];

const PRIORITY: u8 = 96;

const POSITIONS_A_GROUP: u32 = 50;

const SPOTS_AT_ONCE: usize = 8 << 10;

const SEEN: Timing = Timing {
    duration_ms: 350,
    delay_ms: 1130,
    curve: Curve {
        bezier: None,
        spring_damping: None,
        steps: None,
    },
};

const LINE_WIDTH: f32 = 4.;
const ARROW: [[f32; 2]; 4] = [[0., 0.], [0., 17.85], [4.83, 13.86], [13.02, 13.23]];
const ARROW_EDGE: f32 = 1.4;

const STEP: f32 = 0.02;
const STRIDE: f32 = 0.1;
const KEYS: [&str; 10] = [
    "left",
    "right",
    "up",
    "down",
    "shift-left",
    "shift-right",
    "shift-up",
    "shift-down",
    "enter",
    "escape",
];

#[derive(Default)]
pub(crate) struct Pointing {
    pub(crate) yours: Option<[u32; 2]>,
    frame: Option<Bounds<Pixels>>,
    mine: Option<Mine>,
    others: BTreeMap<u64, Theirs>,
}

/// Your hand, published from its first move over a screen on.
struct Mine {
    track: Option<Track<Pointed>>,
    screen: u64,
    hand: Hand,
    positions: u32,
    lines: u64,
    listening: u32,
    by_keys: bool,
}

#[derive(Default)]
enum Hand {
    #[default]
    Off,
    Over(Spot),
    Drawing(Vec<Spot>),
}

/// What another person's track last said.
struct Theirs {
    group: Option<u64>,
    screen: u64,
    at: Option<Spot>,
    line: Vec<Spot>,
    _heard: Task<()>,
}

/// What becomes of the pointer at a stroke's end: a mouse's stays, a finger's goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Leaves {
    Pointer,
    Nothing,
}

impl Mine {
    fn say(&mut self, mark: Mark, begins: bool, host: &Host) {
        let screen = self.screen;
        let Some(track) = &mut self.track else {
            return;
        };
        if begins {
            track.next_group(host);
            self.positions = 0;
        }
        track.send(host, &Pointed { screen, mark });
    }

    fn at(&self) -> Option<Spot> {
        match &self.hand {
            Hand::Off => None,
            Hand::Over(spot) => Some(*spot),
            Hand::Drawing(spots) => spots.last().copied(),
        }
    }

    fn hover(&mut self, spot: Spot, host: &Host) {
        if matches!(self.hand, Hand::Over(held) if held == spot) {
            return;
        }
        let follows = matches!(self.hand, Hand::Over(_)) && self.positions < POSITIONS_A_GROUP;
        self.hand = Hand::Over(spot);
        self.say(Mark::At(spot), !follows, host);
        self.positions += 1;
    }

    fn begin(&mut self, spot: Spot, host: &Host) {
        self.lines += 1;
        self.hand = Hand::Drawing(vec![spot]);
        self.say_whole(host);
    }

    fn draw(&mut self, spot: Spot, host: &Host) {
        let Hand::Drawing(spots) = &mut self.hand else {
            return;
        };
        if spots.last() == Some(&spot) {
            return;
        }
        spots.push(spot);
        self.say(Mark::Drawn(vec![spot]), false, host);
    }

    fn leave(&mut self, host: &Host) {
        if !matches!(self.hand, Hand::Off) {
            self.hand = Hand::Off;
            self.say(Mark::Away, true, host);
        }
    }

    fn say_whole(&mut self, host: &Host) {
        let marks: Vec<Mark> = match &self.hand {
            Hand::Off => vec![Mark::Away],
            Hand::Over(spot) => vec![Mark::At(*spot)],
            Hand::Drawing(spots) => spots
                .chunks(SPOTS_AT_ONCE)
                .map(|spots| Mark::Drawn(spots.to_vec()))
                .collect(),
        };
        for (at, mark) in marks.into_iter().enumerate() {
            self.say(mark, at == 0, host);
        }
    }
}

impl Theirs {
    fn heard(&mut self, group: u64, pointed: Pointed) {
        if self.group.is_some_and(|held| group < held) {
            return;
        }
        if self.group.replace(group) != Some(group) {
            self.line.clear();
        }
        self.screen = pointed.screen;
        match pointed.mark {
            Mark::Away => {
                self.at = None;
                self.line.clear();
            }
            Mark::At(spot) => {
                self.at = Some(spot);
                self.line.clear();
            }
            Mark::Drawn(spots) => {
                self.at = spots.last().copied().or(self.at);
                self.line.extend(spots);
            }
        }
    }
}

impl Pointing {
    pub(crate) fn screen_gone(&mut self, who: u64) {
        self.mine.take_if(|mine| mine.screen == who);
    }

    pub(crate) fn forget_the_list(&mut self) {
        self.others.clear();
        self.mine = None;
    }
}

impl Call {
    pub(crate) fn frame(&self) -> Option<Bounds<Pixels>> {
        self.pointing.frame
    }

    pub(crate) fn in_room(&self, screen: u64) -> Option<InRoom> {
        let theirs = self
            .screens
            .get(&screen)
            .map(|watched| watched.told.picture);
        let [width, height] = theirs.unwrap_or(self.pointing.yours)?;
        InRoom::filling(self.frame()?.size, (width, height))
    }

    fn lies(&self, screen: u64) -> Option<Bounds<Pixels>> {
        let lies = self.in_room(screen)?.lies(self.closer(screen));
        Some(Bounds {
            origin: self.frame()?.origin + lies.origin,
            ..lies
        })
    }

    fn ink(&self, who: u64, me: u64) -> Hsla {
        let others = self.people.keys().chain(self.pointing.others.keys());
        let everyone: BTreeSet<u64> = others.copied().chain([me]).collect();
        rgb(INKS[everyone.range(..who).count() % INKS.len()]).into()
    }
}

impl Huddle {
    pub(crate) fn follow_pointer(&mut self, id: String, who: u64, cx: &mut Context<Self>) {
        let request = LiveSubscribe {
            track: LiveTrack {
                room: id.clone(),
                name: huddle_contract::point_track(who),
            },
            from: LiveStart::Latest,
        };
        let heard = view::live::subscribe(cx, request, move |view: &mut Huddle, item, cx| {
            view.heard_pointer(&id, who, item, cx)
        });
        let Some(call) = &mut self.call else { return };
        let theirs = Theirs {
            group: None,
            screen: who,
            at: None,
            line: Vec::new(),
            _heard: heard,
        };
        call.pointing.others.insert(who, theirs);
    }

    pub(crate) fn drop_pointer(&mut self, who: u64) {
        if let Some(call) = &mut self.call {
            call.pointing.others.remove(&who);
        }
    }

    fn heard_pointer(
        &mut self,
        id: &str,
        who: u64,
        item: Result<Received<Pointed>, Error>,
        cx: &mut Context<Self>,
    ) {
        let call = self.call.as_mut().filter(|call| call.id == id);
        let Some(theirs) = call.and_then(|call| call.pointing.others.get_mut(&who)) else {
            return;
        };
        match item {
            Ok(Received::Object { group, value, .. }) => theirs.heard(group, value),
            Ok(Received::Opened { .. }) => {
                theirs.group = None;
                theirs.at = None;
                theirs.line.clear();
            }
            Ok(Received::Waiting | Received::GroupEnd { .. }) => return,
            Err(refusal) => return cx.log_refused("where someone points", &refusal),
        }
        cx.notify();
    }

    fn hand(&mut self, screen: u64, cx: &mut Context<Self>) -> Option<&mut Mine> {
        let me = self.session.account?;
        let call = self.call.as_mut()?;
        let mine = &mut call.pointing.mine;
        mine.take_if(|mine| mine.track.is_none() && mine.screen != screen);
        let mine = mine.get_or_insert_with(|| {
            let request = LivePublish {
                track: LiveTrack {
                    room: call.id.clone(),
                    name: huddle_contract::point_track(me),
                },
                mode: LiveMode::Stream,
                priority: PRIORITY,
            };
            let track = Track::publish(cx, request, |view: &mut Huddle, item, cx| {
                view.heard_own_pointer(item, cx)
            });
            Mine {
                track: Some(track),
                screen,
                hand: Hand::Off,
                positions: 0,
                lines: 0,
                listening: 0,
                by_keys: false,
            }
        });
        if mine.screen != screen {
            mine.screen = screen;
            mine.hand = Hand::Off;
        }
        mine.track.is_some().then_some(mine)
    }

    fn heard_own_pointer(&mut self, item: Result<Publishing, Error>, cx: &mut Context<Self>) {
        match item {
            Ok(Publishing::Waiting) => {
                self.heard_own_listeners(0, cx);
                self.heard_own_track(&TrackState::Waiting, cx)
            }
            Ok(Publishing::Subscribers(subscribers)) => {
                self.heard_own_listeners(subscribers, cx);
                self.heard_own_track(&TrackState::Up { subscribers }, cx)
            }
            Ok(Publishing::Cut { .. }) => {
                let host = cx.host();
                let call = self.call.as_mut();
                if let Some(mine) = call.and_then(|call| call.pointing.mine.as_mut()) {
                    mine.say_whole(&host);
                }
            }
            Err(refusal) => {
                cx.log_refused("your pointer", &refusal);
                let call = self.call.as_mut();
                if let Some(mine) = call.and_then(|call| call.pointing.mine.as_mut()) {
                    mine.track = None;
                    mine.hand = Hand::Off;
                }
                cx.notify();
            }
        }
    }

    fn heard_own_listeners(&mut self, listening: u32, cx: &mut Context<Self>) {
        let host = cx.host();
        let call = self.call.as_mut();
        let Some(mine) = call.and_then(|call| call.pointing.mine.as_mut()) else {
            return;
        };
        let someone_new_listens = listening > mine.listening;
        mine.listening = listening;
        if someone_new_listens {
            mine.say_whole(&host);
        }
    }

    fn points_by(&mut self, screen: u64, key: &Keystroke, cx: &mut Context<Self>) {
        let Some(times) = self.closer_by(screen) else {
            return;
        };
        let step = match key.modifiers.shift {
            true => STRIDE / times,
            false => STEP / times,
        };
        let (across, down) = match key.key.as_str() {
            "left" => (-step, 0.),
            "right" => (step, 0.),
            "up" => (0., -step),
            "down" => (0., step),
            "enter" => return self.draws_by_keys(screen, cx),
            "escape" | "tab" => return self.puts_away(cx),
            _ => return,
        };
        let Some((x, y)) = self.points_from(screen) else {
            return;
        };
        self.moves(screen, Spot::at(x + across, y + down), cx);
        self.shows_your_pointer(cx);
        if let Some(at) = self.looks_at(screen) {
            self.brings_in_sight(screen, at, cx);
        }
    }

    fn draws_by_keys(&mut self, screen: u64, cx: &mut Context<Self>) {
        let said = match self.drawing() {
            true => {
                self.ends(Leaves::Pointer, cx);
                say!(line_drawn)
            }
            false => {
                let Some((x, y)) = self.points_from(screen) else {
                    return;
                };
                self.begins(screen, Spot::at(x, y), cx);
                if !self.drawing() {
                    return;
                }
                say!(drawing)
            }
        };
        self.telling.results.say(said);
        self.shows_your_pointer(cx);
    }

    fn puts_away(&mut self, cx: &mut Context<Self>) {
        self.ends(Leaves::Nothing, cx);
        self.goes_off(cx);
        cx.notify();
    }

    fn pointed_at(&self) -> Option<Spot> {
        self.call.as_ref()?.pointing.mine.as_ref()?.at()
    }

    fn closer_by(&self, screen: u64) -> Option<f32> {
        let call = self.call.as_ref()?;
        Some(call.in_room(screen)?.times(call.closer(screen)))
    }

    fn points_from(&self, screen: u64) -> Option<(f32, f32)> {
        let call = self.call.as_ref()?;
        let pointed = self.pointed_at().map(Spot::shares);
        let middle = || Some(share_of(call.lies(screen)?, call.frame()?.center()));
        pointed.or_else(middle)
    }

    pub(crate) fn looks_at(&self, screen: u64) -> Option<Point<Pixels>> {
        let call = self.call.as_ref()?;
        let (lies, frame) = (call.lies(screen)?, call.frame()?);
        let Some(spot) = self.pointed_at() else {
            return Some(frame.center());
        };
        let (across, down) = spot.shares();
        let within = Point {
            x: lies.size.width * across,
            y: lies.size.height * down,
        };
        Some(lies.origin + within)
    }

    pub(crate) fn points_under(&mut self, screen: u64, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(call) = &self.call else { return };
        let mine = (call.pointing.mine.as_ref()).filter(|mine| mine.screen == screen);
        let points = mine.is_some_and(|mine| mine.at().is_some() & !mine.by_keys);
        let Some(lies) = call.lies(screen).filter(|_| points) else {
            return;
        };
        match lies.contains(&at) {
            true => self.moves(screen, spot_on(lies, at), cx),
            false => self.goes_off(cx),
        }
    }

    fn shows_your_pointer(&mut self, cx: &mut Context<Self>) {
        let call = self.call.as_mut();
        if let Some(mine) = call.and_then(|call| call.pointing.mine.as_mut()) {
            mine.by_keys = true;
        }
        cx.notify();
    }

    fn moves(&mut self, screen: u64, spot: Spot, cx: &mut Context<Self>) {
        let host = cx.host();
        let Some(mine) = self.hand(screen, cx) else {
            return;
        };
        let was_by_keys = std::mem::take(&mut mine.by_keys);
        if was_by_keys {
            cx.notify();
        }
        match mine.hand {
            Hand::Drawing(_) => {
                mine.draw(spot, &host);
                cx.notify();
            }
            Hand::Off | Hand::Over(_) => mine.hover(spot, &host),
        }
    }

    fn begins(&mut self, screen: u64, spot: Spot, cx: &mut Context<Self>) {
        let host = cx.host();
        if let Some(mine) = self.hand(screen, cx) {
            mine.begin(spot, &host);
            cx.notify();
        }
    }

    fn drawing(&self) -> bool {
        let mine = self
            .call
            .as_ref()
            .and_then(|call| call.pointing.mine.as_ref());
        mine.is_some_and(|mine| matches!(mine.hand, Hand::Drawing(_)))
    }

    fn ends(&mut self, leaves: Leaves, cx: &mut Context<Self>) {
        let host = cx.host();
        let call = self.call.as_mut();
        let Some(mine) = call.and_then(|call| call.pointing.mine.as_mut()) else {
            return;
        };
        let Hand::Drawing(spots) = &mine.hand else {
            return;
        };
        match (leaves, spots.last().copied()) {
            (Leaves::Pointer, Some(last)) => mine.hover(last, &host),
            (Leaves::Nothing, _) | (_, None) => mine.leave(&host),
        }
        cx.notify();
    }

    fn goes_off(&mut self, cx: &mut Context<Self>) {
        let host = cx.host();
        let call = self.call.as_mut();
        let mine = call.and_then(|call| call.pointing.mine.as_mut());
        if let Some(mine) = mine.filter(|mine| matches!(mine.hand, Hand::Over(_))) {
            mine.leave(&host);
        }
    }
}

pub(crate) fn over(
    view: &Huddle,
    screen: u64,
    touch: bool,
    cx: &mut Context<Huddle>,
) -> Option<Stateful<Div>> {
    let (call, me) = (view.call.as_ref()?, view.session.account?);
    let framed = cx.listener(|view: &mut Huddle, bounds: &Bounds<Pixels>, _, cx| {
        let Some(call) = &mut view.call else { return };
        if call.pointing.frame != Some(*bounds) {
            call.pointing.frame = Some(*bounds);
            cx.notify();
        }
    });
    let frame = sensor("huddle-picture-at", div().size_full())
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .size_full()
        .on_bounds(framed);
    let picture = (call.lies(screen).zip(call.pointing.frame))
        .map(|(lies, frame)| pictured(view, call, (screen, me), lies, frame, touch, cx));
    let over = div()
        .id("huddle-pointing")
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .size_full()
        .child(frame)
        .children(picture);
    Some(over)
}

fn pictured(
    view: &Huddle,
    call: &Call,
    (screen, me): (u64, u64),
    lies: Bounds<Pixels>,
    frame: Bounds<Pixels>,
    touch: bool,
    cx: &mut Context<Huddle>,
) -> Stateful<Div> {
    let from = lies.origin - frame.origin;
    let theirs = (call.pointing.others.iter()).filter(|(_, theirs)| theirs.screen == screen);
    let lines = theirs.clone().filter_map(|(who, theirs)| {
        let group = theirs.group.filter(|_| !theirs.line.is_empty())?;
        let id = format!("huddle-line-{who}-{group}");
        Some(line(id, &theirs.line, lies.size, call.ink(*who, me)))
    });
    let yours = call.pointing.mine.as_ref().and_then(|mine| {
        let Hand::Drawing(spots) = &mine.hand else {
            return None;
        };
        let id = format!("huddle-line-yours-{}", mine.lines);
        (mine.screen == screen).then(|| line(id, spots, lies.size, call.ink(me, me)))
    });
    let pointers = theirs.filter_map(|(who, theirs)| {
        let draws = !theirs.line.is_empty();
        let ink = call.ink(*who, me);
        Some(pointer(*who, &view.name(*who), theirs.at?, draws, ink))
    });
    let yours_by_keys = (call.pointing.mine.as_ref())
        .filter(|mine| mine.by_keys & (mine.screen == screen))
        .and_then(|mine| {
            let draws = matches!(mine.hand, Hand::Drawing(_));
            Some(pointer(me, say!(you), mine.at()?, draws, call.ink(me, me)))
        });
    let picture = div()
        .id("huddle-pointed-at")
        .absolute()
        .left(from.x)
        .top(from.y)
        .w(lies.size.width)
        .h(lies.size.height)
        .children(lines)
        .children(yours)
        .children(pointers)
        .children(yours_by_keys);
    match screen == me {
        true => picture,
        false => takes_your_hand(picture, view, screen, lies, touch, cx),
    }
}

fn share_of(lies: Bounds<Pixels>, at: Point<Pixels>) -> (f32, f32) {
    let within = at - lies.origin;
    (within.x / lies.size.width, within.y / lies.size.height)
}

fn spot_on(lies: Bounds<Pixels>, at: Point<Pixels>) -> Spot {
    let (across, down) = share_of(lies, at);
    Spot::at(across, down)
}

fn takes_your_hand(
    picture: Stateful<Div>,
    view: &Huddle,
    screen: u64,
    lies: Bounds<Pixels>,
    touch: bool,
    cx: &mut Context<Huddle>,
) -> Stateful<Div> {
    let spot = move |at: Point<Pixels>| spot_on(lies, at);
    let lifted = |leaves: Leaves, cx: &mut Context<Huddle>| {
        cx.listener(move |view: &mut Huddle, _: &MouseUpEvent, _, cx| view.ends(leaves, cx))
    };
    let picture = picture
        .role(Role::Group)
        .aria_label(words::point_at(&view.name(screen), touch))
        .on_mouse_move(
            cx.listener(move |view: &mut Huddle, event: &MouseMoveEvent, _, cx| {
                let points = match touch {
                    true => view.drawing(),
                    false => !view.is_carrying(screen, event),
                };
                if points {
                    view.moves(screen, spot(event.position), cx)
                }
            }),
        )
        .on_mouse_up_out(MouseButton::Left, lifted(Leaves::Nothing, cx));
    if touch {
        return picture
            .on_aux_click(
                cx.listener(move |view: &mut Huddle, event: &ClickEvent, _, cx| {
                    view.begins(screen, spot(event.position()), cx)
                }),
            )
            .on_mouse_up(MouseButton::Left, lifted(Leaves::Nothing, cx))
            .on_press_cancel(
                cx.listener(|view: &mut Huddle, _: &(), _, cx| view.ends(Leaves::Nothing, cx)),
            );
    }
    let theme = *cx.global::<Theme>();
    let looks = |look: Look| {
        cx.listener(move |view: &mut Huddle, _: &KeyDownEvent, _, cx| {
            view.looks_by_key(screen, look, cx)
        })
    };
    let [closer, further, whole] = [ZOOM_IN, ZOOM_OUT, FIT].map(|shortcut| shortcut.said(cx));
    let picture = design::focus_shown(picture.focusable(), &theme, |style| style)
        .aria_description(words::pointing_keys(closer, further, whole))
        .on_own_shortcut(ZOOM_IN, looks(Look::Closer))
        .on_own_shortcut(ZOOM_OUT, looks(Look::Further))
        .on_own_shortcut(FIT, looks(Look::Whole))
        .consumes_own_keys(KEYS)
        .on_key_down(
            cx.listener(move |view: &mut Huddle, event: &KeyDownEvent, _, cx| {
                view.points_by(screen, &event.keystroke, cx)
            }),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |view: &mut Huddle, event: &MouseDownEvent, _, cx| {
                if !twice(event) {
                    view.begins(screen, spot(event.position), cx)
                }
            }),
        )
        .on_mouse_up(MouseButton::Left, lifted(Leaves::Pointer, cx))
        .on_hover(cx.listener(|view: &mut Huddle, over: &bool, _, cx| {
            if !over {
                view.goes_off(cx)
            }
        }));
    talk::heard(picture, cx)
}

fn fades(timing: Timing) -> Option<Exit> {
    let gone = StyleRefinement {
        opacity: Some(0.),
        ..Default::default()
    };
    Some(Exit {
        pose: Pose {
            style: Some(gone),
            ..Default::default()
        },
        timing,
        ..Default::default()
    })
}

fn line(id: String, spots: &[Spot], picture: Size<Pixels>, ink: Hsla) -> Stateful<Div> {
    let (across, down) = (f32::from(picture.width), f32::from(picture.height));
    let mut points = spots.iter().map(|spot| {
        let (x, y) = spot.shares();
        [x * across, y * down]
    });
    let begins = points.next().map(CanvasSegment::Move);
    let path = begins.into_iter().chain(points.map(CanvasSegment::Line));
    let drawn = CanvasCommand::Draw {
        shape: CanvasShape::Path(path.collect()),
        fill: None,
        even_odd: false,
        stroke: Some(CanvasStroke {
            color: ink,
            width: LINE_WIDTH,
            cap: CanvasLineCap::Round,
            join: CanvasLineJoin::Round,
            dash: Vec::new(),
            dash_offset: 0,
        }),
    };
    div()
        .id(SharedString::from(id))
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .size_full()
        .motion(Motion {
            exit: fades(SEEN),
            ..Default::default()
        })
        .child(canvas().size_full().draw([drawn]))
}

fn pointer(who: u64, name: &str, at: Spot, draws: bool, ink: Hsla) -> Stateful<Div> {
    let (across, down) = at.shares();
    let [tip, rest @ ..] = ARROW.map(|[x, y]| [x + ARROW_EDGE, y + ARROW_EDGE]);
    let segments = std::iter::once(CanvasSegment::Move(tip))
        .chain(rest.map(CanvasSegment::Line))
        .chain([CanvasSegment::Close]);
    let arrow = CanvasCommand::Draw {
        shape: CanvasShape::Path(segments.collect()),
        fill: Some(ink),
        even_odd: false,
        stroke: Some(CanvasStroke {
            color: white(),
            width: ARROW_EDGE,
            cap: CanvasLineCap::Round,
            join: CanvasLineJoin::Round,
            dash: Vec::new(),
            dash_offset: 0,
        }),
    };
    let appears = design::appears();
    let exit = match draws {
        true => fades(SEEN),
        false => appears.exit,
    };
    let tag = div()
        .absolute()
        .left(px(11.))
        .top(px(15.))
        .h(px(20.))
        .px(px(7.))
        .flex()
        .items_center()
        .rounded(px(5.))
        .bg(ink)
        .text_color(white())
        .text_type(design::text::SECONDARY)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .child(name.to_owned());
    div()
        .id(SharedString::from(format!("huddle-pointer-{who}")))
        .absolute()
        .left(relative(across))
        .top(relative(down))
        .motion(Motion {
            enter: appears.enter,
            exit,
            ..Default::default()
        })
        .child(
            canvas()
                .absolute()
                .left(px(-ARROW_EDGE))
                .top(px(-ARROW_EDGE))
                .w(px(18.))
                .h(px(22.))
                .draw([arrow]),
        )
        .child(tag)
}
