//! Live agent rows, the tasks panel and a fold of the last activity of everyone else.
mod asleep;
mod faces;
mod history;
pub(super) use history::HistoryRoom;
mod measures;
mod stage;

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use view::accounts::{Names, Principal};
use view::design::{Ladder, Moved, Nav, space};
use view::faces::{Known, Worn};
use view::motion::Motion;
use view::prelude::*;
use view::{Bounds, Div, FontWeight, Memo, Paged, Pixels, Rems, Stateful, sensor};
use working_view::{AtWork, Work};

use crate::walk::{Walk, row_id, walks};
use crate::{Line, Now};
use measures::Measures;
pub(crate) use measures::Shape;

#[derive(Clone, Copy)]
struct Look {
    theme: Theme,
    ladder: Ladder,
    measures: Measures,
    cards_room: Rems,
}

/// All a row at rest draws, so it is lowered again only once one of these moved.
#[derive(PartialEq)]
struct AtRest {
    line: Line,
    came: Came,
    is_told: bool,
    is_met: bool,
    names_are_refused: bool,
    shape: Shape,
    ladder: Ladder,
    spoken_of: String,
    worn: Worn,
}

/// All a row at work draws but what its agent is at and the hand on it, which the row asks for.
#[derive(PartialEq)]
struct Works {
    still: bool,
    agent: u64,
    came: Came,
    shape: Shape,
    ladder: Ladder,
    cards_room: Rems,
    chain: Option<String>,
    names: Names,
    worn: Worn,
}

impl Look {
    fn lines(&self, words: Div, most: usize) -> Div {
        match self.ladder.narrow {
            true => words,
            false => words.line_clamp(most),
        }
    }
}

#[derive(Clone, PartialEq)]
struct Came {
    is_new: bool,
    turned_before_the_reader: Option<u64>,
}

impl Came {
    fn motion(&self) -> Motion {
        let comes = match self.is_new {
            true => design::arrives(),
            false => design::stands(),
        };
        Motion {
            moves: design::slides().moves,
            ..comes
        }
    }
}

#[derive(Default)]
pub(super) struct Attention {
    over: bool,
    pressed: bool,
    still: Option<Still>,
}

struct Still {
    who: Vec<(u64, usize)>,
    works: BTreeMap<u64, Vec<(Work, stage::Tool)>>,
}

impl Attention {
    pub(super) fn holds(&self) -> bool {
        self.over | self.pressed
    }

    pub(super) fn holds_work(&self) -> bool {
        self.still.is_some()
    }
}

impl Now {
    pub(super) fn let_go(&mut self, cx: &mut Context<Self>) {
        self.attention = Attention::default();
        self.waits.leave_receipts();
        self.settle_waits(cx);
        if self.at_work.is_some() {
            self.work_moved(cx);
        }
        cx.notify();
    }

    fn attend(&mut self, change: impl FnOnce(&mut Attention), cx: &mut Context<Self>) {
        let was_held = self.attention.holds();
        change(&mut self.attention);
        if self.attention.holds() == was_held {
            return;
        }
        if was_held {
            self.let_go(cx);
            return;
        }
        self.seek_wait = false;
        self.hold_work(cx);
    }

    pub(super) fn hold_work(&mut self, cx: &mut Context<Self>) {
        let work = self.work().get();
        let Some(who) = work.who() else {
            return;
        };
        let works = who
            .iter()
            .map(|(agent, _)| (*agent, stage::at_hand(&work, *agent)))
            .collect();
        drop(work);
        self.attention.still = Some(Still { who, works });
        cx.notify();
    }

    pub(crate) fn slim(&self) -> bool {
        self.shape == Shape::Slim
    }

    fn working_above_panel(&self) -> Option<Vec<(u64, usize)>> {
        match &self.attention.still {
            Some(still) => Some(still.who.clone()),
            None => self.work().tells(AtWork::who),
        }
    }

    fn tasks_link(&self) -> Option<String> {
        if self.slim() {
            return None;
        }
        let (chain, _) = self.reader.as_ref()?;
        self.tasks.mint(chain, &[])
    }

    pub(super) fn settle_panel(&mut self, cx: &mut Context<Self>) {
        let has_panel = self.waits.is_present() || self.tasks_link().is_some();
        let has_gone = self.attention.holds() && !has_panel;
        if has_gone {
            self.let_go(cx);
        }
    }

    fn panel(&self, look: &Look, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let asks = self.requests(&look.ladder, &look.theme, cx);
        let tasks = self.tasks_link().map(|link| {
            let panel = view::embed("now-tasks", link)
                .body()
                .fits()
                .shares_layer()
                .w_full()
                .flex_none();
            view::fitted(panel, |size, style| style.max_h(size.height))
        });
        if asks.is_none() && tasks.is_none() {
            return None;
        }
        let divide = (asks.is_some() && tasks.is_some()).then(|| rule("now-tasks-rule", look));
        let place =
            div()
                .id("now-panel")
                .role(Role::Group)
                .aria_label(say!(now))
                .w_full()
                .flex_none()
                .flex()
                .flex_col()
                .children(asks)
                .children(divide)
                .children(tasks)
                .on_hover(cx.listener(|view: &mut Now, over: &bool, _, cx| {
                    view.attend(|a| a.over = *over, cx)
                }))
                .capture_any_mouse_down(cx.listener(|view: &mut Now, _: &MouseDownEvent, _, cx| {
                    view.attend(|a| a.pressed = true, cx)
                }))
                .capture_any_mouse_up(cx.listener(|view: &mut Now, _: &MouseUpEvent, _, cx| {
                    view.attend(|a| a.pressed = false, cx)
                }))
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|view: &mut Now, _: &MouseUpEvent, _, cx| {
                        view.attend(|a| a.pressed = false, cx)
                    }),
                )
                .on_press_cancel(cx.listener(|view: &mut Now, _: &(), _, cx| {
                    view.attend(|a| a.pressed = false, cx)
                }));
        Some(place)
    }
}

impl Render for Now {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let rem = window.rem_size();
        let shape = cx.measure(move |size| Shape::at(size.width, rem, ladder.touch));
        let measures = Measures::of(&ladder, shape != Shape::Wide);
        if self.shape != shape {
            let was_slim = self.slim();
            self.shape = shape;
            if was_slim != self.slim() {
                self.waits.remeasure();
                self.history_room.keep_fold();
            }
            for hands in self.hands.values() {
                hands.update(cx, |hands, _| hands.let_go());
            }
        }
        let sleepers = match shape {
            Shape::Slim => 0,
            _ => cx.measure(move |size| measures.sleepers(size.width, rem)),
        };
        let busy = self.working_above_panel();
        self.history_room.while_at_work(busy.as_deref());
        let counts = busy.iter().flatten().map(|(_, count)| *count);
        let most = counts.max().unwrap_or(0);
        let cards_room = match shape {
            Shape::Slim => design::rem(0.),
            _ => cx.measure(move |size| measures.cards_room(size.width, rem, most)),
        };
        let look = Look {
            theme,
            ladder,
            measures,
            cards_room,
        };
        let body = self.body(busy, sleepers, &look, cx);
        let nowhere = self
            .visits
            .led_nowhere(|view| &mut view.visits, &ladder, &theme, cx);
        let screen = div()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground);
        match ladder.touch {
            true => {
                let page = design::page("now-page", say!(now), Nav::Child, &ladder, &theme);
                screen.child(page.over_content(nowhere).child(body))
            }
            false => screen.flex().flex_col().children(nowhere).child(body),
        }
    }
}

impl Now {
    fn body(
        &mut self,
        busy: Option<Vec<(u64, usize)>>,
        sleepers: usize,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Look { theme, ladder, .. } = look;
        let Some(lines) = &self.lines else {
            return to_come(look);
        };
        let is_told = busy.is_some();
        let busy: Vec<u64> = busy.iter().flatten().map(|(agent, _)| *agent).collect();
        let who = busy
            .iter()
            .copied()
            .chain(lines.rows().iter().map(|line| line.did.who));
        let known = self.has_stood || !self.reads_who(who);
        let ready = self.has_stood | (self.work().tells(AtWork::is_read) & known);
        self.has_stood |= ready & (!busy.is_empty() | !lines.is_loading());
        let waiting = (!self.has_stood).then(|| {
            design::reading("now-reading", say!(reading_what_everyone_does), theme).p(space::BLOCK)
        });
        let busy = if ready { busy } else { Vec::new() };
        let mut drawn: BTreeSet<u64> = busy.iter().copied().collect();
        let mut rest: Vec<&Line> = (lines.rows().iter())
            .filter(|line| drawn.insert(line.did.who))
            .collect();
        let asleep: Vec<&Line> = match ready & is_told & busy.is_empty() {
            true => {
                let agents = rest.iter().filter(|line| self.is_an_agent(line.did.who));
                agents.take(sleepers).copied().collect()
            }
            false => Vec::new(),
        };
        let slim = self.slim();
        let show_rest = self.shows_history();
        if show_rest & ready {
            rest.retain(|line| asleep.iter().all(|asleep| asleep.did.n != line.did.n));
        } else {
            rest.clear();
        }

        if slim {
            rest.sort_by_key(|line| !self.is_an_agent(line.did.who));
        }

        let newest = lines.rows().first().map(|line| line.did.n);
        let before = newest.and_then(|newest| self.newest.row((), newest, cx));
        let before = before.map(|moved| moved.from);
        let at_work = busy.iter().copied();
        let at_rest = rest.iter().chain(&asleep).map(|line| line.did.who);
        let turned = (at_work.clone().map(|agent| (agent, true)))
            .chain(at_rest.map(|account| (account, false)));
        let turned = self.turned.of(turned, cx);
        let rows = at_work.chain(rest.iter().map(|line| line.did.who));
        let unseen = (self.came).turns(rows.filter(|_| !lines.is_loading()), cx);
        let came = |account: u64, may_be_new: bool| Came {
            is_new: may_be_new & unseen.contains_key(&account),
            turned_before_the_reader: turned.get(&account).map(|moved: &Moved<bool>| moved.times),
        };

        let at_work: Vec<_> = (busy.iter())
            .map(|agent| self.at_work(*agent, came(*agent, true), look, cx))
            .collect();
        if self.seek_wait && waiting.is_none() {
            self.seek_wait = !self.waits.reveal_first();
        }
        let is_waiting = waiting.is_some();
        let panel = self.panel(look, cx);
        let held_without_panel = panel.is_none() && self.attention.holds();
        if held_without_panel {
            self.panel_gone.note(|gone| !std::mem::replace(gone, true));
        }
        let tail = if !show_rest | is_waiting {
            None
        } else if let Some(refusal) = lines.failed() {
            let again = cx.listener(|view, _: &ClickEvent, _, cx| view.read_on(cx));
            let why = design::sentence(refusal);
            Some(design::refused("now", why, ladder, theme, again).into_any_element())
        } else if lines.is_loading() {
            let reading =
                design::reading("now-rest-reading", say!(reading_what_everyone_does), theme);
            Some(reading.p(space::BLOCK).into_any_element())
        } else if slim & lines.rows().is_empty() {
            (busy.is_empty() && panel.is_none()).then(|| {
                div()
                    .id("now-quiet")
                    .p(space::SM)
                    .text_type(ladder.body)
                    .text_color(theme.muted)
                    .child(say!(all_quiet))
                    .into_any_element()
            })
        } else if lines.rows().is_empty() {
            Some(
                design::empty_scene(
                    "now-quiet",
                    scene_view::by_a_fire(),
                    say!(all_quiet),
                    say!(what_people_and_agents_do),
                    ladder,
                    theme,
                )
                .into_any_element(),
            )
        } else {
            rest_of(lines, ladder, theme, cx)
        };
        let everyone_asleep =
            (!asleep.is_empty()).then(|| self.everyone_asleep(&asleep, &turned, look, cx));
        self.walk = Walk::of(rest.iter().map(|line| line.did.who), self.stood);
        let at_rest: Vec<_> = (rest.iter())
            .map(|line| {
                let is_newer = before.is_some_and(|before| line.did.n > before);
                let came = came(line.did.who, is_newer);
                self.at_rest(line, came, is_told, look, cx)
            })
            .collect();
        let top = div()
            .relative()
            .pt(design::rem(look.measures.first_above))
            .flex_none()
            .flex()
            .flex_col()
            .children(waiting)
            .children(everyone_asleep);
        let panel = panel.map(|panel| unseen_while(is_waiting, panel));
        let top = if slim {
            let divide = panel.is_some() && !(at_work.is_empty() && at_rest.is_empty());
            let recent = !at_work.is_empty() && (!at_rest.is_empty() || self.history_pressed);
            top.children(panel)
                .when(divide, |lines| lines.child(rule("now-work-rule", look)))
                .children(at_work)
                .when(recent, |lines| lines.child(rule("now-rule", look)))
        } else {
            top.children(at_work)
                .children(panel)
                .child(unseen_while(is_waiting, rule("now-rule", look)))
        };
        let fold = (!slim || self.history_pressed)
            .then(|| unseen_while(is_waiting, self.history_fold(look, cx)));
        let top = top.children(fold).children(self.through_heading(look, cx));
        let lines = div()
            .id("now-lines")
            .relative()
            .flex_none()
            .flex()
            .flex_col()
            .when(!slim, |lines| lines.mr(-design::bar_room(ladder.touch)))
            .child(top)
            .children(at_rest)
            .children(tail)
            .children(self.scroll_of_history(cx));
        let scrolls = div()
            .id("now-scrolls")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .pb(space::XS)
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(lines);
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(scrolls)
            .children(self.history_pane(cx))
            .into_any_element()
    }

    fn history_fold(&self, look: &Look, cx: &mut Context<Self>) -> Stateful<Div> {
        let ladder = &look.ladder;
        let row = div()
            .id("now-history")
            .flex_none()
            .flex()
            .items_center()
            .min_h(if ladder.touch {
                design::rem(49.)
            } else {
                design::rem(37.)
            })
            .px(if self.slim() {
                space::SM
            } else {
                design::rem(look.measures.side)
            })
            .text_type(ladder.body)
            .child(say!(recent_activity))
            .child(div().flex_1())
            .child(design::fold_mark(self.shows_history(), ladder.icon_row));
        design::pressed_row(row, ladder)
            .role(Role::Button)
            .aria_label(say!(recent_activity))
            .aria_expanded(self.shows_history())
            .focusable()
            .on_click(cx.listener(|view: &mut Now, _: &ClickEvent, _, cx| {
                view.history_open = !view.shows_history();
                view.history_pressed = true;
                view.history_room.keep_fold();
                view.came = Default::default();
                cx.notify();
            }))
    }

    /// One of `accounts` is still being read, and each that is not read yet is asked for.
    fn reads_who(&self, accounts: impl IntoIterator<Item = u64>) -> bool {
        let faces = self.accounts.faces();
        let coming = accounts
            .into_iter()
            .filter(|account| faces.of(*account).being == Known::Coming);
        (coming.count() > 0) & self.accounts.refused().is_none()
    }

    fn row(&self, account: u64, came: &Came, look: &Look) -> Stateful<Div> {
        let measures = look.measures;
        div()
            .id(ElementId::Name(row_id(account).into()))
            .flex_none()
            .w_full()
            .flex()
            .when(look.ladder.narrow, |row| row.flex_wrap())
            .items_start()
            .px(design::rem(measures.side))
            .gap(design::rem(measures.beside))
            .motion(came.motion())
    }

    fn at_work(&self, agent: u64, came: Came, look: &Look, cx: &mut Context<Self>) -> Memo {
        let stirs = design::Stirs::AtWork {
            called: came.turned_before_the_reader.is_some(),
        };
        let shown = Rc::new(Works {
            still: self.attention.holds_work(),
            agent,
            came,
            shape: self.shape,
            ladder: look.ladder,
            cards_room: look.cards_room,
            chain: self.reader.as_ref().map(|(chain, _)| chain.clone()),
            names: self.accounts.names().clone(),
            worn: self.accounts.faces().stirring(agent, Some(stirs)),
        });
        let look = *look;
        let id = ElementId::Name(row_id(agent).into());
        cx.memo(id, shown.clone(), move |view, _, cx| {
            view.at_work_row(&shown, &look, cx)
        })
    }

    fn at_rest(
        &self,
        line: &Line,
        came: Came,
        is_told: bool,
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Memo {
        let who = line.did.who;
        let stirs = is_told.then_some(design::Stirs::Asleep { nods_off: None });
        let shown = Rc::new(AtRest {
            line: line.clone(),
            came,
            is_told,
            is_met: self.walk.is_met(who),
            names_are_refused: self.accounts.refused().is_some(),
            shape: self.shape,
            ladder: look.ladder,
            spoken_of: self.accounts.names().spoken(&Principal::Account(who)),
            worn: self.accounts.faces().stirring(who, stirs),
        });
        let look = *look;
        let id = ElementId::Name(row_id(who).into());
        cx.memo(id, shown.clone(), move |view, _, cx| {
            let row = view.at_rest_row(&shown, &look, cx);
            walks(who, shown.is_met, row, cx)
        })
    }

    fn at_rest_row(&self, shown: &AtRest, look: &Look, cx: &mut Context<Self>) -> Stateful<Div> {
        let AtRest {
            line,
            came,
            is_told,
            spoken_of,
            ..
        } = shown;
        let Look {
            theme,
            ladder,
            measures,
            ..
        } = look;
        let did = &line.did;
        let hovered = theme.surface;
        let row = if shown.shape == Shape::Slim {
            let face = design::face(shown.worn.wearer.clone(), now_line::FACE, theme);
            slim_row(
                row_id(did.who),
                face,
                did.what.words(),
                line.place.clone(),
                look,
            )
        } else {
            let face = self.face_at_rest(did.who, came.turned_before_the_reader, *is_told, look);
            let words = look
                .lines(div(), 2)
                .text_type(measures.rest_words)
                .text_color(theme.muted)
                .child(did.what.words());
            let told = design::beside(div())
                .child(self.who_and_where(line, measures.rest_name, look))
                .child(words);
            self.row(did.who, came, look)
                .py(design::rem(measures.rest_above))
                .child(face)
                .child(told)
        };
        let row = row
            .motion(design::ripples(theme.accent, came.motion()))
            .hover(move |style| style.bg(hovered))
            .role(Role::Button)
            .aria_label(spoken(spoken_of, line, cx))
            .aria_description(did.what.words())
            .resource(did.link.clone())
            .on_click(opens(&did.link, cx));
        design::pressed_row(row, ladder)
    }

    fn who_and_where(&self, line: &Line, name: design::Type, look: &Look) -> Div {
        let Look {
            theme, measures, ..
        } = look;
        let who = Principal::Account(line.did.who);
        let who = self.accounts.names().member(&who);
        let small = |tone: Hsla| div().text_type(measures.small).text_color(tone);
        let ago = (line.did.at).map(|at| design::aged("ago", at, design::ago));
        let place = match look.ladder.narrow {
            true => small(theme.muted).max_w_full(),
            false => small(theme.muted).flex_1().min_w_0().truncate(),
        };
        let head = div()
            .flex()
            .when(look.ladder.narrow, |head| head.flex_wrap())
            .items_center()
            .gap_x(space::SM);
        (self.accounts.once_named(head, [who.as_ref()]))
            .child(
                design::one_line(div(), &look.ladder)
                    .text_type(name)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(who),
            )
            .child(place.child(line.place.clone()))
            .child(small(theme.muted).flex_none().children(ago))
    }
}

fn slim_row(id: String, face: Div, words: String, place: String, look: &Look) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let parts = now_line::parts(face, words, place, ladder, theme);
    now_line::row(id, ladder, theme)
        .bg(theme.background)
        .flex_none()
        .children(parts)
}

fn spoken(who: &str, line: &Line, app: &App) -> String {
    let at = line.did.at;
    let ago = at.and_then(|at| app.timed(move |now| design::ago_in_words(now, at)));
    let head = [Some(who.to_owned()), Some(line.place.clone()), ago];
    let head: Vec<String> = head.into_iter().flatten().collect();
    head.join(", ")
}

fn opens(
    link: &str,
    cx: &mut Context<Now>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<> {
    let link = link.to_owned();
    cx.listener(move |_, _: &ClickEvent, _, cx| {
        cx.host().open_link(&link);
    })
}

/// While it is not known who works or sleeps above it, `part` is laid out and read but not seen and
/// takes no press, so it is first seen where it stays.
fn unseen_while(is_waiting: bool, part: Stateful<Div>) -> Stateful<Div> {
    part.when(is_waiting, |part| part.invisible())
}

fn rule(id: &'static str, look: &Look) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .h(px(1.))
        .mx(design::rem(look.measures.side))
        .mt(space::SM)
        .mb(design::rem(5.))
        .bg(look.theme.border)
        .motion(design::slides())
}

fn to_come(look: &Look) -> AnyElement {
    let lines = design::coming(
        "now-reading",
        say!(reading_what_everyone_does),
        &look.ladder,
        &look.theme,
    );
    let lines = lines.rows(design::Lead::Face, design::placeholder::PAGE);
    lines.pane().into_any_element()
}

fn rest_of(
    lines: &Paged<Line, Now>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Now>,
) -> Option<AnyElement> {
    if let Some(refusal) = lines.refused() {
        let again = cx.listener(|view, _: &ClickEvent, _, cx| view.read_on(cx));
        let why = design::sentence(refusal);
        let refused = design::refused("now-rest", why, ladder, theme, again);
        return Some(refused.into_any_element());
    }
    let near = cx.listener(|view, _: &Bounds<Pixels>, _, cx| view.read_on(cx));
    let after = lines.rows().len();
    (lines.goes_on()).then(|| {
        sensor(
            format!("now-rest-{after}"),
            design::reading("now-rest-reading", say!(reading_what_everyone_does), theme)
                .p(space::BLOCK),
        )
        .on_bounds(near)
        .into_any_element()
    })
}
