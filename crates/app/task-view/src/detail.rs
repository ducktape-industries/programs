//! The opened task: its title row (its title opens it apart) and what it waits on stay at the top; the
//! row folds the preamble (its people, brief, NOW and links); its conversation fills the rest, its
//! sessions docked beside it where the pane holds both, else folded or pinned over its right edge.
use std::collections::BTreeMap;

use view::design::{Ladder, LinkCard, Nav, Page};
use view::prelude::*;
use view::{Div, Stateful};

use crate::panes::{Panes, Placement};
use crate::ui::{caption, reading_line};
use crate::words::task_title;
use crate::{Head, Tasks, held, waits};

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
    let renaming = (view.renaming.as_ref()).filter(|renaming| renaming.task == task.id);
    let renames = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.start_rename(cx));
    let rename = renaming.is_none().then(|| {
        design::icon_button(
            "task-rename-start",
            design::icon("pencil", ladder.icon),
            "Rename the task",
            ladder,
            theme,
            renames,
        )
    });
    let named = match renaming {
        Some(renaming) => crate::rename::field(renaming, ladder, theme, cx),
        None => {
            let title = design::row_title(task_title(task.id, &task.title), ladder, theme);
            let raised = theme.surface_raised;
            let title = div()
                .id("task-open")
                .min_w(px(0.))
                .min_h(ladder.hit)
                .flex()
                .items_center()
                .cursor_pointer()
                .hover(move |style| style.bg(raised))
                .child(title);
            design::pressed(title, ladder)
                .role(Role::Button)
                .aria_label("Open the task separately")
                .focusable()
                .on_click(apart)
                .into_any_element()
        }
    };
    let count = view.sessions.count();
    let shown = view.placement(cx) != Placement::Folded;
    let (glyph, said) = match shown {
        true => ("panel-right-close", "Hide the sessions"),
        false => ("panel-right-open", "Show the sessions"),
    };
    let toggled = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_sessions(cx));
    let has_sessions = count > 0;
    let folded = has_sessions && !shown;
    let folded_count = folded.then(|| caption(count.to_string(), ladder, theme));
    let toggle = has_sessions.then(|| {
        design::icon_button(
            "task-sessions-toggle",
            design::icon(glyph, ladder.icon),
            said,
            ladder,
            theme,
            toggled,
        )
        .toggled(shown)
    });
    let (word, tone) = waits::stands(task.status, task.wait.as_ref());
    div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(div().flex_1().min_w(px(0.)).child(named))
        .children(rename)
        .child(design::status("task-status", word, tone, theme))
        .child(design::icon_button(
            "task-fold",
            design::icon(chevron, ladder.icon),
            action,
            ladder,
            theme,
            fold,
        ))
        .children(folded_count)
        .children(toggle)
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
            design::face(view.face(*account, cx), ladder.icon_row, theme)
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
    let fold = links_head(view.links_open, links.count(), ladder, theme, cx);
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
            cards = cards.child(card(view, index, link, ladder, theme, cx));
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
        standing: None,
        unfolded: view.unfolded.contains(link),
        whole: false,
        arriving: false,
        frame_h,
    };
    design::link_card(&format!("link-{index}"), card, ladder, theme, toggle, open)
}

fn frame_h(size: Size<Pixels>) -> Pixels {
    size.height / 3.
}

fn talk(view: &Tasks, cx: &mut Context<Tasks>) -> Option<AnyElement> {
    let link = view.talk_link()?;
    let given = conversations_contract::frame::Given {
        rows: Some(view.rows_rev),
        latest: true,
        ..conversations_contract::frame::Given::default()
    };
    let asked = cx
        .listener(|view: &mut Tasks, asked: &view::FrameAsked, _, cx| view.frame_asked(asked, cx));
    let frame = view::embed("task-talk-frame", link)
        .body()
        .given(conversations_contract::frame::encode(&given))
        .on_ask(asked)
        .shares_layer()
        .flex_1()
        .w_full();
    Some(fitted(frame, |size, style| style.min_h(frame_h(size))).into_any_element())
}

fn preamble(
    view: &mut Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    div()
        .id(format!("task-preamble-{}", task.id))
        .flex_initial()
        .min_h_0()
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .child(people(view, task, ladder, theme, cx))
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
        _ => return page.child(reading_line("task-reading", theme)),
    };
    let top = title_row(view, &task, ladder, theme, cx)
        .id("task-head")
        .flex_none();
    let waits = waits::line(view, &task, ladder, theme, cx);
    let stages = crate::stages::line(view, &task, ladder, theme, cx);
    let preamble = match view.preamble_open {
        true => Some(preamble(view, &task, ladder, theme, cx)),
        false => None,
    };
    let placement = view.placement(cx);
    let sessions = match placement {
        Placement::Folded => None,
        Placement::Docked | Placement::Over => crate::sessions::section(view, ladder, theme, cx),
    };
    let beside = Panes::of(view).sessions;
    let (docked, over) = match (placement, sessions) {
        (Placement::Docked, Some(side)) => {
            let edge = design::divider(
                "task-sessions-resize",
                "Resize the sessions",
                |view: &Tasks, size| Panes::of(view).sessions_held(size),
                theme,
                cx,
                |view: &mut Tasks, width| view.sessions_w = width,
            );
            let pane = side.id("task-sessions").overflow_y_scroll();
            (Some((edge, beside.pane(pane))), None)
        }
        (Placement::Over, Some(side)) => {
            let pane = side
                .id("task-sessions")
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .w(px(design::width::SIDE as f32))
                .max_w_full()
                .bg(theme.background)
                .border_l_1()
                .border_color(theme.border)
                .overflow_y_scroll()
                .occlude();
            (None, Some(pane))
        }
        _ => (None, None),
    };
    let (edge, docked) = docked.unzip();
    let conversation = match talk(view, cx) {
        Some(frame) => frame,
        None => reading_line("task-talk-reading", theme).into_any_element(),
    };
    let conversation = div().flex().flex_col().child(conversation);
    let conversation = match edge.is_some() {
        true => beside.rest(conversation),
        false => conversation.flex_1().min_w(px(0.)),
    };
    let body = div()
        .relative()
        .flex()
        .flex_1()
        .min_h_0()
        .child(conversation)
        .children(edge)
        .children(docked)
        .children(over);
    page.child(top)
        .children(waits)
        .children(stages)
        .children(preamble)
        .child(body)
}
