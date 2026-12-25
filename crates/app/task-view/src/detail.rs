//! The opened task, each part drawn again alone: under the page's head, which alone says its title
//! and holds its buttons, how it stands and what it waits on, the preamble the head folds (its people,
//! what a person changes, brief, NOW and links), then its conversation with its sessions beside it.
use std::collections::BTreeMap;

use view::design::{Ladder, LinkCard, Nav, Page};
use view::prelude::*;
use view::{Div, Stateful};

use crate::panes::{Panes, Placement};
use crate::rename::{self, Renaming};
use crate::ui::{caption, counted, heading, reading_line};
use crate::words::task_title;
use crate::{Head, Tasks, handover, sessions, stages, steer, waits};

const NOW_RISES: f32 = 12.;

fn section(title: &'static str, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .child(titled(title, 2, ladder, theme))
}

pub(crate) fn titled(title: &str, level: usize, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    heading(format!("task-part-{title}"), level).child(caption(title.to_owned(), ladder, theme))
}

fn stamp(view: &Tasks, by: u64, time: u64) -> String {
    format!("{} · {}", view.who(Some(by)), design::date(time))
}

fn is_typed(view: &Tasks, task: u32) -> bool {
    matches!(view.renames.get(&task), Some(Renaming::Typed { .. }))
}

fn head_controls(
    view: &Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Vec<AnyElement> {
    let renames =
        cx.listener(|view: &mut Tasks, _: &ClickEvent, window, cx| view.start_rename(window, cx));
    let fold = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_preamble(cx));
    let rename = (!is_typed(view, task.id)).then(|| {
        design::icon_button(
            rename::PENCIL,
            design::icon("pencil", ladder.icon),
            "Rename the task",
            ladder,
            theme,
            renames,
        )
        .into_any_element()
    });
    let fold = design::icon_button(
        "task-fold",
        design::fold_mark(view.preamble_open, ladder.icon),
        fold_says(view),
        ladder,
        theme,
        fold,
    )
    .into_any_element();
    rename.into_iter().chain([fold]).collect()
}

fn fold_says(view: &Tasks) -> &'static str {
    match view.preamble_open {
        false => "Show the task's details",
        true => "Hide the task's details",
    }
}

fn sessions_toggle(
    view: &Tasks,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Option<Div> {
    let sessions = &view.open.sessions;
    if sessions.is_empty() {
        return None;
    }
    let shown = view.placement(cx) != Placement::Folded;
    let (glyph, said) = match shown {
        true => ("panel-right-close", "Hide the sessions"),
        false => ("panel-right-open", "Show the sessions"),
    };
    let toggled = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_sessions(cx));
    let count = (!shown).then(|| caption(sessions.counted(), ladder, theme));
    let toggle = design::icon_button(
        "task-sessions-toggle",
        design::icon(glyph, ladder.icon),
        said,
        ladder,
        theme,
        toggled,
    )
    .opened(shown);
    let row = div().flex().flex_none().items_center();
    Some(row.gap(design::space::XS).children(count).child(toggle))
}

fn renaming(
    view: &Tasks,
    task: u32,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let field = match view.renames.get(&task) {
        Some(Renaming::Typed { title, refused, .. }) => Some(rename::field(
            task,
            title,
            refused.as_ref(),
            ladder,
            theme,
            cx,
        )),
        Some(Renaming::Sent { .. }) | None => None,
    };
    div()
        .id("task-renaming")
        .flex_none()
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .children(field)
}

fn standing(
    view: &Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let (word, tone) = waits::stands(task.status, task.waits.first());
    let unfold = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_preamble(cx));
    let status = div()
        .id("task-status-press")
        .flex_none()
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .cursor_pointer()
        .text_type(ladder.caption)
        .child(design::status("task-status", word, tone, theme));
    let status = design::pressed(status, ladder)
        .role(Role::Button)
        .aria_label(format!("{word}. {}", fold_says(view)))
        .aria_expanded(view.preamble_open)
        .focusable()
        .on_click(unfold);
    let requester = view.who(task.requester);
    let opened = stamp(view, task.opened.by, task.opened.time);
    let asked = format!("· asked by {requester} · opened by {opened}");
    let handed = view.owners.row(task.id, task.owner, cx);
    let whose = handover::whose(view, task, &handed, asked, ladder, theme);
    let toggle = ladder
        .touch
        .then(|| sessions_toggle(view, ladder, theme, cx));
    let one_line_of_controls = ladder.touch && !ladder.narrow;
    design::wraps(div().flex().gap(design::space::SM), ladder)
        .id("task-standing")
        .flex_none()
        .items_center()
        .px(design::space::BLOCK)
        .when(!one_line_of_controls, |line| line.py(design::space::XS))
        .border_b_1()
        .border_color(theme.border)
        .child(status)
        .child(design::beside(whose))
        .children(toggle.flatten())
}

fn people(
    view: &Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    let handed = view.owner_faces.row(task.id, task.owner, cx);
    div()
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(handover::faces(view, task, &handed, ladder, theme, cx))
}

fn brief_now(
    view: &Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    let side = px(design::width::SIDE as f32);
    let brief = match view.open.told_brief() {
        Some(brief) => {
            let by = stamp(view, brief.by, brief.time);
            section("Brief", ladder, theme)
                .child(div().child(brief.what.clone()))
                .child(caption(by, ladder, theme))
        }
        None => section("Brief", ladder, theme).child(design::quiet("No brief yet.", theme)),
    };
    let now = match task.now.is_empty() {
        true => section("NOW", ladder, theme).child(design::quiet("Nothing said yet.", theme)),
        false => {
            let said = div().child(task.now.clone());
            let said = match view.nows.row(task.id, task.now.clone(), cx) {
                Some(moved) => said
                    .id(("said", moved.times))
                    .motion(design::arrives_from(NOW_RISES))
                    .into_any_element(),
                None => said.into_any_element(),
            };
            section("NOW", ladder, theme).child(div().id("task-now").child(said))
        }
    };
    div()
        .flex()
        .flex_wrap()
        .border_b_1()
        .border_color(theme.border)
        .child(brief.flex_1().flex_basis(side).min_w_0())
        .child(now.flex_1().flex_basis(side).min_w_0())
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

fn links_row(view: &Tasks, ladder: &Ladder, theme: &Theme, cx: &mut Context<Tasks>) -> Option<Div> {
    let links = view.open.links.as_ref()?;
    if links.rows().is_empty() {
        return None;
    }
    let fold = links_head(view.links_open, counted(links), ladder, theme, cx);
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
    view: &Tasks,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Option<Div> {
    let links = view.open.links.as_ref()?;
    let folded = !view.links_open || links.rows().is_empty();
    if folded {
        return None;
    }
    let groups = by_kind(links.rows());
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
            cards = cards.child(titled(heading, 3, ladder, theme));
        }
        for (index, link) in members {
            cards = cards.child(card(view, index, link, ladder, theme, cx));
        }
    }
    if links.goes_on() {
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
    let said = format!("Links, {shown}");
    let pressed = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_links(cx));
    let end = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(shown)
        .child(design::fold_mark(open, ladder.icon_row));
    let head = design::section_head("task-links", "Links", ladder, theme)
        .when(ladder.touch, |head| head.min_h(ladder.hit))
        .child(end);
    let press = design::pressed_row(head, ladder)
        .role(Role::Button)
        .aria_label(said)
        .aria_expanded(open)
        .focusable()
        .on_click(pressed);
    heading("task-links-head", 2).child(press)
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
        cx.listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| cx.host().open_link_beside(&paned));
    let card = LinkCard {
        link,
        label: view.open.labels.label(link),
        caption: None,
        standing: None,
        unfolded: view.open.unfolded.contains(link),
        whole: false,
        arriving: false,
        slim: false,
        frame_h,
    };
    design::link_card(&format!("link-{index}"), card, ladder, theme, toggle, open)
}

fn frame_h(size: Size<Pixels>) -> Pixels {
    size.height / 3.
}

const TALK_ALONE: f32 = 0.75;

fn talk(view: &Tasks, ladder: &Ladder, cx: &mut Context<Tasks>) -> Option<AnyElement> {
    let link = view.talk_link()?;
    let given = conversations_contract::frame::Given {
        rows: Some(view.rows_rev),
        latest: true,
        visit: view.visit.shown(),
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
    let least: fn(Size<Pixels>) -> Pixels = match ladder.narrow {
        true => |size: Size<Pixels>| size.height * TALK_ALONE,
        false => frame_h,
    };
    Some(fitted(frame, move |size, style| style.min_h(least(size))).into_any_element())
}

fn conversation(view: &Tasks, ladder: &Ladder, theme: &Theme, cx: &mut Context<Tasks>) -> Div {
    let conversation = match talk(view, ladder, cx) {
        Some(frame) => frame,
        None => reading_line("task-talk-reading", theme).into_any_element(),
    };
    let column = div().flex().flex_col().child(conversation);
    column.flex_1().min_w(px(0.))
}

fn body(conversation: Div) -> Div {
    let row = div().relative().flex().flex_1().min_h_0();
    row.child(conversation)
}

fn preamble(
    view: &Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    div()
        .id(format!("task-preamble-{}", task.id))
        .flex()
        .flex_col()
        .child(people(view, task, ladder, theme, cx))
        .children(steer::controls(view, task, ladder, theme, cx))
        .child(brief_now(view, task, ladder, theme, cx))
        .children(links_row(view, ladder, theme, cx))
        .child(design::unfolded(
            "task-links-held",
            link_cards(view, ladder, theme, cx),
        ))
}

fn unread(
    view: &Tasks,
    id: u32,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> AnyElement {
    if let Some(refusal) = view.open.refusal() {
        let retry = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.read_anew(cx));
        let said = design::sentence(refusal);
        return design::refused("task", said, ladder, theme, retry).into_any_element();
    }
    match view.open.head.ready() {
        Some(_) => div()
            .p(design::space::BLOCK)
            .child(design::quiet(format!("No task {id}."), theme))
            .into_any_element(),
        None => reading_line("task-reading", theme).into_any_element(),
    }
}

fn sessions_pane(
    view: &Tasks,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let side = sessions::section(view, ladder, theme, cx)
        .id("task-sessions")
        .overflow_y_scroll();
    match view.placement(cx) {
        Placement::Docked | Placement::Folded => Panes::of(view).sessions.pane(side),
        Placement::Over => side
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .w(px(design::width::SIDE as f32))
            .max_w_full()
            .bg(theme.background)
            .border_l_1()
            .border_color(theme.border)
            .occlude(),
    }
}

pub(crate) fn task_page(
    view: &Tasks,
    id: u32,
    beside: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Page {
    let title = match view.open.head() {
        Some(task) => task_title(task.id, &task.title),
        None => format!("T-{id}"),
    };
    let nav = match beside {
        true => Nav::Child,
        false => Nav::back(
            1,
            cx.listener(|view: &mut Tasks, _: &ClickEvent, window, cx| view.step_back(window, cx)),
        ),
    };
    let page =
        design::page("task-page", title, nav, ladder, theme).goes_on(crate::ui::title_key(id));
    let Some(task) = view.open.head().cloned() else {
        let talk = (view.open.is_being_read()).then(|| body(conversation(view, ladder, theme, cx)));
        return page
            .child(unread(view, id, ladder, theme, cx))
            .children(talk);
    };
    let (ladder, theme) = (*ladder, *theme);
    let apart = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.open_apart(cx));
    let mut page = page.opens("Opens the task separately", apart);
    for control in head_controls(view, &task, &ladder, &theme, cx) {
        page = page.trailing(control);
    }
    let toggle = (!ladder.touch).then(|| sessions_toggle(view, &ladder, &theme, cx));
    if let Some(toggle) = toggle.flatten() {
        page = page.trailing(toggle);
    }
    let renaming = is_typed(view, id).then(|| {
        cx.part("task-renaming", move |view, _, cx| {
            renaming(view, id, &ladder, &theme, cx)
        })
    });
    let told = task.clone();
    let standing = cx.part("task-standing", move |view, _, cx| {
        standing(view, &told, &ladder, &theme, cx)
    });
    let waiting = (!view.open.waited.is_empty()).then(|| task.clone());
    let waits = waiting.map(|task| {
        cx.part("task-waits", move |view, _, cx| {
            waits::lines(view, &task, &ladder, &theme, cx)
        })
    });
    let staged = stages::has_a_line(view, &task).then(|| task.clone());
    let stages = staged.map(|task| {
        cx.part("task-way", move |view, _, cx| {
            stages::line(view, &task, &ladder, &theme, cx)
        })
    });
    let preamble = view.preamble_open.then(|| {
        cx.part(format!("task-preamble-{id}"), move |view, _, cx| {
            preamble(view, &task, &ladder, &theme, cx)
        })
    });
    let placement = match view.open.sessions.is_empty() {
        true => Placement::Folded,
        false => view.placement(cx),
    };
    let sessions = (placement != Placement::Folded).then(|| {
        cx.part("task-sessions", move |view, _, cx| {
            sessions_pane(view, &ladder, &theme, cx)
        })
    });
    let edge = (placement == Placement::Docked).then(|| {
        design::divider(
            "task-sessions-resize",
            "Resize the sessions",
            |view: &Tasks, size| Panes::of(view).sessions_held(size),
            &theme,
            cx,
            |view: &mut Tasks, width| view.sessions_w = width,
        )
    });
    let conversation = conversation(view, &ladder, &theme, cx);
    let conversation = match edge.is_some() {
        true => Panes::of(view).sessions.rest(conversation),
        false => conversation,
    };
    let body = body(conversation).children(edge).children(sessions);
    let preamble = design::unfolded("task-preamble-held", preamble);
    if ladder.narrow {
        let whole = div()
            .id("task-whole")
            .role(Role::Group)
            .aria_label("The task")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .children(renaming)
            .child(standing)
            .children(waits)
            .children(stages)
            .child(preamble)
            .child(body.flex_none());
        return page.child(whole);
    }
    let preamble = div()
        .id("task-preamble-room")
        .flex_initial()
        .min_h_0()
        .overflow_y_scroll()
        .child(preamble);
    page.children(renaming)
        .child(standing)
        .children(waits)
        .children(stages)
        .child(preamble)
        .child(body)
}
