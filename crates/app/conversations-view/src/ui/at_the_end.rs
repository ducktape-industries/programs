//! The work after the last words in a flow. A press opens the one session, or lists the agent's
//! sessions right under its name. The last line of a finished flow opens to the people who helped.
use agents_trait::Work;
use conversations_contract::Principal;
use conversations_contract::frame::{AtTheEnd, Helped, MORE_SESSIONS, Rests};
use view::design::{Ladder, Rim, Stirs, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};
use working_view::{Doing, steps};

use super::{hosted, story};
use crate::at_the_end::{Agent, shows_steps};
use crate::working::Working;
use crate::{Control, Conversation, words};

const WITH_WORDS_BESIDE_THE_OWNER: usize = 2;

/// What is said of an owner who isn't at work.
#[derive(Clone, Copy)]
enum Resting<'a> {
    /// Whether it rests at all isn't known yet, so its line says nothing, as tall as it will be.
    Unread,
    On(&'a Rests),
}

struct Flow<'a> {
    chat: &'a Conversation,
    work: &'a Working,
    theme: &'a Theme,
    ladder: &'a Ladder,
    more: bool,
    rests: Option<Resting<'a>>,
}

pub(crate) fn draw(
    chat: &Conversation,
    end: &AtTheEnd,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let work = chat.work().get();
    let more = end.more || work.more();
    let rests = end.first.as_ref().and_then(|first| first.rests.as_ref());
    let is_reading = chat.room_seal_is_coming() || work.is_asking_of_related();
    let rests = rests.map(|rests| match is_reading || rests.said.is_empty() {
        true => Resting::Unread,
        false => Resting::On(rests),
    });
    let flow = Flow {
        chat,
        work: &work,
        theme,
        ladder,
        more,
        rests,
    };
    let body = div()
        .flex()
        .flex_col()
        .w_full()
        .py(space::MD)
        .gap(space::MD);
    if end.finished {
        return body.child(flow.helped(&end.helped, cx));
    }
    let agents = chat.at_foot(end, &work);
    let owner = agents.first().is_some_and(|agent| agent.first);
    let full = WITH_WORDS_BESIDE_THE_OWNER + usize::from(owner);
    let (shown, others) = agents.split_at(agents.len().min(full));
    let shown = shown.iter().map(|agent| flow.line(agent, false, cx));
    let body = body.children(shown);
    let body = body.when(!others.is_empty(), |body| {
        let key = "others-at-work";
        let said = say!(count_more_at_work, count = others.len());
        let who: Vec<u64> = others.iter().map(|agent| agent.account).collect();
        let held = chat.opened(key).then(|| {
            let others = others.iter().map(|agent| flow.line(agent, true, cx));
            div().flex().flex_col().gap(space::MD).children(others)
        });
        body.child(flow.fold(key, &who, said, held, cx))
    });
    body.when(more, |body| {
        let sessions = end.more;
        let press = cx.listener(move |chat: &mut Conversation, _: &ClickEvent, _, cx| {
            if sessions {
                let ask = view::methods::FrameAsking {
                    kind: MORE_SESSIONS.to_owned(),
                    body: Vec::new(),
                };
                cx.host().notify::<view::methods::FrameTell>(ask);
            }
            if chat.work().read(Working::more) {
                chat.more_work(cx);
            }
        });
        body.child(div().flex().child(super::button(
            "more-sessions",
            say!(show_more),
            ladder,
            theme,
            press,
        )))
    })
}

impl Flow<'_> {
    /// What an agent is called, the word for one while its account is still being read.
    fn name(&self, account: u64) -> String {
        let name = self.chat.names().member(&Principal::Account(account));
        match name.is_empty() {
            true => words::AGENT.to_string(),
            false => name,
        }
    }

    fn size(&self) -> design::Face {
        match self.ladder.touch {
            true => self.ladder.avatar,
            false => super::message::corners(),
        }
    }

    fn resting(&self, agent: &Agent) -> Option<Resting<'_>> {
        self.rests
            .filter(|_| agent.first && agent.running.is_none())
    }

    fn face(&self, agent: &Agent, doing: Option<&Doing>) -> Stateful<Div> {
        let account = agent.account;
        let (stirs, rim) = match doing {
            Some(Doing::Stopped) => (Some(Stirs::Stuck), Some(Rim::Stopped)),
            Some(doing) if shows_steps(doing) => {
                (Some(Stirs::AtWork { called: false }), Some(Rim::Runs))
            }
            _ => match self.resting(agent) {
                Some(Resting::Unread) => (None, None),
                _ => (Some(Stirs::Asleep { nods_off: None }), None),
            },
        };
        let worn = self.chat.faces().stirring(account, stirs);
        let size = self.size();
        let face = design::stirring(worn, size, self.theme);
        design::rimmed(format!("work-face-{account}"), face, size, rim, self.theme).flex_none()
    }

    fn line(
        &self,
        agent: &Agent,
        is_folded_in: bool,
        cx: &mut Context<Conversation>,
    ) -> Stateful<Div> {
        let key = agent.key();
        let unfolds = agent.unfolds(self.more);
        let open = unfolds && self.chat.opened(&key);
        let doing = agent.running.map(|row| self.work.turns.in_session(row));
        let status = agent.running.zip(doing.as_ref());
        let status = status.and_then(|(row, doing)| self.status(row, doing, agent.first, cx));
        let (heard, status) = status.unzip();
        let is_under = agent.first || self.ladder.touch || self.ladder.narrow;
        let (status, beside) = match is_under {
            true => (status, None),
            false => (None, status),
        };
        let heading = self.heading(agent, doing.as_ref(), (heard, beside), open, cx);
        let lines = div()
            .pl(self.size().side + space::MD)
            .flex()
            .flex_col()
            .gap(space::XXS)
            .children(status)
            .children(self.resting(agent).map(|rests| self.rests(rests, cx)));
        let sessions = open.then(|| {
            let sessions = agent.sessions.iter().map(|row| self.session(row, cx));
            div().flex().flex_col().children(sessions)
        });
        let sessions = match is_folded_in {
            true => sessions.map(IntoElement::into_any_element),
            false => Some(design::unfolded(format!("{key}-held"), sessions).into_any_element()),
        };
        let running = agent.running.zip(doing.as_ref()).filter(|_| !open);
        let works = running.and_then(|(row, doing)| match doing {
            Doing::Stopped => {
                let look = (self.theme, self.ladder);
                let (agent, conversation) = (agent.account, row.conversation);
                Some(story::stopped(
                    self.chat,
                    &key,
                    agent,
                    conversation,
                    cx,
                    look,
                ))
            }
            doing => (agent.first && shows_steps(doing)).then(|| self.steps(row, doing, cx)),
        });
        let lines = lines
            .when(unfolds, |lines| lines.children(sessions))
            .children(works);
        div()
            .id(format!("{key}-line"))
            .flex()
            .flex_col()
            .min_w_0()
            .when(is_folded_in, |line| line.motion(design::folds()))
            .child(heading)
            .child(lines)
    }

    fn heading(
        &self,
        agent: &Agent,
        doing: Option<&Doing>,
        (heard, beside): (Option<String>, Option<Div>),
        open: bool,
        cx: &mut Context<Conversation>,
    ) -> Div {
        let (theme, ladder) = (self.theme, self.ladder);
        let name = self.name(agent.account);
        let key = agent.key();
        let line = div()
            .id(key.clone())
            .flex()
            .items_center()
            .min_h(ladder.hit)
            .gap(space::MD)
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(self.face(agent, doing))
            .child(
                design::one_line(div().min_w_0(), ladder)
                    .text_type(ladder.body)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .child(name.clone()),
            )
            .children(beside);
        if agent.unfolds(self.more) {
            let count = agent.sessions.len();
            let caption = match self.more {
                true => say!(sessions_so_far, count),
                false => say!(count_of_sessions, count),
            };
            let mark = design::drop_mark(open, ladder.icon_row).text_color(theme.faint);
            let line = line
                .aria_expanded(open)
                .aria_label(design::heard(
                    [Some(name), heard, Some(caption.clone())]
                        .into_iter()
                        .flatten(),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(space::XXS)
                        .child(caption)
                        .child(mark),
                );
            let press = story::pressed(self.chat, Control::Unfold(key), line, cx);
            return story::as_wide_as_it_is(press);
        }
        let Some(row) = agent.sessions.first() else {
            return story::as_wide_as_it_is(line.into_any_element());
        };
        let mark = design::icon("chevron-right", ladder.icon_row).text_color(theme.faint);
        let control = Control::Work {
            agent: agent.account,
            conversation: row.conversation,
        };
        let line = line
            .aria_label(design::heard([Some(name), heard].into_iter().flatten()))
            .child(mark);
        story::as_wide_as_it_is(story::pressed(self.chat, control, line, cx))
    }

    /// What stands by an agent's name: what it can't go on without, else since when the first one works,
    /// whose steps say what it does, and what any other does.
    fn status(&self, row: &Work, doing: &Doing, first: bool, cx: &App) -> Option<(String, Div)> {
        let held_up = story::held_up(self.chat, row.conversation, doing, self.theme);
        let (said, ink) = match (held_up, first) {
            (Some(held_up), _) => held_up,
            (None, true) => {
                let since = self.chat.works_here_since(row)?;
                (words::working_since(since, cx), self.theme.highlight)
            }
            (None, false) => (design::capital(&doing.act()), self.theme.highlight),
        };
        let since = self.work.turns.since(row).filter(|_| !first);
        let age = since.map(|then| design::aged("age", then, steps::elapsed));
        let words = design::one_line(div().min_w_0(), self.ladder)
            .text_color(ink)
            .child(said.clone());
        let status = div()
            .flex()
            .items_center()
            .min_w_0()
            .gap(space::SM)
            .text_type(self.ladder.secondary)
            .text_color(self.theme.muted)
            .child(words)
            .children(age);
        Some((said, status))
    }

    fn rests(&self, rests: Resting, cx: &mut Context<Conversation>) -> Stateful<Div> {
        let line = div().id("work-rests").min_h(self.ladder.hit);
        let Resting::On(rests) = rests else {
            return line;
        };
        let said = match rests.since {
            Some(time) => say!(
                said_since_time,
                said = rests.said.clone(),
                time = words::moment(time, cx)
            ),
            None => rests.said.clone(),
        };
        let line = line
            .flex()
            .items_center()
            .text_type(self.ladder.secondary)
            .text_color(self.theme.muted)
            .child(said);
        match &rests.opens {
            Some(link) => self.link(line, link, cx),
            None => line,
        }
    }

    fn link(
        &self,
        line: Stateful<Div>,
        link: &str,
        cx: &mut Context<Conversation>,
    ) -> Stateful<Div> {
        let opens = link.to_owned();
        let press =
            cx.listener(move |chat, _: &ClickEvent, _, cx| chat.open_in_pane(opens.clone(), cx));
        line.min_h(self.ladder.hit)
            .flex()
            .items_center()
            .role(Role::Link)
            .resource(link.to_owned())
            .focusable()
            .on_click(press)
    }

    fn session(&self, row: &Work, cx: &mut Context<Conversation>) -> Stateful<Div> {
        let (agent, conversation) = (row.agent, row.conversation);
        let line = self.chat.linked().read(|linked| {
            linked.naming(self.chat.names(), |names| {
                working_view::session_line(
                    format!("session-{conversation}"),
                    row,
                    &self.work.turns,
                    names,
                    false,
                    self.theme,
                    self.ladder,
                )
            })
        });
        let link = self.chat.work_link(agent, conversation);
        let open =
            cx.listener(move |chat, _: &ClickEvent, _, cx| chat.open_work(agent, conversation, cx));
        line.when_some(link, |line, link| line.resource(link))
            .on_click(open)
    }

    fn steps(&self, row: &Work, doing: &Doing, cx: &mut Context<Conversation>) -> AnyElement {
        let latest = self.work.latest.as_ref().map(Entity::get);
        let latest = latest
            .as_deref()
            .filter(|last| last.conversation == row.conversation);
        let taken = latest.map_or(&[][..], |last| last.steps());
        let watched = latest.is_some_and(|last| last.watched);
        let since = latest.and_then(|last| last.since(doing));
        let steps = steps::under_way(taken, doing, since, watched, self.theme, self.ladder);
        let drawn = div().id("work-steps").aria_label(steps::LOG).child(steps);
        let control = Control::Work {
            agent: row.agent,
            conversation: row.conversation,
        };
        let press = story::pressed(self.chat, control, drawn, cx);
        story::as_wide_as_it_is(press).into_any_element()
    }

    fn fold(
        &self,
        key: &'static str,
        who: &[u64],
        said: String,
        held: Option<Div>,
        cx: &mut Context<Conversation>,
    ) -> Div {
        let open = self.chat.opened(key);
        let marker = design::drop_mark(open, self.ladder.icon_row).text_color(self.theme.faint);
        let line = div()
            .id(key)
            .flex()
            .items_center()
            .min_h(self.ladder.hit)
            .gap(space::XS)
            .text_type(self.ladder.secondary)
            .text_color(self.theme.muted)
            .aria_label(said.clone())
            .aria_expanded(open)
            .child(hosted::small_faces(self.chat, who, self.theme))
            .child(design::one_line(div().min_w_0(), self.ladder).child(said))
            .child(marker);
        let press = story::pressed(self.chat, Control::Unfold(key.into()), line, cx);
        let held = held.map(|held| held.pt(space::SM));
        div()
            .flex()
            .flex_col()
            .child(story::as_wide_as_it_is(press))
            .child(design::unfolded(format!("{key}-held"), held))
    }

    fn helped(&self, helped: &[Helped], cx: &mut Context<Conversation>) -> Div {
        let key = "work-helped";
        let names: Vec<_> = helped.iter().map(|one| self.name(one.agent)).collect();
        let said = say!(names_helped, names = design::listed(&names));
        let who: Vec<u64> = helped.iter().map(|one| one.agent).collect();
        let held = self.chat.opened(key).then(|| {
            let lines = helped.iter().map(|one| self.helper(one, cx));
            div().flex().flex_col().gap(space::XXS).children(lines)
        });
        self.fold(key, &who, said, held, cx)
    }

    fn helper(&self, helped: &Helped, cx: &mut Context<Conversation>) -> Stateful<Div> {
        let (name, said) = (self.name(helped.agent), helped.said.clone());
        let line = div()
            .id(format!("helped-{}", helped.agent))
            .gap(space::SM)
            .text_type(self.ladder.secondary)
            .text_color(self.theme.muted)
            .aria_label(design::heard([name.clone(), said.clone()]))
            .child(
                design::one_line(div().min_w_0(), self.ladder)
                    .text_type(self.ladder.body)
                    .text_color(self.theme.foreground)
                    .child(name),
            )
            .child(div().flex_none().child(said));
        self.link(line, &helped.opens, cx)
    }
}
