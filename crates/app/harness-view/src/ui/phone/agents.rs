//! The root: the reader's agents, the rest of the network's, then the revoked in a closed fold,
//! each a row with its state and what it is doing; then what else the view holds, the create form
//! and the models.
use view::design::{Ladder, Orientation};
use view::prelude::*;

use super::parts::{badged, glyph, opening_row, scroller, section};
use crate::read::{Card, Roster};
use crate::ui::{Groups, REVOKED, agent_face, fold, groups, opened, state_badge, waiting};
use crate::words::{agent_sentence_topic, last_moved, network};
use crate::{Agents, Picture, Screen, agent_state};

const PAGE: &str = "agents-page";

pub(super) fn page(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let caption = network(&view.chain).to_owned();
    let body = match waiting("agents", &view.roster, cx, theme, ladder) {
        Some(shown) => shown,
        None => rows(view, cx, theme, ladder),
    };
    super::page(PAGE, "Agents", view, cx, theme, ladder)
        .caption(caption)
        .child(
            scroller("agents-list")
                .child(tabs(view, cx, theme, ladder))
                .child(body),
        )
        .into_any_element()
}

pub(super) fn budget(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let caption = network(&view.chain).to_owned();
    super::page("agents-budget-page", "Agents", view, cx, theme, ladder)
        .caption(caption)
        .child(
            scroller("agents-budget-list")
                .child(tabs(view, cx, theme, ladder))
                .child(crate::ui::budget_or_waiting(view, cx, theme, ladder)),
        )
        .into_any_element()
}

pub(super) fn stats(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let caption = network(&view.chain).to_owned();
    super::page("agents-stats-page", "Agents", view, cx, theme, ladder)
        .caption(caption)
        .child(
            scroller("agents-stats-list")
                .child(tabs(view, cx, theme, ladder))
                .child(
                    div()
                        .px(design::space::BLOCK)
                        .py(design::space::SM)
                        .child(crate::ui::stats::body(view, cx, theme, ladder)),
                ),
        )
        .into_any_element()
}

const TABS: [(Screen, &str, &str); 3] = [
    (Screen::List, "Agents", "agents"),
    (Screen::Budget, "Model budget", "budget"),
    (Screen::Stats, "Stats", "stats"),
];

fn tabs(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let at = TABS
        .iter()
        .position(|(screen, ..)| *screen == view.screen)
        .unwrap_or(0);
    let tabs: Vec<_> = TABS
        .into_iter()
        .map(|(screen, label, key)| {
            let click =
                cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| view.go(screen, cx));
            let picked = screen == view.screen;
            let id = SharedString::from(format!("agents-tab-{key}"));
            design::item(
                design::tab(id, label, picked, ladder, theme, click),
                Role::Tab,
                picked,
            )
        })
        .collect();
    design::strip(
        design::composite("agents-tabs", Role::TabList, "Agents")
            .orientation(Orientation::Horizontal)
            .active(at, TABS.len())
            .build()
            .flex()
            .children(tabs),
        ladder,
        theme,
    )
}

fn rows(view: &Agents, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let Some(roster) = view.roster.ready() else {
        return div().into_any_element();
    };
    if roster.agents.is_empty() {
        let create = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.start_create(cx));
        return design::empty_state(
            "agents-empty",
            "bot",
            "No agents yet",
            "Harness runs no agent on this network. A manager creates one here; people then talk to it in chat.",
            ladder,
            theme,
        )
        .children(view.me.map(|_| {
            div().mt(design::space::SM).child(
                design::button("agents-empty-create", "Create an agent", ladder, theme, create)
                    .kind(design::Kind::Outline)
                    .small(),
            )
        }))
        .into_any_element();
    }
    let Groups {
        mine,
        others,
        revoked,
    } = groups(roster, view.me);
    let mut list = div().flex().flex_col();
    if !mine.is_empty() {
        let count = mine.len();
        list = list
            .child(section("agents-mine", "My agents", count, theme, ladder))
            .children(mine.iter().map(|card| {
                row(
                    card,
                    view.picture(card.setup.agent, cx),
                    roster,
                    cx,
                    theme,
                    ladder,
                )
            }));
    }
    if !others.is_empty() {
        let label = match mine.is_empty() {
            true => "Agents",
            false => "Other agents",
        };
        list = list
            .child(section("agents-others", label, others.len(), theme, ladder))
            .children(others.iter().map(|card| {
                row(
                    card,
                    view.picture(card.setup.agent, cx),
                    roster,
                    cx,
                    theme,
                    ladder,
                )
            }));
    }
    if !revoked.is_empty() {
        let open = opened(view, REVOKED, false);
        let count = Some(revoked.len().to_string());
        let head = fold(
            REVOKED.to_owned(),
            open,
            "Revoked",
            count,
            cx,
            theme,
            ladder,
        )
        .px(design::space::BLOCK);
        list = list.child(head);
        if open {
            list = list.children(revoked.iter().map(|card| {
                row(
                    card,
                    view.picture(card.setup.agent, cx),
                    roster,
                    cx,
                    theme,
                    ladder,
                )
            }));
        }
    }
    list.child(more(view, cx, theme, ladder))
        .child(
            design::quiet(
                "To talk to an agent, mention it or send it a DM in Chat.",
                theme,
            )
            .text_type(ladder.secondary)
            .p(design::space::BLOCK),
        )
        .into_any_element()
}

fn row(
    card: &Card,
    picture: Picture,
    roster: &Roster,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let agent = card.setup.agent;
    let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
        view.go(Screen::Agent(agent), cx)
    });
    let badge = state_badge(
        format!("agent-{agent}-state"),
        agent_state(card),
        theme,
        ladder,
    );
    let words = badged(
        design::row_title(card.name.clone(), ladder, theme),
        Some(badge),
        Some(agent_sentence_topic(card, roster)),
        theme,
        ladder,
    );
    let moved = last_moved(card).map(|time| design::ago(roster.now, time));
    opening_row(
        crate::ui::agent_row_id(card),
        agent_face(&card.name, picture, ladder.avatar, theme),
        words,
        moved,
        theme,
        ladder,
        open,
    )
}

fn more(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let create = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.start_create(cx));
    let routes =
        cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.go(Screen::Routes, cx));
    let records = match view.routes.ready() {
        Some(routes) if !routes.is_empty() => {
            let named: Vec<&str> = routes
                .iter()
                .map(|route| route.row.provider.as_str())
                .collect();
            format!(
                "{} · {}",
                design::plural(routes.len() as u64, "route", "routes"),
                named.join(", ")
            )
        }
        _ => "How harness reaches each provider".to_owned(),
    };
    let line = |title: &'static str, caption: String| {
        design::row_words(design::row_title(title, ladder, theme))
            .child(design::row_caption(caption, ladder, theme))
    };
    div()
        .flex()
        .flex_col()
        .child(design::section_head("agents-more", "More", ladder, theme))
        .children(view.me.map(|_| {
            opening_row(
                "agents-create",
                glyph("plus", theme, ladder),
                line("Create an agent", crate::create::CREATE_INTRO.to_owned()),
                None,
                theme,
                ladder,
                create,
            )
        }))
        .child(opening_row(
            "agents-routes",
            glyph("server", theme, ladder),
            line("Routes", records),
            None,
            theme,
            ladder,
            routes,
        ))
}
