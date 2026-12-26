//! What is under way in a conversation whose words take the whole width: one quiet line over its
//! field that says who answers here, then the work a thread's messages link that is not finished.
//! A press opens the one it says, or unfolds them all where there are more.
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, Rems, Stateful, relative};

use super::full;
use crate::linked::Unfinished;
use crate::working::AtWork;
use crate::{Conversation, Pane, words};

const LINE: Rems = design::rem(28.);
const NAME_KEEPS: f32 = 0.5;

/// What a press on one thing opens.
#[derive(Clone, PartialEq)]
enum Opens {
    Agent { agent: u64, conversation: u64 },
    Work(String),
}

/// One thing under way: who and what on the folded line, a title over a caption unfolded, which says
/// how long ago it moved where that is known.
#[derive(Clone, PartialEq)]
struct Item {
    id: String,
    who: String,
    what: String,
    title: String,
    caption: String,
    since: Option<u64>,
    moves: bool,
    opens: Opens,
}

pub(crate) fn stands(chat: &Conversation) -> bool {
    chat.full_width && chat.inline_post().is_none()
}

pub(super) fn strip(
    chat: &Conversation,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let has_unfinished = |root| chat.has_unfinished(root);
    let says_something = stands(chat)
        && (crate::working::is_under_way_in(chat, pane) || pane.root().is_some_and(has_unfinished));
    if !says_something {
        return None;
    }
    let (theme, ladder) = (*theme, *ladder);
    let strip = cx.part(id(pane), move |chat, _, cx| {
        drawn(chat, pane, cx, (&theme, &ladder))
    });
    Some(strip.into_any_element())
}

fn id(pane: Pane) -> String {
    format!("chat-under-way-{pane:?}")
}

fn drawn(
    chat: &Conversation,
    pane: Pane,
    cx: &mut Context<Conversation>,
    look: (&Theme, &Ladder),
) -> Stateful<Div> {
    let (answers, more) = crate::working::under_way(chat, pane);
    let linked = pane.root().map(|root| chat.unfinished(root));
    let linked = linked.into_iter().flatten().enumerate();
    let items: Vec<Item> = (answers.into_iter().map(answer))
        .chain(linked.map(|(at, work)| work_item(chat, pane, at, work)))
        .collect();
    let unfolded_in = chat.room.as_ref().and_then(|room| room.under_way);
    let (line, rows) = match (items.len(), more) {
        (0, _) => (
            Some(the_rest(chat, pane, cx, look).into_any_element()),
            None,
        ),
        (1, false) => (folded(chat, items, pane, None, cx, look), None),
        _ if unfolded_in == Some(pane) => {
            let (head, rows) = unfolded(chat, (items, more), pane, cx, look);
            (Some(head), Some(rows))
        }
        (said, more) => {
            let others = words::and_others(said as u64 - 1, more);
            (folded(chat, items, pane, Some(others), cx, look), None)
        }
    };
    div()
        .id(id(pane))
        .w_full()
        .flex_none()
        .role(Role::Group)
        .aria_label(words::UNDER_WAY)
        .children(line)
        .child(design::unfolded(
            format!("chat-under-way-{pane:?}-room"),
            rows,
        ))
}

fn answer((name, one): (String, AtWork)) -> Item {
    let doing = one.doing.act();
    Item {
        id: format!("chat-working-{}", working_view::mark_key(&one.mark)),
        who: name.clone(),
        what: doing.clone(),
        title: name,
        caption: doing,
        since: None,
        moves: one.doing.under_way(),
        opens: Opens::Agent {
            agent: one.mark.agent,
            conversation: one.mark.conversation,
        },
    }
}

fn work_item(chat: &Conversation, pane: Pane, at: usize, work: Unfinished) -> Item {
    let title = chat.link_reads(&work.link);
    let stands = work.line.words();
    let agent = work.agent.map(chat_contract::Principal::Account);
    let agent = agent.map(|agent| crate::ui::answering::name(chat, &agent));
    Item {
        id: format!("chat-under-way-{pane:?}-{at}"),
        what: title.clone(),
        title,
        caption: stands.clone(),
        since: work.line.since(),
        moves: agent.is_some(),
        who: agent.unwrap_or(stands),
        opens: Opens::Work(work.link),
    }
}

impl Opens {
    fn link(&self, chat: &Conversation) -> Option<String> {
        match self {
            Opens::Agent {
                agent,
                conversation,
            } => chat.work_link(*agent, *conversation),
            Opens::Work(link) => Some(link.clone()),
        }
    }

    fn press(
        self,
        cx: &mut Context<Conversation>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> + 'static {
        cx.listener(
            move |chat: &mut Conversation, _: &ClickEvent, _, cx| match &self {
                Opens::Agent {
                    agent,
                    conversation,
                } => chat.open_work(*agent, *conversation, cx),
                Opens::Work(link) => chat.open_in_pane(link.clone(), cx),
            },
        )
    }
}

fn turn(
    pane: Pane,
    unfolds: bool,
    cx: &mut Context<Conversation>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> + 'static {
    cx.listener(move |chat: &mut Conversation, _: &ClickEvent, _, cx| {
        let Some(room) = &mut chat.room else { return };
        room.under_way = unfolds.then_some(pane);
        cx.notify();
    })
}

fn line(chat: &Conversation, pane: Pane, theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .relative()
        .w_full()
        .h(LINE)
        .flex()
        .items_center()
        .gap(space::SM)
        .pl(full::edge(chat, pane))
        .pr(space::BLOCK)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
}

fn press(id: String, ladder: &Ladder) -> Stateful<Div> {
    design::hit(id, ladder.hit, LINE, px(0.), ladder)
        .role(Role::Button)
        .focusable()
}

fn folded(
    chat: &Conversation,
    items: Vec<Item>,
    pane: Pane,
    others: Option<String>,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> Option<AnyElement> {
    let first = items.into_iter().next()?;
    let what = div()
        .id("what")
        .flex_1()
        .min_w_0()
        .truncate()
        .child(first.what.clone());
    let what = match first.moves {
        true => design::gleams(what, theme.foreground, theme),
        false => what,
    };
    let line = line(chat, pane, theme, ladder)
        .child(
            div()
                .flex_none()
                .max_w(relative(NAME_KEEPS))
                .truncate()
                .child(first.who.clone()),
        )
        .child(what);
    let says = format!("{}, {}", first.who, first.what);
    let line = match others {
        Some(others) => {
            let unfold = press(format!("chat-under-way-{pane:?}-fold"), ladder)
                .aria_label(format!("{says}, {others}"))
                .aria_expanded(false)
                .on_click(turn(pane, true, cx));
            line.child(div().flex_none().child(others))
                .child(design::drop_mark(true, ladder.icon_row).text_color(theme.muted))
                .child(unfold)
        }
        None => {
            let open = press(first.id, ladder)
                .aria_label(format!("Open {says}"))
                .when_some(first.opens.link(chat), |open, link| open.resource(link))
                .on_click(first.opens.press(cx));
            line.child(open)
        }
    };
    Some(line.into_any_element())
}

fn unfolded(
    chat: &Conversation,
    (items, more): (Vec<Item>, bool),
    pane: Pane,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> (AnyElement, AnyElement) {
    let fold = press(format!("chat-under-way-{pane:?}-fold"), ladder)
        .aria_label(words::FOLD_UNFINISHED)
        .aria_expanded(true)
        .on_click(turn(pane, false, cx));
    let head = line(chat, pane, theme, ladder)
        .child(div().flex_1().min_w_0().truncate().child(words::UNDER_WAY))
        .child(design::drop_mark(false, ladder.icon_row).text_color(theme.muted))
        .child(fold);
    let edge = full::edge(chat, pane);
    let rows: Vec<_> = (items.into_iter())
        .map(|item| {
            let link = item.opens.link(chat);
            row(item, link, edge, cx, theme, ladder)
        })
        .collect();
    let more = more.then(|| the_rest(chat, pane, cx, (theme, ladder)));
    let rows = div()
        .id(format!("chat-under-way-{pane:?}-rows"))
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .children(rows)
        .children(more);
    let rows = fitted(rows, |size, style| {
        style.max_h(crate::threads_open::composer_tallest(size.height))
    });
    (head.into_any_element(), rows.into_any_element())
}

fn the_rest(
    chat: &Conversation,
    pane: Pane,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> Div {
    let more = crate::working::show_more(pane, cx, theme, ladder);
    let edge = full::edge(chat, pane);
    div().flex().pl(edge).py(space::XS).child(more)
}

fn row(
    item: Item,
    link: Option<String>,
    edge: Rems,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Memo {
    let (theme, ladder) = (*theme, *ladder);
    let deps = (item.clone(), link.clone(), edge, ladder);
    cx.memo(item.id.clone(), deps, move |_, _, cx| {
        let row = drawn_row(&item, edge, cx, &theme, &ladder);
        row.when_some(link.clone(), |row, link| row.resource(link))
    })
}

fn drawn_row(
    item: &Item,
    edge: Rems,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let moved = item.since;
    let moved = moved.and_then(|since| cx.timed(move |now| design::ago_in_words(now, since)));
    let heard = match moved {
        Some(ago) => format!("Open {}, {}, {ago}", item.title, item.caption),
        None => format!("Open {}, {}", item.title, item.caption),
    };
    let row = div()
        .id(item.id.clone())
        .w_full()
        .flex_none()
        .min_h(ladder.hit)
        .pl(edge)
        .pr(space::BLOCK)
        .py(space::XS)
        .flex()
        .flex_col()
        .justify_center()
        .role(Role::Button)
        .aria_label(heard)
        .focusable()
        .on_click(item.opens.clone().press(cx))
        .child(
            div()
                .w_full()
                .truncate()
                .text_type(ladder.small)
                .child(item.title.clone()),
        )
        .child(caption(item, theme, ladder));
    design::pressed_row(row, ladder)
}

fn caption(item: &Item, theme: &Theme, ladder: &Ladder) -> Memo {
    let id = format!("{}-caption", item.id);
    let (stands, since) = (item.caption.clone(), item.since);
    let (size, ink) = (ladder.caption, theme.muted);
    let deps = (stands.clone(), since, size);
    memo(id.clone(), deps, move |_, app| {
        let ago = since.and_then(|since| app.timed(move |now| design::ago(now, since)));
        let said = match ago {
            Some(ago) => format!("{stands} · {ago}"),
            None => stands.clone(),
        };
        div()
            .id(id.clone())
            .w_full()
            .truncate()
            .text_type(size)
            .text_color(ink)
            .child(said)
    })
}
