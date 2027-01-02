//! How far a film or a picture that moves has played, and what takes it to any other moment: a line under
//! it ([`PlayLine::under`]), or, where it is seen large, the same line between its times with what holds it
//! ([`PlayLine::in_a_row`]). The host moves the line with the piece, so a view draws nothing as it plays.
use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::accesskit::{Action, ActionData};

use super::{Ladder, Orientation, lasted, rem, space};
use crate::motion::{Follows, Motion, Pose};
use crate::prelude::*;
use crate::{
    CursorStyle, Div, FontWeight, Img, PlayHandle, Plays, Rems, Stateful, Video, relative,
};

const GAP: Rems = rem(2.);
const TALL: Rems = rem(3.);
const TALL_HELD: Rems = rem(5.);
const TALL_TOUCHED: Rems = rem(6.);
const GRIP: (Rems, Rems) = (rem(4.), rem(16.));
const GRIP_TOUCHED: (Rems, Rems) = (rem(5.), rem(22.));
const REACH: (Rems, Rems) = (rem(6.), rem(3.));
const REACH_TOUCHED: (Rems, Rems) = (rem(28.), rem(13.));
const TAG: Rems = rem(88.);
const LEAST: Rems = rem(120.);
const IN_A_ROW: Rems = rem(200.);
const DIGIT: f32 = 0.6;
const LONGEST_STEP_MS: u64 = 5_000;

/// How one piece plays where a view draws it, kept by that view.
#[derive(Clone, Default)]
pub struct Played {
    handle: PlayHandle,
    stands: bool,
    said_by: SaidBy,
    is_over: bool,
    at_ms: u64,
    length_ms: u64,
    /// Where each line of it lies: from the window's left, and how wide.
    lines: BTreeMap<String, (f32, f32)>,
    hand: Option<Hand>,
    turn: u64,
}

/// Whose word it is that a piece stands.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum SaidBy {
    /// Of a picture, which is held wherever it is drawn: a view asks for it and shows what the host says.
    #[default]
    Host,
    /// Of a video, which plays in one place.
    View,
    /// A pause or a seek may still answer Idle until the player starts again.
    Resuming,
}

/// The line a hand has hold of, and how far along it.
#[derive(Clone)]
struct Hand {
    line: String,
    along: f32,
}

/// What a person does to a [`PlayLine`], handed to the [`Played`] it is drawn of. `Laid` is the host's word
/// of where a line lies.
#[derive(Clone, Debug, PartialEq)]
pub enum PlayAct {
    Laid { line: String, left: f32, wide: f32 },
    TakenAt { line: String, at: f32 },
    PulledBy(f32),
    LetGo,
    Back,
    On,
    ToTheStart,
    ToTheEnd,
    PlayOrPause,
}

/// What the host's word of a piece changes of what is drawn: the look of its line, or no more than the
/// second a view may say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayTold {
    Nothing,
    Second,
    Look,
}

impl Played {
    /// A video nobody plays yet, at its first picture.
    pub fn standing() -> Self {
        Self {
            stands: true,
            ..Self::asked_for()
        }
    }

    /// A video that plays because the person asked for it.
    pub fn asked_for() -> Self {
        Self {
            said_by: SaidBy::View,
            ..Self::default()
        }
    }

    /// `video` as it plays here, with what the host says of it going to `told`.
    pub fn of_a_video(
        &self,
        video: Video,
        told: impl Fn(&MediaState, &mut Window, &mut App) + 'static,
    ) -> Video {
        let stands = self.stands || self.hand.is_some();
        video.track(&self.handle).paused(stands).on_state(told)
    }

    /// `picture` as it plays here, where it moves, with what the host says of it going to `told`. It takes the
    /// `id` its line follows it by.
    pub fn of_a_picture(
        &self,
        id: impl Into<ElementId>,
        picture: Img,
        told: impl Fn(&MediaState, &mut Window, &mut App) + 'static,
    ) -> Stateful<Img> {
        let plays = Plays::new().track(&self.handle).on_state(told);
        picture.plays(plays).id(id)
    }

    /// How often its look has changed: what a row the view keeps drawn is drawn again by.
    pub fn turn(&self) -> u64 {
        self.turn
    }

    /// Whether the piece stands, but for the hand on its line.
    pub fn stands(&self) -> bool {
        self.stands
    }

    /// Whether the piece goes from a beginning to an end, so that a line says something of it.
    pub fn moves(&self) -> bool {
        self.length_ms > 0
    }

    pub fn told(&mut self, state: &MediaState) -> PlayTold {
        let seeks_while_held = self.said_by == SaidBy::Resuming
            && state.status == MediaStatus::Live
            && state.playback == Playback::Idle;
        if seeks_while_held {
            return PlayTold::Nothing;
        }
        let before = (self.length_ms, self.stands, self.is_over);
        let second = self.at_ms / 1_000;
        self.length_ms = state.length_ms;
        match state.status {
            MediaStatus::Starting if self.said_by == SaidBy::Resuming => {
                self.said_by = SaidBy::View;
            }
            MediaStatus::Live if self.hand.is_none() => {
                let held = state.playback == Playback::Idle;
                match self.said_by {
                    SaidBy::Host => self.stands = held,
                    SaidBy::View if held && self.moves() => self.stands = true,
                    SaidBy::Resuming => self.said_by = SaidBy::View,
                    SaidBy::View => {}
                }
                self.at_ms = state.at_ms;
            }
            MediaStatus::Gone if self.moves() => {
                self.at_ms = self.length_ms;
                self.is_over = true;
                self.stands = true;
            }
            _ => {}
        }
        let after = (self.length_ms, self.stands, self.is_over);
        match (after != before, self.at_ms / 1_000 != second) {
            (true, _) => {
                self.turn += 1;
                PlayTold::Look
            }
            (false, true) => PlayTold::Second,
            (false, false) => PlayTold::Nothing,
        }
    }

    /// Whether the act changed what is drawn.
    pub fn does(&mut self, act: PlayAct) -> bool {
        let does = self.act(act);
        self.turn += u64::from(does);
        does
    }

    fn act(&mut self, act: PlayAct) -> bool {
        match act {
            PlayAct::Laid { line, left, wide } => {
                let is_held = self.is_held_by(&line);
                self.lines.insert(line, (left, wide));
                return is_held;
            }
            PlayAct::TakenAt { line, at } => {
                if self.hand.is_none() && !self.stands {
                    self.asks_to_stand(true);
                }
                let along = at - self.lies(&line).0;
                self.goes_with(Hand { line, along });
            }
            PlayAct::PulledBy(by) => match self.hand.take() {
                Some(Hand { line, along }) => self.goes_with(Hand {
                    line,
                    along: along + by,
                }),
                None => return false,
            },
            PlayAct::LetGo => {
                let was_held = self.hand.take().is_some();
                if was_held && !self.stands {
                    self.asks_to_stand(false);
                }
                return was_held;
            }
            PlayAct::Back => self.go_to(self.at_ms.saturating_sub(self.step_ms())),
            PlayAct::On => self.go_to(self.at_ms + self.step_ms()),
            PlayAct::ToTheStart => self.go_to(0),
            PlayAct::ToTheEnd => self.go_to(self.length_ms),
            PlayAct::PlayOrPause if self.is_over => self.go_to(0),
            PlayAct::PlayOrPause => {
                self.stands = !self.stands;
                self.asks_to_stand(self.stands);
            }
        }
        true
    }

    /// Asks the host to have a picture stand or go on. A video is told by its own `paused`.
    fn asks_to_stand(&mut self, stands: bool) {
        match (self.said_by, stands) {
            (SaidBy::Host, true) => self.handle.hold(),
            (SaidBy::Host, false) => self.handle.go_on(),
            (_, true) => self.said_by = SaidBy::View,
            (_, false) => self.said_by = SaidBy::Resuming,
        }
    }

    fn step_ms(&self) -> u64 {
        (self.length_ms / 20).clamp(1, LONGEST_STEP_MS)
    }

    fn goes_with(&mut self, hand: Hand) {
        self.hand = Some(hand);
        let share = f64::from(self.share());
        self.go_to((share * self.length_ms as f64) as u64);
    }

    fn go_to(&mut self, at_ms: u64) {
        self.at_ms = at_ms.min(self.length_ms);
        if std::mem::take(&mut self.is_over) {
            self.stands = false;
            if self.said_by != SaidBy::Host {
                self.said_by = SaidBy::Resuming;
            }
        }
        self.handle.go_to(self.at_ms);
    }

    fn lies(&self, line: &str) -> (f32, f32) {
        self.lines.get(line).copied().unwrap_or_default()
    }

    fn is_held_by(&self, line: &str) -> bool {
        self.hand.as_ref().is_some_and(|hand| hand.line == line)
    }

    fn share(&self) -> f32 {
        let (part, whole) = match &self.hand {
            Some(hand) => (hand.along, self.lies(&hand.line).1),
            None => (self.at_ms as f32, self.length_ms as f32),
        };
        match whole > 0. {
            true => (part / whole).clamp(0., 1.),
            false => 0.,
        }
    }

    fn times(&self) -> (String, String) {
        (lasted(self.at_ms), lasted(self.length_ms))
    }
}

type Does = Rc<dyn Fn(&PlayAct, &mut Window, &mut App)>;

/// The line of the piece that is drawn under the id `piece`: what is done to it goes to `does`, and from
/// there to [`Played::does`]. There is none for a piece that does not move.
pub struct PlayLine<'a> {
    id: String,
    piece: ElementId,
    played: &'a Played,
    does: Does,
}

pub fn play_line(
    id: impl Into<String>,
    piece: impl Into<ElementId>,
    played: &Played,
    does: impl Fn(&PlayAct, &mut Window, &mut App) + 'static,
) -> Option<PlayLine<'_>> {
    played.moves().then(|| PlayLine {
        id: id.into(),
        piece: piece.into(),
        played,
        does: Rc::new(does),
    })
}

/// What a place keeps free beneath a piece `wide` pixels across, whether its line is there yet or not,
/// where what comes next is drawn over what hangs into it.
pub fn play_room(wide: f32, ladder: &Ladder, cx: &App) -> Rems {
    let (tall, grip) = match ladder.touch {
        true => (TALL_TOUCHED, GRIP_TOUCHED.1),
        false => (TALL_HELD, GRIP.1),
    };
    match has_a_way(wide, cx) {
        true => GAP + tall * 0.5 + grip * 0.5,
        false => Rems::ZERO,
    }
}

/// Whether a hand has a way to go along a piece so wide.
fn has_a_way(wide: f32, cx: &App) -> bool {
    px(wide) >= LEAST.to_pixels(cx.rem_size())
}

impl PlayLine<'_> {
    /// Just beneath what holds the piece, apart from it so that a dark picture's edge doesn't swallow it. It
    /// takes no room of its own ([`play_room`]). A piece `wide` pixels across has none where a hand would
    /// have no way to go.
    pub fn under(self, wide: f32, ladder: &Ladder, theme: &Theme, cx: &App) -> Option<AnyElement> {
        if !has_a_way(wide, cx) {
            return None;
        }
        let (over, below) = match ladder.touch {
            true => REACH_TOUCHED,
            false => REACH,
        };
        let line = self.line(over, self.is_held(), ladder, theme);
        let hangs = div()
            .absolute()
            .left_0()
            .top(relative(1.))
            .mt(GAP)
            .w_full()
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(-over)
                    .w_full()
                    .h(over + TALL + below)
                    .child(line),
            )
            .children(self.tag(ladder, theme, cx));
        Some(hangs.into_any_element())
    }

    /// With what holds the piece and has it go on, where it is and how long it is, in the room its row gives.
    /// The line stays where it is while the time beside it changes.
    pub fn in_a_row(self, ladder: &Ladder, theme: &Theme) -> Div {
        let stands = self.played.stands();
        let (glyph, name) = match stands {
            true => ("play", say!(play)),
            false => ("pause", say!(pause)),
        };
        let does = self.does.clone();
        let press = move |_: &ClickEvent, window: &mut Window, app: &mut App| {
            does(&PlayAct::PlayOrPause, window, app)
        };
        let glyph = super::icon(glyph, ladder.icon);
        let hold = super::icon_button(self.part("hold"), glyph, name, ladder, theme, press);
        let (at, length) = self.played.times();
        let time = |said: String| {
            let wide = ladder.secondary.size * (DIGIT * length.len() as f32);
            let time = div().flex_none().min_w(wide).text_type(ladder.secondary);
            time.child(said)
        };
        let over = (ladder.hit - TALL) * 0.5;
        let line = self.line(over, true, ladder, theme);
        div()
            .flex_1()
            .min_w(IN_A_ROW)
            .flex()
            .items_center()
            .gap(space::SM)
            .child(hold)
            .child(time(at).text_right().text_color(theme.foreground))
            .child(div().flex_1().h(ladder.hit).child(line))
            .child(time(length.clone()).text_color(theme.muted))
    }

    fn is_held(&self) -> bool {
        self.played.is_held_by(&self.id)
    }

    fn part(&self, part: &str) -> ElementId {
        ElementId::Name(format!("{}/{part}", self.id).into())
    }

    fn follows(&self, own: f32) -> Motion {
        if self.is_held() {
            return super::stands();
        }
        let at_its_end = gpui::StyleRefinement::default().left(relative(own + 1.));
        Motion {
            follows: Some(Follows {
                pose: Pose {
                    style: Some(at_its_end),
                    ..Pose::default()
                },
                plays: Some(self.piece.clone()),
                ..Follows::default()
            }),
            ..Motion::default()
        }
    }

    fn goes(&self, own: f32) -> gpui::DefiniteLength {
        match self.is_held() {
            true => relative(own + self.played.share()),
            false => relative(own),
        }
    }

    /// The line, `over` pixels down the box it is taken hold of by, with its grip where `is_gripped` or a
    /// pointer is on it.
    fn line(&self, over: Rems, is_gripped: bool, ladder: &Ladder, theme: &Theme) -> AnyElement {
        let group = SharedString::from(format!("{}/line", self.id));
        let thick = match (self.is_held(), ladder.touch) {
            (false, _) => TALL,
            (true, false) => TALL_HELD,
            (true, true) => TALL_TOUCHED,
        };
        let (grip_wide, grip_tall) = match ladder.touch {
            true => GRIP_TOUCHED,
            false => GRIP,
        };
        let fill = div()
            .id(self.part("played"))
            .absolute()
            .top_0()
            .left(self.goes(-1.))
            .size_full()
            .bg(theme.foreground)
            .motion(self.follows(-1.));
        let track = div()
            .absolute()
            .left_0()
            .top(over)
            .w_full()
            .h(thick)
            .overflow_hidden()
            .bg(theme.border_strong)
            .group_hover(group.clone(), |track| track.h(TALL_HELD))
            .child(fill);
        let grip = div()
            .id(self.part("grip"))
            .w(grip_wide)
            .h_full()
            .bg(theme.foreground)
            .when(!is_gripped, |grip| {
                grip.opacity(0.)
                    .group_hover(group.clone(), |grip| grip.opacity(1.))
            });
        let along = div()
            .id(self.part("along"))
            .absolute()
            .top_0()
            .left(self.goes(0.))
            .size_full()
            .motion(self.follows(0.))
            .child(grip);
        let way = div()
            .absolute()
            .left(-grip_wide * 0.5)
            .right(-grip_wide * 0.5)
            .top(over + thick * 0.5 - grip_tall * 0.5)
            .h(grip_tall)
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right(grip_wide)
                    .h_full()
                    .child(along),
            );
        let (laid, name) = (self.does.clone(), self.id.clone());
        let room = sensor(self.part("room"), div().size_full())
            .absolute()
            .inset_0()
            .on_bounds(move |room: &Bounds<Pixels>, window, app| {
                let laid_out = PlayAct::Laid {
                    line: name.clone(),
                    left: room.origin.x.into(),
                    wide: room.size.width.into(),
                };
                laid(&laid_out, window, app)
            });
        let drawn = div()
            .group(group)
            .relative()
            .size_full()
            .child(room)
            .child(track)
            .child(way);
        let handle = resize_handle(self.part("line"), drawn)
            .size_full()
            .cursor(CursorStyle::PointingHand);
        super::focus_shown(self.is_taken(handle), theme, |line| line).into_any_element()
    }

    fn is_taken(&self, handle: crate::ResizeHandle) -> crate::ResizeHandle {
        let act = |act: PlayAct| {
            let does = self.does.clone();
            move |_: Option<&ActionData>, window: &mut Window, app: &mut App| {
                does(&act, window, app)
            }
        };
        let (taken, pulled) = (self.does.clone(), self.does.clone());
        let (let_go, keyed) = (self.does.clone(), self.does.clone());
        let line = self.id.clone();
        let (at, length) = self.played.times();
        handle
            .on_mouse_down(MouseButton::Left, move |event, window, app| {
                let taken_at = PlayAct::TakenAt {
                    line: line.clone(),
                    at: event.position.x.into(),
                };
                taken(&taken_at, window, app)
            })
            .on_drag(move |(by, _), window, app| {
                pulled(&PlayAct::PulledBy((*by).into()), window, app)
            })
            .on_release(move |_, window, app| let_go(&PlayAct::LetGo, window, app))
            .role(Role::Slider)
            .aria_label(say!(how_far_it_has_played))
            .aria_orientation(Orientation::Horizontal)
            .aria_value(say!(time_of_its_length, at, length))
            .aria_numeric_value(self.played.at_ms as f64 / 1_000.)
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(self.played.length_ms as f64 / 1_000.)
            .aria_numeric_value_step(self.played.step_ms() as f64 / 1_000.)
            .on_a11y_action(Action::Increment, act(PlayAct::On))
            .on_a11y_action(Action::Decrement, act(PlayAct::Back))
            .focusable()
            .tab_stop(true)
            .consumes_own_keys(["left", "right", "home", "end", "space"])
            .on_key_down(move |event, window, app| {
                let act = match event.keystroke.key.as_str() {
                    "left" => PlayAct::Back,
                    "right" => PlayAct::On,
                    "home" => PlayAct::ToTheStart,
                    "end" => PlayAct::ToTheEnd,
                    "space" => PlayAct::PlayOrPause,
                    _ => return,
                };
                if !event.keystroke.modifiers.modified() {
                    keyed(&act, window, app)
                }
            })
    }

    /// The moment under the hand, over the grip and never past an end of the line.
    fn tag(&self, ladder: &Ladder, theme: &Theme, cx: &App) -> Option<AnyElement> {
        let (_, wide) = self.is_held().then(|| self.played.lies(&self.id))?;
        let root = cx.rem_size();
        let half = f32::from(TAG.to_pixels(root)) / 2.;
        let (at, length) = self.played.times();
        let middle = (self.played.share() * wide).clamp(half, (wide - half).max(half));
        let tag = div()
            .flex_none()
            .px(space::XS)
            .py(space::HAIR)
            .bg(theme.foreground)
            .text_color(theme.background)
            .text_type(ladder.secondary)
            .font_weight(FontWeight::MEDIUM)
            .child(format!("{at} / {length}"));
        let grip_tall = match ladder.touch {
            true => GRIP_TOUCHED.1,
            false => GRIP.1,
        };
        let above = div()
            .absolute()
            .left(px(middle - half))
            .bottom(grip_tall * 0.5 + space::XXS)
            .w(TAG)
            .flex()
            .justify_center()
            .child(tag);
        Some(above.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};

    use super::super::POINTER;
    use super::*;
    use crate::methods::Capability;
    use crate::testing::TestAppContext;
    use crate::wire::{ElementIdWire, Node, PlayCommand, VideoFile};

    const LINE: &str = "watched/line";

    #[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
    enum Shown {
        #[default]
        Beneath,
        Twice,
        Large,
        LargeVideo,
    }

    #[derive(Default, Serialize, Deserialize)]
    struct Watched {
        #[serde(skip)]
        played: Played,
        failed: String,
        shown: Shown,
    }

    impl View for Watched {
        const NAME: &'static str = "Watched";
        const CAPABILITIES: &'static [Capability] = &[Capability::Sound];
    }

    fn piece(watched: &Watched, cx: &mut Context<Watched>) -> AnyElement {
        let told = cx.listener(|watched: &mut Watched, state: &MediaState, _, cx| {
            if state.status == MediaStatus::Failed {
                watched.failed = state.detail.clone();
                cx.notify();
            }
            if watched.played.told(state) == PlayTold::Look {
                cx.notify();
            }
        });
        if watched.shown == Shown::LargeVideo {
            let film = VideoFile {
                name: "duck.mp4".into(),
                blobs: vec![[7; 32]],
                lengths: vec![9],
            };
            let film = watched.played.of_a_video(video("film", film), told);
            return film.into_any_element();
        }
        let film = blob_img(vec![format!("sha256:{}", "ab".repeat(32))]);
        let film = watched.played.of_a_picture("film", film, told);
        film.into_any_element()
    }

    fn line(id: &str, watched: &Watched, cx: &mut Context<Watched>) -> Option<AnyElement> {
        let does = cx.listener(|watched: &mut Watched, act: &PlayAct, _, cx| {
            if watched.played.does(act.clone()) {
                cx.notify();
            }
        });
        let theme = Theme::light();
        let line = play_line(id, "film", &watched.played, does)?;
        match watched.shown {
            Shown::Beneath | Shown::Twice => line.under(360., &POINTER, &theme, cx),
            Shown::Large | Shown::LargeVideo => {
                Some(line.in_a_row(&POINTER, &theme).into_any_element())
            }
        }
    }

    impl Render for Watched {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let again = (self.shown == Shown::Twice).then_some("again");
            let lines: Vec<_> = ["watched"].into_iter().chain(again).collect();
            let lines = lines.into_iter().filter_map(|id| line(id, self, cx));
            let lines: Vec<_> = lines.collect();
            div().relative().child(piece(self, cx)).children(lines)
        }
    }

    fn at(at_ms: u64) -> MediaState {
        MediaState {
            status: MediaStatus::Live,
            playback: Playback::Playing,
            length_ms: 8_000,
            at_ms,
            ..MediaState::default()
        }
    }

    fn standing(state: MediaState) -> MediaState {
        MediaState {
            playback: Playback::Idle,
            ..state
        }
    }

    fn opening(shown: Shown) -> (TestAppContext, Entity<Watched>) {
        let mut cx = TestAppContext::new();
        let watched = cx.open::<Watched>();
        cx.update(&watched, |watched, _, cx| {
            watched.shown = shown;
            if shown == Shown::LargeVideo {
                watched.played = Played::asked_for();
            }
            cx.notify();
        });
        cx.run_until_parked();
        (cx, watched)
    }

    fn playing(shown: Shown) -> (TestAppContext, Entity<Watched>) {
        let (mut cx, watched) = opening(shown);
        cx.simulate_media_state("film", at(0));
        cx.simulate_bounds("watched/room", (40., 300.), (400., 20.));
        (cx, watched)
    }

    fn asked(cx: &TestAppContext) -> Vec<PlayCommand> {
        match cx.node("film") {
            Node::Image {
                plays: Some(plays), ..
            } => plays.commands.clone(),
            other => panic!("no picture that plays: {other:?}"),
        }
    }

    fn goes_to(at_ms: u64) -> PlayCommand {
        PlayCommand::GoTo { at_ms }
    }

    fn pressed(x: f32) -> MouseDownEvent {
        MouseDownEvent {
            button: MouseButton::Left,
            position: gpui::point(px(x), px(302.)),
            click_count: 1,
            ..MouseDownEvent::default()
        }
    }

    #[test]
    fn a_line_comes_once_the_piece_says_how_long_it_is_and_the_host_moves_it() {
        let mut cx = TestAppContext::new();
        cx.open::<Watched>();
        assert!(cx.find(LINE).is_none(), "nothing says yet that it moves");
        cx.simulate_media_state("film", at(0));
        for part in ["watched/played", "watched/along"] {
            let motion = cx.interactivity(part).motion.clone();
            let follows = motion.and_then(|motion| motion.follows);
            let piece = follows.and_then(|follows| follows.plays);
            assert_eq!(piece, Some(ElementIdWire::Name("film".into())), "{part}");
        }
        let before = cx.renders();
        cx.simulate_media_state("film", at(1_000));
        cx.simulate_media_state("film", at(2_000));
        assert_eq!(cx.renders(), before, "a second of it draws nothing again");
    }

    #[test]
    fn a_press_goes_where_it_lands_and_a_drag_holds_the_piece_until_it_is_let_go() {
        let (mut cx, _) = playing(Shown::Beneath);
        cx.simulate_mouse_down(LINE, pressed(240.));
        assert_eq!(asked(&cx), [PlayCommand::Hold, goes_to(4_000)]);
        assert!(cx.has_text("0:04 / 0:08"), "{:?}", cx.texts());
        cx.simulate_drag(LINE, 100., 0.);
        assert_eq!(asked(&cx), [goes_to(6_000)]);
        cx.simulate_media_state("film", standing(at(5_000)));
        assert!(cx.has_text("0:06 / 0:08"), "the hand says where it is");
        cx.simulate_drag(LINE, 500., 0.);
        assert_eq!(asked(&cx), [goes_to(8_000)], "and no further");
        cx.simulate_release(LINE);
        assert_eq!(asked(&cx), [PlayCommand::GoOn]);
        assert!(!cx.has_text("0:08 / 0:08"));
    }

    #[test]
    fn one_that_stood_stands_where_the_hand_leaves_it() {
        let (mut cx, watched) = playing(Shown::Beneath);
        cx.simulate_media_state("film", standing(at(0)));
        cx.simulate_mouse_down(LINE, pressed(240.));
        assert_eq!(asked(&cx), [goes_to(4_000)]);
        cx.simulate_release(LINE);
        assert_eq!(asked(&cx), [], "nothing has it go on");
        assert!(cx.update(&watched, |watched, _, _| watched.played.stands()));
    }

    #[test]
    fn two_lines_of_one_piece_each_go_where_they_are_pressed() {
        let (mut cx, _) = playing(Shown::Twice);
        cx.simulate_bounds("again/room", (640., 300.), (200., 20.));
        cx.simulate_mouse_down(LINE, pressed(240.));
        assert_eq!(asked(&cx), [PlayCommand::Hold, goes_to(4_000)]);
        cx.simulate_release(LINE);
        cx.simulate_mouse_down("again/line", pressed(690.));
        assert_eq!(asked(&cx), [PlayCommand::Hold, goes_to(2_000)]);
        cx.simulate_drag("again/line", 100., 0.);
        assert_eq!(asked(&cx), [goes_to(6_000)]);
    }

    #[test]
    fn its_line_is_a_slider_the_keys_and_a_reader_move() {
        let (mut cx, _) = playing(Shown::Beneath);
        let line = cx.interactivity(LINE);
        assert_eq!(line.role, Some(Role::Slider));
        assert_eq!(line.aria.max_numeric_value, Some(8.));
        cx.simulate_focus(LINE);
        for (key, at_ms) in [("right", 400), ("end", 8_000), ("left", 7_600), ("home", 0)] {
            cx.simulate_key_down(LINE, key);
            assert_eq!(asked(&cx), [goes_to(at_ms)], "{key}");
        }
        cx.simulate_key_down(LINE, "space");
        assert_eq!(asked(&cx), [PlayCommand::Hold]);
        cx.simulate_key_down(LINE, "space");
        assert_eq!(asked(&cx), [PlayCommand::GoOn]);
    }

    fn film(cx: &TestAppContext) -> (bool, u32) {
        match cx.node("film") {
            Node::Video {
                paused,
                on_state: Some(handler),
                ..
            } => (*paused, *handler),
            other => panic!("no video: {other:?}"),
        }
    }

    #[test]
    fn an_interruption_holds_even_the_first_picture_until_one_press() {
        let (mut cx, _) = opening(Shown::LargeVideo);
        cx.simulate_media_state(
            "film",
            MediaState {
                length_ms: 0,
                ..standing(at(0))
            },
        );
        assert!(!film(&cx).0, "a player too old to tell playback");
        cx.simulate_media_state("film", standing(at(0)));
        assert!(film(&cx).0);
        cx.simulate_click("Play");
        assert!(!film(&cx).0);
        cx.simulate_media_state(
            "film",
            MediaState {
                status: MediaStatus::Starting,
                ..standing(at(0))
            },
        );
        cx.simulate_media_state("film", standing(at(0)));
        assert!(film(&cx).0, "interrupted while opening the speaker again");
        cx.simulate_click("Play");
        cx.simulate_media_state("film", at(300));
        assert!(!film(&cx).0);
        cx.simulate_media_state("film", standing(at(1_800)));
        assert!(film(&cx).0, "the device stopped a playing film");
    }

    #[test]
    fn a_seek_heard_after_the_hand_lets_go_does_not_pause_the_film() {
        let (mut cx, _) = playing(Shown::LargeVideo);
        cx.simulate_mouse_down(LINE, pressed(240.));
        assert!(film(&cx).0);
        cx.simulate_drag(LINE, 100., 0.);
        cx.simulate_release(LINE);
        cx.simulate_media_state("film", standing(at(4_000)));
        cx.simulate_media_state("film", standing(at(6_000)));
        assert!(!film(&cx).0);
        cx.simulate_media_state("film", at(6_000));
        cx.simulate_media_state("film", standing(at(6_100)));
        assert!(film(&cx).0);
    }

    #[test]
    fn a_failure_on_its_way_as_a_person_pauses_reaches_them() {
        let (mut cx, watched) = playing(Shown::LargeVideo);
        let (_, handler) = film(&cx);
        cx.simulate_click("Pause");
        cx.simulate_event(crate::wire::Event::Media {
            handler,
            state: MediaState {
                status: MediaStatus::Failed,
                detail: "read refused".into(),
                ..at(10)
            },
        });
        assert_eq!(
            cx.update(&watched, |w, _, _| w.failed.clone()),
            "read refused"
        );
    }

    #[test]
    fn a_video_that_is_over_stands_at_its_end_and_plays_on_from_where_it_is_taken() {
        let (mut cx, _) = playing(Shown::LargeVideo);
        let stood = |cx: &TestAppContext| match cx.node("film") {
            Node::Video {
                paused, commands, ..
            } => (*paused, commands.clone()),
            other => panic!("no video: {other:?}"),
        };
        assert_eq!(stood(&cx), (false, vec![]));
        let over = MediaState {
            status: MediaStatus::Gone,
            ..at(8_000)
        };
        cx.simulate_media_state("film", over);
        assert_eq!(stood(&cx), (true, vec![]));
        cx.simulate_click("Play");
        assert_eq!(stood(&cx), (false, vec![goes_to(0)]), "from the start");
        cx.simulate_media_state("film", standing(at(0)));
        assert!(!film(&cx).0, "the installed player seeks before resuming");
        cx.simulate_media_state("film", at(0));
        assert!(!film(&cx).0);
        cx.simulate_click("Pause");
        assert_eq!(stood(&cx), (true, vec![]), "it stands by its own word");
        cx.simulate_media_state("film", at(1_000));
        assert_eq!(stood(&cx), (true, vec![]), "and no late word moves it");
    }

    #[test]
    fn whether_a_picture_stands_is_the_hosts_word_wherever_it_was_asked() {
        let (mut cx, _) = playing(Shown::Large);
        cx.simulate_media_state("film", standing(at(0)));
        cx.simulate_click("Play");
        assert_eq!(asked(&cx), [PlayCommand::GoOn], "held elsewhere");
        cx.simulate_media_state("film", at(0));
        cx.simulate_click("Pause");
        assert_eq!(asked(&cx), [PlayCommand::Hold]);
        cx.simulate_media_state("film", standing(at(0)));
        cx.simulate_media_state("film", at(0));
        assert_eq!(asked(&cx), [], "it went on elsewhere, and nothing holds it");
        cx.simulate_click("Pause");
        assert_eq!(asked(&cx), [PlayCommand::Hold], "one press holds it again");
    }
}
