//! The reader's requests. Notifications orders the rows and each sender supplies its own link,
//! words and ops. Hold the list during a press and keep a changed answer until it is read.
use std::collections::{BTreeMap, BTreeSet};

use notifications_trait::ask::Asks;
use notifier_trait::{PanelClear, PanelPress, PanelRow, PanelsFor, Unanswered};
use serde::{Deserialize, Serialize};
use view::accounts::Principal;
use view::design::{self, Kind, Ladder, space};
use view::host::Ended;
use view::methods::{Call, NamedSubmit};
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful};

use crate::Now;

const TITLE_LINES: usize = 2;
const CHANGED: Words = crate::sentences::show_what_changed;
const NOTHING: Words = crate::sentences::nothing_waits_on_you_now;

/// One thing that waits on the reader, as its program lists it.
#[derive(Clone, Debug, PartialEq)]
struct Waiting {
    id: String,
    program: String,
    row: PanelRow,
}

impl Waiting {
    fn new(program: String, row: PanelRow) -> Self {
        let PanelRow {
            link,
            text,
            at,
            clears,
            ..
        } = &row;
        let thing = link.as_ref().unwrap_or(text);
        let since = at.0.unwrap_or_default();
        let lets_it_go = clears.0.iter().flat_map(|clears| &clears.op);
        let lets_it_go: String = lets_it_go.map(|byte| format!("{byte:02x}")).collect();
        let id = format!("{program}/{thing}/{since}/{lets_it_go}");
        Self { id, program, row }
    }

    fn id(&self) -> &str {
        &self.id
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
    /// As they stand on screen, which may be behind what was read.
    #[serde(skip)]
    drawn: Vec<Waiting>,
    #[serde(skip)]
    rows: ListState,
    #[serde(skip)]
    moved: bool,
    told: Option<String>,
    #[serde(skip)]
    given: BTreeMap<String, Given>,
    #[serde(skip)]
    cleared: BTreeSet<String>,
}

impl Waits {
    fn refusal(&self) -> Option<&Error> {
        self.read.failed().or(self.read.refused())
    }

    pub(super) fn is_present(&self) -> bool {
        !self.drawn.is_empty() || self.refusal().is_some()
    }

    pub(super) fn reveal_first(&self) -> bool {
        if self.refusal().is_some() {
            return true;
        }
        if self.read.ready().is_none() || self.moved {
            return false;
        }
        if let Some(at) = self.drawn.iter().position(|row| self.still_asks(row.id())) {
            self.rows.scroll_to_reveal_item(at);
        }
        true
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
            .filter(|waiting| self.still_asks(waiting.id()))
            .count()
    }

    /// Whether the one told would be answered by one press in words its program tells otherwise by now.
    fn has_changed(&self, waiting: &Waiting) -> bool {
        let read = self.read_as(waiting.id());
        read != Some(waiting)
    }

    /// Draws what was read, but for the one told, whose words stay while one press would answer them.
    fn take_what_was_read(&mut self) -> bool {
        let Some(read) = self.read.ready() else {
            return false;
        };
        let keeps = self
            .told()
            .filter(|told| told.press().is_some())
            .map(|row| (row.id(), row));
        let drawn: Vec<Waiting> = (read.iter())
            .filter(|waiting| !self.cleared.contains(waiting.id()))
            .map(|waiting| match &keeps {
                Some((id, told)) if *id == waiting.id() => (*told).clone(),
                _ => waiting.clone(),
            })
            .collect();
        let still_read: BTreeSet<&str> = read.iter().map(Waiting::id).collect();
        let draws_others = self.drawn != drawn;
        if draws_others {
            fn ids(rows: &[Waiting]) -> Vec<&str> {
                rows.iter().map(Waiting::id).collect()
            }
            self.rows.follow_from_top(&ids(&self.drawn), &ids(&drawn));
            self.drawn = drawn;
        }
        self.cleared.retain(|id| still_read.contains(id.as_str()));
        self.given
            .retain(|id, _| still_read.contains(id.as_str()) && !self.cleared.contains(id));
        self.moved = false;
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
        if let Some(at) = self.place(&id) {
            self.drawn.remove(at);
            self.rows.splice(at..at + 1, 0);
        }
        self.given.remove(&id);
        if self.told.as_ref() == Some(&id) {
            self.told = None;
        }
        if self.read_as(&id).is_some() {
            self.cleared.insert(id);
        }
    }

    /// Tells the one at `at` or the next one after it that still asks, coming round to the first.
    fn tell_from(&mut self, at: usize) {
        let (before, after) = self.drawn.split_at(at.min(self.drawn.len()));
        let mut ids = after.iter().chain(before).map(Waiting::id);
        self.told = ids.find(|id| self.still_asks(id)).map(str::to_owned);
    }
    fn settle(&mut self, held: bool) -> bool {
        if !self.moved || held {
            return false;
        }
        let changed = self.take_what_was_read();
        if self.told().is_none() {
            self.told = None;
        }
        changed
    }
}

impl Now {
    pub(crate) fn follow_waits(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.reader.as_ref().and_then(|(_, account)| *account) else {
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
                let readable = |(program, row): (String, abi::open::Open<PanelRow>)| {
                    let row = row.read()?;
                    Some(Waiting::new(program, row))
                };
                asks.into_iter().filter_map(readable).collect()
            },
            Self::waits_landed,
        );
    }

    fn waits_landed(&mut self, cx: &mut Context<Self>) {
        self.waits.moved = true;
        self.settle_waits(cx);
        cx.notify();
    }

    pub(super) fn settle_waits(&mut self, cx: &mut Context<Self>) {
        if self.waits.settle(self.attention.holds()) {
            cx.notify();
        }
    }

    fn turn_wait(&mut self, id: &str, cx: &mut Context<Self>) {
        let waits = &mut self.waits;
        let opens = waits.told.as_deref() != Some(id);
        waits.told = opens.then(|| id.to_owned());
        if opens {
            waits.take_what_changed(id);
        }
        cx.notify();
    }

    fn show_what_changed(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.waits.read_as(id).is_some() {
            self.waits.take_what_changed(id);
        } else {
            self.waits.let_go(id.to_owned());
        }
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
            .filter(|waiting| takes_one && self.waits.read_as(id) == Some(*waiting))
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

    pub(super) fn requests(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.waits.is_present() {
            return None;
        }
        if let Some(why) = self.waits.refusal() {
            let again = cx.listener(|view, _: &ClickEvent, _, cx| {
                view.waits.read.try_anew();
                view.follow_waits(cx);
                cx.notify();
            });
            return Some(
                design::refused("waits", design::sentence(why), ladder, theme, again)
                    .into_any_element(),
            );
        }
        let said = self.waits_said();
        let head = div()
            .id("waits-head")
            .px(space::SM)
            .py(space::SM)
            .text_type(ladder.body)
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.warning)
            .child(said.clone());
        let (ladder, theme) = (*ladder, *theme);
        let paint = cx.processor(move |view: &mut Now, at: usize, _, cx| {
            view.wait_row(&view.waits.drawn[at], &ladder, &theme, cx)
                .into_any_element()
        });
        let paint = move |at: usize, window: &mut Window, app: &mut App| paint(at, window, app);
        let rows = view::list("waits-rows", self.waits.rows.clone(), paint)
            .with_sizing_behavior(ListSizingBehavior::Infer)
            .w_full()
            .flex_none();
        let list = div()
            .id("waits-list")
            .flex_none()
            .flex()
            .flex_col()
            .role(Role::List)
            .aria_label(said)
            .child(rows);
        Some(
            div()
                .id("waits")
                .flex_none()
                .flex()
                .flex_col()
                .child(head)
                .child(list)
                .pb(space::SM)
                .into_any_element(),
        )
    }

    fn waits_said(&self) -> SharedString {
        match self.waits.count() {
            0 => NOTHING.into(),
            1 => say!(n1_thing_waits_on_you).into(),
            many => say!(many_things_wait_on_you, many).into(),
        }
    }

    fn wait_row(
        &self,
        waiting: &Waiting,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = waiting.id();
        let is_told = self.waits.told.as_deref() == Some(id);
        let told = is_told.then(|| self.wait_told(waiting, id, ladder, theme, cx));
        div()
            .id(format!("wait-{id}"))
            .role(Role::ListItem)
            .flex_none()
            .flex()
            .flex_col()
            .motion(design::folds())
            .child(self.wait_head(waiting, id, is_told, ladder, theme, cx))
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
        let Waiting { row, .. } = waiting;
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
            .text_color(theme.foreground)
            .when(!(is_told | ladder.narrow), |title| {
                title.line_clamp(TITLE_LINES)
            })
            .child(row.text.clone());
        let caption = design::wraps(div(), ladder)
            .flex()
            .items_center()
            .gap(space::XS)
            .text_type(ladder.secondary)
            .text_color(theme.muted);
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
            .when(
                !is_told && answered.is_none() && !row.line.0.is_empty(),
                |words| {
                    let preview = div()
                        .text_type(ladder.secondary)
                        .text_color(theme.muted)
                        .line_clamp(TITLE_LINES)
                        .child(row.line.0.clone());
                    words.child(preview)
                },
            )
            .child(caption);
        let head = in_columns(ladder)
            .id(format!("wait-{id}-head"))
            .py(above(ladder))
            .child(design::lead(on_the_first_line(ladder).child(
                design::icon("message-circle", ladder.icon_row).text_color(theme.muted),
            )))
            .child(words);
        if let Some(said) = answered {
            return head
                .role(Role::Group)
                .aria_label(format!("{}. {said}", row.text));
        }
        let turned = id.to_owned();
        let turns = cx.listener(move |view, _: &ClickEvent, _, cx| view.turn_wait(&turned, cx));
        let age = row
            .at
            .0
            .and_then(|at| cx.timed(move |now| design::ago_in_words(now, at)));
        let description = [
            (!is_told && !row.line.0.is_empty()).then(|| row.line.0.clone()),
            who.map(|who| who.to_string()),
            age,
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(". ");
        let raised = theme.hover;
        let head = head
            .hover(move |style| style.bg(raised))
            .aria_expanded(is_told)
            .when(!description.is_empty(), |head| {
                head.aria_description(description)
            })
            .on_click(turns)
            .child(
                on_the_first_line(ladder)
                    .child(design::fold_mark(is_told, ladder.icon_row).text_color(theme.faint)),
            );
        design::pressed_row(pressable(head, row.text.clone()), ladder)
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
        let link = (row.link.as_deref())
            .and_then(|path| ducklink::on_chain(&self.reader.as_ref()?.0, path));
        let said = (!row.line.0.is_empty()).then(|| {
            let words = div()
                .text_type(ladder.body)
                .text_color(theme.foreground)
                .child(row.line.0.clone());
            let said = under_the_lead(words, ladder).id("wait-said");
            let Some(link) = link.clone() else {
                return said;
            };
            let raised = theme.hover;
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
        let changed = self.waits.has_changed(waiting) && out.is_none();
        let answer = if changed {
            let given = id.to_owned();

            let shows = cx.listener(move |view, _: &ClickEvent, _, cx| {
                view.show_what_changed(&given, cx);
            });
            Some(design::button("wait-changed", CHANGED, ladder, theme, shows).into_any_element())
        } else {
            waiting.press().map(|press| {
                let given = id.to_owned();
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
            })
        };
        let open = link.map(|link| {
            let opens = Self::opens(&link, cx);
            design::button("wait-open", crate::sentences::open, ladder, theme, opens)
                .leads_to(Some(link))
                .into_any_element()
        });
        let clear = waiting.clears().filter(|_| !changed).map(|(_, word)| {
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
                .text_type(ladder.secondary)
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
        cx.listener(move |_, _: &ClickEvent, _, cx| cx.host().open_link_beside(&link))
    }
}

fn pressable(press: Stateful<Div>, name: impl Into<SharedString>) -> Stateful<Div> {
    press.role(Role::Button).aria_label(name).focusable()
}

fn in_columns(ladder: &Ladder) -> Div {
    let apart = match ladder.touch {
        true => design::rem(12.),
        false => space::SM,
    };
    div().w_full().flex().items_start().gap(apart).px(space::SM)
}

fn under_the_lead(words: Div, ladder: &Ladder) -> Div {
    let lead = design::lead(div());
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
