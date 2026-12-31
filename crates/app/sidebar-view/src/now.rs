//! Now: the newest thing each of the network's other people and agents did, as the subscriptions
//! role keeps it, three lines at the top of the sidebar or, under a finger, one that unfolds to
//! them. Each is worded by the program whose thing it is, so what the reader may not read is none.
//! Its room stands before its lines do and is let go only while the sidebar is left alone.
use std::collections::HashMap;

use futures::StreamExt as _;
use newest_view::{Did, Place, beat};
use serde::{Deserialize, Serialize};
use subscriptions_trait::PageRequest;
use view::accounts::Principal;
use view::design::{self, Ladder, placeholder, space};
use view::motion::{Enter, Motion, Pose, Timing};
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful, StyleRefinement, relative};

use crate::render::pressable;
use crate::{Reader, Sidebar};

const SHOWN: usize = 3;
const NOW: Words = crate::sentences::now;
const SEE_ALL: Words = crate::sentences::see_all;
const EACH: Rems = design::rem(34.);
const FACE: design::Face = design::Face::of(20.);

const ROLLS: Timing = Timing {
    duration_ms: 360,
    ..design::CHANGE
};

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Now {
    reader: Option<(String, Option<u64>)>,
    #[serde(skip)]
    did: Reread<Vec<Did>>,
    room: usize,
    #[serde(skip)]
    came: design::Arrivals<u64>,
    #[serde(skip)]
    newest: design::Moves<(), Did>,
    unfolded: bool,
}

impl Default for Now {
    fn default() -> Self {
        Self {
            reader: None,
            did: Reread::default(),
            room: SHOWN,
            came: design::Arrivals::default(),
            newest: design::Moves::default(),
            unfolded: false,
        }
    }
}

impl Now {
    /// How many lines its reading found, none where it was refused, and no number before it answers.
    fn found(&self) -> Option<usize> {
        match self.did.failed() {
            Some(_) => Some(0),
            None => self.did.ready().map(Vec::len),
        }
    }

    pub(crate) fn wants_other_room(&self) -> bool {
        self.found().is_some_and(|lines| lines != self.room)
    }
}

impl Sidebar {
    pub(crate) fn follow_now(&mut self, cx: &mut Context<Self>) {
        let reader = Some(self.reader.whom());
        let the_same = self.reader.chain.is_empty() | (self.now.reader == reader);
        if the_same {
            return;
        }
        self.now = Now {
            reader,
            ..Now::default()
        };
        self.read_now(cx);
    }

    pub(crate) fn follow_who_tells_the_newest(&mut self, cx: &mut Context<Self>) {
        cx.follow_seat(
            self,
            subscriptions_trait::NAME,
            |view| &mut view.news,
            |_, _| {},
        );
    }

    /// New code reads Now for the reader it was read for, in the room and the fold it was left in.
    pub(crate) fn go_on_with_now(&mut self, cx: &mut Context<Self>) {
        if self.now.reader.is_some() {
            self.read_now(cx);
        }
    }

    fn read_now(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.now.did,
            |view, reading| {
                let Reader { chain, account, .. } = &view.reader;
                newest(reading.host(), chain.clone(), *account)
            },
            Self::read_now,
        );
    }

    pub(crate) fn settle_now(&mut self, cx: &mut Context<Self>) {
        let takes_its_room = self.is_left_alone() & self.now.wants_other_room();
        if let Some(lines) = self.now.found().filter(|_| takes_its_room) {
            self.now.room = lines;
            cx.notify();
        }
    }

    /// Now's newest lines, as many as its room takes, or the room alone while it has none.
    pub(crate) fn happening(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let did = self.now.did.ready().map_or(&[][..], Vec::as_slice);
        let did = &did[did.len().saturating_sub(self.now.room)..];
        let is_one_row = ladder.touch & !self.now.unfolded;
        let drawn = (!ladder.touch).then(|| {
            self.desk_sensor(
                "sidebar-now-drawn",
                |view, bounds| view.desk_drawn.now = bounds,
                cx,
            )
        });
        let now = match did.last() {
            None => self.room_of_now(is_one_row, ladder, theme),
            Some(newest) => {
                let (head, lines) = match is_one_row {
                    true => {
                        let alone = self.newest_alone(newest, ladder, theme, cx);
                        (alone.into_any_element(), None)
                    }
                    false => {
                        let came = self.now.came.turns(did.iter().map(|did| did.n), cx);
                        let beats = came.contains_key(&newest.n);
                        let head = self.head_of_lines(newest.n, beats, ladder, theme, cx);
                        (head, Some(self.lines_of_now(did, &came, ladder, theme, cx)))
                    }
                };
                div()
                    .id("sidebar-now")
                    .role(view::Role::Group)
                    .aria_label(NOW)
                    .flex()
                    .flex_col()
                    .child(head)
                    .child(design::unfolded("sidebar-now-lines", lines))
            }
        };
        div()
            .id("sidebar-now-held")
            .relative()
            .flex_none()
            .children(drawn)
            .child(now)
    }

    fn room_of_now(&self, is_one_row: bool, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
        let is_read = self.now.found().is_some();
        let room = (self.now.room > 0).then(|| {
            let head = (!is_one_row).then(|| {
                in_a_row(name_of_now(ladder, theme))
                    .id("sidebar-now-name")
                    .h(ladder.row)
                    .px(space::SM)
                    .motion(design::shows_if_it_lasts())
            });
            let room = div().flex().flex_col().children(head);
            let lines = lines_to_come(self.now.room, is_one_row, ladder, theme);
            match is_read {
                true => room.child(lines).invisible(),
                false => {
                    let lines =
                        placeholder::region("sidebar-now-reading", say!(reading_now), lines);
                    room.child(lines)
                }
            }
        });
        design::unfolded("sidebar-now-room", room)
    }

    fn head_of_lines(
        &self,
        newest: u64,
        beats: bool,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let head = div()
            .child(name_of_now(ladder, theme))
            .child(beat(newest, beats, theme));
        match (self.now_alone(), ladder.touch) {
            (Some(alone), true) => {
                (self.head_that_opens_and_folds(head, alone, ladder, theme, cx)).into_any_element()
            }
            (Some(alone), false) => {
                (self.see_all(head, alone, ladder, theme, cx)).into_any_element()
            }
            (None, true) => {
                let head = head.child(div().flex_1());
                (self.now_head(head, NOW, ladder, theme, cx)).into_any_element()
            }
            (None, false) => in_a_row(head)
                .h(ladder.row)
                .px(space::SM)
                .into_any_element(),
        }
    }

    fn lines_of_now(
        &self,
        did: &[Did],
        came: &HashMap<u64, usize>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let gone = self.now.room - did.len();
        let kept = (gone > 0).then(|| div().h(Rems(each(ladder).0 * gone as f32)));
        let mut lines = div().id("now-lines").flex().flex_col().overflow_hidden();
        for did in did {
            lines = lines.child(self.did_row(did, came.contains_key(&did.n), ladder, theme, cx));
        }
        let lines = lines.flex_none().children(kept);
        div().flex().flex_col().child(lines).child(rule(theme))
    }

    pub(crate) fn now_alone(&self) -> Option<String> {
        let program = self.news.program()?;
        let has_a_screen = (self.slot.rail.rows.iter()).any(|row| row.program == program);
        let alone = self.app_link(program)?;
        has_a_screen.then_some(alone)
    }

    fn see_all(
        &self,
        head: Div,
        alone: String,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let address = alone.clone();
        let opens = cx.listener(move |view, _: &ClickEvent, _, cx| {
            view.open(Some(alone.clone()), cx);
        });
        let row = design::sidebar_row("now-all", false, ladder, theme)
            .resource(address)
            .on_click(opens)
            .child(in_a_row(head).flex_1())
            .child(design::sidebar_caption(SEE_ALL, ladder, theme).flex_none());
        design::pressed(pressable(row, format!("{NOW}: {SEE_ALL}")), ladder)
    }

    fn head_that_opens_and_folds(
        &self,
        head: Div,
        alone: String,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let folds = cx.listener(|view, _: &ClickEvent, _, cx| view.turn_now(cx));
        let opens = self.see_all(head, alone, ladder, theme, cx);
        let fold = design::sidebar_fold("now-fold", true, ladder, theme)
            .flex_none()
            .aria_expanded(true)
            .on_click(folds);
        let fold = design::pressed(pressable(fold, say!(fold_now)), ladder);
        (div().flex().items_center())
            .id("now-head")
            .min_h(ladder.hit)
            .child(opens.flex_1().min_w_0().min_h(ladder.hit))
            .child(fold)
    }

    fn turn_now(&mut self, cx: &mut Context<Self>) {
        self.now.unfolded = !self.now.unfolded;
        cx.notify();
    }

    fn now_head(
        &self,
        head: Div,
        said: impl Into<SharedString>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let unfolded = self.now.unfolded;
        let turns = cx.listener(|view, _: &ClickEvent, _, cx| view.turn_now(cx));
        let head = in_a_row(head)
            .id("now-head")
            .min_h(ladder.hit)
            .pl(space::SM)
            .aria_expanded(unfolded)
            .on_click(turns)
            .child(design::sidebar_fold("now-fold", unfolded, ladder, theme));
        design::pressed_row(pressable(head, said), ladder)
    }

    fn newest_alone(
        &self,
        newest: &Did,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let who = self
            .accounts
            .names()
            .member(&Principal::Account(newest.who));
        let said = format!(
            "{NOW}. {who}: {}, {}",
            newest.what.words(),
            self.place_of(newest)
        );
        if ladder.narrow {
            let line = (div().flex().flex_1().flex_wrap().items_center())
                .id(ElementId::Name(format!("now-{}", newest.n).into()))
                .min_w_0()
                .gap_x(space::SM)
                .children(self.said_of(newest, ladder, theme));
            let head = div().child(beat(newest.n, false, theme)).child(line);
            return self.now_head(head, said, ladder, theme, cx);
        }
        let height = ladder.hit;
        let moved = self.now.newest.row((), newest.clone(), cx);
        let before = moved
            .map(|moved| moved.from)
            .filter(|before| before.n != newest.n);
        let came = before.is_some();
        let line = |did: &Did, id: String| {
            in_a_row(div())
                .id(ElementId::Name(id.into()))
                .w_full()
                .h(height)
                .children(self.said_of(did, ladder, theme))
        };
        let before = before.map(|before| {
            line(&before, format!("now-was-{}", before.n))
                .absolute()
                .left_0()
                .top(Rems(-height.0))
                .opacity(0.)
                .motion(design::comes_from(placed(1., height), ROLLS))
        });
        let line = line(newest, format!("now-{}", newest.n)).when(came, |line| {
            line.motion(design::comes_from(placed(0., height), ROLLS))
        });
        let rolls = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h(height)
            .overflow_hidden()
            .children(before)
            .child(line);
        let head = div().child(beat(newest.n, came, theme)).child(rolls);
        self.now_head(head, said, ladder, theme, cx)
    }

    fn did_row(
        &self,
        did: &Did,
        came: bool,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let link = did.link.clone();
        let opens = cx.listener(move |view, _: &ClickEvent, _, cx| {
            view.open(Some(link.clone()), cx);
        });
        let row = design::sidebar_row(format!("now-{}", did.n), false, ladder, theme)
            .map(|row| match ladder.narrow {
                true => row.h_auto().min_h(each(ladder)).flex_wrap(),
                false => row.h(each(ladder)),
            })
            .resource(did.link.clone())
            .on_click(opens)
            .motion(rolls(came, each(ladder)))
            .children(self.said_of(did, ladder, theme));
        let who = self.accounts.names().member(&Principal::Account(did.who));
        pressable(
            row,
            format!("{who}: {}, {}", did.what.words(), self.place_of(did)),
        )
    }

    fn said_of(&self, did: &Did, ladder: &Ladder, theme: &Theme) -> [Div; 3] {
        let wearer = self.accounts.faces().of(did.who);
        let words = design::one_line(design::beside(div()), ladder)
            .text_type(ladder.secondary)
            .child(did.what.words());
        let place = design::sidebar_caption(self.place_of(did), ladder, theme)
            .flex_none()
            .map(|place| match ladder.narrow {
                true => place.max_w_full(),
                false => place.truncate().max_w(relative(1. / 3.)),
            });
        [design::face(wearer, FACE, theme), words, place]
    }

    fn place_of(&self, did: &Did) -> String {
        match &did.place {
            Place::Named(name) => name.clone(),
            Place::Program(program) => self.rail_label(program),
        }
    }

    pub(crate) fn rail_label(&self, program: &str) -> String {
        let row = (self.slot.rail.rows.iter()).find(|row| row.program == program);
        let name = || program.rsplit('/').next().unwrap_or(program).to_owned();
        row.map_or_else(name, |row| row.label.clone())
    }
}

fn each(ladder: &Ladder) -> Rems {
    match ladder.touch {
        true => ladder.hit,
        false => EACH,
    }
}

fn in_a_row(line: Div) -> Div {
    line.flex().items_center().gap(space::SM)
}

fn rule(theme: &Theme) -> Div {
    div()
        .p(space::SM)
        .child(div().border_t_1().border_color(theme.sidebar_border))
}

fn name_of_now(ladder: &Ladder, theme: &Theme) -> Div {
    design::sidebar_caption(NOW, ladder, theme)
        .font_weight(FontWeight::MEDIUM)
        .flex_none()
}

fn lines_to_come(lines: usize, is_one_row: bool, ladder: &Ladder, theme: &Theme) -> Div {
    let fill = theme.sidebar_raised;
    let line = |_| {
        let words = placeholder::line(ladder.secondary, relative(0.7), fill);
        in_a_row(div())
            .h(each(ladder))
            .px(space::SM)
            .child(placeholder::face(FACE, fill))
            .child(words.flex_1().min_w_0())
    };
    let column = div().flex().flex_col();
    if is_one_row {
        return column.child(line(0));
    }
    column.children((0..lines).map(line)).child(rule(theme))
}

fn placed(opacity: f32, below: Rems) -> Pose {
    Pose {
        style: Some(StyleRefinement::default().opacity(opacity)),
        translate: Some([0., below.0 * design::ROOT as f32]),
        ..Default::default()
    }
}

fn rolls(came: bool, each: Rems) -> Motion {
    Motion {
        enter: came.then(|| Enter {
            pose: placed(0., each),
            timing: ROLLS,
            ..Default::default()
        }),
        ..design::slides_in(ROLLS)
    }
}

async fn newest(host: Host, chain: String, reader: Option<u64>) -> Result<Vec<Did>, Error> {
    let the_lines_and_the_reader = SHOWN as u64 + 1;
    let first = PageRequest {
        after: None,
        limit: None,
    };
    let (mut shown, mut after, mut left) = (Vec::new(), None, first.limit());
    loop {
        let limit = match &after {
            None => left.min(the_lines_and_the_reader),
            Some(_) => left,
        };
        let (kept, next) = newest_view::page(&host, after, Some(limit)).await?;
        left -= limit;
        let others = (kept.into_iter()).filter(|newest| Some(newest.by) != reader);
        let lines = newest_view::worded(&host, &chain, others, SHOWN, 1);
        let lines: Vec<Did> = lines.take(SHOWN - shown.len()).collect().await;
        shown.extend(lines);
        let is_over = (shown.len() == SHOWN) | next.is_none() | (left == 0);
        if is_over {
            break;
        }
        after = next;
    }
    shown.reverse();
    Ok(shown)
}

#[cfg(test)]
pub(crate) mod tests;
