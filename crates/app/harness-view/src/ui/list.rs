//! The agents: the reader's, the rest of the network's, then the revoked in a closed fold, each a
//! row that says what it does now, how much it worked lately and when it last moved.
//! Each group is one Tab stop, and a row is named by all it draws.
use std::rc::Rc;

use view::design::{Ladder, Presses, Rows, space, text};
use view::prelude::*;
use view::{FontWeight, Memo, Stateful};

use super::{
    BESIDE_THE_LIST, REVOKED, agents_to_come, caption, flow, fold, folded_head, listed_face,
    opened, state_badge, state_words,
};
use crate::lately::Listed;
use crate::read::{Card, Groups, Roster};
use crate::roll::Roll;
use crate::walked::List;
use crate::words::age;
use crate::{Agents, Screen};

pub(super) const ROW: Pixels = px(44.);

const FACE: Pixels = px(36.);
const LISTED: &str = "agents-listed";

pub(super) fn render(cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let (theme, ladder) = (*theme, *ladder);
    let listed = cx.part(LISTED, move |view, _, cx| {
        let roll = view.roll();
        let body = match agents_to_come(view, cx, &theme, &ladder) {
            Some(shown) => shown,
            None => rows(view, &roll, cx, &theme, &ladder),
        };
        div()
            .id(LISTED)
            .flex()
            .flex_col()
            .gap(space::BLOCK)
            .child(head(view, &roll, cx, &theme, &ladder))
            .child(body)
    });
    listed.into_any_element()
}

fn head(
    view: &Agents,
    roll: &Roll,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> view::Div {
    let create = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.start_create(cx));
    let offers_its_own = (roll.roster.ready()).is_some_and(Roster::is_empty);
    let offers_one = (view.me.is_some() || !view.is_seated) && !offers_its_own;
    div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap(space::LG)
        .child(
            div()
                .flex_1()
                .min_w(px(240.))
                .flex()
                .flex_col()
                .gap(space::HAIR)
                .child(design::heading("agents-title", say!(agents), 1, theme))
                .child(caption(say!(to_talk_to_agent_mention), theme)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(space::LG)
                .children(offers_one.then(|| {
                    design::button(
                        "agents-create",
                        say!(create_agent_ellipsis),
                        ladder,
                        theme,
                        create,
                    )
                    .kind(design::Kind::Primary)
                    .enabled(view.is_seated)
                })),
        )
}

fn rows(
    view: &Agents,
    roll: &Roll,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let Some(roster) = roll.roster.ready() else {
        return div().into_any_element();
    };
    let external = roll.unlisted(roster);
    let Groups {
        mine,
        others,
        revoked,
    } = &roster.groups;
    let is_docked = super::docked(view, cx);
    let chosen = view.screen.agent().filter(|_| is_docked);
    let laid = |of: List,
                label: &'static str,
                cards: &[Rc<Card>],
                from: usize,
                cx: &mut Context<Agents>| {
        let cards = cards.iter().zip(from..);
        let listed = cards.map(|(card, place)| view.listed(roll, card, place, cx));
        let more = external
            .iter()
            .filter(|_| of == List::Mine)
            .map(|account| view.external_row(account));
        let listed = listed.chain(more).collect();
        walked(view, of, label, listed, chosen, cx, theme, ladder)
    };
    let mut list = div()
        .flex()
        .flex_col()
        .gap(space::BLOCK)
        .children(crate::ui::managed_to_come(view, cx, theme, ladder));
    let count = mine.len() + external.len();
    if count > 0 {
        let group = group("agents-mine", say!(my_agents), count, theme);
        list = list.child(group.child(laid(List::Mine, say!(my_agents), mine, 0, cx)));
    }
    if roster.is_empty() {
        let empty = super::team::empty(view, roster, cx, theme, ladder);
        return list.child(empty).into_any_element();
    }
    if !others.is_empty() {
        let label = match count == 0 {
            true => say!(agents),
            false => say!(other_agents),
        };
        let group = group("agents-others", label, others.len(), theme);
        list = list.child(group.child(laid(List::Others, label, others, mine.len(), cx)));
    }
    if !revoked.is_empty() {
        let is_chosen = |card: &Rc<Card>| Some(card.setup.agent) == chosen;
        let open = revoked.iter().any(is_chosen) || opened(view, REVOKED, false);
        let label = div()
            .text_type(text::BODY)
            .font_weight(FontWeight::SEMIBOLD)
            .child(say!(revoked));
        let count = Some(revoked.len().to_string());
        let head = fold(REVOKED.to_owned(), open, label, count, cx, theme, ladder)
            .pb(space::XS)
            .border_b_1()
            .border_color(theme.border);
        let head = folded_head(head, REVOKED);
        let mut group = div().flex().flex_col().child(head);
        if open {
            let from = mine.len() + others.len();
            group = group.child(laid(List::Revoked, say!(revoked), revoked, from, cx));
        }
        list = list.child(group);
    }
    list.into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn walked(
    view: &Agents,
    of: List,
    label: &'static str,
    listed: Vec<Listed>,
    chosen: Option<u64>,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<view::Div> {
    let is_open = |listed: &Listed| chosen == Some(listed.agent);
    let presses = listed.iter().map(|listed| {
        let goes = match is_open(listed) {
            true => Screen::List,
            false => Screen::Agent(listed.agent),
        };
        let open =
            cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.enter(goes, cx));
        Presses::of(listed.row_id()).press(open)
    });
    let presses = presses.collect();
    let (list, made) = view.walks(of, label, presses, cx);
    let rows = listed.into_iter().enumerate().map(|(at, listed)| {
        let chosen = is_open(&listed);
        row(listed, at, &made, chosen, cx, theme, ladder)
    });
    let rows: Vec<Memo> = rows.collect();
    list.flex().flex_col().mx(-BESIDE_THE_LIST).children(rows)
}

pub(super) fn group(
    id: &'static str,
    label: &'static str,
    count: usize,
    theme: &Theme,
) -> Stateful<view::Div> {
    div().id(id).flex().flex_col().child(
        div()
            .id(SharedString::from(format!("{id}-head")))
            .flex()
            .items_baseline()
            .justify_between()
            .pb(space::XS)
            .border_b_1()
            .border_color(theme.border)
            .role(Role::Heading)
            .aria_level(2)
            .child(
                div()
                    .text_type(text::BODY)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label),
            )
            .child(caption(count.to_string(), theme)),
    )
}

pub(super) fn walked_row(
    id: impl Into<ElementId>,
    lit: bool,
    theme: &Theme,
) -> Stateful<view::Div> {
    let theme = *theme;
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(space::LG)
        .min_h(ROW)
        .px(space::SM)
        .py(space::XS)
        .border_b_1()
        .border_color(theme.border)
        .when(lit, |row| row.bg(theme.surface))
        .hover(move |style| style.bg(theme.surface))
}

fn row(
    listed: Listed,
    at: usize,
    made: &Rows,
    chosen: bool,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Memo {
    let (theme, ladder, made) = (*theme, *ladder, made.clone());
    let lit = made.is_lit(at);
    let shown = (listed.clone(), chosen, made.kept(at));
    cx.memo(listed.row_id(), shown, move |_, _, cx| {
        let row = walked_row(listed.row_id(), lit, &theme).border_b_0();
        let row = row.when(chosen, |row| row.bg(theme.surface_raised));
        made.option(at, drawn(row, &listed, &theme, &ladder), chosen)
            .aria_label(heard(&listed, cx))
            .when_some(listed.link.clone(), |row, link| row.resource(link))
    })
}

pub(super) fn heard(listed: &Listed, app: &App) -> String {
    let state = state_words(listed.state).to_owned();
    let mut lines = vec![listed.name.clone(), state, listed.said()];
    lines.extend(listed.called_lately());
    let moved = listed.moved;
    let moved = moved.and_then(|then| app.timed(move |now| design::ago_in_words(now, then)));
    lines.extend(moved.map(|ago| say!(last_moved_ago, ago)));
    design::heard(lines)
}

fn drawn(
    row: Stateful<view::Div>,
    listed: &Listed,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<view::Div> {
    design::wraps(row, ladder)
        .flex_none()
        .child(listed_face(listed, FACE, theme))
        .child(agent_words(listed, theme, ladder))
        .child(design::chevron(ladder, theme))
}

pub(super) fn name_key(agent: u64) -> String {
    format!("agent-{agent}-name")
}

pub(super) fn agent_words(listed: &Listed, theme: &Theme, ladder: &Ladder) -> view::Div {
    let agent = listed.agent;
    let title = flow()
        .text_type(ladder.body)
        .text_color(theme.foreground)
        .child(listed.name.clone());
    let (title, ago): (_, design::Worded) = match ladder.touch {
        true => (design::goes_on(name_key(agent), title), design::ago),
        false => (title.font_weight(FontWeight::MEDIUM), age),
    };
    let badge = state_badge(format!("agent-{agent}-state"), listed.state, theme, ladder);
    let status = div()
        .flex()
        .flex_wrap()
        .gap_x(space::SM)
        .items_center()
        .child(badge)
        .children(listed.moved.map(|then| design::aged("ago", then, ago)));
    let detail = flow().child(listed.said());
    let lines = div()
        .flex()
        .flex_col()
        .text_type(ladder.secondary)
        .text_color(theme.muted);
    let lines = match listed.activity {
        Some(_) => lines.child(status).child(detail),
        None => lines.child(status.child(detail)),
    };
    design::row_words(title)
        .child(lines)
        .children(listed.lately(theme, ladder))
}
