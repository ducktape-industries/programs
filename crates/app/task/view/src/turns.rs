//! The task keeps the reader's next action at its head and names the agents at the foot of its flow.
use conversation::frame::{AtTheEnd, First, Helped, Rests};
use view::accounts::Read;
use view::design::{Kind, Rim, Stirs, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful};
use working_view::AtWork;

use crate::hands;
use crate::measures::OpenedLook;
use crate::sessions::Sessions;
use crate::waits::{NOTHING_SAID, held, untold};
use crate::{Head, Tasks, Wait, Word, steer, words};

const CELL: Rems = rem(150.);
const APART: Rems = rem(13.);
/// How one whose turn it is stands, as their face wears it and the ink of their words says it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stands {
    Yours,
    Waits,
    Stopped,
    Rests,
    Done,
    Cancelled,
}

impl Stands {
    fn rim(self) -> Option<Rim> {
        match self {
            Stands::Yours => Some(Rim::AsksAPerson),
            Stands::Stopped => Some(Rim::Stopped),
            _ => None,
        }
    }

    fn stirs(self) -> Stirs {
        match self {
            Stands::Yours => Stirs::Asking,
            Stands::Stopped => Stirs::Stuck,
            Stands::Done => Stirs::Glad,
            _ => Stirs::Asleep { nods_off: None },
        }
    }

    fn ink(self, theme: &Theme) -> Hsla {
        match self {
            Stands::Yours => theme.warning,
            Stands::Stopped => theme.danger,
            Stands::Done => theme.success,
            Stands::Waits | Stands::Rests | Stands::Cancelled => theme.muted,
        }
    }
}

/// One whose turn it is, what the line under their name says, and the place it opens.
#[derive(Clone, Debug, PartialEq)]
struct Turn {
    who: Option<u64>,
    stands: Stands,
    said: String,
    opens: Option<String>,
}

fn at_a_wait(view: &Tasks, task: &Head, wait: &Wait) -> Vec<(u64, u64)> {
    if wait.unwoken {
        return Vec::new();
    }
    let (owner, wait, kinds) = (task.owner, wait.clone(), view.kinds().clone());
    let there = move |work: &AtWork| hands::at_a_wait(work, owner, &wait, &kinds);
    view.at_work().tells(there)
}

fn waited_for(view: &Tasks, task: &Head) -> String {
    let stand = || task.waits.iter().filter(|wait| !wait.unwoken);
    let ends = || stand().filter(|wait| !wait.holds);
    let only_held = stand().find_map(Wait::held_until);
    if let Some(until) = only_held.filter(|_| ends().next().is_none()) {
        return held(until, view.account(), |account| view.who(Some(account)));
    }
    let mut names: Vec<String> = Vec::new();
    for wait in ends() {
        let at_it = at_a_wait(view, task, wait);
        let who = wait
            .awaited
            .into_iter()
            .chain(at_it.iter().map(|(agent, _)| *agent));
        let mut who: Vec<String> = who.map(|account| view.who(Some(account))).collect();
        if who.is_empty() {
            who.push(view.place_of(task.id, wait).called);
        }
        for name in who {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    let names = design::listed(&names);
    say!(waits_for_names, names)
}

fn waits(view: &Tasks, task: &Head) -> Turn {
    let turn = |stands, said: String, opens: Option<&Wait>| Turn {
        who: task.owner,
        stands,
        said,
        opens: opens
            .filter(|wait| !view.is_in_the_flow(task.id, wait))
            .map(|wait| wait.link.clone()),
    };
    let yours = task.waits.iter().find(|wait| view.is_mine(wait));
    if yours.is_some() {
        return turn(Stands::Yours, say!(waits_for_your_answer).to_owned(), yours);
    }
    let stands = task.waits.iter().find(|wait| !wait.unwoken);
    if stands.is_some() {
        return turn(Stands::Waits, waited_for(view, task), stands);
    }
    let said = match task.waits.is_empty() {
        true => NOTHING_SAID.to_owned(),
        false => untold(task.owner.map(|owner| view.who(Some(owner)))),
    };
    turn(Stands::Stopped, said, task.waits.first())
}

fn owner(view: &Tasks, task: &Head) -> Turn {
    let (stands, said) = match task.status {
        Word::Done => (Stands::Done, say!(done)),
        Word::Cancelled => (Stands::Cancelled, say!(cancelled)),
        Word::Waiting => return waits(view, task),
        Word::Todo => (Stands::Rests, say!(not_started)),
        Word::Active => (Stands::Rests, say!(under_way)),
    };
    Turn {
        who: task.owner,
        stands,
        said: said.to_owned(),
        opens: None,
    }
}

fn agent(view: &Tasks, task: &Head) -> Option<u64> {
    task.owner.filter(|account| view.is_agent(*account))
}

fn in_the_flow(turn: &Turn) -> bool {
    matches!(turn.stands, Stands::Waits | Stands::Rests)
}

fn is_read(view: &Tasks, account: u64) -> bool {
    !matches!(view.accounts.names().read(account), Read::Coming)
}

pub(crate) fn awaits_owner(view: &Tasks, task: &Head) -> bool {
    let unread = task.owner.is_some_and(|owner| !is_read(view, owner));
    unread && view.accounts.refused().is_none()
}

fn helped(view: &Tasks, task: &Head) -> Vec<Helped> {
    let mut helpers = Vec::new();
    let mut add = |agent, said: &str, opens, is_coming: bool| {
        let shown =
            task.owner == Some(agent) || helpers.iter().any(|row: &Helped| row.agent == agent);
        let helps = !shown && (is_coming || view.is_agent(agent));
        if helps {
            helpers.push(Helped {
                agent,
                said: said.to_owned(),
                opens,
            });
        }
    };
    for (account, link) in view.open.flow.reviewers() {
        // who reviewed stands before it is known what account it is: the line's room moves no words later
        add(
            account,
            say!(reviewed),
            link.to_owned(),
            !is_read(view, account),
        );
    }
    for speaker in view.open.speakers.ready().into_iter().flatten() {
        let Some(account) = speaker.who.account() else {
            continue;
        };
        if let Some(link) = view.talk_link(Some(speaker.first)) {
            add(account, say!(wrote_here), link, false);
        }
    }
    helpers
}

/// Whether the owner stands at the end of the flow: in a task under way with what it does or rests on,
/// else with what the task itself says of it.
fn has_a_line(view: &Tasks, task: &Head) -> bool {
    task.status == Word::Active || in_the_flow(&owner(view, task))
}

/// What the owner rests on. Nothing is said where it is at work or that isn't read yet: its line is laid
/// all the same, or what comes to stand there pushes up the words somebody reads already.
fn rests(view: &Tasks, task: &Head, agent: u64, running: &[(u64, u64)]) -> Option<Rests> {
    if task.status == Word::Active {
        if !running.is_empty() {
            let is_at_work = running.iter().any(|(at_work, _)| *at_work == agent);
            return is_at_work.then(Rests::default);
        }
        let faces = view.faces().clone();
        let sessions = view.open.sessions.as_ref()?;
        return sessions.tells(move |read| read.idle(agent, &faces));
    }
    let turn = owner(view, task);
    let since = task.waits.iter().find(|wait| !wait.unwoken);
    in_the_flow(&turn).then(|| Rests {
        said: turn.said,
        since: since.map(|wait| wait.since),
        opens: turn.opens,
    })
}

pub(crate) fn at_the_end(view: &Tasks, task: &Head) -> AtTheEnd {
    if matches!(task.status, Word::Done | Word::Cancelled) {
        return AtTheEnd {
            finished: true,
            helped: helped(view, task),
            ..AtTheEnd::default()
        };
    }
    let id = task.id;
    let running = view.hands().tells(move |hands| {
        let at = hands.at(id).iter();
        at.map(|at| (at.agent, at.conversation)).collect::<Vec<_>>()
    });
    let sessions = view.open.sessions.as_ref();
    let flow = sessions.and_then(|sessions| sessions.tells(Sessions::for_the_flow));
    let unread = task.owner.filter(|owner| !is_read(view, *owner));
    let first = unread.or_else(|| agent(view, task)).map(|agent| First {
        agent,
        rests: match flow.is_some() && is_read(view, agent) {
            true => rests(view, task, agent, &running),
            false => has_a_line(view, task).then(Rests::default),
        },
    });
    let Some((mut conversations, more)) = flow else {
        return AtTheEnd {
            first,
            ..AtTheEnd::default()
        };
    };
    let running = running.into_iter().map(|(_, conversation)| conversation);
    conversations.extend(running);
    for wait in &task.waits {
        conversations.extend(
            at_a_wait(view, task, wait)
                .into_iter()
                .map(|(_, conversation)| conversation),
        );
    }
    conversations.sort_unstable();
    conversations.dedup();
    AtTheEnd {
        first,
        conversations,
        more,
        ..AtTheEnd::default()
    }
}

pub(crate) fn leading(
    view: &Tasks,
    task: &Head,
    look: &OpenedLook,
    cx: &mut Context<Tasks>,
) -> Option<Stateful<Div>> {
    if awaits_owner(view, task) {
        return None;
    }
    let turn = owner(view, task);
    let below = in_the_flow(&turn) && agent(view, task).is_some();
    if below {
        return None;
    }
    let lead = cell(view, &turn, look, cx);
    let next = next(view, task, look, cx);
    Some(
        div()
            .id("task-turns")
            .flex()
            .items_center()
            .gap(space::SM)
            .when(look.ladder.narrow, |row| row.flex_wrap())
            .child(lead)
            .children(next),
    )
}

fn face(view: &Tasks, turn: &Turn, look: &OpenedLook) -> Stateful<Div> {
    let OpenedLook { sizes, theme, .. } = look;
    let Some(account) = turn.who else {
        let mark = design::icon("user-plus", look.ladder.icon).text_color(theme.muted);
        return div()
            .id("turn-face")
            .flex_none()
            .size(sizes.face)
            .rounded_full()
            .border_1()
            .border_color(theme.border_strong)
            .flex()
            .items_center()
            .justify_center()
            .child(mark);
    };
    let stands = turn.stands;
    let worn = view.faces().stirring(account, Some(stands.stirs()));
    let worn = design::stirring(worn, sizes.face, theme);
    design::rimmed("turn-face", worn, sizes.face, stands.rim(), theme).flex_none()
}

fn cell(view: &Tasks, turn: &Turn, look: &OpenedLook, cx: &mut Context<Tasks>) -> Stateful<Div> {
    let OpenedLook {
        sizes,
        ladder,
        theme,
    } = look;
    let (key, name) = match turn.who {
        Some(account) => (account.to_string(), view.who(turn.who)),
        None => ("no-one".to_owned(), say!(no_one_yet).to_owned()),
    };
    let heard = design::heard([name.clone(), turn.said.clone()]);
    let is_over = matches!(turn.stands, Stands::Done | Stands::Cancelled);
    let ended = view.open.head().and_then(|task| task.finished);
    let ended = ended.filter(|_| is_over);
    let compact = !ladder.narrow;
    let line = div().min_w_0().child(turn.said.replace(['\r', '\n'], " "));
    let line = match compact {
        true => line.truncate(),
        false => line.line_clamp(3),
    };
    let said = div()
        .flex()
        .when(!compact, |row| row.flex_wrap())
        .gap_x(space::XS)
        .text_type(sizes.line)
        .text_color(turn.stands.ink(theme))
        .child(line)
        .children(ended.map(|ended| design::aged("ago", ended, words::long_ago)));
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(space::XXS)
        .child(
            div()
                .truncate()
                .text_type(sizes.name)
                .font_weight(FontWeight::SEMIBOLD)
                .child(name.replace(['\r', '\n'], " ")),
        )
        .child(said);
    let cell = div()
        .id(format!("turn-{key}"))
        .flex_1()
        .flex_basis(CELL)
        .min_w_0()
        .flex()
        .items_start()
        .gap(APART)
        .aria_label(heard)
        .child(face(view, turn, look))
        .child(words);
    let Some(link) = turn.opens.clone() else {
        return cell.role(Role::Group);
    };
    let address = link.clone();
    let open =
        cx.listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| cx.host().open_link_beside(&link));
    design::pressed_row(cell, ladder)
        .resource(address)
        .role(Role::Link)
        .focusable()
        .on_click(open)
}

fn next(view: &Tasks, task: &Head, look: &OpenedLook, cx: &mut Context<Tasks>) -> Option<Div> {
    let OpenedLook { ladder, theme, .. } = look;
    let is_over = matches!(task.status, Word::Done | Word::Cancelled);
    let may_open_again = is_over && view.account().is_some();
    if may_open_again {
        let again = steer::reopen(view, task.id, look, cx);
        return Some(div().flex_none().flex().child(again));
    }
    let is_elsewhere = |wait: &&Wait| view.is_mine(wait) && !view.is_in_the_flow(task.id, wait);
    let elsewhere = task.waits.iter().find(is_elsewhere).filter(|_| !is_over)?;
    let link = elsewhere.link.clone();
    let open =
        cx.listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| cx.host().open_link_beside(&link));
    let answer = design::button("task-answer", say!(answer), ladder, theme, open)
        .kind(Kind::Primary)
        .leads_to(Some(elsewhere.link.clone()));
    Some(div().flex_none().flex().child(answer))
}

impl Tasks {
    pub(crate) fn is_in_the_flow(&self, task: u32, wait: &Wait) -> bool {
        let chain = self.chain.as_deref();
        chain.is_some_and(|chain| words::is_within_the_task(&wait.link, chain, task))
    }
}
