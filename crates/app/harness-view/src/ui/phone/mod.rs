//! Agents under a finger, in the kit's touch look: the desktop's screens as a stack of pages whose
//! depth the screen fixes (`agents`, `agent`, `thread`, `create`, with `parts` they share);
//! a page's writes open as a sheet from its title row, a frame's facts from a long press.
use view::design::{Ladder, Nav, TOUCH};
use view::prelude::*;

use crate::{Agents, Screen};

mod agent;
mod agents;
mod create;
mod parts;
mod thread;

pub(crate) fn render(view: &Agents, cx: &mut Context<Agents>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = &TOUCH;
    let (page, sheet) = match view.screen {
        Screen::List => (agents::page(view, cx, &theme, ladder), None),
        Screen::Stats => (agents::stats(view, cx, &theme, ladder), None),
        Screen::Work => (agents::work(view, cx, &theme, ladder), None),
        Screen::Subject => (agents::subject(view, cx, &theme, ladder), None),
        Screen::Agent(agent) => (
            agent::page(view, agent, cx, &theme, ladder),
            agent::sheet(view, agent, cx, &theme, ladder),
        ),
        Screen::Part(agent, part) => (agent::part(view, agent, part, cx, &theme, ladder), None),
        Screen::Thread(id) => (
            thread::page(view, id, cx, &theme, ladder),
            thread::sheet(view, cx, &theme, ladder),
        ),
        Screen::Usage(id) => (thread::usage(view, id, cx, &theme, ladder), None),
        Screen::Create => (create::page(view, cx, &theme, ladder), None),
        Screen::Team => (agents::team(view, cx, &theme, ladder), None),
    };
    let sheet = crate::policies::sheet(view, cx, ladder, &theme)
        .or_else(|| crate::ui::payload::sheet(view, cx, &theme, ladder))
        .or(sheet);
    let back = (sheet.is_some() || view.visits.pops(view.depth()))
        .then(|| cx.listener(|view: &mut Agents, _: &BackEvent, _, cx| view.back(cx)));
    div()
        .id("agents")
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .child(page)
        .children(sheet)
        .when_some(back, |root, back| root.on_back(back))
        .into_any_element()
}

fn nav(view: &Agents, cx: &mut Context<Agents>) -> Nav {
    match (view.depth(), view.me) {
        (0, Some(me)) => Nav::root_with(
            view.home().unwrap_or_default().to_owned(),
            view.picture(me, cx),
        ),
        (0, None) => Nav::Child,
        (depth, _) => Nav::back(
            depth,
            cx.listener(|view: &mut Agents, _: &ClickEvent, _, cx| view.step_back(cx)),
        ),
    }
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
    design::page(id, title, nav, ladder, theme).children(parts::note(view, theme, ladder))
}
