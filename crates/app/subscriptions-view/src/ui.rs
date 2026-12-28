//! How Now reads on screen: a row for each agent at work, a rule, and a row for everyone else. One
//! column holds them all, so an agent that begins or ends goes to its place among the others.
mod asleep;
mod faces;
mod measures;
mod stage;

use std::collections::BTreeSet;
use std::rc::Rc;

use view::accounts::{Names, Principal};
use view::design::{Ladder, Moved, Nav, space};
use view::faces::{Known, Worn};
use view::motion::Motion;
use view::prelude::*;
use view::{Bounds, Div, FontWeight, Memo, Paged, Pixels, Rems, Stateful, sensor};
use working_view::AtWork;

use crate::walk::{Walk, row_id, walks};
use crate::{Line, Now};
use measures::Measures;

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
    is_narrow: bool,
    ladder: Ladder,
    spoken_of: String,
    worn: Worn,
}

/// All a row at work draws but what its agent is at and the hand on it, which the row asks for.
#[derive(PartialEq)]
struct Works {
    agent: u64,
    came: Came,
    is_narrow: bool,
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

impl Render for Now {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let rem = window.rem_size();
        let is_narrow = cx.measure(move |size| measures::is_narrow(size.width, rem));
        let measures = Measures::of(ladder.touch, is_narrow);
        let was_narrow = std::mem::replace(&mut self.is_narrow, measures.is_narrow);
        if was_narrow != measures.is_narrow {
            for hands in self.hands.values() {
                hands.update(cx, |hands, _| hands.let_go());
            }
        }
        let sleepers = cx.measure(move |size| measures.sleepers(size.width, rem));
        let busy = self.work().tells(AtWork::who);
        let counts = busy.iter().flatten().map(|(_, count)| *count);
        let most = counts.max().unwrap_or(0);
        let cards_room = cx.measure(move |size| measures.cards_room(size.width, rem, most));
        let look = Look {
            theme,
            ladder,
            measures,
            cards_room,
        };
        let body = self.body(busy, sleepers, &look, cx);
        let screen = div()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground);
        match ladder.touch {
            true => {
                let page = design::page("now-page", Self::NAME, Nav::Child, &ladder, &theme);
                screen.child(page.child(body))
            }
            false => screen.flex().flex_col().child(body),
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
        if let Some(refusal) = lines.failed() {
            let again = cx.listener(|view, _: &ClickEvent, _, cx| view.read_on(cx));
            let why = design::sentence(refusal);
            return design::refused("now", why, ladder, theme, again).into_any_element();
        }
        if lines.is_loading() | !self.work().tells(AtWork::is_read) {
            return to_come(look);
        }
        let is_told = busy.is_some();
        let busy: Vec<u64> = busy.iter().flatten().map(|(agent, _)| *agent).collect();
        let who = (busy.iter().copied()).chain(lines.rows().iter().map(|line| line.did.who));
        let first_waits = !self.has_said_who && self.reads_who(who);
        if first_waits {
            return to_come(look);
        }
        self.has_said_who = true;
        if lines.rows().is_empty() & busy.is_empty() {
            return design::empty_scene(
                "now-quiet",
                scene_view::by_a_fire(),
                say!(all_quiet),
                say!(what_people_and_agents_do),
                ladder,
                theme,
            )
            .into_any_element();
        }
        let mut drawn: BTreeSet<u64> = busy.iter().copied().collect();
        let mut rest: Vec<&Line> = (lines.rows().iter())
            .filter(|line| drawn.insert(line.did.who))
            .collect();
        let asleep: Vec<&Line> = match is_told & busy.is_empty() {
            true => {
                let agents = rest.iter().filter(|line| self.is_an_agent(line.did.who));
                agents.take(sleepers).copied().collect()
            }
            false => Vec::new(),
        };
        rest.retain(|line| asleep.iter().all(|asleep| asleep.did.n != line.did.n));

        let newest = lines.rows().first().map(|line| line.did.n);
        let before = newest.and_then(|newest| self.newest.row((), newest, cx));
        let before = before.map(|moved| moved.from);
        let at_work = busy.iter().copied();
        let at_rest = rest.iter().chain(&asleep).map(|line| line.did.who);
        let turned = (at_work.clone().map(|agent| (agent, true)))
            .chain(at_rest.map(|account| (account, false)));
        let turned = self.turned.of(turned, cx);
        let rows = at_work.chain(rest.iter().map(|line| line.did.who));
        let unseen = self.came.turns(rows, cx);
        let came = |account: u64, may_be_new: bool| Came {
            is_new: may_be_new & unseen.contains_key(&account),
            turned_before_the_reader: turned.get(&account).map(|moved: &Moved<bool>| moved.times),
        };

        let at_work: Vec<_> = (busy.iter())
            .map(|agent| self.at_work(*agent, came(*agent, true), look, cx))
            .collect();
        let is_split = !at_work.is_empty() | !asleep.is_empty();
        let rule = (is_split & !rest.is_empty()).then(|| rule(look));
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
        let lines = div()
            .id("now-lines")
            .flex_none()
            .flex()
            .flex_col()
            .mr(-design::bar_room(ladder.touch))
            .children(everyone_asleep)
            .children(at_work)
            .children(rule)
            .children(at_rest)
            .children(rest_of(lines, ladder, theme, cx));
        div()
            .id("now-scrolls")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .pt(design::rem(look.measures.first_above))
            .pb(space::XS)
            .overflow_y_scroll()
            .child(lines)
            .into_any_element()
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
            agent,
            came,
            is_narrow: look.measures.is_narrow,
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
            is_narrow: look.measures.is_narrow,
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
        let face = self.face_at_rest(did.who, came.turned_before_the_reader, *is_told, look);
        let words = look
            .lines(div(), 2)
            .text_type(measures.rest_words)
            .text_color(theme.muted)
            .child(did.what.words());
        let told = design::beside(div())
            .child(self.who_and_where(line, measures.rest_name, look))
            .child(words);
        let row = self
            .row(did.who, came, look)
            .py(design::rem(measures.rest_above))
            .motion(design::ripples(theme.accent, came.motion()))
            .hover(move |style| style.bg(hovered))
            .role(Role::Button)
            .aria_label(spoken(spoken_of, line, cx))
            .aria_description(did.what.words())
            .resource(did.link.clone())
            .on_click(opens(&did.link, cx))
            .child(face)
            .child(told);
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

fn rule(look: &Look) -> Stateful<Div> {
    div()
        .id("now-rule")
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
    lines.build().into_any_element()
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
