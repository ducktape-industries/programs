//! The agents: the reader's, the rest of the network's, then the revoked in a closed fold, each a
//! row of its own: what it is doing now, who manages it, how much it worked lately, when it last
//! moved; docked beside a side pane without its manager and counts, the chosen one marked.
use std::rc::Rc;

use view::design::Ladder;
use view::design::{space, text};
use view::prelude::*;
use view::{FontWeight, Memo, Stateful};

use super::{REVOKED, caption, fold, listed_face, opened, state_badge, waiting};
use crate::lately::Listed;
use crate::read::{Card, Groups, Roster};
use crate::roll::Roll;
use crate::{Agents, Screen};

pub(super) const ROW: Pixels = px(44.);

/// How a row is laid: wide on the page, or beside a pane that may show its agent.
#[derive(Clone, Copy, PartialEq)]
enum Layout {
    Wide,
    Docked { chosen: bool },
}

const FACE: Pixels = px(36.);
const LISTED: &str = "agents-listed";

pub(super) fn render(cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let (theme, ladder) = (*theme, *ladder);
    let listed = cx.part(LISTED, move |view, _, cx| {
        let roll = view.roll();
        let body = match waiting("agents", &roll.roster, cx, &theme, &ladder) {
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
                .child(design::heading("agents-title", "Agents", 1, theme))
                .child(caption(
                    "To talk to an agent, mention it or send it a DM in chat. Here you see what each one is doing, and what it did.",
                    theme,
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(space::LG)
                .children(view.me.filter(|_| !offers_its_own).map(|_| {
                    design::button("agents-create", "Create an agent…", ladder, theme, create)
                        .kind(design::Kind::Primary)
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
    if roster.is_empty() {
        return super::team::empty(view, roster, cx, theme, ladder);
    }
    let Groups {
        mine,
        others,
        revoked,
    } = &roster.groups;
    let is_docked = super::docked(view, cx);
    let chosen = view.screen.agent().filter(|_| is_docked);
    let laid = |cards: &[Rc<Card>], from: usize, cx: &mut Context<Agents>| -> Vec<Memo> {
        let cards = cards.iter().zip(from..);
        let rows = cards.map(|(card, place)| {
            let listed = view.listed(roll, card, place, cx);
            let layout = match is_docked {
                true => Layout::Docked {
                    chosen: chosen == Some(listed.agent),
                },
                false => Layout::Wide,
            };
            row(listed, layout, cx, theme, ladder)
        });
        rows.collect()
    };
    let mut list = div().flex().flex_col().gap(space::BLOCK);
    if !mine.is_empty() {
        let group = group("agents-mine", "My agents", mine.len(), theme);
        list = list.child(group.children(laid(mine, 0, cx)));
    }
    if !others.is_empty() {
        let label = match mine.is_empty() {
            true => "Agents",
            false => "Other agents",
        };
        let group = group("agents-others", label, others.len(), theme);
        list = list.child(group.children(laid(others, mine.len(), cx)));
    }
    if !revoked.is_empty() {
        let is_chosen = |card: &Rc<Card>| Some(card.setup.agent) == chosen;
        let open = revoked.iter().any(is_chosen) || opened(view, REVOKED, false);
        let label = div()
            .text_size(text::SECTION)
            .font_weight(FontWeight::SEMIBOLD)
            .child("Revoked");
        let count = Some(revoked.len().to_string());
        let head = fold(REVOKED.to_owned(), open, label, count, cx, theme, ladder)
            .pb(space::XS)
            .border_b_1()
            .border_color(theme.border);
        let mut group = div().flex().flex_col().child(head);
        if open {
            group = group.children(laid(revoked, mine.len() + others.len(), cx));
        }
        list = list.child(group);
    }
    list.into_any_element()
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
                    .text_size(text::SECTION)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label),
            )
            .child(caption(count.to_string(), theme)),
    )
}

pub(super) fn pressable(id: impl Into<ElementId>, theme: &Theme) -> Stateful<view::Div> {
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
        .cursor_pointer()
        .hover(move |style| style.bg(theme.surface))
        .role(Role::Button)
        .focusable()
}

fn who(
    name: String,
    face: Stateful<view::Div>,
    below: String,
    theme: &Theme,
) -> impl IntoElement + use<> {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(space::LG)
        .w(px(220.))
        .child(face)
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().truncate().font_weight(FontWeight::MEDIUM).child(name))
                .child(caption(below, theme).truncate()),
        )
}

fn row(
    listed: Listed,
    layout: Layout,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    let shown = (listed.clone(), layout);
    cx.memo(listed.row_id(), shown, move |_, _, cx| match layout {
        Layout::Wide => wide_row(&listed, cx, &theme, &ladder),
        Layout::Docked { chosen } => docked_row(&listed, chosen, cx, &theme, &ladder),
    })
}

fn docked_row(
    listed: &Listed,
    chosen: bool,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<view::Div> {
    let goes = match chosen {
        true => Screen::List,
        false => Screen::Agent(listed.agent),
    };
    let named = div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(
            div()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child(listed.name.clone()),
        )
        .child(state_badge(
            format!("agent-{}-state", listed.agent),
            listed.state,
            theme,
            ladder,
        ));
    pressable(listed.row_id(), theme)
        .when(!ladder.touch, |row| row.aria_toggled(chosen.into()))
        .when(chosen, |row| row.bg(theme.surface_raised))
        .on_click(cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.go(goes, cx)))
        .child(listed_face(listed, FACE, theme))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(named)
                .child(caption(listed.said.clone(), theme).truncate()),
        )
        .children(listed.lately(theme))
        .child(caption(ago(listed), theme).flex_none())
}

fn ago(listed: &Listed) -> String {
    let ago = listed.ago.as_ref();
    ago.map(|ago| format!("{ago} ago")).unwrap_or_default()
}

fn wide_row(
    listed: &Listed,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<view::Div> {
    let agent = listed.agent;
    let counts = match (listed.open, listed.closed) {
        (open, 0) => format!("{open} open"),
        (open, closed) => format!("{open} open · {closed} closed"),
    };
    let mut below = format!("account {agent}");
    for more in listed.model.as_deref().into_iter().chain(listed.note) {
        below.push_str(&format!(" · {more}"));
    }
    let face = listed_face(listed, FACE, theme);
    pressable(listed.row_id(), theme)
        .on_click(
            cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
                view.go(Screen::Agent(agent), cx)
            }),
        )
        .child(who(listed.name.clone(), face, below, theme))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(space::SM)
                .child(state_badge(
                    format!("agent-{agent}-state"),
                    listed.state,
                    theme,
                    ladder,
                ))
                .child(caption(listed.said.clone(), theme).min_w_0().truncate()),
        )
        .child(
            div()
                .flex_none()
                .w(px(120.))
                .flex()
                .gap(space::XXS)
                .child(div().truncate().child(listed.manager.clone()))
                .when(listed.is_the_readers, |manager| {
                    manager.child(div().text_color(theme.muted).child("(you)"))
                }),
        )
        .child(caption(counts, theme).flex_none().w(px(130.)))
        .children(listed.lately(theme))
        .child(
            caption(ago(listed), theme)
                .flex_none()
                .w(px(72.))
                .text_right(),
        )
        .child(design::chevron(ladder, theme))
}
