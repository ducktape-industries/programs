//! What is under way in a conversation whose words take the whole width: one quiet line over its
//! field that says who answers here, then the work a thread's messages link that is not finished.
//! A press opens the one it says, or unfolds them all where there are more.
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, Rems, Stateful, relative};

use super::{floating, full};
use crate::linked::Unfinished;
use crate::working::AtWork;
use crate::{Conversation, Pane, words};
use working_view::Doing;

const LINE: Rems = design::rem(28.);
const NAME_KEEPS: f32 = 0.5;
const DOING_KEEPS: f32 = 0.4;
const DOTS_REST: f32 = 0.35;

/// What a press on one thing opens.
#[derive(Clone, PartialEq)]
enum Opens {
    Agent { agent: u64, conversation: u64 },
    Work(String),
}

/// One thing under way: who and on what on the folded line, with what is being done where it stands
/// alone; unfolded, what it is on over a caption of who does what and since when, as far as that is
/// known. Work nothing names is called by who does it.
#[derive(Clone, PartialEq)]
struct Item {
    id: String,
    who: String,
    what: String,
    does: Option<String>,
    title: String,
    caption: String,
    since: Option<Since>,
    moves: bool,
    has_stopped: bool,
    opens: Opens,
}

impl Item {
    /// Red once its agent stopped, since it goes on only once somebody acts.
    fn ink(&self, goes_on: Hsla, theme: &Theme) -> Hsla {
        match self.has_stopped {
            true => theme.danger,
            false => goes_on,
        }
    }
}

/// The time (ms) a row counts from, and what happened then.
#[derive(Clone, Copy, PartialEq)]
enum Since {
    Asked(u64),
    Moved(u64),
}

impl Since {
    fn shown(self, now: u64) -> String {
        match self {
            Since::Asked(at) => words::asked_ago(&design::ago(now, at)),
            Since::Moved(at) => design::ago(now, at),
        }
    }

    fn lasts(self, now: u64) -> String {
        let (Since::Asked(at) | Since::Moved(at)) = self;
        design::ago(now, at)
    }

    fn heard(self, now: u64) -> String {
        match self {
            Since::Asked(at) => words::asked(&design::ago_in_words(now, at)),
            Since::Moved(at) => design::ago_in_words(now, at),
        }
    }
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
    let says_something = || {
        crate::working::is_under_way_in(chat, pane)
            || crate::working::keeps_their_line(chat, pane)
            || pane.root().is_some_and(has_unfinished)
    };
    let draws = !chat.in_flow(pane) && stands(chat) && says_something();
    if !draws {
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
    if chat.floats {
        let answers: Vec<Item> = answers
            .into_iter()
            .map(|one| answer(chat, one, pane))
            .collect();
        return match answers.is_empty() {
            true => kept(pane, look.1.hit + floating::UNDER),
            false => over_a_screen(chat, answers, pane, cx, look),
        };
    }
    let linked = pane.root().map(|root| chat.unfinished(root));
    let linked = linked.unwrap_or_default();
    let answers = answers.into_iter();
    let answers = answers.filter(|(_, one)| !is_said_by_a_link(one, &linked));
    let answers = answers.map(|one| answer(chat, one, pane));
    let answers: Vec<Item> = answers.collect();
    let linked = linked.into_iter().enumerate();
    let linked = linked.map(|(at, work)| work_item(chat, pane, at, work));
    let items: Vec<Item> = answers.into_iter().chain(linked).collect();
    if items.is_empty() && !more {
        return kept(pane, LINE);
    }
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

/// The room of the line once nothing is under way, so that the words over it stay where they are read.
fn kept(pane: Pane, height: Rems) -> Stateful<Div> {
    div().id(id(pane)).w_full().flex_none().h(height)
}

/// Over a screen that is not the conversation's own, each answer under way stands where the answer
/// will: what is being done, and for how long.
fn over_a_screen(
    chat: &Conversation,
    answers: Vec<Item>,
    pane: Pane,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> Stateful<Div> {
    let lines = answers.into_iter().map(|item| {
        let link = item.opens.link(chat);
        doing_now(item, link, cx, theme, ladder)
    });
    let lines: Vec<_> = lines.collect();
    full::inset(div(), chat, pane)
        .id(id(pane))
        .w_full()
        .flex_none()
        .flex()
        .flex_col()
        .items_start()
        .pb(floating::UNDER)
        .role(Role::Group)
        .aria_label(words::UNDER_WAY)
        .children(lines)
}

fn doing_now(
    item: Item,
    link: Option<String>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let lit = Theme {
        faint: theme.highlight.opacity(DOTS_REST),
        foreground: theme.highlight,
        ..*theme
    };
    let ink = item.ink(theme.highlight, theme);
    let does = item.does.unwrap_or(item.what);
    let says = format!("{}, {does}", item.who);
    let doing = div().min_w_0().truncate().child(does);
    let doing = div().id("doing").min_w_0().child(doing);
    let doing = match item.moves {
        true => design::dots_after(doing, &lit),
        false => doing,
    };
    let since = item.since.map(|since| {
        let id = format!("{}-lasts", item.id);
        lasts(id, since, ladder.secondary, theme.muted)
    });
    let line = div()
        .id(item.id)
        .min_w_0()
        .max_w_full()
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .gap(space::SM)
        .text_type(ladder.body)
        .text_color(ink)
        .role(Role::Button)
        .aria_label(say!(open_says, says))
        .focusable()
        .when_some(link, |line, link| line.resource(link))
        .on_click(item.opens.press(cx))
        .child(doing)
        .children(since);
    design::pressed(line, ladder)
}

fn lasts(id: String, since: Since, size: design::Type, ink: Hsla) -> Memo {
    memo(id.clone(), (since, size), move |_, app| {
        let lasts = app.timed(move |now| since.lasts(now));
        div()
            .id(id.clone())
            .flex_none()
            .text_type(size)
            .text_color(ink)
            .children(lasts)
    })
}

// Work on a thing the thread links is one thing where the link's own row names who does it; whoever
// else is bound to that thing is said by a row of their own.
fn is_said_by_a_link(one: &AtWork, linked: &[Unfinished]) -> bool {
    let named = linked.iter().filter_map(|work| work.at_work);
    let mut named = named.map(|(_, conversation)| conversation);
    one.doing != Doing::Held && named.any(|named| named == one.mark.conversation)
}

fn answer(chat: &Conversation, (name, one): (String, AtWork), pane: Pane) -> Item {
    let doing = one.doing.act();
    let given = one.given.unwrap_or_default();
    let called = match chat.sealed(&chat.room_id()) {
        true => None,
        false => given.called(pane.root()),
    };
    let (what, does, title, caption) = match called.map(str::to_owned) {
        Some(work) => {
            let caption = format!("{name} · {doing}");
            (work.clone(), Some(doing), work, caption)
        }
        None => (doing.clone(), None, name.clone(), doing),
    };
    Item {
        id: format!("chat-working-{}", working_view::mark_key(&one.mark)),
        who: name,
        what,
        does,
        title,
        caption,
        since: given.since().map(Since::Asked),
        moves: one.doing.under_way(),
        has_stopped: one.doing == Doing::Stopped,
        opens: Opens::Agent {
            agent: one.mark.agent,
            conversation: one.mark.conversation,
        },
    }
}

fn work_item(chat: &Conversation, pane: Pane, at: usize, work: Unfinished) -> Item {
    let title = chat.link_reads(&work.link);
    let stands = work.line.words();
    let agent = work.at_work.map(|(agent, _)| agent);
    let agent = agent.map(conversations_contract::Principal::Account);
    let agent = agent.map(|agent| crate::ui::answering::name(chat, &agent));
    Item {
        id: format!("chat-under-way-{pane:?}-{at}"),
        what: title.clone(),
        does: None,
        title,
        caption: stands.clone(),
        since: work.line.since().map(Since::Moved),
        moves: agent.is_some(),
        has_stopped: false,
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
    let press = design::hit(id, ladder.hit, LINE, px(0.), ladder)
        .role(Role::Button)
        .focusable();
    design::pressed_row(press, ladder)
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
    let ink = first.ink(theme.muted, theme);
    let does = first.does.filter(|_| others.is_none());
    let what = div()
        .id("what")
        .when(does.is_none(), |what| what.flex_1())
        .min_w_0()
        .truncate()
        .child(first.what.clone());
    let what = match first.moves {
        true => design::gleams(what, theme.foreground, theme),
        false => what,
    };
    let line = line(chat, pane, theme, ladder)
        .text_color(ink)
        .child(
            div()
                .flex_none()
                .max_w(relative(NAME_KEEPS))
                .truncate()
                .child(first.who.clone()),
        )
        .child(what)
        .children(does.clone().map(|does| {
            div()
                .flex_none()
                .max_w(relative(DOING_KEEPS))
                .truncate()
                .child(does)
        }));
    let says: Vec<String> = [first.who, first.what].into_iter().chain(does).collect();
    let says = says.join(", ");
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
                .aria_label(say!(open_says, says))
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
    let rows = chat.share(pane).of(rows);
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
    let since = item.since;
    let since = since.and_then(|since| cx.timed(move |now| since.heard(now)));
    let heard = match since {
        Some(ago) => say!(
            open_title_caption_ago,
            title = item.title,
            caption = item.caption,
            ago
        ),
        None => say!(
            open_title_caption,
            title = item.title,
            caption = item.caption
        ),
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
                .text_type(ladder.body)
                .child(item.title.clone()),
        )
        .child(caption(item, theme, ladder));
    design::pressed_row(row, ladder)
}

fn caption(item: &Item, theme: &Theme, ladder: &Ladder) -> Memo {
    let id = format!("{}-caption", item.id);
    let (stands, since) = (item.caption.clone(), item.since);
    let (size, ink) = (ladder.secondary, item.ink(theme.muted, theme));
    let deps = (stands.clone(), since, size, item.has_stopped);
    memo(id.clone(), deps, move |_, app| {
        let ago = since.and_then(|since| app.timed(move |now| since.shown(now)));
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
