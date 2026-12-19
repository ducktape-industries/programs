//! The opened task: its title row stays at the top and folds the preamble under it (who and when,
//! its people, its brief and NOW, its links behind a fold of their own); its conversation fills the
//! rest, with its sessions in a sidebar beside it where the width holds one, else in the preamble.
use std::collections::BTreeMap;

use view::design::{Ladder, LinkCard, Nav, Page};
use view::prelude::*;
use view::{Div, Stateful};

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

fn title_row(
    view: &Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    let (chevron, action) = match view.preamble_open {
        false => ("chevron-right", "Show the task's details"),
        true => ("chevron-down", "Hide the task's details"),
    };
    let fold = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_preamble(cx));
    let apart = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.open_apart(cx));
    let renaming = (view.renaming.as_ref())
        .filter(|renaming| renaming.task == task.id)
        .and_then(|renaming| renaming.field.as_ref());
    let named = match renaming {
        Some(field) => crate::rename::field(field, ladder, theme, cx),
        None => {
            design::row_title(task_title(task.id, &task.title), ladder, theme).into_any_element()
        }
    };
    div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(div().flex_1().min_w(px(0.)).child(named))
        .child(design::status(
            "task-status",
            status_word(task.status),
            tone(task.status),
            theme,
        ))
        .child(design::icon_button(
            "task-fold",
            design::icon(chevron, ladder.icon),
            action,
            ladder,
            theme,
            fold,
        ))
        .child(design::icon_button(
            "task-open",
            design::icon("maximize-2", ladder.icon),
            "Open separately",
            ladder,
            theme,
            apart,
        ))
}

fn people(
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
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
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

fn links_row(
    view: &mut Tasks,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Option<Div> {
    let links = held(view.links.as_ref());
    if links.rows.is_empty() {
        return None;
    }
    let shown = match links.more {
        true => format!("{}+", links.rows.len()),
        false => links.rows.len().to_string(),
    };
    let fold = links_head(view.links_open, shown, ladder, theme, cx);
    Some(
        div()
            .flex()
            .flex_col()
            .border_b_1()
            .border_color(theme.border)
            .child(fold),
    )
}

fn link_cards(
    view: &mut Tasks,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Option<Div> {
    let links = held(view.links.as_ref());
    let folded = !view.links_open || links.rows.is_empty();
    if folded {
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

fn links_head(
    open: bool,
    shown: String,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> impl IntoElement {
    let (chevron, action) = match open {
        true => ("chevron-down", "Hide"),
        false => ("chevron-right", "Show"),
    };
    let pressed = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_links(cx));
    let end = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(shown)
        .child(design::icon(chevron, ladder.icon_row));
    let head = design::section_head("task-links", "Links", ladder, theme).child(end);
    design::pressed(head, ladder)
        .role(Role::Button)
        .aria_label(format!("{action} the links"))
        .focusable()
        .on_click(pressed)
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
        rows: Some(view.rows_rev),
        latest: true,
        ..conversations::frame::Given::default()
    };
    let asked = cx
        .listener(|view: &mut Tasks, asked: &view::FrameAsked, _, cx| view.frame_asked(asked, cx));
    Some(
        view::embed("task-talk-frame", link)
            .body()
            .given(conversations::frame::encode(&given))
            .on_ask(asked)
            .shares_layer()
            .flex_1()
            .min_h(px(view.frame_h))
            .w_full()
            .into_any_element(),
    )
}

fn preamble(
    view: &mut Tasks,
    task: &Head,
    sessions_here: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let sessions = match sessions_here {
        true => crate::sessions::section(view, ladder, theme, cx),
        false => None,
    };
    div()
        .id(format!("task-preamble-{}", task.id))
        .flex_initial()
        .min_h_0()
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .child(people(view, task, ladder, theme, cx))
        .children(sessions)
        .child(brief_now(view, task, ladder, theme, cx))
        .children(links_row(view, ladder, theme, cx))
        .children(link_cards(view, ladder, theme, cx))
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
            cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.step_back(cx)),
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
    let top = title_row(view, &task, ladder, theme, cx)
        .id("task-head")
        .flex_none();
    let sidebar_fits = view.width >= (design::width::DETAIL + design::width::SIDE) as f32;
    let preamble = match view.preamble_open {
        true => Some(preamble(view, &task, !sidebar_fits, ladder, theme, cx)),
        false => None,
    };
    let sidebar = match sidebar_fits {
        true => crate::sessions::section(view, ladder, theme, cx),
        false => None,
    };
    let sidebar = sidebar.map(|side| {
        side.id("task-sessions")
            .flex_none()
            .w(px(design::width::SIDE as f32))
            .border_l_1()
            .border_color(theme.border)
            .overflow_y_scroll()
    });
    let conversation = match talk(view, cx) {
        Some(frame) => frame,
        None => quiet_line("Reading…", theme).into_any_element(),
    };
    let body = div()
        .flex()
        .flex_1()
        .min_h_0()
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .child(conversation),
        )
        .children(sidebar);
    page.child(top).children(preamble).child(body)
}
