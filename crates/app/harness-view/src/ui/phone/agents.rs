//! The root: the reader's agents, the rest of the network's, then the revoked in a closed fold,
//! each a row with its state, what it is doing and how much it worked lately; then the create form.
//! The first team's page.
use std::rc::Rc;

use view::design::{Ladder, Orientation, Presses, Rows};
use view::prelude::*;
use view::{Div, Memo, Stateful};

use super::parts::{badged, glyph, opening_row, opens, scroller, section};
use crate::lately::Listed;
use crate::read::{Card, Groups};
use crate::roll::Roll;
use crate::ui::list::heard;
use crate::ui::{REVOKED, fold, folded_head, listed_face, opened, state_badge, waiting};
use crate::walked::List;
use crate::{Agents, Look, Screen};

const PAGE: &str = "agents-page";
const LISTED: &str = "agents-listed";

pub(super) fn page(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let body = vec![
        tabs(view, cx, theme, ladder).into_any_element(),
        listed(cx, theme, ladder).into_any_element(),
    ];
    let names = (PAGE, "Agents");
    super::first(names, "agents-list", body, view, cx, theme, ladder)
}

pub(super) fn team(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let body = crate::ui::team::body(view, cx, theme, ladder).p(design::space::BLOCK);
    let names = ("team-page", crate::team::TITLE);
    let body = vec![body.into_any_element()];
    super::first(names, "team-scroll", body, view, cx, theme, ladder)
}

pub(super) fn stats(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let body = vec![
        tabs(view, cx, theme, ladder).into_any_element(),
        crate::ui::stats::page(view),
    ];
    let names = ("agents-stats-page", "Agents");
    super::first(names, "agents-stats-list", body, view, cx, theme, ladder)
}

pub(super) fn work(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let body = vec![
        tabs(view, cx, theme, ladder).into_any_element(),
        crate::ui::work::page(cx, theme, ladder).into_any_element(),
    ];
    let names = ("agents-work-page", "Agents");
    super::first(names, "agents-work-list", body, view, cx, theme, ladder)
}

pub(super) fn subject(cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    const ID: &str = "agents-subject-page";
    let (theme, ladder) = (*theme, *ladder);
    let page = cx.part(ID, move |view, _, cx| {
        let subject = crate::ui::subject::page(cx, &theme, &ladder);
        let lead = view.subject_lead();
        let agent = lead.map(|lead| view.agent_name(lead.agent));
        let agent = agent.unwrap_or_else(|| "Work".to_owned());
        super::page(ID, agent, view, cx, &theme, &ladder)
            .child(scroller("agents-subject").child(subject))
            .child(crate::ui::subject::write(cx, &theme, &ladder))
    });
    page.into_any_element()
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

fn listed(cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    cx.part(LISTED, move |view, _, cx| {
        let roll = view.roll();
        let body = match waiting("agents", &roll.roster, cx, &theme, &ladder) {
            Some(shown) => shown,
            None => rows(view, &roll, cx, &theme, &ladder),
        };
        div().id(LISTED).flex().flex_col().child(body)
    })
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
        return crate::ui::team::empty(view, roster, cx, theme, ladder);
    }
    let Groups {
        mine,
        others,
        revoked,
    } = &roster.groups;
    let laid = |of: List,
                label: &'static str,
                cards: &[Rc<Card>],
                from: usize,
                cx: &mut Context<Agents>| {
        let cards = cards.iter().zip(from..);
        let listed = cards.map(|(card, place)| view.listed(roll, card, place, cx));
        let listed = listed.collect();
        walked(view, of, label, listed, cx, theme, ladder)
    };
    let standing = mine.len() + others.len();
    let mut list = div().flex().flex_col();
    if !mine.is_empty() {
        let count = mine.len();
        list = list
            .child(section("agents-mine", "My agents", count, theme, ladder))
            .child(laid(List::Mine, "My agents", mine, 0, cx));
    }
    if !others.is_empty() {
        let label = match mine.is_empty() {
            true => "Agents",
            false => "Other agents",
        };
        list = list
            .child(section("agents-others", label, others.len(), theme, ladder))
            .child(laid(List::Others, label, others, mine.len(), cx));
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
        list = list.child(folded_head(head, REVOKED));
        if open {
            list = list.child(laid(List::Revoked, "Revoked", revoked, standing, cx));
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

fn walked(
    view: &Agents,
    of: List,
    label: &'static str,
    listed: Vec<Listed>,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let presses = listed.iter().map(|listed| {
        let agent = listed.agent;
        let open = cx.listener(move |view: &mut Agents, _: &ClickEvent, _, cx| {
            view.enter(Screen::Agent(agent), cx)
        });
        Presses::of(listed.row_id()).press(open)
    });
    let presses = presses.collect();
    let (list, made) = view.walks(of, label, presses, cx);
    let rows = listed.into_iter().enumerate();
    let rows: Vec<Memo> = rows
        .map(|(at, listed)| row(listed, at, &made, cx, theme, ladder))
        .collect();
    list.flex().flex_col().children(rows)
}

fn row(
    listed: Listed,
    at: usize,
    made: &Rows,
    cx: &Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> Memo {
    let (theme, ladder, made) = (*theme, *ladder, made.clone());
    let lit = made.is_lit(at);
    let shown = (listed.clone(), at, made.met(at), lit);
    cx.memo(listed.row_id(), shown, move |_, _, _| {
        let row = agent_row(&listed, &theme, &ladder);
        let row = row.when(lit, |row| row.bg(theme.surface));
        made.option(at, row, false).aria_label(heard(&listed))
    })
}

fn agent_row(listed: &Listed, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let agent = listed.agent;
    let badge = state_badge(format!("agent-{agent}-state"), listed.state, theme, ladder);
    let words = badged(
        design::goes_on(
            super::name_key(agent),
            design::row_title(listed.name.clone(), ladder, theme),
        ),
        Some(badge),
        Some(listed.said.clone()),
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
        .children(listed.lately(theme));
    opens(
        listed.row_id(),
        listed_face(listed, ladder.avatar, theme),
        words,
        listed.ago.clone(),
        theme,
        ladder,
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
