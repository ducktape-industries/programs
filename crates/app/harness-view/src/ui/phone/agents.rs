//! The root: the reader's agents, the rest of the network's, then the revoked in a closed fold,
//! each a row with its state, what it is doing and how much it worked lately; then the create form.
//! The first team's page.
use std::rc::Rc;

use view::design::{Ladder, Orientation, Presses, Rows};
use view::prelude::*;
use view::{Div, Memo, Stateful};

use super::parts::{badged, glyph, opening_row, opens, section};
use crate::lately::Listed;
use crate::read::{Card, Groups};
use crate::roll::Roll;
use crate::ui::list::heard;
use crate::ui::{REVOKED, agents_to_come, fold, folded_head, listed_face, opened, state_badge};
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
    let names = (PAGE, say!(agents));
    super::first(names, "agents-list", body, view, cx, theme, ladder)
}

pub(super) fn team(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let body = crate::ui::team::body(view, cx, theme, ladder).p(design::space::BLOCK);
    let names = ("team-page", say!(set_up_team));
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
    let names = ("agents-stats-page", say!(agents));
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
    let names = ("agents-work-page", say!(agents));
    super::first(names, "agents-work-list", body, view, cx, theme, ladder)
}

type HomeTab = (Screen, Words, &'static str);

const WORK: HomeTab = (Screen::Work, crate::sentences::work, "work");
const AGENTS: HomeTab = (Screen::List, crate::sentences::agents, "agents");
const STATS: HomeTab = (Screen::Stats, crate::sentences::stats, "stats");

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
    let bar = design::composite("agents-tabs", Role::TabList, say!(agents))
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
            items.placed(
                index,
                design::tab(id, label, picked, ladder, theme, click),
                Role::Tab,
            )
        })
        .collect();
    design::strip(bar.build().flex().children(tabs), ladder, theme)
}

fn listed(cx: &Context<Agents>, theme: &Theme, ladder: &Ladder) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    cx.part(LISTED, move |view, _, cx| {
        let roll = view.roll();
        let body = match agents_to_come(view, cx, &theme, &ladder) {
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
    let external = roll.unlisted(roster);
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
        let more = external
            .iter()
            .filter(|_| of == List::Mine)
            .map(|account| view.external_row(account));
        let listed = listed.chain(more).collect();
        walked(view, of, label, listed, cx, theme, ladder)
    };
    let standing = mine.len() + others.len();
    let mut list = div()
        .flex()
        .flex_col()
        .children(crate::ui::managed_to_come(view, cx, theme, ladder));
    let count = mine.len() + external.len();
    if count > 0 {
        list = list
            .child(section(
                "agents-mine",
                say!(my_agents),
                count,
                theme,
                ladder,
            ))
            .child(laid(List::Mine, say!(my_agents), mine, 0, cx));
    }
    if roster.is_empty() {
        let empty = crate::ui::team::empty(view, roster, cx, theme, ladder);
        return list.child(empty).into_any_element();
    }
    if !others.is_empty() {
        let label = match count == 0 {
            true => say!(agents),
            false => say!(other_agents),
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
            say!(revoked),
            count,
            cx,
            theme,
            ladder,
        )
        .px(design::space::BLOCK);
        list = list.child(folded_head(head, REVOKED));
        if open {
            list = list.child(laid(List::Revoked, say!(revoked), revoked, standing, cx));
        }
    }
    list.children(more(view, cx, theme, ladder))
        .child(
            design::quiet(say!(to_talk_to_agent_mention_it), theme)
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
    let shown = (listed.clone(), made.kept(at));
    cx.memo(listed.row_id(), shown, move |_, _, cx| {
        let row = agent_row(&listed, &theme, &ladder);
        let row = row.when(lit, |row| row.bg(theme.surface));
        made.option(at, row, false).aria_label(heard(&listed, cx))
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
        (listed.moved).map(|then| design::aged("ago", then, design::ago)),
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
    let title = design::row_title(say!(create_an_agent), ladder, theme);
    let intro = design::row_caption(say!(new_agent_account_managed_by).to_owned(), ladder, theme);
    let words = design::row_words(title).child(intro);
    Some(
        div()
            .flex()
            .flex_col()
            .child(design::section_head(
                "agents-more",
                say!(more),
                ladder,
                theme,
            ))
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
