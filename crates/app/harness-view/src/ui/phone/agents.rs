//! The root: the reader's agents, the rest of the network's, then the revoked in a closed fold,
//! each a row with its state, what it is doing and how much it worked lately; then the create form.
//! The first team's page.
use view::design::{Ladder, Orientation};
use view::prelude::*;
use working_view::Waits;

use super::parts::{badged, glyph, opening_row, scroller, section};
use crate::lately::Listed;
use crate::ui::{Groups, REVOKED, fold, groups, opened, state_badge, waiting};
use crate::words::{Called, agent_sentence_topic, last_moved, network};
use crate::{Agents, Look, Screen, agent_state};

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

pub(super) fn team(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let caption = network(&view.chain).to_owned();
    let body = crate::ui::team::body(view, cx, theme, ladder).p(design::space::BLOCK);
    super::page("team-page", crate::team::TITLE, view, cx, theme, ladder)
        .caption(caption)
        .child(scroller("team-scroll").child(body))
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

pub(super) fn work(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let caption = network(&view.chain).to_owned();
    let nobody = (view.roster.ready()).filter(|roster| roster.agents.is_empty());
    let body = match nobody {
        Some(roster) => crate::ui::team::empty(view, roster, cx, theme, ladder),
        None => crate::ui::work::page(view, cx, theme, ladder),
    };
    super::page("agents-work-page", "Agents", view, cx, theme, ladder)
        .caption(caption)
        .child(
            scroller("agents-work-list")
                .child(tabs(view, cx, theme, ladder))
                .child(body),
        )
        .into_any_element()
}

pub(super) fn subject(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let title = view.subject_title();
    super::page("agents-subject-page", title, view, cx, theme, ladder)
        .child(
            scroller("agents-subject")
                .pt(design::space::MD)
                .child(crate::ui::work::subject(view, cx, theme, ladder)),
        )
        .into_any_element()
}

type HomeTab = (Screen, &'static str, &'static str);

const WORK: HomeTab = (Screen::Work, "Work", "work");
const AGENTS: HomeTab = (Screen::List, "Agents", "agents");
const STATS: HomeTab = (Screen::Stats, "Stats", "stats");

fn home_tabs(look: Look) -> &'static [HomeTab] {
    match look {
        Look::Work => &[WORK, AGENTS, STATS],
        Look::Log | Look::Activity => &[AGENTS, STATS],
    }
}

fn tabs(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let shown = home_tabs(view.look);
    let at = shown
        .iter()
        .position(|(screen, ..)| *screen == view.screen)
        .unwrap_or(0);
    let bar = design::composite("agents-tabs", Role::TabList, "Agents")
        .orientation(Orientation::Horizontal)
        .active(at, shown.len())
        .on_move(cx.processor(move |view: &mut Agents, index: usize, _, cx| {
            view.go(shown[index].0, cx);
        }));
    let items = bar.items();
    let tabs: Vec<_> = shown
        .iter()
        .copied()
        .enumerate()
        .map(|(index, (screen, label, key))| {
            let click = items.click(index);
            let picked = screen == view.screen;
            let id = SharedString::from(format!("agents-tab-{key}"));
            design::item(
                design::tab(id, label, picked, ladder, theme, click),
                Role::Tab,
                picked,
            )
        })
        .collect();
    design::strip(bar.build().flex().children(tabs), ladder, theme)
}

fn rows(view: &Agents, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let Some(roster) = view.roster.ready() else {
        return div().into_any_element();
    };
    if roster.agents.is_empty() {
        return crate::ui::team::empty(view, roster, cx, theme, ladder);
    }
    let Groups {
        mine,
        others,
        revoked,
    } = groups(roster, view.me);
    let standing = mine.len() + others.len();
    let mut list = div().flex().flex_col();
    if !mine.is_empty() {
        let count = mine.len();
        list = list
            .child(section("agents-mine", "My agents", count, theme, ladder))
            .children(mine.iter().enumerate().map(|(place, card)| {
                row(
                    view.listed(card, place, ladder.avatar, theme, cx),
                    (roster.now, view.called()),
                    &view.waits,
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
            .children(others.iter().zip(mine.len()..).map(|(card, place)| {
                row(
                    view.listed(card, place, ladder.avatar, theme, cx),
                    (roster.now, view.called()),
                    &view.waits,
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
            list = list.children(revoked.iter().zip(standing..).map(|(card, place)| {
                row(
                    view.listed(card, place, ladder.avatar, theme, cx),
                    (roster.now, view.called()),
                    &view.waits,
                    cx,
                    theme,
                    ladder,
                )
            }));
        }
    }
    list.children(more(view, cx, theme, ladder))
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
    listed: Listed<'_>,
    (now, called): (u64, Called),
    waits: &Waits,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let Listed { card, face, lately } = listed;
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
        Some(agent_sentence_topic(card, called, waits)),
        theme,
        ladder,
    );
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(words)
        .children(lately);
    let moved = last_moved(card).map(|time| design::ago(now, time));
    opening_row(
        crate::ui::agent_row_id(card),
        face,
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
) -> Option<impl IntoElement + use<>> {
    view.me?;
    let create = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.start_create(cx));
    let title = design::row_title("Create an agent", ladder, theme);
    let intro = design::row_caption(crate::create::CREATE_INTRO.to_owned(), ladder, theme);
    let words = design::row_words(title).child(intro);
    Some(
        div()
            .flex()
            .flex_col()
            .child(design::section_head("agents-more", "More", ladder, theme))
            .child(opening_row(
                "agents-create",
                glyph("plus", theme, ladder),
                words,
                None,
                theme,
                ladder,
                create,
            )),
    )
}
