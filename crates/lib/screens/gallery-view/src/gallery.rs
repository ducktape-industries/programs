//! Which page is seen, how close, where a finger holds it, how far what moves on it has played, and the
//! colours read for its ground.
use std::collections::BTreeMap;

use view::closer::{Closer, InRoom};
use view::design::{PlayAct, PlayTold, Played};
use view::methods::{FileShrink, ShrinkPicture};
use view::prelude::*;
use view::wire::interactivity::TouchPhase;
use view::{Div, Img, Point, Stateful};

use crate::place::{PicturePlace, Up};

const BETWEEN: f32 = 24.;

/// What a gallery's pages show, as the view that opened them holds it: a picture and its size once it can
/// be drawn, and the chunks its colours are read of once they are known, none where there is no picture.
pub trait Pages: 'static {
    fn name(&self, at: usize) -> &str;
    fn picture(&self, at: usize) -> Option<(Img, (u32, u32))>;
    fn chunks(&self, at: usize) -> Option<Option<Vec<[u8; 32]>>>;
}

pub struct Gallery<P> {
    from: String,
    which: Vec<u64>,
    pub pages: P,
    selected: usize,
    room: Option<Bounds<Pixels>>,
    closer: Option<Closer>,
    motion: Motion,
    played: BTreeMap<usize, Played>,
    reads_colours: bool,
    grounds: Vec<Ground>,
    reading: Option<Task<()>>,
    telling: design::Results,
}

/// What a page's ground is drawn of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ground {
    Unread,
    Plain,
    Tones { upper: [u8; 3], lower: [u8; 3] },
}

impl Ground {
    fn of(halves: &[[u8; 4]]) -> Self {
        let &[[red, green, blue, _], [r, g, b, _]] = halves else {
            return Self::Plain;
        };
        Self::Tones {
            upper: [red, green, blue],
            lower: [r, g, b],
        }
    }
}

#[derive(Clone, Copy, Default)]
enum Motion {
    #[default]
    Idle,
    Drag(Point<Pixels>),
    Swipe(Swipe),
}

/// A finger's way across since it came down, and which way across it last went.
#[derive(Clone, Copy)]
struct Swipe {
    x: f32,
    y: f32,
    toward: f32,
}

impl Swipe {
    fn on(self, x: f32, y: f32) -> Self {
        Self {
            x: self.x + x,
            y: self.y + y,
            toward: if x == 0. { self.toward } else { x },
        }
    }

    fn across(self) -> Option<Step> {
        let step = match self.x < 0. {
            true => Step::Next,
            false => Step::Previous,
        };
        (self.x.abs() > self.y.abs()).then_some(step)
    }

    fn turns(self) -> Option<Step> {
        self.across().filter(|_| self.x * self.toward > 0.)
    }
}

#[derive(Clone, Copy)]
pub enum Step {
    Previous,
    Next,
}

#[derive(Clone, Copy)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Copy)]
pub enum Action {
    Select(Step),
    Fit,
    Grow,
    Shrink,
    Arrow(Direction, bool),
    Bounds(Bounds<Pixels>),
    Pinch(Point<Pixels>, f32),
    Press(Point<Pixels>),
    Drag(Point<Pixels>),
    Release,
    Leave,
    Wheel(TouchPhase, f32, f32),
}

pub(crate) struct Draw {
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) factor: f32,
}

impl<P: Pages> Gallery<P> {
    pub fn open(
        (from, which): (String, Vec<u64>),
        pages: P,
        selected: usize,
        reads_colours: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut gallery = Self::of((from, which), pages, selected, reads_colours);
        gallery.read_grounds(cx);
        gallery
    }

    fn of(
        (from, which): (String, Vec<u64>),
        pages: P,
        selected: usize,
        reads_colours: bool,
    ) -> Self {
        Self {
            from,
            pages,
            selected,
            room: None,
            closer: None,
            motion: Motion::Idle,
            played: BTreeMap::new(),
            reads_colours,
            grounds: vec![Ground::Unread; which.len()],
            which,
            reading: None,
            telling: design::Results::default(),
        }
    }

    pub fn read_grounds(&mut self, cx: &mut Context<Self>) {
        let may_read = self.reads_colours && self.reading.is_none();
        let Some((at, chunks)) = may_read.then(|| self.unread()).flatten() else {
            return;
        };
        let ask = chunks.map(|blobs| {
            cx.host().ask::<FileShrink>(ShrinkPicture {
                blobs,
                columns: 1,
                rows: 2,
            })
        });
        let reading = cx.spawn(async move |this, cx| {
            let ground = match ask {
                Some(ask) => ask.await.map_or(Ground::Plain, |cells| Ground::of(&cells)),
                None => Ground::Plain,
            };
            let _ = this.update(cx, |gallery, cx| gallery.ground_read(at, ground, cx));
        });
        self.reading = Some(reading);
    }

    fn unread(&self) -> Option<(usize, Option<Vec<[u8; 32]>>)> {
        (self.near())
            .filter(|&at| self.grounds[at] == Ground::Unread)
            .find_map(|at| Some((at, self.pages.chunks(at)?)))
    }

    fn ground_read(&mut self, at: usize, ground: Ground, cx: &mut Context<Self>) {
        self.grounds[at] = ground;
        self.reading = None;
        self.read_grounds(cx);
        cx.notify();
    }

    pub fn act(&mut self, action: Action, cx: &mut Context<Self>) -> bool {
        let size = self.size();
        let row = f32::from(design::POINTER.row.to_pixels(cx.rem_size()));
        let state = |g: &Self| (g.room, g.selected, g.closer, g.dragging(), g.held());
        let before = state(self);
        self.apply(action, size, row);
        let after = state(self);
        let moved = after != before;
        if moved {
            cx.notify();
        }
        let stepped = after.1 != before.1;
        if stepped {
            self.read_grounds(cx);
        }
        let zooms = matches!(action, Action::Fit | Action::Grow | Action::Shrink);
        let told = match (stepped, zooms && moved) {
            (true, _) => Some(format!("{}, {}", self.name(), self.turn())),
            (false, true) => size.and_then(|size| self.draw(size)).map(|draw| {
                say!(
                    zoom_factor,
                    factor = format_args!("{:.0}", draw.factor * 100.)
                )
            }),
            (false, false) => None,
        };
        if let Some(told) = told {
            self.telling.say(told);
        }
        stepped
    }

    /// What the host says of the picture on a page, as it plays.
    pub(crate) fn told(&mut self, at: usize, state: &MediaState, cx: &mut Context<Self>) {
        let told = self.played.entry(at).or_default().told(state);
        let is_said = told != PlayTold::Nothing && at == self.selected;
        if is_said {
            cx.notify();
        }
    }

    pub(crate) fn play(&mut self, act: PlayAct, cx: &mut Context<Self>) {
        if self.played.entry(self.selected).or_default().does(act) {
            cx.notify();
        }
    }

    pub(crate) fn played(&self, at: usize) -> Played {
        self.played.get(&at).cloned().unwrap_or_default()
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn count(&self) -> usize {
        self.which.len()
    }

    pub fn name(&self) -> &str {
        self.pages.name(self.selected)
    }

    pub(crate) fn turn(&self) -> String {
        say!(at_of_files, at = self.selected + 1, files = self.count())
    }

    pub fn reads_colours(&self) -> bool {
        self.reads_colours
    }

    pub(crate) fn says(&self, cx: &App) -> Stateful<Div> {
        self.telling.told_in("gallery/told", cx)
    }

    pub(crate) fn size(&self) -> Option<(u32, u32)> {
        self.pages.picture(self.selected).map(|(_, size)| size)
    }

    pub fn can_step(&self, step: Step) -> bool {
        match step {
            Step::Previous => self.selected > 0,
            Step::Next => self.selected + 1 < self.count(),
        }
    }

    pub(crate) fn place(&self) -> PicturePlace<'_> {
        PicturePlace {
            files: &self.from,
            which: self.which[self.selected],
        }
    }

    pub fn up(&self) -> Option<Up> {
        self.draw(self.size()?)?;
        Some(Up {
            files: self.from.clone(),
            which: self.which[self.selected],
        })
    }

    pub(crate) fn zoomed(&self) -> bool {
        self.closer.is_some()
    }

    pub(crate) fn dragging(&self) -> bool {
        matches!(self.motion, Motion::Drag(_))
    }

    pub(crate) fn near(&self) -> impl Iterator<Item = usize> + use<P> {
        let last = self.count();
        let (here, before) = (self.selected, self.selected.checked_sub(1));
        [Some(here), Some(here + 1), before]
            .into_iter()
            .flatten()
            .filter(move |&at| at < last)
    }

    /// Whether the host told the room its pictures lie in, so that they have a place there.
    pub(crate) fn has_its_room(&self) -> bool {
        self.room.is_some()
    }

    fn page(&self) -> Option<f32> {
        self.room.map(|room| f32::from(room.size.width) + BETWEEN)
    }

    pub(crate) fn held(&self) -> Option<f32> {
        let Motion::Swipe(swipe) = self.motion else {
            return None;
        };
        let (step, page) = (swipe.across()?, self.page()?);
        self.can_step(step).then(|| swipe.x.clamp(-page, page))
    }

    pub(crate) fn left(&self, at: usize) -> Option<f32> {
        let pages_on = at as f32 - self.selected as f32;
        Some(pages_on * self.page()? + self.held().unwrap_or_default())
    }

    pub(crate) fn covers(&self, at: usize) -> f32 {
        let turned = match (self.held(), self.page()) {
            (Some(held), Some(page)) => -held / page,
            _ => 0.,
        };
        (self.selected as f32 + turned - at as f32 + 1.).clamp(0., 1.)
    }

    pub(crate) fn ground(&self, at: usize) -> Ground {
        self.grounds[at]
    }

    pub(crate) fn below(&self, size: Option<(u32, u32)>) -> Option<f32> {
        let room = f32::from(self.room?.size.height);
        let picture = size.and_then(|size| self.draw(size));
        Some(picture.map_or(room, |draw| (draw.top + draw.height).min(room)))
    }

    pub(crate) fn wide(&self) -> f32 {
        self.room.map_or(0., |room| f32::from(room.size.width))
    }

    fn in_room(&self, size: (u32, u32)) -> Option<InRoom> {
        Some(InRoom::filling(self.room?.size, size)?.no_larger_than_it_is())
    }

    pub(crate) fn draw(&self, size: (u32, u32)) -> Option<Draw> {
        self.drawn_at(self.closer, size)
    }

    pub(crate) fn draw_beside(&self, size: (u32, u32)) -> Option<Draw> {
        self.drawn_at(None, size)
    }

    fn drawn_at(&self, closer: Option<Closer>, size: (u32, u32)) -> Option<Draw> {
        let picture = self.in_room(size)?;
        let lies = picture.lies(closer);
        Some(Draw {
            left: lies.origin.x.into(),
            top: lies.origin.y.into(),
            width: lies.size.width.into(),
            height: lies.size.height.into(),
            factor: picture.times(closer),
        })
    }

    fn select(&mut self, step: Step) {
        self.motion = Motion::Idle;
        if !self.can_step(step) {
            return;
        }
        self.selected = match step {
            Step::Previous => self.selected - 1,
            Step::Next => self.selected + 1,
        };
        self.closer = None;
    }

    fn wheel(&mut self, phase: TouchPhase, x: f32, y: f32, picture: Option<InRoom>) {
        if self.dragging() {
            return;
        }
        if matches!(phase, TouchPhase::Cancelled) {
            self.motion = Motion::Idle;
            return;
        }
        if self.zoomed() {
            if let Some(picture) = picture {
                self.pan(picture, x, y);
            }
            return;
        }
        if matches!(phase, TouchPhase::Started) {
            self.motion = Motion::Swipe(Swipe { x, y, toward: x });
            return;
        }
        let Motion::Swipe(swipe) = self.motion else {
            return;
        };
        let swipe = swipe.on(x, y);
        if matches!(phase, TouchPhase::Moved) {
            self.motion = Motion::Swipe(swipe);
            return;
        }
        self.motion = Motion::Idle;
        if let Some(step) = swipe.turns() {
            self.select(step);
        }
    }

    fn pan(&mut self, picture: InRoom, x: f32, y: f32) {
        let by = Point { x: px(x), y: px(y) };
        self.closer = picture.moved(self.closer, by);
    }

    fn zoom(&mut self, picture: InRoom, by: f32, at: Point<Pixels>) {
        self.closer = picture.zoomed(self.closer, by, at);
    }

    fn apply(&mut self, action: Action, size: Option<(u32, u32)>, line: f32) {
        let picture = size.and_then(|size| self.in_room(size));
        match action {
            Action::Wheel(phase, x, y) => return self.wheel(phase, x, y, picture),
            Action::Drag(position) => {
                if let (Motion::Drag(from), Some(picture)) = (self.motion, picture) {
                    let delta = position - from;
                    self.motion = Motion::Drag(position);
                    self.pan(picture, delta.x.into(), delta.y.into());
                }
                return;
            }
            Action::Release if !self.dragging() => return,
            _ => self.motion = Motion::Idle,
        }
        match action {
            Action::Select(step) => self.select(step),
            Action::Bounds(bounds) => {
                self.room = Some(bounds);
                if let Some(picture) = size.and_then(|size| self.in_room(size)) {
                    self.closer = self.closer.and_then(|closer| picture.keeps(closer));
                }
            }
            Action::Fit => self.closer = None,
            Action::Arrow(key, repeated) if !self.zoomed() => {
                if !repeated {
                    match key {
                        Direction::Left => self.select(Step::Previous),
                        Direction::Right => self.select(Step::Next),
                        _ => (),
                    }
                }
            }
            _ => {
                let Some(picture) = picture else {
                    return;
                };
                match action {
                    Action::Grow => self.zoom(picture, 2., picture.middle()),
                    Action::Shrink => self.zoom(picture, 0.5, picture.middle()),
                    Action::Pinch(position, delta) => {
                        let at = position - self.room.unwrap().origin;
                        self.zoom(picture, 1. + delta, at);
                    }
                    Action::Press(at) if self.zoomed() => self.motion = Motion::Drag(at),
                    Action::Arrow(key, _) => match key {
                        Direction::Left => self.pan(picture, line, 0.),
                        Direction::Right => self.pan(picture, -line, 0.),
                        Direction::Up => self.pan(picture, 0., line),
                        Direction::Down => self.pan(picture, 0., -line),
                    },
                    _ => (),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
