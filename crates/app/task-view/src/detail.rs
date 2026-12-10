//! The opened task: its head (title, status, who and when, its people), its brief and NOW, every
//! link under its kind, each a card that unfolds what it links in place, and under them its
//! conversation with the task's steps as rows, at least a frame tall; the whole body scrolls.
use std::collections::BTreeMap;

use view::Div;
use view::design::{Ladder, LinkCard, Nav, Page};
use view::prelude::*;

use crate::read::status_word;
use crate::ui::{caption, quiet_line, tone};
use crate::words::task_title;
use crate::{Head, Tasks, held};

fn section(title: &'static str, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .child(caption(title, ladder, theme))
}

fn stamp(view: &mut Tasks, by: u64, time: u64, cx: &mut Context<Tasks>) -> String {
    format!("{} · {}", view.who(Some(by), cx), design::date(time))
}

fn head(
    view: &mut Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    let owner = view.who(task.owner, cx);
    let requester = view.who(task.requester, cx);
    let opened = stamp(view, task.opened.by, task.opened.time, cx);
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
    let apart = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.open_apart(cx));
    let title = div()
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
        ))
        .child(design::icon_button(
            "task-open",
            design::icon("maximize-2", ladder.icon),
            "Open separately",
            ladder,
            theme,
            apart,
        ));
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(title)
        .child(design::row_caption(
            format!("owner {owner} · asked by {requester} · opened by {opened}"),
            ladder,
            theme,
        ))
        .child(stack)
}

fn brief_now(
    view: &mut Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    let side = px(design::width::SIDE as f32);
    let brief = match view.opened_brief().cloned() {
        Some(brief) => {
            let by = stamp(view, brief.by, brief.time, cx);
            section("Brief", ladder, theme)
                .child(div().child(brief.what))
                .child(caption(by, ladder, theme))
        }
        None => section("Brief", ladder, theme).child(design::quiet("No brief yet.", theme)),
    };
    let now = match task.now.is_empty() {
        true => section("NOW", ladder, theme).child(design::quiet("Nothing said yet.", theme)),
        false => section("NOW", ladder, theme).child(div().id("task-now").child(task.now.clone())),
    };
    div()
        .flex()
        .flex_wrap()
        .border_b_1()
        .border_color(theme.border)
        .child(brief.flex_1().min_w(side))
        .child(now.flex_1().min_w(side))
}

type Members<'a> = Vec<(usize, &'a str)>;

fn by_kind(rows: &[(String, Option<String>)]) -> Vec<(Option<&str>, Members<'_>)> {
    let mut groups: BTreeMap<(bool, Option<&str>), Members<'_>> = BTreeMap::new();
    for (index, (link, kind)) in rows.iter().enumerate() {
        let kind = kind.as_deref();
        groups
            .entry((kind.is_none(), kind))
            .or_default()
            .push((index, link.as_str()));
    }
    groups
        .into_iter()
        .map(|((_, kind), links)| (kind, links))
        .collect()
}

fn linked(
    view: &mut Tasks,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Option<Div> {
    let links = held(view.links.as_ref());
    if links.rows.is_empty() {
        return None;
    }
    let groups = by_kind(&links.rows);
    let kinded = groups.iter().any(|(kind, _)| kind.is_some());
    let mut cards = div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .border_b_1()
        .border_color(theme.border);
    let frame_h = px(view.frame_h);
    for (kind, members) in groups {
        let heading = match kind {
            Some(kind) => Some(kind),
            None if kinded => Some("Other"),
            None => None,
        };
        if let Some(heading) = heading {
            cards = cards.child(caption(heading.to_owned(), ladder, theme));
        }
        for (index, link) in members {
            cards = cards.child(card(view, index, link, frame_h, ladder, theme, cx));
        }
    }
    if links.more {
        let more = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.more_links(cx));
        cards = cards.child(design::button("more-links", "More", ladder, theme, more).small());
    }
    Some(cards)
}

fn card(
    view: &Tasks,
    index: usize,
    link: &str,
    frame_h: Pixels,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> impl IntoElement {
    let toggled = link.to_owned();
    let toggle =
        cx.listener(move |view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_card(&toggled, cx));
    let paned = link.to_owned();
    let open =
        cx.listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| cx.host().open_link_pane(&paned));
    let card = LinkCard {
        link,
        label: view.labels.label(link),
        caption: None,
        unfolded: view.unfolded.contains(link),
        frame_h,
    };
    design::link_card(&format!("link-{index}"), card, ladder, theme, toggle, open)
}

fn talk(view: &Tasks, cx: &mut Context<Tasks>) -> Option<AnyElement> {
    let link = view.talk_link()?;
    let given = conversations::frame::Given {
        entry: None,
        rows: Some(view.rows_rev),
    };
    let asked = cx
        .listener(|view: &mut Tasks, asked: &view::FrameAsked, _, cx| view.frame_asked(asked, cx));
    Some(
        view::embed("task-talk-frame", link)
            .given(conversations::frame::encode(&given))
            .on_ask(asked)
            .flex_1()
            .min_h(px(view.frame_h))
            .w_full()
            .into_any_element(),
    )
}

pub(crate) fn task_page(
    view: &mut Tasks,
    id: u32,
    beside: bool,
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
    let top = div()
        .id("task-head")
        .flex_none()
        .flex()
        .flex_col()
        .child(head(view, &task, ladder, theme, cx))
        .child(brief_now(view, &task, ladder, theme, cx))
        .children(linked(view, ladder, theme, cx));
    let conversation = match talk(view, cx) {
        Some(frame) => frame,
        None => quiet_line("Reading…", theme).into_any_element(),
    };
    let body = div()
        .id("task-body")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .child(top)
        .child(conversation);
    page.child(body)
}
