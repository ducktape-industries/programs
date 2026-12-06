//! The opened task as forge draws a change: its head (title, status, who and when, the links
//! marked with a kind), one timeline from its brief to the reply box, and its facts (NOW, people,
//! links, its conversation apart) in a panel beside it or, on a narrow body, over it.
use std::collections::HashMap;
use std::rc::Rc;

use view::design::{Ladder, LinkCard, Nav, Page};
use view::prelude::*;
use view::{Div, Stateful};

use crate::read::status_word;
use crate::timeline::{Checks, Line, Shape, lines, short};
use crate::ui::{caption, listing_state, more_button, quiet_line, tone};
use crate::words::task_title;
use crate::{Head, Replying, Tasks, held};

fn section(title: &'static str, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(caption(title, ladder, theme))
}

fn marked(
    view: &mut Tasks,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Option<Div> {
    let kinds = held(view.kinds.as_ref());
    if kinds.rows.is_empty() {
        return None;
    }
    let mut row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM);
    for (index, (link, kind)) in kinds.rows.iter().enumerate() {
        row = row
            .child(caption(kind.clone(), ladder, theme))
            .child(design::link(
                format!("marked-{index}"),
                view.labels.shown(link),
                link.clone(),
                ladder,
                theme,
            ));
    }
    if kinds.more {
        let more = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.more_kinds(cx));
        row = row.child(design::button("more-marked", "More", ladder, theme, more).small());
    }
    Some(row)
}

fn head(
    view: &mut Tasks,
    task: &Head,
    facts_docked: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    let owner = view.who(task.owner, cx);
    let requester = view.who(task.requester, cx);
    let opened = design::date(task.opened.time);
    let mut title = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(div().flex_1().min_w(px(0.)).child(design::row_title(
            task_title(task.id, &task.title),
            ladder,
            theme,
        )))
        .child(design::status(
            "task-status",
            status_word(task.status),
            tone(task.status),
            theme,
        ));
    if !facts_docked {
        let info = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_facts(cx));
        title = title.child(design::button("task-info", "Info", ladder, theme, info).small());
    }
    let apart = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.open_apart(cx));
    title = title.child(design::icon_button(
        "task-open",
        design::icon("maximize-2", ladder.icon),
        "Open separately",
        ladder,
        theme,
        apart,
    ));
    let shows_now = !facts_docked && !task.now.is_empty();
    let now = shows_now.then(|| {
        div()
            .id("task-head-now")
            .text_type(ladder.secondary)
            .child(task.now.clone())
    });
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(title)
        .child(design::row_caption(
            format!("owner {owner} · asked by {requester} · opened {opened}"),
            ladder,
            theme,
        ))
        .children(marked(view, ladder, theme, cx))
        .children(now)
}

fn brief(view: &mut Tasks, theme: &Theme, cx: &mut Context<Tasks>) -> Stateful<Div> {
    let block = div()
        .id("task-brief")
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .pb(design::space::LG)
        .border_b_1()
        .border_color(theme.border);
    let Some(brief) = view.opened_brief().cloned() else {
        return block.child(design::quiet("No brief yet.", theme));
    };
    let name = view.who(Some(brief.by), cx);
    block
        .child(design::timeline_head(
            &name,
            None,
            Some(name.clone()),
            "wrote the brief",
            design::date(brief.time),
            theme,
        ))
        .child(design::timeline_body(div().child(brief.what)))
}

fn message(
    view: &mut Tasks,
    index: usize,
    line: &Line,
    row: &conversations::MsgRow,
    theme: &Theme,
    ladder: &Ladder,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let name = view.who(Some(line.by), cx);
    let what = match row.thread {
        Some(_) => "replied in a thread",
        None => "wrote",
    };
    let mut head = design::timeline_head(
        &name,
        None,
        Some(name.clone()),
        what,
        design::date(line.time),
        theme,
    );
    if let Some(root) = row.thread {
        let open = cx.listener(move |view: &mut Tasks, _: &ClickEvent, _, cx| {
            view.open_talk(Some(root), cx)
        });
        head = head.child(
            design::button(
                format!("thread-{index}"),
                "Open thread",
                ladder,
                theme,
                open,
            )
            .small(),
        );
    }
    let mentions = conversations::document::Mentions::NameOnly;
    let blocks = conversations::document::read(&row.blocks, &view.roster(), mentions);
    let on_link: markdown::OnLink =
        Rc::new(|dest: &String, _: &mut Window, cx: &mut App| cx.host().open_link(dest));
    let body =
        markdown::desktop::render_blocks(&format!("line-{index}-body"), &blocks, theme, &on_link);
    div()
        .id(format!("line-{index}"))
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(head)
        .child(design::timeline_body(body))
        .into_any_element()
}

fn written(
    view: &mut Tasks,
    index: usize,
    line: &Line,
    what: &'static str,
    text: &str,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let name = view.who(Some(line.by), cx);
    div()
        .id(format!("line-{index}"))
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(design::timeline_head(
            &name,
            None,
            Some(name.clone()),
            what,
            design::date(line.time),
            theme,
        ))
        .child(design::timeline_body(div().child(text.to_owned())))
        .into_any_element()
}

fn event(
    view: &mut Tasks,
    index: usize,
    line: &Line,
    (what, link): (&str, Option<&str>),
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let name = view.who(Some(line.by), cx);
    let about = link.map(|link| {
        design::timeline_body(design::link(
            format!("line-{index}-link"),
            view.labels.shown(link),
            link.to_owned(),
            ladder,
            theme,
        ))
    });
    design::timeline_event(
        format!("line-{index}"),
        Some(name),
        None,
        what,
        design::date(line.time),
        theme,
    )
    .flex()
    .flex_col()
    .children(about)
    .into_any_element()
}

fn checks(
    view: &mut Tasks,
    index: usize,
    checks: &Checks,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    let key = checks.key();
    let unfolded = view.checks_unfolded.contains(&key);
    let passed = checks.count("passed");
    let failed = checks.count("failed");
    let others = checks.latest.len() - passed - failed;
    let change = (checks.link.as_deref())
        .map(|link| view.labels.shown(link))
        .unwrap_or_default();
    let mut said = format!(
        "{change} · {} checks: {passed} passed, {failed} failed",
        short(&checks.commit)
    );
    if others > 0 {
        said.push_str(&format!(", {others} other"));
    }
    let ink = match failed {
        0 => theme.foreground,
        _ => theme.danger,
    };
    let glyph = match unfolded {
        true => "chevron-down",
        false => "chevron-right",
    };
    let toggled = key.clone();
    let toggle = cx
        .listener(move |view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_checks(&toggled, cx));
    let summary = div()
        .id(format!("checks-{index}"))
        .flex()
        .items_center()
        .gap(design::space::SM)
        .min_h(ladder.hit)
        .cursor_pointer()
        .role(Role::Button)
        .aria_label(said.clone())
        .focusable()
        .on_click(toggle)
        .child(design::icon(glyph, ladder.icon_row))
        .child(div().text_color(ink).child(said));
    let mut line = div()
        .id(format!("line-{index}"))
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(summary);
    if unfolded {
        for (context, state) in &checks.latest {
            line = line.child(design::timeline_body(caption(
                format!("{context}: {state}"),
                ladder,
                theme,
            )));
        }
    }
    line.into_any_element()
}

fn line(
    view: &mut Tasks,
    index: usize,
    line: &Line,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    match &line.shape {
        Shape::Message(row) => message(view, index, line, row, theme, ladder, cx),
        Shape::Note(text) => written(view, index, line, "noted", text, theme, cx),
        Shape::Now(now) => written(view, index, line, "changed NOW", now, theme, cx),
        Shape::Event { what, link } => event(
            view,
            index,
            line,
            (what, link.as_deref()),
            ladder,
            theme,
            cx,
        ),
        Shape::Checks(folded) => checks(view, index, folded, ladder, theme, cx),
    }
}

fn reply(
    view: &Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    if task.status.is_finished() {
        return div().child(
            quiet_line("This task is finished, so it takes no replies.", theme)
                .id("task-reply-closed"),
        );
    }
    let send = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.send_reply(cx));
    let sending = matches!(view.replying, Replying::Sending);
    let refused = match &view.replying {
        Replying::Refused(refusal) => Some(
            design::quiet(design::sentence(refusal), theme)
                .id("task-reply-refused")
                .text_color(theme.danger),
        ),
        _ => None,
    };
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(design::reply_box(
            "task",
            &view.reply,
            "Reply in this task's conversation",
            !sending,
            ladder,
            theme,
            send,
        ))
        .children(refused)
}

fn timeline(
    view: &mut Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    let steps = held(view.steps.as_ref());
    let mut column = div()
        .flex()
        .flex_col()
        .gap(design::space::LG)
        .px(design::space::BLOCK)
        .py(design::space::BLOCK)
        .child(brief(view, theme, cx));
    if steps.more {
        let more = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.more_steps(cx));
        column = column.child(
            div().child(design::button("more-steps", "Show earlier", ladder, theme, more).small()),
        );
    }
    let reading_or_refused = steps.loading || steps.failed.is_some();
    if reading_or_refused {
        column = column.children(listing_state(&steps, theme));
    }
    for (index, each) in lines(&steps.rows).iter().enumerate() {
        column = column.child(line(view, index, each, ladder, theme, cx));
    }
    column.child(reply(view, task, ladder, theme, cx))
}

fn people(view: &mut Tasks, ladder: &Ladder, theme: &Theme, cx: &mut Context<Tasks>) -> Div {
    let people = held(view.people.as_ref());
    let mut stack = div()
        .id("participants")
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::XS);
    for account in &people.rows {
        let name = view.who(Some(*account), cx);
        stack = stack.child(
            design::avatar(&name, ladder.icon_row, theme)
                .id(format!("person-{account}"))
                .role(Role::Image)
                .aria_label(name),
        );
    }
    if people.more {
        let more = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.more_people(cx));
        stack = stack.child(design::button("more-people", "More", ladder, theme, more).small());
    }
    section("People", ladder, theme).child(stack)
}

fn links(view: &mut Tasks, ladder: &Ladder, theme: &Theme, cx: &mut Context<Tasks>) -> Div {
    let links = held(view.links.as_ref());
    let kinds: HashMap<String, String> = held(view.kinds.as_ref()).rows.into_iter().collect();
    let mut linked = section("Links", ladder, theme);
    if let Some(state) = listing_state(&links, theme) {
        linked = linked.child(state);
    }
    let mut ordered: Vec<(Option<&String>, &String)> = (links.rows.iter())
        .map(|link| (kinds.get(link), link))
        .collect();
    ordered.sort_by_key(|(kind, _)| kind.is_none());
    for (index, (kind, link)) in ordered.into_iter().enumerate() {
        let read = link.clone();
        let toggle =
            cx.listener(move |view: &mut Tasks, _: &ClickEvent, _, cx| view.read_here(&read, cx));
        let paned = link.clone();
        let open = cx
            .listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| cx.host().open_link_pane(&paned));
        let card = LinkCard {
            link,
            label: view.labels.label(link),
            caption: kind.map(String::as_str),
            unfolded: false,
            frame_h: px(0.),
        };
        let id = format!("link-{index}");
        linked = linked.child(design::link_card(&id, card, ladder, theme, toggle, open));
    }
    if links.more {
        let more = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.more_links(cx));
        linked = linked.child(more_button("more-links", ladder, theme, more));
    }
    linked
}

fn facts(
    view: &mut Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let now = match task.now.is_empty() {
        true => section("NOW", ladder, theme).child(design::quiet("Nothing said yet.", theme)),
        false => section("NOW", ladder, theme).child(div().child(task.now.clone())),
    };
    let talk = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.open_talk(None, cx));
    let apart = div().p(design::space::BLOCK).child(
        design::button(
            "task-talk-open",
            "Open the conversation",
            ladder,
            theme,
            talk,
        )
        .small(),
    );
    div()
        .id("task-facts")
        .size_full()
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .bg(theme.background)
        .child(now)
        .child(people(view, ladder, theme, cx))
        .child(links(view, ladder, theme, cx))
        .child(apart)
}

fn reading(link: &str, ladder: &Ladder, theme: &Theme, cx: &mut Context<Tasks>) -> Div {
    let back = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.back_to_timeline(cx));
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_none()
                .px(design::space::BLOCK)
                .py(design::space::SM)
                .border_b_1()
                .border_color(theme.border)
                .child(
                    design::button("task-back-to-timeline", "← Timeline", ladder, theme, back)
                        .small(),
                ),
        )
        .child(
            view::embed("task-reading", link.to_owned())
                .flex_1()
                .min_h_0()
                .w_full(),
        )
}

pub(crate) fn task_page(
    view: &mut Tasks,
    id: u32,
    beside: bool,
    facts_docked: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Page {
    let title = match view.opened_task() {
        Some(task) => task_title(task.id, &task.title),
        None => format!("T-{id}"),
    };
    let nav = match beside {
        true => Nav::Child,
        false => Nav::back(
            1,
            cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.back(cx)),
        ),
    };
    let page = design::page("task-page", title, nav, ladder, theme);
    let task = match &*view.task {
        Loadable::Ready(Some(task)) | Loadable::Reloading(Some(task), _) => task.clone(),
        Loadable::Ready(None) | Loadable::Reloading(None, _) => {
            return page.child(
                div()
                    .p(design::space::BLOCK)
                    .child(design::quiet(format!("No task {id}."), theme)),
            );
        }
        Loadable::Failed(refusal) => {
            let retry = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.reread_task(cx));
            return page.child(design::refused(
                "task",
                design::sentence(refusal),
                ladder,
                theme,
                retry,
            ));
        }
        _ => return page.child(quiet_line("Reading…", theme)),
    };
    view.show_labels(cx);
    let center = match view.reading.clone() {
        Some(link) => reading(&link, ladder, theme, cx).into_any_element(),
        None => div()
            .id("task-body")
            .size_full()
            .overflow_y_scroll()
            .child(timeline(view, &task, ladder, theme, cx))
            .into_any_element(),
    };
    let facts_over = view.facts_over && !facts_docked;
    let over = facts_over.then(|| {
        design::over(
            "task-facts-over",
            facts(view, &task, ladder, theme, cx),
            theme,
        )
    });
    let docked = facts_docked.then(|| {
        div()
            .h_full()
            .w(px(design::width::SIDE as f32))
            .flex_none()
            .border_l_1()
            .border_color(theme.border)
            .child(facts(view, &task, ladder, theme, cx))
    });
    let body = div()
        .relative()
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .child(center)
        .children(over);
    page.child(head(view, &task, facts_docked, ladder, theme, cx))
        .child(
            div()
                .flex_1()
                .min_h(px(0.))
                .flex()
                .child(body)
                .children(docked),
        )
}
