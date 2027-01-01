//! Who stands at the end of a conversation given `Given::at_the_end`: each agent with its sessions,
//! and the latest steps of the first one's. They are the newest page of its frames and those that came
//! since, so what led to an answer is never read off them (`story.rs`).
use std::collections::{BTreeMap, BTreeSet};

use agents_trait::{Gist, PageRequest, Since, Stretch, Work};
use conversations_contract::frame::AtTheEnd;
use view::Task;
use view::prelude::*;
use working_view::story::{Step, Stories, began};
use working_view::{Doing, Spot};

use crate::story::Begun;
use crate::working::Working;
use crate::{Conversation, Pane};

pub(crate) struct Agent<'a> {
    pub(crate) account: u64,
    pub(crate) first: bool,
    pub(crate) sessions: Vec<&'a Work>,
    pub(crate) running: Option<&'a Work>,
}

impl Agent<'_> {
    pub(crate) fn key(&self) -> String {
        format!("work-of-{}", self.account)
    }

    /// Whether a press lists its sessions, where `more` of the task's may come yet, or opens the one.
    pub(crate) fn unfolds(&self, more: bool) -> bool {
        match self.sessions.len() {
            0 => false,
            1 => more,
            _ => true,
        }
    }
}

impl Conversation {
    pub(crate) fn in_flow(&self, pane: Pane) -> bool {
        pane == Pane::Timeline && self.at_the_end.is_some()
    }

    /// What the embedder says of the end, none in a sealed conversation. While it is still being read whether
    /// this one is, only the owner's empty line stands there (`at_foot`).
    pub(crate) fn task_end(&self, pane: Pane) -> Option<&AtTheEnd> {
        let end = self.at_the_end.as_ref()?;
        let here = pane == Pane::Timeline
            && (self.room_unsealed() || self.room_seal_is_coming())
            && self.room.as_ref()?.filter.is_none()
            && !self.is_short_of_its_newest(pane);
        here.then_some(end)
    }

    pub(crate) fn task_foot(&self, pane: Pane) -> bool {
        self.agent_at_foot(pane, None)
    }

    pub(crate) fn agent_at_foot(&self, pane: Pane, agent: Option<u64>) -> bool {
        let Some(end) = self.task_end(pane) else {
            return false;
        };
        if end.finished {
            return agent.is_none() && !end.helped.is_empty();
        }
        let (end, here) = (end.clone(), crate::working::drawn(self, pane));
        let written = self.written_by(pane);
        let is_read = !self.room_seal_is_coming();
        let (more, agents) = self.work().tells(move |work| {
            let agents = match is_read {
                true => work.agents(&end, &here, &written),
                false => the_owner_alone(&end),
            };
            let agents: Vec<u64> = agents.iter().map(|agent| agent.account).collect();
            (end.more || work.more(), agents)
        });
        match agent {
            Some(agent) => agents.contains(&agent),
            None => more || !agents.is_empty(),
        }
    }

    pub(crate) fn at_foot<'a>(&self, end: &AtTheEnd, work: &'a Working) -> Vec<Agent<'a>> {
        if self.room_seal_is_coming() {
            return the_owner_alone(end);
        }
        let here = crate::working::drawn(self, Pane::Timeline);
        work.agents(end, here, &self.written_by(Pane::Timeline))
    }

    /// The session whose steps are in view, and what they begin at where its agent said something here.
    fn shown_session(&self) -> Option<(u64, Option<Begun>)> {
        let end = self.task_end(Pane::Timeline).filter(|end| !end.finished)?;
        let work = self.work().get();
        let agents = self.at_foot(end, &work);
        let first = agents.first().filter(|agent| agent.first)?;
        let listed = first.unfolds(end.more || work.more()) && self.opened(&first.key());
        if listed {
            return None;
        }
        let session = first.running?;
        let doing = work.turns.in_session(session);
        if !shows_steps(&doing) {
            return None;
        }
        Some((session.conversation, self.since_its_words(first.account)))
    }

    pub(crate) fn follow_latest(&self, cx: &mut Context<Self>) {
        let shown = self.shown_session();
        let page = crate::room::screenful(cx) as u64;
        self.work().clone().update(cx, |work, cx| {
            let held = work.latest.take();
            let Some((conversation, begun)) = shown else {
                if held.is_some() {
                    cx.notify();
                }
                return;
            };
            let is_it = |last: &Latest| last.conversation == conversation && last.page == page;
            work.latest = Some(match held.filter(|last| last.read(is_it)) {
                Some(last) => {
                    last.update(cx, |last, cx| last.begins(begun, cx));
                    last
                }
                None => {
                    cx.notify();
                    cx.new(|cx| Latest::follow(conversation, begun, page, cx))
                }
            });
        });
    }
}

fn the_owner_alone<'a>(end: &AtTheEnd) -> Vec<Agent<'a>> {
    let first = end.first.iter().filter(|first| first.rests.is_some());
    let alone = first.map(|first| Agent {
        account: first.agent,
        first: true,
        sessions: Vec::new(),
        running: None,
    });
    alone.collect()
}

pub(crate) fn shows_steps(doing: &Doing) -> bool {
    doing.under_way() && !matches!(doing, Doing::Held | Doing::Reaching { .. } | Doing::Waiting)
}

impl Working {
    /// Who stands at the end, the first of `end` before the others in the order they began. One whose
    /// session is `written` as its answer stands there by another it is at work in, or not at all. Nobody
    /// does while the embedder names no one: it reads yet whose work this is.
    fn agents(
        &self,
        end: &AtTheEnd,
        here: impl Fn(u64) -> bool,
        written: &BTreeSet<u64>,
    ) -> Vec<Agent<'_>> {
        let nobody_named = end.first.is_none() && end.conversations.is_empty();
        if nobody_named {
            return Vec::new();
        }
        let ids: BTreeSet<_> = end.conversations.iter().copied().collect();
        let related = self.related().iter();
        let related = related.filter(|row| ids.contains(&row.conversation));
        let marks = self.marks().iter().filter(|mark| {
            !mark.is_held && working_view::spot(mark, None, &here) == Some(Spot::End)
        });
        let first = end.first.as_ref();
        let stays = first.filter(|first| first.rests.is_some());
        let stays = stays.map(|first| first.agent);
        let mut sessions = BTreeMap::<u64, Vec<&Work>>::new();
        sessions.extend(stays.map(|agent| (agent, Vec::new())));
        let mut seen = BTreeSet::new();
        for row in marks.chain(related) {
            if seen.insert(row.conversation) {
                sessions.entry(row.agent).or_default().push(row);
            }
        }
        let is_active = |row: &Work| row.is_at_work || self.turns.doing(row) == Doing::Stopped;
        let is_written = |row: &&Work| written.contains(&row.conversation);
        let agents = sessions.into_iter().filter_map(|(account, mut sessions)| {
            sessions.sort_by_key(|row| {
                let stopped = self.turns.doing(row) == Doing::Stopped;
                (
                    !is_active(row),
                    stopped,
                    !self.belongs_here(row),
                    row.conversation,
                )
            });
            let mut active = sessions.iter().copied().filter(|row| is_active(row));
            let running = active.find(|row| !is_written(row));
            let rests = stays == Some(account) && !sessions.iter().any(is_written);
            (running.is_some() || rests).then_some(Agent {
                account,
                first: first.is_some_and(|first| first.agent == account),
                sessions,
                running,
            })
        });
        let mut agents: Vec<_> = agents.collect();
        agents.sort_by_key(|agent| (!agent.first, agent.running.map(|row| row.conversation)));
        agents
    }
}

/// The latest steps of the one session whose steps are in view. Only the part that draws it reads it.
pub(crate) struct Latest {
    pub(crate) conversation: u64,
    begun: Option<Begun>,
    page: u64,
    stories: Stories,
    pub(crate) watched: bool,
    _heard: Task<()>,
}

impl Latest {
    fn follow(conversation: u64, begun: Option<Begun>, page: u64, cx: &mut Context<Self>) -> Self {
        let heard = cx.keep(
            move |last: &mut Self, reading| {
                let stretch = Stretch {
                    conversation,
                    since: Since::Frame(last.stories.next.max(1)),
                    to: None,
                };
                let ask = agents_trait::ask::Told {
                    stretches: vec![stretch],
                    page: PageRequest::first(page),
                };
                reading.host().query(ask)
            },
            |last, read, cx| {
                let page = match read {
                    Ok(page) => page,
                    Err(why) => {
                        let name = Conversation::NAME;
                        return cx
                            .host()
                            .log(format!("{name}: the latest steps refused: {why}"));
                    }
                };
                if page.items.is_empty() {
                    return;
                }
                last.watched = last.stories.next > 0;
                let skips = page.next.is_some();
                if skips {
                    last.stories = Stories::default();
                }
                let frames = page.items.iter().rev();
                let frames: Vec<Gist> = frames.filter_map(|(_, frame)| frame.read()).collect();
                let changed = last.stories.fold_latest(&frames, last.page);
                let redraw = skips || changed;
                if redraw {
                    cx.notify();
                }
            },
        );
        Self {
            conversation,
            begun,
            page,
            stories: Stories::default(),
            watched: false,
            _heard: heard,
        }
    }

    fn begins(&mut self, begun: Option<Begun>, cx: &mut Context<Self>) {
        if self.begun != begun {
            self.begun = begun;
            cx.notify();
        }
    }

    pub(crate) fn steps(&self) -> &[Step] {
        match &self.begun {
            Some(begun) => begun.steps_in(&self.stories),
            None => self.stories.since(None, 0),
        }
    }

    pub(crate) fn since(&self, doing: &Doing) -> Option<u64> {
        began(self.stories.since(None, 0), doing)
    }
}
