//! Agents under a finger, in the kit's touch look: the desktop's screens as a stack of pages whose
//! depth the screen fixes (`agents`, `agent`, `conversation`, `create`, with `parts` they share);
//! a page's writes open as a sheet from its title row.
use view::design::{Ladder, Nav};
use view::prelude::*;

use crate::ui::{placeholders, waiting_as};
use crate::{Agents, Screen};

mod agent;
pub(super) use agent::renaming;
mod agents;
mod conversation;
mod create;
mod parts;

pub(crate) fn render(view: &Agents, ladder: &Ladder, cx: &mut Context<Agents>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let (page, sheet) = match view.screen {
        _ if view.arriving.is_some() => (arriving(view, cx, &theme, ladder), None),
        Screen::List => (agents::page(view, cx, &theme, ladder), None),
        Screen::Stats => (agents::stats(view, cx, &theme, ladder), None),
        Screen::Work => (agents::work(view, cx, &theme, ladder), None),
        Screen::Agent(agent) => (
            agent::page(agent, cx, &theme, ladder),
            agent::sheet(view, agent, cx, &theme, ladder),
        ),
        Screen::Part(agent, part) => (agent::part(agent, part, cx, &theme, ladder), None),
        Screen::Subject | Screen::Thread(_) => (
            conversation::page(cx, &theme, ladder),
            conversation::sheet(view, cx, &theme, ladder),
        ),
        Screen::Usage(_) => (conversation::usage(cx, &theme, ladder), None),
        Screen::Create => (create::page(view, cx, &theme, ladder), None),
        Screen::Team => (agents::team(view, cx, &theme, ladder), None),
    };
    let sheet = crate::policies::sheet(view, ladder, &theme)
        .or_else(|| crate::ui::payload::sheet(view, cx, &theme, ladder))
        .or(sheet);
    let back = (sheet.is_some() || view.visits.pops(view.depth()))
        .then(|| cx.listener(|view: &mut Agents, _: &BackEvent, _, cx| view.back(cx)));
    div()
        .id("agents")
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .child(page)
        .children(sheet)
        .child(view.told.tells(super::TOLD, view.tells(), cx))
        .when_some(back, |root, back| root.on_back(back))
        .into_any_element()
}

fn nav(view: &Agents, cx: &mut Context<Agents>) -> Nav {
    let back = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.step_back(cx));
    match (view.depth(), view.me) {
        _ if view.arriving.is_some() => Nav::arriving(back),
        (0, Some(me)) => Nav::root(view.faces().of(me)),
        (0, None) => Nav::Child,
        (depth, _) if view.visits.landed_on(depth) => {
            let show = cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.show_parent(cx));
            Nav::landed(depth, back, view.parent_name(), show)
        }
        (depth, _) => Nav::back(depth, back),
    }
}

fn arriving(view: &Agents, cx: &mut Context<Agents>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    const LINK: &str = "agents-link";
    let page = page("agents-link-page", say!(agents), view, cx, theme, ladder);
    let Some(arriving) = &view.arriving else {
        return page.into_any_element();
    };
    let nowhere = &arriving.nowhere;
    let page = match nowhere {
        Loadable::Idle => page.still_read(),
        _ => page,
    };
    let unread = waiting_as(placeholders::rows, LINK, nowhere, cx, theme, ladder);
    let why = nowhere.ready().map(|why| {
        let id = "agents-link-nowhere";
        design::empty_state(id, "bot", say!(nothing_to_open), why.clone(), ladder, theme)
    });
    page.children(unread).children(why).into_any_element()
}

fn name_key(agent: u64) -> String {
    format!("agent-{agent}-name")
}

fn page(
    id: &'static str,
    title: impl Into<SharedString>,
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> design::Page {
    let nav = nav(view, cx);
    design::page(id, title, nav, ladder, theme).children(parts::note(view, cx, theme, ladder))
}

fn first(
    (id, title): (&'static str, &'static str),
    scroller: &'static str,
    body: Vec<AnyElement>,
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let (page, room) = design::page(id, title, nav(view, cx), ladder, theme)
        .caption(design::network_called(&view.chain).to_owned())
        .shrinks(scroller);
    page.children(parts::note(view, cx, theme, ladder))
        .child(parts::scroller(scroller).children(room).children(body))
        .into_any_element()
}
