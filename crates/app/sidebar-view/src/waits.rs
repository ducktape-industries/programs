//! What waits on the reader, of every program that lists it with the notifications role: one line over
//! Desk that says how much it is and unfolds to it where it stands, one of it told whole over the answer
//! its asker recommends. It comes and goes only while the sidebar is left alone, and what one press would
//! answer changes only when the reader asks to see it, so nobody answers what they have not read. One let
//! go without an answer is gone at once, and no other is told in its place. Where something waited as
//! the line was drawn last on this device, its room is held until what waits is read, so that Desk
//! doesn't go down as it comes.
use std::collections::{BTreeMap, BTreeSet};

use borsh::{BorshDeserialize, BorshSerialize};
use notifications_contract::ask::Asks;
use notifications_contract::{PanelClear, PanelPress, PanelRow, PanelsFor, ProgramId, Unanswered};
use serde::{Deserialize, Serialize};
use view::accounts::Principal;
use view::design::placeholder::{self, TITLE};
use view::design::{self, Kind, Ladder, space};
use view::host::Ended;
use view::methods::{Call, ChainHeads, NamedSubmit};
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful, relative};

use crate::apps::glyph;
use crate::phone::{ROW_TILE, rows_rest, tile};
use crate::render::pressable;
use crate::{Sidebar, shape, words};

const SHARE: f32 = 0.4;
/// The rows the list under Desk keeps while what waits is unfolded.
const LIST_KEEPS: f32 = 3.;
const TITLE_LINES: usize = 2;
const CHANGED: Words = crate::sentences::show_what_changed;
const NOTHING: Words = crate::sentences::nothing_waits_on_you_now;

/// One thing that waits on the reader, as its program lists it.
#[derive(Clone, Debug, PartialEq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Waiting {
    program: ProgramId,
    row: PanelRow,
}

impl Waiting {
    fn id(&self) -> String {
        let PanelRow {
            link,
            text,
            at,
            clears,
            ..
        } = &self.row;
        let thing = link.as_ref().unwrap_or(text);
        let since = at.0.unwrap_or_default();
        let lets_it_go = clears.0.iter().flat_map(|clears| &clears.op);
        let lets_it_go: String = lets_it_go.map(|byte| format!("{byte:02x}")).collect();
        format!("{}/{thing}/{since}/{lets_it_go}", self.program)
    }

    fn press(&self) -> Option<&PanelPress> {
        self.row.press.0.as_ref()
    }

    /// The press that lets it go unanswered, under the word for how that leaves it.
    fn clears(&self) -> Option<(&PanelClear, Words)> {
        let clears = self.row.clears.0.as_ref()?;
        let word = match clears.leaves_it {
            Unanswered::Cleared => crate::sentences::clear_unanswered,
            Unanswered::Declined => crate::sentences::decline,
            Unanswered::Other(_) => return None,
        };
        Some((clears, word))
    }
}

/// What the reader's press does to one of them.
#[derive(Clone, PartialEq)]
enum Pressed {
    Answers { says: String },
    Clears,
}

/// How far the reader's press on one of them is.
enum Given {
    Sent { pressed: Pressed, _ends: Task<()> },
    Refused(String),
    Answered(String),
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Waits {
    #[serde(skip)]
    read: Reread<Vec<Waiting>>,
    /// As they stand in the sidebar, which may be behind what was read.
    #[serde(with = "view::borsh_bytes")]
    drawn: Vec<Waiting>,
    #[serde(skip)]
    has_moved: bool,
    /// What was read has been drawn, by this code.
    #[serde(skip)]
    was_drawn: bool,
    told: Option<String>,
    tells_none: bool,
    /// Those told since the list was unfolded.
    #[serde(skip)]
    were_told: BTreeSet<String>,
    #[serde(skip)]
    given: BTreeMap<String, Given>,
    /// Those let go unanswered that what was read still held.
    #[serde(skip)]
    cleared: BTreeSet<String>,
    #[serde(skip)]
    heads: Option<Task<()>>,
}

impl Waits {
    pub(crate) fn wait_to_move(&self) -> bool {
        self.has_moved
    }

    fn place(&self, id: &str) -> Option<usize> {
        self.drawn.iter().position(|waiting| waiting.id() == id)
    }

    fn told(&self) -> Option<&Waiting> {
        self.drawn.get(self.place(self.told.as_deref()?)?)
    }

    fn read_as(&self, id: &str) -> Option<&Waiting> {
        let mut read = self.read.ready()?.iter();
        read.find(|waiting| waiting.id() == id)
    }

    fn still_asks(&self, id: &str) -> bool {
        !matches!(self.given.get(id), Some(Given::Answered(_)))
    }

    fn count(&self) -> usize {
        let asking = self.drawn.iter();
        asking
            .filter(|waiting| self.still_asks(&waiting.id()))
            .count()
    }

    /// Whether the one told would be answered by one press in words its program tells otherwise by now.
    fn has_changed(&self, waiting: &Waiting) -> bool {
        let read = self.read_as(&waiting.id());
        waiting.press().is_some() & read.is_some_and(|read| read != waiting)
    }

    /// Draws what was read, but for the one told, whose words stay while one press would answer them.
    fn take_what_was_read(&mut self) -> bool {
        let Some(read) = self.read.ready() else {
            return false;
        };
        let keeps = self.told().filter(|told| told.press().is_some());
        let drawn: Vec<Waiting> = (read.iter())
            .filter(|waiting| !self.cleared.contains(&waiting.id()))
            .map(|waiting| match keeps {
                Some(told) if told.id() == waiting.id() => told.clone(),
                _ => waiting.clone(),
            })
            .collect();
        let still_read: BTreeSet<String> = read.iter().map(Waiting::id).collect();
        let draws_others = self.drawn != drawn;
        self.drawn = drawn;
        self.cleared.retain(|id| still_read.contains(id));
        self.given
            .retain(|id, _| self.drawn.iter().any(|waiting| waiting.id() == *id));
        (self.has_moved, self.was_drawn) = (false, true);
        draws_others
    }

    fn take_what_changed(&mut self, id: &str) {
        let (at, read) = (self.place(id), self.read_as(id).cloned());
        if let Some((at, read)) = at.zip(read).filter(|(at, read)| self.drawn[*at] != *read) {
            self.drawn[at] = read;
            if let Some(Given::Refused(_)) = self.given.get(id) {
                self.given.remove(id);
            }
        }
    }

    /// Takes one off what is drawn, and tells no other by itself: a second press where this one's stood
    /// would answer what nobody read.
    fn let_go(&mut self, id: String) {
        self.drawn.retain(|waiting| waiting.id() != id);
        self.given.remove(&id);
        if self.told.as_ref() == Some(&id) {
            (self.told, self.tells_none) = (None, true);
        }
        self.cleared.insert(id);
    }

    /// Tells the one at `at` or the next one after it that still asks, coming round to the first.
    fn tell_from(&mut self, at: usize) {
        let (before, after) = self.drawn.split_at(at.min(self.drawn.len()));
        let mut ids = after.iter().chain(before).map(Waiting::id);
        self.told = ids.find(|id| self.still_asks(id));
    }

    /// Answers whether anything moved in what is drawn or told.
    fn settle(&mut self, may_move: bool, is_unfolded: bool) -> bool {
        let stood = self.told.as_deref().and_then(|told| self.place(told));
        let before = (self.told.clone(), self.tells_none);
        let draws_others = match may_move & self.has_moved {
            true => self.take_what_was_read(),
            false => false,
        };
        let tells_one = is_unfolded & !self.tells_none & self.told().is_none();
        if self.drawn.is_empty() {
            (self.told, self.tells_none) = (None, false);
        } else if tells_one {
            self.tell_from(stood.unwrap_or_default());
        }
        match is_unfolded {
            true => self.were_told.extend(self.told.clone()),
            false => self.were_told.clear(),
        }
        draws_others | (before != (self.told.clone(), self.tells_none))
    }
}

impl Sidebar {
    pub(crate) fn follow_waits(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.reader.account else {
            return;
        };
        let of = PanelsFor {
            account,
            rows: u8::MAX,
        };
        cx.stand(
            self,
            |view| &mut view.waits.read,
            Asks { of },
            |asks| {
                let readable = |(program, row): (ProgramId, abi::open::Open<PanelRow>)| {
                    let row = row.read()?;
                    Some(Waiting { program, row })
                };
                asks.into_iter().filter_map(readable).collect()
            },
            Self::waits_landed,
        );
    }

    fn waits_landed(&mut self, cx: &mut Context<Self>) {
        let read = &self.waits.read;
        if let Some(refused) = read.failed().or(read.refused()) {
            return cx.log_refused("what waits on the reader", refused);
        }
        self.waits.has_moved = true;
        cx.notify();
    }

    pub(crate) fn settle_waits(&mut self, cx: &mut Context<Self>) {
        let may_move = self.is_left_alone() | self.fills_the_waits_room();
        if self.waits.settle(may_move, self.waits_unfolded) {
            cx.notify();
        }
        self.remember_whether_something_waited(cx);
        let shows_ages =
            self.waits_unfolded & !self.attended.is_undrawn & !self.waits.drawn.is_empty();
        match (shows_ages, self.waits.heads.is_some()) {
            (true, false) => {
                let heads = cx.follow::<ChainHeads>((), |_, head, cx| match head {
                    Ok(head) => cx.time_is(head.time),
                    Err(refused) => cx.log_refused("the chain's time", &refused),
                });
                self.waits.heads = Some(heads);
            }
            (false, true) => self.waits.heads = None,
            (true, true) | (false, false) => {}
        }
    }

    /// The room held for the line goes by it too, so a change to it is drawn.
    fn remember_whether_something_waited(&mut self, cx: &mut Context<Self>) {
        let waits = !self.waits.drawn.is_empty();
        let is_known = self.shape_is_read & self.waits.was_drawn;
        if is_known & (self.waited != waits) {
            self.waited = waits;
            shape::keep_waited(&cx.store(), waits);
            cx.notify();
        }
    }

    fn turn_waits(&mut self, cx: &mut Context<Self>) {
        self.waits_unfolded = !self.waits_unfolded;
        (self.waits.told, self.waits.tells_none) = (None, false);
        self.waits.take_what_was_read();
        shape::keep_waits_unfolded(&cx.store(), self.waits_unfolded);
        cx.notify();
    }

    fn turn_wait(&mut self, id: &str, cx: &mut Context<Self>) {
        let waits = &mut self.waits;
        waits.tells_none = waits.told.as_deref() == Some(id);
        waits.told = (!waits.tells_none).then(|| id.to_owned());
        waits.take_what_changed(id);
        waits.has_moved = true;
        cx.notify();
    }

    fn show_what_changed(&mut self, id: &str, cx: &mut Context<Self>) {
        self.waits.take_what_changed(id);
        cx.notify();
    }

    fn answer_wait(&mut self, id: &str, cx: &mut Context<Self>) {
        let press = |waiting: &Waiting| {
            let PanelPress { says, op } = waiting.press()?.clone();
            Some((op, Pressed::Answers { says }))
        };
        self.press_wait(id, press, cx);
    }

    fn clear_wait(&mut self, id: &str, cx: &mut Context<Self>) {
        let press = |waiting: &Waiting| {
            let (clears, _) = waiting.clears()?;
            Some((clears.op.clone(), Pressed::Clears))
        };
        self.press_wait(id, press, cx);
    }

    /// Sends the op one press stands for, once: while any press on it is out, no other is taken.
    fn press_wait(
        &mut self,
        id: &str,
        press: impl Fn(&Waiting) -> Option<(Vec<u8>, Pressed)>,
        cx: &mut Context<Self>,
    ) {
        let is_out = matches!(self.waits.given.get(id), Some(Given::Sent { .. }));
        let takes_one = self.waits.still_asks(id) & !is_out;
        let waiting = self.waits.place(id).map(|at| &self.waits.drawn[at]);
        let Some((waiting, (op, pressed))) = waiting
            .filter(|_| takes_one)
            .and_then(|waiting| Some((waiting, press(waiting)?)))
        else {
            return;
        };
        let call = Call {
            target: waiting.program.clone(),
            body: op,
        };
        let host = cx.host();
        let sent = async move {
            let program = call.target.clone();
            let answer = host.ask::<NamedSubmit>(call).await;
            host.ended(&program, answer).await
        };
        let (of, does) = (id.to_owned(), pressed.clone());
        let ends = cx.hear(sent, move |view, ended, cx| {
            view.press_ended(of, does, &ended, cx);
        });
        let sent = Given::Sent {
            pressed,
            _ends: ends,
        };
        self.waits.given.insert(id.to_owned(), sent);
        cx.notify();
    }

    fn press_ended(&mut self, id: String, pressed: Pressed, ended: &Ended, cx: &mut Context<Self>) {
        let waits = &mut self.waits;
        match (design::ended(ended), pressed) {
            (Some(refused), _) => {
                waits.given.insert(id, Given::Refused(refused));
            }
            (None, Pressed::Clears) => waits.let_go(id),
            (None, Pressed::Answers { says }) => {
                let told_at = waits
                    .place(&id)
                    .filter(|_| waits.told.as_ref() == Some(&id));
                waits.given.insert(id, Given::Answered(says));
                if let Some(at) = told_at {
                    waits.tell_from(at);
                }
            }
        }
        cx.notify();
    }

    fn waits_show(&self) -> bool {
        self.shape_is_read & !self.waits.drawn.is_empty()
    }

    /// Whether the line is on its way: something waited here last, and what waits now is yet to be read.
    fn waits_are_coming(&self) -> bool {
        let Waits {
            read,
            drawn,
            was_drawn,
            ..
        } = &self.waits;
        let is_over = *was_drawn | !drawn.is_empty() | read.failed().is_some();
        self.shape_is_read & self.waited & !is_over
    }

    /// Whether what was read is one line in the room held for it, which moves nothing under a hand.
    fn fills_the_waits_room(&self) -> bool {
        let read = self.waits.read.ready();
        let is_a_line = !self.waits_unfolded & read.is_some_and(|read| !read.is_empty());
        self.waits_are_coming() & is_a_line
    }

    /// What waits as rows of its own, by the ids they are drawn under.
    pub(crate) fn waits_drawn(&self) -> Vec<String> {
        match self.waits_show() & self.waits_unfolded {
            true => self.waits.drawn.iter().map(Waiting::id).collect(),
            false => Vec::new(),
        }
    }

    /// The rows of the column that Desk leaves to the list under it.
    pub(crate) fn rows_under_desk(&self) -> f32 {
        match self.waits_show() & self.waits_unfolded {
            true => LIST_KEEPS,
            false => 0.,
        }
    }

    /// The line and what it unfolds to, or its place alone while nothing waits. On a computer that
    /// scrolls within its share of the column, which Desk makes room for; under a finger the whole
    /// page scrolls. The line's place comes with the shape that says what it stood as: an app shows what
    /// a place holds from the first at its height, and unfolds what comes into it later.
    pub(crate) fn waits_line(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let shows = self.waits_show();
        let head = match shows {
            true => Some(self.waits_head(ladder, theme, cx)),
            false => (self.waits_are_coming()).then(|| line_to_come(ladder, theme)),
        };
        let line = (self.shape_is_read).then(|| design::unfolded("waits-line", head));
        let rows = (shows & self.waits_unfolded).then(|| {
            let rows = self.waits.drawn.iter();
            let rows: Vec<_> = rows
                .map(|waiting| self.wait_row(waiting, ladder, theme, cx))
                .collect();
            div()
                .id("waits-rows")
                .flex()
                .flex_col()
                .pb(space::SM)
                .role(Role::List)
                .aria_label(self.waits_said())
                .children(rows)
        });
        let rows = design::unfolded("waits-unfolded", rows);
        if ladder.touch {
            let waits = div().id("waits").flex_none();
            return waits.children(line).child(rows);
        }
        div()
            .id("waits")
            .flex_initial()
            .min_h_0()
            .max_h(relative(SHARE))
            .flex()
            .flex_col()
            .children(line.map(Styled::flex_none))
            .child(
                div()
                    .id("waits-scroll")
                    .flex_initial()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(rows),
            )
    }

    fn waits_said(&self) -> SharedString {
        match self.waits.count() {
            0 => NOTHING.into(),
            1 => say!(n1_thing_waits_on_you).into(),
            many => say!(many_things_wait_on_you, many).into(),
        }
    }

    fn waits_head(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let (said, unfolded) = (self.waits_said(), self.waits_unfolded);
        let turns = cx.listener(|view, _: &ClickEvent, _, cx| view.turn_waits(cx));
        let tone = match self.waits.count() {
            0 => theme.sidebar_muted,
            _ => theme.warning,
        };
        let words = design::one_line(design::beside(div()), ladder)
            .text_type(ladder.body)
            .font_weight(FontWeight::MEDIUM)
            .text_color(tone)
            .child(said.clone());
        let head = design::sidebar_row("waits-head", false, ladder, theme)
            .flex_none()
            .when(ladder.touch, |head| head.pr_0())
            .aria_expanded(unfolded)
            .on_click(turns)
            .child(words)
            .child(design::sidebar_fold("waits-fold", unfolded, ladder, theme).flex_none());
        design::pressed(pressable(head, said), ladder)
    }

    fn wait_row(
        &self,
        waiting: &Waiting,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = waiting.id();
        let is_told = self.waits.told.as_ref() == Some(&id);
        let told = is_told.then(|| self.wait_told(waiting, &id, ladder, theme, cx));
        let was_told = self.waits.were_told.contains(&id);
        let told = design::unfolded_within(format!("wait-{id}-told"), told, was_told);
        div()
            .id(format!("wait-{id}"))
            .role(Role::ListItem)
            .flex_none()
            .flex()
            .flex_col()
            .motion(rows_rest(self.rows_ride()))
            .child(self.wait_head(waiting, &id, is_told, ladder, theme, cx))
            .children(told)
    }

    fn wait_head(
        &self,
        waiting: &Waiting,
        id: &str,
        is_told: bool,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let Waiting { program, row } = waiting;
        let answered = match self.waits.given.get(id) {
            Some(Given::Answered(said)) => Some(say!(you_answered_it, it = said)),
            _ => None,
        };
        let who = row.who.map(|who| {
            let who = self.accounts.names().member(&Principal::Account(who));
            SharedString::from(who.to_string())
        });
        let weight = match is_told {
            true => FontWeight::MEDIUM,
            false => FontWeight::NORMAL,
        };
        let title = div()
            .text_type(ladder.body)
            .font_weight(weight)
            .text_color(theme.sidebar_foreground)
            .when(!(is_told | ladder.narrow), |title| {
                title.line_clamp(TITLE_LINES)
            })
            .child(row.text.clone());
        let caption = design::wraps(div(), ladder)
            .flex()
            .items_center()
            .gap(space::XS)
            .text_type(ladder.caption)
            .text_color(theme.sidebar_muted);
        let caption = match &answered {
            Some(said) => caption
                .id("answered")
                .child(design::icon("check", ladder.icon_row).text_color(theme.success))
                .child(div().min_w_0().child(said.clone())),
            None => {
                let age = row
                    .at
                    .0
                    .map(|at| design::aged("ago", at, design::ago_in_words));
                let dot = age.is_some().then(|| div().flex_none().child("·"));
                let who = who.clone().map(|who| {
                    let who = design::one_line(div(), ladder).min_w_0().child(who);
                    let who = div().max_w_full().flex().gap(space::XS).child(who);
                    who.children(dot)
                });
                caption.id("asked").flex_wrap().children(who).children(age)
            }
        };
        let words = design::beside(div())
            .flex()
            .flex_col()
            .gap(space::XXS)
            .child(title)
            .child(caption);
        let head = in_columns(ladder)
            .id(format!("wait-{id}-head"))
            .py(above(ladder))
            .child(self.wait_lead(program, ladder, theme))
            .child(words);
        if let Some(said) = answered {
            return head
                .role(Role::Group)
                .aria_label(format!("{}. {said}", row.text));
        }
        let turned = id.to_owned();
        let turns = cx.listener(move |view, _: &ClickEvent, _, cx| view.turn_wait(&turned, cx));
        let raised = theme.sidebar_raised;
        let head = head
            .hover(move |style| style.bg(raised))
            .aria_expanded(is_told)
            .when_some(who, |head, who| head.aria_description(who))
            .on_click(turns)
            .child(
                on_the_first_line(ladder)
                    .child(design::fold_mark(is_told, ladder.icon_row).text_color(theme.faint)),
            );
        design::pressed_row(pressable(head, row.text.clone()), ladder)
    }

    fn wait_lead(&self, program: &str, ladder: &Ladder, theme: &Theme) -> Div {
        let drawn = self.drawn(program);
        match ladder.touch {
            true => tile(&drawn, program, theme, ladder),
            false => {
                let (side, ink) = (ladder.icon_row, theme.sidebar_muted);
                let icon = glyph(&drawn, program, side, ink, ladder);
                design::lead(on_the_first_line(ladder).child(icon))
            }
        }
    }

    fn wait_told(
        &self,
        waiting: &Waiting,
        id: &str,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let row = &waiting.row;
        let link =
            (row.link.as_deref()).and_then(|path| ducklink::on_chain(&self.reader.chain, path));
        let said = (!row.line.0.is_empty()).then(|| {
            let words = div()
                .text_type(ladder.body)
                .text_color(theme.sidebar_foreground)
                .child(row.line.0.clone());
            let said = under_the_lead(words, ladder).id("wait-said");
            let Some(link) = link.clone() else {
                return said;
            };
            let raised = theme.sidebar_raised;
            let said = pressable(said, row.line.0.clone())
                .hover(move |style| style.bg(raised))
                .on_click(Self::opens(&link, cx))
                .resource(link);
            design::pressed_row(said, ladder)
        });
        let (out, refused) = match self.waits.given.get(id) {
            Some(Given::Sent { pressed, .. }) => (Some(pressed), None),
            Some(Given::Refused(said)) => (None, Some(said.clone())),
            Some(Given::Answered(_)) | None => (None, None),
        };
        let is_answering = matches!(out, Some(Pressed::Answers { .. }));
        let is_clearing = out == Some(&Pressed::Clears);
        let answer = waiting.press().map(|press| {
            let given = id.to_owned();
            if self.waits.has_changed(waiting) & out.is_none() {
                let shows = cx.listener(move |view, _: &ClickEvent, _, cx| {
                    view.show_what_changed(&given, cx);
                });
                return design::button("wait-changed", CHANGED, ladder, theme, shows)
                    .into_any_element();
            }
            let answers = cx.listener(move |view, _: &ClickEvent, _, cx| {
                view.answer_wait(&given, cx);
            });
            let said = press.says.clone();
            design::button("wait-answer", said.clone(), ladder, theme, answers)
                .named(say!(answer_it, it = said))
                .wraps()
                .kind(Kind::Primary)
                .busy(is_answering)
                .enabled(!is_clearing)
                .into_any_element()
        });
        let open = link.map(|link| {
            let opens = Self::opens(&link, cx);
            design::button("wait-open", words::OPEN, ladder, theme, opens)
                .leads_to(Some(link))
                .into_any_element()
        });
        let clear = waiting.clears().map(|(_, word)| {
            let cleared = id.to_owned();
            let clears = cx.listener(move |view, _: &ClickEvent, _, cx| {
                view.clear_wait(&cleared, cx);
            });
            design::button("wait-clear", word, ladder, theme, clears)
                .kind(Kind::Quiet)
                .busy(is_clearing)
                .enabled(!is_answering)
                .into_any_element()
        });
        let beside = open.into_iter().chain(clear);
        let presses = match ladder.touch {
            true => {
                let halves = beside.map(|press| div().flex_1().min_w_0().child(press));
                let halves = div().flex().gap(space::SM).children(halves);
                let presses = div().flex().flex_col().gap(space::SM);
                presses.children(answer).child(halves)
            }
            false => {
                let beside = div().flex().gap(space::XS).children(beside);
                let answer = answer.map(|answer| div().max_w_full().child(answer));
                let presses = div().flex().flex_wrap().gap(space::XS);
                presses.children(answer).child(beside)
            }
        };
        let refused = refused.map(|said| {
            let said = div()
                .id("wait-refused")
                .text_type(ladder.caption)
                .text_color(theme.danger)
                .child(said);
            design::alerted(said)
        });
        let presses = div()
            .flex()
            .flex_col()
            .gap(space::SM)
            .child(presses)
            .children(refused);
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(space::SM)
            .pb(space::SM)
            .children(said)
            .child(under_the_lead(presses, ladder))
    }

    fn opens(
        link: &str,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let link = link.to_owned();
        cx.listener(move |view, _: &ClickEvent, _, cx| view.open(Some(link.clone()), cx))
    }
}

fn line_to_come(ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let words = placeholder::line(ladder.body, TITLE, theme.sidebar_raised);
    let line = design::sidebar_line("waits-to-come", ladder, theme).child(words);
    let said = say!(reading_what_waits_on_you);
    placeholder::region("waits-reading", said, div().child(line))
}

/// A row's lead beside its words, as wide under the ones told whole as over them.
fn in_columns(ladder: &Ladder) -> Div {
    let apart = match ladder.touch {
        true => design::rem(12.),
        false => space::SM,
    };
    div().w_full().flex().items_start().gap(apart).px(space::SM)
}

fn under_the_lead(words: Div, ladder: &Ladder) -> Div {
    let lead = match ladder.touch {
        true => div().flex_none().w(ROW_TILE),
        false => design::lead(div()),
    };
    in_columns(ladder).child(lead).child(design::beside(words))
}

fn on_the_first_line(ladder: &Ladder) -> Div {
    div()
        .flex_none()
        .h(ladder.body.line_h())
        .flex()
        .items_center()
}

fn above(ladder: &Ladder) -> Rems {
    match ladder.touch {
        true => design::rem(10.),
        false => design::rem(6.),
    }
}
