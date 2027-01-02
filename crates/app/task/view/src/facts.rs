//! The details of the opened task, a list drawn only where it is on screen: who asked for it and who does
//! it, how it stands and what it waits for, what a person changes of it, its brief, its links and how it
//! went; and under them the record kept of it, folded until it is asked for.
use markdown::OnLink;
use view::design::{Further, Ladder, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::measures::OpenedLook;
use crate::panes::Details;
use crate::read::status_word;
use crate::waits::{NOTHING_SAID, held, untold};
use crate::words::{when_at, whole};
use crate::{Head, Tasks, Wait, Word, handover, links, record, sessions, steer, went, whom};

const NAMES_ACROSS: f64 = 118.;
const FACE: f64 = 22.;

/// A line that opens in place: what it is called, its icon and whether it stands open.
pub(crate) struct Fold {
    pub(crate) id: &'static str,
    pub(crate) icon: &'static str,
    pub(crate) said: String,
    pub(crate) is_open: bool,
}

pub(crate) fn fold_line(
    line: Fold,
    look: &OpenedLook,
    toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let Fold {
        id,
        icon,
        said,
        is_open,
    } = line;
    let ladder = &look.ladder;
    let line = lined(look)
        .id(id)
        .child(design::icon(icon, ladder.icon_row).text_color(look.theme.muted))
        .child(div().flex_1().min_w_0().truncate().child(said.clone()))
        .child(design::fold_mark(is_open, ladder.icon_row));
    design::pressed_row(line, ladder)
        .role(Role::Button)
        .aria_label(said)
        .aria_expanded(is_open)
        .focusable()
        .on_click(toggle)
}

pub(crate) fn lined(look: &OpenedLook) -> Div {
    let OpenedLook { sizes, theme, .. } = look;
    div()
        .min_h(sizes.row)
        .py(space::XS)
        .flex()
        .items_center()
        .gap(rem(12.))
        .border_b_1()
        .border_color(theme.border)
        .text_type(sizes.said)
}

pub(crate) fn fact(named: &'static str, look: &OpenedLook) -> Div {
    lined(look).child(
        div()
            .flex_none()
            .w(rem(NAMES_ACROSS))
            .text_color(look.theme.muted)
            .child(named),
    )
}

pub(crate) fn who(view: &Tasks, account: u64, look: &OpenedLook) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(design::face(view.face(account), rem(FACE), &look.theme))
        .child(div().min_w_0().truncate().child(view.who(Some(account))))
}

pub(crate) fn heading(id: &'static str, said: &'static str, look: &OpenedLook) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(2)
        .pt(rem(26.))
        .pb(space::XS)
        .text_type(look.sizes.section)
        .font_weight(FontWeight::SEMIBOLD)
        .child(said)
}

fn waits_for(view: &Tasks, task: &Head, wait: &Wait) -> (String, bool) {
    let place = view.place_of(task.id, wait);
    let there = place.said();
    match wait.awaited {
        _ if view.is_mine(wait) => (say!(waits_for_your_answer_there, there), false),
        _ if wait.unwoken => {
            let owner = task.owner.map(|owner| view.who(Some(owner)));
            (untold(owner), true)
        }
        Some(until) if wait.holds => {
            let who = |account| view.who(Some(account));
            (held(until, view.account(), who), false)
        }
        Some(account) => {
            let who = view.who(Some(account));
            (say!(waits_for_who_s_answer, who, there), false)
        }
        None => (say!(waits_for_called, called = place.called), false),
    }
}

fn wait_line(
    view: &Tasks,
    task: &Head,
    (at, wait): (usize, &Wait),
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let (said, is_stopped) = waits_for(view, task, wait);
    let since = when_at(wait.since, cx);
    let since = say!(since_since, since);
    let line = Line {
        id: format!("task-wait-{at}"),
        icon: "clock",
        said,
        beneath: since,
        ink: match is_stopped {
            true => look.theme.danger,
            false => look.theme.foreground,
        },
    };
    let link = (!view.is_in_the_flow(task.id, wait)).then_some(&wait.link);
    linked_line(line, link, look, cx)
}

/// What a task may not be finished before.
fn open_until_line(
    view: &Tasks,
    link: &String,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let line = Line {
        id: "task-open-until".to_owned(),
        icon: "lock",
        said: say!(stays_open_until_this_is).to_owned(),
        beneath: view.place_at(link).called,
        ink: look.theme.foreground,
    };
    linked_line(line, Some(link), look, cx)
}

/// A line that says one thing over another, and opens what it is about where that is elsewhere.
struct Line {
    id: String,
    icon: &'static str,
    said: String,
    beneath: String,
    ink: Hsla,
}

fn linked_line(
    line: Line,
    link: Option<&String>,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let OpenedLook {
        sizes,
        ladder,
        theme,
    } = look;
    let Line {
        id,
        icon,
        said,
        beneath,
        ink,
    } = line;
    let heard = design::heard([said.clone(), beneath.clone()]);
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(div().text_color(ink).child(said))
        .child(
            div()
                .text_type(sizes.small)
                .text_color(theme.muted)
                .child(beneath),
        );
    let line = lined(look)
        .id(id)
        .child(design::icon(icon, ladder.icon_row).text_color(theme.muted))
        .child(words);
    let Some(link) = link else {
        return line;
    };
    let address = link.clone();
    let link = link.clone();
    let open =
        cx.listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| cx.host().open_link_beside(&link));
    let line = line.child(design::chevron(ladder, theme));
    design::pressed_row(line, ladder)
        .resource(address)
        .role(Role::Link)
        .aria_label(heard)
        .focusable()
        .on_click(open)
}

fn waits(view: &Tasks, task: &Head, look: &OpenedLook, cx: &mut Context<Tasks>) -> Div {
    let says_nothing = task.status == Word::Waiting && task.waits.is_empty();
    let nothing = says_nothing.then(|| {
        lined(look)
            .id("task-wait-none")
            .text_color(look.theme.danger)
            .child(NOTHING_SAID)
    });
    let lines: Vec<_> = (task.waits.iter().enumerate())
        .map(|wait| wait_line(view, task, wait, look, cx))
        .collect();
    let open_until = (task.open_until.as_ref()).map(|link| open_until_line(view, link, look, cx));
    let lines = div().flex().flex_col().children(lines).children(nothing);
    lines.children(open_until)
}

/// Opens the calendar's form with the task in it. A network that keeps no calendar has no such line.
fn puts_on_a_day(view: &Tasks, look: &OpenedLook) -> Option<Div> {
    let form = days_view::ui::begins(&view.open.days, view.chain.as_deref()?)?;
    let open = move |_: &ClickEvent, _: &mut Window, app: &mut App| app.host().open_link(&form);
    let words = days_view::ui::PUT_IT_ON_A_DAY;
    let button = design::button("task-put-on-a-day", words, &look.ladder, &look.theme, open);
    Some(fact(say!(a_day), look).child(button.kind(design::Kind::Quiet)))
}

fn facts(view: &Tasks, task: &Head, look: &OpenedLook, cx: &mut Context<Tasks>) -> Div {
    let OpenedLook { ladder, theme, .. } = look;
    let no_title_in_sight = ladder.touch && view.details_stand(cx) == Details::InPlace;
    let title = no_title_in_sight.then(|| {
        design::heading("task-details-name", task.title.clone(), 2, theme)
            .text_type(look.sizes.title)
            .pt(space::BLOCK)
    });
    let asked = match task.requester {
        Some(requester) => fact(say!(asked_by), look).child(who(view, requester, look)),
        None => fact(say!(opened_by), look).child(who(view, task.opened.by, look)),
    };
    let opened = when_at(task.opened.time, cx);
    let handed = view.owners.row(task.id, task.owner, cx);
    let people = view.open.people.as_ref();
    let others = people.map_or(0, |people| people.rows().len());
    let unread = people.and_then(|people| people.failed()).map(|refusal| {
        let read_on = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.more_people(cx));
        let said = design::sentence(refusal);
        let refused = design::refused("task-people", said, ladder, theme, read_on);
        fact(say!(people), look).child(refused.flex_1().min_w_0())
    });
    let people = unread.or_else(|| {
        (others > 1).then(|| {
            let faces = handover::faces(view, task, &handed, look, cx);
            fact(say!(people), look).child(faces)
        })
    });
    let sized = (task.sizing.as_ref())
        .map(|sizing| fact(say!(effort), look).child(crate::effort::said(sizing, task.status)));
    let number = task.id.to_string();
    let number = design::value_to_copy("task-number", say!(the_number), number, ladder, theme);
    let number = number.copies(&view.copied, |view: &mut Tasks| &mut view.copied, cx);
    div()
        .flex()
        .flex_col()
        .children(title)
        .child(asked)
        .child(whom::row(view, task, look, cx))
        .children(people)
        .child(fact(say!(status), look).child(status_word(task.status)))
        .children(sized)
        .children(puts_on_a_day(view, look))
        .child(waits(view, task, look, cx))
        .child(fact(say!(opened), look).child(opened))
        .child(fact(say!(number), look).child(number))
}

/// The press that reads a listing of the details on, in line with its rows.
pub(crate) fn more(
    further: Further<'_>,
    named: (&str, &str),
    look: &OpenedLook,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Option<Stateful<Div>> {
    let row = design::show_more(further, named, &look.ladder, &look.theme, press)?;
    Some(match further {
        Further::Refused(_) => row,
        Further::Ended | Further::Offered | Further::Reading => row.px(px(0.)),
    })
}

/// `written` of the task as the message markdown it is, its links pressed.
pub(crate) fn as_written(view: &Tasks, id: &str, written: &str, look: &OpenedLook) -> AnyElement {
    let OpenedLook {
        sizes,
        ladder,
        theme,
    } = look;
    let named = |link: &str| Some(view.open.labels.shown(link));
    let said = markdown::labels::labelled(&whole(view.faces(), written), &named);
    let opens = OnLink::new(|link: &String, _: &mut Window, app: &mut App| {
        app.host().open_link(link);
    });
    if ladder.touch {
        let ladder = Ladder {
            body: sizes.said,
            ..*ladder
        };
        let fence = &mut markdown::as_code;
        return markdown::phone::markdown(id, &said, &opens, fence, &ladder, theme);
    }
    let said = (said.iter().enumerate()).map(|(at, block)| {
        let id = format!("{id}-{at}");
        markdown::desktop::block(&id, block, theme, &opens, &mut markdown::as_code)
    });
    let said: Vec<AnyElement> = said.collect();
    let column = div().flex().flex_col().gap(space::SM);
    column.children(said).into_any_element()
}

fn brief(view: &Tasks, look: &OpenedLook, cx: &mut Context<Tasks>) -> Option<Div> {
    let OpenedLook {
        sizes,
        ladder,
        theme,
    } = look;
    let heading = heading("task-brief-head", say!(brief), look);
    if let Some(refusal) = view.open.brief.failed() {
        let retry = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.read_brief(cx));
        let said = design::sentence(refusal);
        let refused = design::refused("task-brief-said", said, ladder, theme, retry);
        return Some(div().flex().flex_col().child(heading).child(refused));
    }
    let brief = view.open.told_brief()?;
    let by = format!("{}, {}", view.who(Some(brief.by)), design::date(brief.time));
    Some(
        div()
            .flex()
            .flex_col()
            .gap(space::XS)
            .child(heading)
            .child(
                div()
                    .id("task-brief-said")
                    .text_type(sizes.said)
                    .child(as_written(view, "task-brief-words", &brief.what, look)),
            )
            .child(
                div()
                    .text_type(sizes.small)
                    .text_color(theme.muted)
                    .child(by),
            ),
    )
}

fn above_the_record(view: &Tasks, task: &Head, look: &OpenedLook, cx: &mut Context<Tasks>) -> Div {
    div()
        .flex()
        .flex_col()
        .child(facts(view, task, look, cx))
        .children(steer::acts(view, task, look, cx))
        .children(brief(view, look, cx))
        .children(links::section(view, look, cx))
        .children(went::section(view, look, cx))
        .child(heading("task-record-head", say!(agent_record), look))
        .children(sessions::section(view, look, cx))
        .child(record::fold(view, look, cx))
}

fn line(view: &Tasks, at: usize, look: &OpenedLook, cx: &mut Context<Tasks>) -> AnyElement {
    let drawn = match (at.checked_sub(1), view.open.head().cloned()) {
        (Some(at), _) => record::line(view, at, look, cx),
        (None, Some(task)) => Some(above_the_record(view, &task, look, cx).into_any_element()),
        (None, None) => None,
    };
    div()
        .id(("task-details-line", at))
        .flex()
        .flex_col()
        .px(look.sizes.side)
        .children(drawn)
        .into_any_element()
}

pub(crate) fn section(view: &Tasks, look: &OpenedLook, cx: &mut Context<Tasks>) -> AnyElement {
    let look = *look;
    let paint = cx.processor(move |view: &mut Tasks, at: usize, _, cx| line(view, at, &look, cx));
    let paint = move |at: usize, window: &mut Window, app: &mut App| paint(at, window, app);
    view::list("task-details-lines", view.open.record.drawn.clone(), paint)
        .flex_1()
        .min_h(px(0.))
        .into_any_element()
}
