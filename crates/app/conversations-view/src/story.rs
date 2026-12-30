//! An agent's part of a conversation told as a story, where the embedder asks for it
//! (`Given::story`): the gists the `agents` trait tells of the frames that led to each of its posts here, read once
//! and kept by message, and of what it does now, followed on while it works.
use std::collections::{BTreeMap, BTreeSet};

use abi::open::Open;
use agents_trait::{
    ActivityState, Gist, Mark as Work, PageRequest, Since, Standing, Stretch, Which,
};
use conversations_contract::{Block, Mark as Marked, MsgRow, every_block};
use view::Task;
use view::prelude::*;
use working_view::Hold;
use working_view::story::{self, Step, Stories};

use crate::actions::Write;
use crate::room::{room_of, screenful};
use crate::{Conversation, Pane};
use view::stamped::fresh_stamp;

impl Write for agents_trait::act::Retry {
    fn sent(self, host: Host) -> impl Future<Output = Result<Submitted, Error>> + 'static {
        host.send(self)
    }
}

/// Where what led to a post begins: when the first of what it answers was written here, else when
/// its agent last posted here.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Begun {
    time: u64,
    since: Since,
}

impl Begun {
    /// What `stories` tell of the steps from here to the post `to`, or to where they end.
    fn led(&self, stories: &Stories, to: Option<&str>) -> Option<story::Led> {
        let after = match &self.since {
            Since::Post(message) => Some(message.as_str()),
            Since::Time(_) => None,
        };
        stories.led(after, self.time, to)
    }
}

/// What began each agent's post among a room's rows, and what begins what each agent does now.
#[derive(Default, PartialEq)]
struct Begins {
    posts: BTreeMap<String, Begun>,
    now: BTreeMap<u64, Begun>,
    first: Option<Begun>,
}

impl Begins {
    /// `rows` in order, each with the agent that wrote it, none where a person did.
    fn of<'a>(rows: impl Iterator<Item = (&'a MsgRow, Option<u64>)>) -> Begins {
        let mut begins = Begins::default();
        for (row, agent) in rows {
            let written = Begun {
                time: row.time,
                since: Since::Time(row.time),
            };
            for (other, begun) in &mut begins.now {
                let asked = Some(*other) != agent && matches!(begun.since, Since::Post(_));
                if asked {
                    *begun = written.clone();
                }
            }
            if let Some(agent) = agent {
                let posted = Begun {
                    time: row.time,
                    since: Since::Post(row.message_id.clone()),
                };
                let begun = begins.now.insert(agent, posted).or(begins.first.clone());
                let begun = begun.map(|begun| (row.message_id.clone(), begun));
                begins.posts.extend(begun);
            }
            begins.first.get_or_insert(written);
        }
        begins
    }

    fn now(&self, agent: u64) -> Option<&Begun> {
        self.now.get(&agent).or(self.first.as_ref())
    }
}

/// The steps that led to a post, kept once they are read. `begun` is what they were read from, none
/// where they are what was known as its agent came to rest, to be read whole. A call among them that
/// has not ended ends by the frames its conversation goes on with.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Answer {
    begun: Option<Begun>,
    conversation: u64,
    steps: Vec<Step>,
    until: u64,
}

enum Read {
    Asking,
    Told(Stories),
    Refused,
}

/// One conversation at work here, its frames folded on as they come.
struct Live {
    agent: u64,
    begun: Begun,
    read: Read,
    moved_on: bool,
    writes: Option<String>,
    _heard: Task<()>,
}

impl Live {
    fn stories(&self) -> Option<&Stories> {
        match &self.read {
            Read::Told(stories) => Some(stories),
            Read::Asking | Read::Refused => None,
        }
    }

    fn is_refused(&self) -> bool {
        matches!(self.read, Read::Refused)
    }

    /// Whether its frames reach back to where this begins.
    fn covers(&self, begun: &Begun) -> bool {
        begun.time >= self.begun.time
    }
}

/// What a room's agents did and do, as its rows and its end draw it.
#[derive(Default)]
pub(crate) struct Telling {
    pub(crate) stamp: u64,
    begins: Begins,
    answers: BTreeMap<String, Answer>,
    reading: Reread<Vec<(String, Answer)>>,
    lives: BTreeMap<u64, Live>,
    holding: Reread<Vec<Standing>>,
    again: BTreeSet<u64>,
}

/// What led to one message of an agent's: the steps, what they made that the message does not name
/// itself, and how long it all took (ms).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Led {
    pub(crate) agent: u64,
    pub(crate) conversation: u64,
    pub(crate) steps: Vec<Step>,
    pub(crate) made: Vec<String>,
    pub(crate) took: Option<u64>,
}

/// What an agent at work here has done since it was asked, or since it last posted.
pub(crate) struct Now {
    pub(crate) led: Led,
    pub(crate) since: u64,
    pub(crate) watched: bool,
}

/// A post whose steps are to be read.
struct Wanted {
    message: String,
    conversation: u64,
    begun: Begun,
}

enum Next {
    Since(Since),
    From(u64),
}

impl Telling {
    fn moved(&mut self) {
        self.stamp = fresh_stamp();
    }

    /// Lets go of the conversations no longer at work, keeping what they told of their posts.
    fn let_go(&mut self, working: &BTreeMap<u64, u64>) -> bool {
        let lives = std::mem::take(&mut self.lives).into_iter();
        let (at_work, over): (BTreeMap<u64, Live>, BTreeMap<u64, Live>) =
            lives.partition(|(conversation, _)| working.contains_key(conversation));
        self.lives = at_work;
        let moved = !over.is_empty();
        for (conversation, live) in over {
            self.put_away(conversation, live);
        }
        moved
    }

    fn put_away(&mut self, conversation: u64, live: Live) {
        let posted = live.stories().into_iter().flat_map(Stories::posted);
        let listed = posted.filter(|message| self.begins.posts.contains_key(*message));
        let told: Vec<(String, Answer)> = (listed.chain(&live.writes))
            .filter_map(|message| {
                Some((message.clone(), self.come_to(conversation, &live, message)?))
            })
            .collect();
        self.answers.extend(told);
        let kept = self.answers.values_mut();
        for answer in kept.filter(|answer| answer.conversation == conversation) {
            if let Some(stories) = live.stories() {
                stories.end(&mut answer.steps);
            }
            if !story::are_over(&answer.steps) {
                answer.begun = None;
            }
        }
    }

    /// What a conversation that rests was last known to have done for `message`.
    fn come_to(&self, conversation: u64, live: &Live, message: &str) -> Option<Answer> {
        let stories = live.stories()?;
        let listed = self.begins.posts.get(message);
        let begun = listed.or_else(|| self.begins.now(live.agent))?;
        if !live.covers(begun) {
            return None;
        }
        let is_told = stories.has_posted(message);
        let led = begun.led(stories, is_told.then_some(message))?;
        Some(Answer {
            begun: listed.filter(|_| is_told).cloned(),
            conversation,
            steps: led.steps,
            until: led.until,
        })
    }

    fn writes(&mut self, writing: BTreeMap<u64, String>) -> bool {
        let mut moved = false;
        for (conversation, message) in writing {
            let Some(live) = self.lives.get_mut(&conversation) else {
                continue;
            };
            if live.writes.as_ref() != Some(&message) {
                live.writes = Some(message);
                moved = true;
            }
        }
        moved
    }

    fn next(&self, conversation: u64) -> Option<Next> {
        let live = self.lives.get(&conversation)?;
        let folded = live.stories().map_or(0, |stories| stories.next);
        Some(match folded {
            0 => Next::Since(live.begun.since.clone()),
            next => Next::From(next),
        })
    }

    /// Whether the steps of `message`, posted by `conversation`, are known or on their way.
    fn knows(&self, message: &str, conversation: u64, begun: &Begun) -> bool {
        let kept = self.answers.get(message);
        let on_its_way = (self.lives.get(&conversation))
            .is_some_and(|live| live.covers(begun) && !live.is_refused());
        on_its_way || kept.is_some_and(|answer| answer.begun.as_ref() == Some(begun))
    }

    fn led(&self, row: &MsgRow) -> Option<Led> {
        let agent = row.author.account()?;
        let message = row.message_id.as_str();
        let is_written = row.seq == 0;
        let begun = match is_written {
            true => (self.begins.posts.get(message)).or_else(|| self.begins.now(agent)),
            false => self.begins.posts.get(message),
        }?;
        let told = self.lives.iter().find_map(|(&conversation, live)| {
            let covering = live.stories().filter(|_| live.covers(begun))?;
            let led = begun.led(covering, Some(message))?;
            Some((conversation, led.steps, led.until))
        });
        let kept = || {
            let answer = self.answers.get(message)?;
            let mut steps = answer.steps.clone();
            let live = self.lives.get(&answer.conversation);
            if let Some(stories) = live.and_then(Live::stories) {
                stories.end(&mut steps);
            }
            Some((answer.conversation, steps, answer.until))
        };
        let being_written = || {
            let mut lives = self.lives.iter();
            let (&conversation, live) =
                lives.find(|(_, live)| live.writes.as_deref() == Some(message))?;
            let done = match &live.read {
                Read::Refused => return None,
                Read::Asking => None,
                Read::Told(stories) => begun.led(stories, None),
            };
            let done = done.map(|led| (led.steps, led.until));
            let (steps, until) = done.unwrap_or_default();
            Some((conversation, steps, until))
        };
        let (conversation, steps, until) = told.or_else(kept).or_else(being_written)?;
        if !is_written && story::taken(&steps) == 0 {
            return None;
        }
        let until = match is_written {
            true => until,
            false => row.time,
        };
        let named = named(row);
        let made = story::made(&steps).into_iter();
        Some(Led {
            agent,
            conversation,
            made: made.filter(|link| !named.contains(link)).collect(),
            steps,
            took: Some(until.saturating_sub(begun.time)),
        })
    }
}

fn named(row: &MsgRow) -> BTreeSet<&String> {
    let spans = every_block(&row.blocks).flat_map(Block::spans);
    let marks = spans.flat_map(|span| &span.marks);
    marks
        .filter_map(|mark| match mark {
            Marked::Link(link) => Some(link),
            _ => None,
        })
        .collect()
}

/// Whether this mark's work is told as a story: one here, and not a message its agent holds while
/// its turn runs elsewhere.
fn is_told(work: &Work) -> bool {
    work.at.thread().is_none() && work.state != ActivityState::Held
}

impl Conversation {
    pub(crate) fn settle_story(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &mut self.room else { return };
        if !self.tells {
            room.telling = Telling::default();
            return;
        }
        let begins = self.begins();
        let telling = &mut room_of(self).telling;
        if telling.begins != begins {
            telling.begins = begins;
            telling.moved();
            cx.notify();
        }
        self.follow_work(cx);
        self.read_what_led(cx);
        self.follow_holding(cx);
    }

    fn begins(&self) -> Begins {
        let names = self.names();
        let working = self.work().get();
        let works = working.marks();
        let is_agent = |row: &MsgRow, account: &u64| {
            let at_work = works.iter().any(|work| work.agent == *account);
            at_work || crate::message::agent(names, &row.author)
        };
        let shown = self.shown(Pane::Timeline);
        let listed = shown.rows().filter(|row| row.seq != 0);
        Begins::of(listed.map(|row| {
            let account = row.author.account();
            (row, account.filter(|account| is_agent(row, account)))
        }))
    }

    fn told_here(&self) -> Vec<Work> {
        let working = self.work().get();
        let told = working.marks().iter();
        let told = told.filter(|work| self.tells && is_told(work));
        told.cloned().collect()
    }

    fn follow_work(&mut self, cx: &mut Context<Self>) {
        let working: BTreeMap<u64, u64> = (self.told_here().iter())
            .map(|work| (work.conversation, work.agent))
            .collect();
        let writing: BTreeMap<u64, String> = (self.room.iter())
            .flat_map(|room| room.writing())
            .map(|(conversation, message)| (conversation, message.to_owned()))
            .collect();
        let telling = &mut room_of(self).telling;
        let mut moved = telling.let_go(&working);
        let starting: Vec<(u64, u64, Begun)> = (working.iter())
            .filter(|&(conversation, _)| !telling.lives.contains_key(conversation))
            .filter_map(|(&conversation, &agent)| {
                Some((conversation, agent, telling.begins.now(agent)?.clone()))
            })
            .collect();
        for (conversation, agent, begun) in starting {
            let live = Live {
                agent,
                begun,
                read: Read::Asking,
                moved_on: false,
                writes: None,
                _heard: self.hear_work(conversation, cx),
            };
            room_of(self).telling.lives.insert(conversation, live);
            moved = true;
        }
        let telling = &mut room_of(self).telling;
        moved |= telling.writes(writing);
        if moved {
            telling.moved();
            cx.notify();
        }
    }

    fn hear_work(&self, conversation: u64, cx: &mut Context<Self>) -> Task<()> {
        let page = screenful(cx) as u64;
        cx.keep(
            move |chat: &mut Self, reading| {
                let next = room_of(chat).telling.next(conversation);
                read_on(reading.host(), conversation, next, page)
            },
            move |chat, gists, cx| chat.work_told(conversation, gists, cx),
        )
    }

    fn work_told(
        &mut self,
        conversation: u64,
        gists: Result<Vec<Gist>, Error>,
        cx: &mut Context<Self>,
    ) {
        let telling = &mut room_of(self).telling;
        let Some(live) = telling.lives.get_mut(&conversation) else {
            return;
        };
        match (gists, &mut live.read) {
            (Ok(gists), Read::Told(_)) if gists.is_empty() => return,
            (Ok(gists), Read::Told(stories)) => {
                stories.fold(&gists);
                live.moved_on = true;
            }
            (Ok(gists), read) => *read = Read::Told(Stories::of(&gists)),
            (Err(refusal), read) => {
                cx.log_refused("what an agent does here", &refusal);
                if matches!(read, Read::Asking) {
                    *read = Read::Refused;
                }
            }
        }
        telling.moved();
        cx.notify();
    }

    fn unread_answers(&self) -> Vec<Wanted> {
        let Some((room, facts)) = self.room.as_ref().zip(self.origins.facts.ready()) else {
            return Vec::new();
        };
        let telling = &room.telling;
        let shown = self.shown(Pane::Timeline);
        let mut wanted: Vec<Wanted> = (shown.rows())
            .filter_map(|row| {
                let begun = telling.begins.posts.get(&row.message_id)?;
                let conversation = facts.post(row)?.conversation;
                let known = telling.knows(&row.message_id, conversation, begun);
                (!known).then(|| Wanted {
                    message: row.message_id.clone(),
                    conversation,
                    begun: begun.clone(),
                })
            })
            .collect();
        wanted.reverse();
        wanted
    }

    fn read_what_led(&mut self, cx: &mut Context<Self>) {
        let reading = &room_of(self).telling.reading;
        let refused = reading.failed().is_some() || reading.refused().is_some();
        if refused || self.unread_answers().is_empty() {
            return;
        }
        let page = screenful(cx) as u64;
        cx.reread_then(
            self,
            |chat| &mut room_of(chat).telling.reading,
            move |chat, reading| answers(reading.host(), chat.unread_answers(), page),
            Self::read_what_led,
            Self::what_led_landed,
        );
    }

    fn what_led_landed(&mut self, cx: &mut Context<Self>) {
        let telling = &mut room_of(self).telling;
        let refusal = telling.reading.failed().or(telling.reading.refused());
        if let Some(refusal) = refusal {
            cx.log_refused("what led to the posts here", refusal);
        }
        let read = telling.reading.ready_mut().map(std::mem::take);
        telling.answers.extend(read.into_iter().flatten());
        telling.reading.rest();
        telling.moved();
        cx.notify();
    }

    fn follow_holding(&mut self, cx: &mut Context<Self>) {
        let waiting: Vec<u64> = (self.told_here().iter())
            .filter(|work| work.state == ActivityState::Waiting)
            .map(|work| work.conversation)
            .collect();
        if waiting.is_empty() {
            room_of(self).telling.holding = Reread::default();
            return;
        }
        let page = PageRequest::first(waiting.len() as u64);
        cx.stand(
            self,
            |chat| &mut room_of(chat).telling.holding,
            agents_trait::ask::Standing {
                of: Which::These(waiting),
                page,
            },
            |page| page.items.iter().filter_map(Open::read).collect(),
            |_, _| {},
        );
    }

    /// What each conversation waiting here waits for.
    pub(crate) fn holds_here(&self) -> impl Iterator<Item = (u64, Hold)> {
        let held = self.room.iter();
        let held = held.filter_map(|room| room.telling.holding.ready());
        held.flatten()
            .filter_map(|row| Some((row.conversation, Hold::by(row.waits_on.as_ref()?))))
    }

    pub(crate) fn led(&self, row: &MsgRow) -> Option<Led> {
        let room = self.room.as_ref().filter(|_| self.tells)?;
        room.telling.led(row)
    }

    /// What this work has come to, told at the timeline's end: none where it stands as a chip, one
    /// elsewhere or one whose frames are not told.
    pub(crate) fn now(&self, pane: Pane, work: &Work) -> Option<Now> {
        let here = self.tells && pane == Pane::Timeline && is_told(work);
        let telling = &self.room.as_ref().filter(|_| here)?.telling;
        let live = telling.lives.get(&work.conversation)?;
        let begun = telling.begins.now(work.agent)?;
        let done = match &live.read {
            Read::Refused => return None,
            Read::Asking => None,
            Read::Told(stories) => begun.led(stories, None),
        };
        let took = (done.as_ref()).map(|led| led.until.saturating_sub(begun.time));
        Some(Now {
            led: Led {
                agent: work.agent,
                conversation: work.conversation,
                steps: done.map_or_else(Vec::new, |led| led.steps),
                made: Vec::new(),
                took,
            },
            since: begun.time,
            watched: live.moved_on,
        })
    }

    /// Whether this work is told by the answer it writes, until that is written to its end: nothing
    /// stands for it at the pane's end meanwhile. The room may list the message before the marks say
    /// that it is written, since a node answers each program's questions apart.
    pub(crate) fn told_by_its_answer(&self, pane: Pane, work: &Work) -> bool {
        let is_written = || {
            let forming = self.forming(pane);
            forming.iter().any(|one| one.is_by(work.conversation))
        };
        let is_listed = || {
            work.state == ActivityState::Answering && self.lists_its_answer(pane, work.conversation)
        };
        self.now(pane, work).is_some() && (is_written() || is_listed())
    }

    pub(crate) fn tries_again(&self, conversation: u64) -> bool {
        let room = self.room.as_ref();
        room.is_some_and(|room| room.telling.again.contains(&conversation))
    }

    pub(crate) fn try_again(&mut self, conversation: u64, cx: &mut Context<Self>) {
        if !room_of(self).telling.again.insert(conversation) {
            return;
        }
        let over = move |chat: &mut Self, _: &mut Context<Self>| {
            if let Some(room) = &mut chat.room {
                room.telling.again.remove(&conversation);
            }
        };
        let retry = agents_trait::act::Retry { conversation };
        self.submit_then(retry, over, over, cx);
        cx.notify();
    }
}

async fn between(
    host: &Host,
    stretches: Vec<Stretch>,
    page: u64,
) -> Result<Vec<(u32, Gist)>, Error> {
    let told = host.query_all_by(page, |page| agents_trait::ask::ToldBetween {
        stretches: stretches.clone(),
        page,
    });
    let told = told.await?;
    let read = told.iter().map(|(nth, gist)| (*nth, gist.read()));
    Ok(read.filter_map(|(nth, gist)| Some((nth, gist?))).collect())
}

async fn read_on(
    host: Host,
    conversation: u64,
    next: Option<Next>,
    page: u64,
) -> Result<Vec<Gist>, Error> {
    match next {
        None => Ok(Vec::new()),
        Some(Next::Since(since)) => {
            let stretch = Stretch {
                conversation,
                since,
                to: None,
            };
            let told = between(&host, vec![stretch], page).await?;
            Ok(told.into_iter().rev().map(|(_, gist)| gist).collect())
        }
        Some(Next::From(from)) => {
            let told = host.query_all_by(page, |page| agents_trait::ask::Told {
                conversation,
                from,
                page,
            });
            Ok(told.await?.iter().filter_map(Open::read).collect())
        }
    }
}

async fn answers(
    host: Host,
    wanted: Vec<Wanted>,
    page: u64,
) -> Result<Vec<(String, Answer)>, Error> {
    let stretches: Vec<Stretch> = (wanted.iter())
        .map(|post| Stretch {
            conversation: post.conversation,
            since: post.begun.since.clone(),
            to: Some(post.message.clone()),
        })
        .collect();
    let mut gists: BTreeMap<u32, Vec<Gist>> = BTreeMap::new();
    for (nth, gist) in between(&host, stretches, page).await? {
        gists.entry(nth).or_default().push(gist);
    }
    let answered = (0u32..).zip(wanted).map(|(nth, post)| {
        let newest_first = gists.remove(&nth).unwrap_or_default();
        let in_order: Vec<Gist> = newest_first.into_iter().rev().collect();
        let stories = Stories::of(&in_order);
        let to_the_post = stories.has_posted(&post.message);
        let led = post
            .begun
            .led(&stories, to_the_post.then_some(post.message.as_str()));
        let (steps, until) = led.map(|led| (led.steps, led.until)).unwrap_or_default();
        let answer = Answer {
            begun: Some(post.begun),
            conversation: post.conversation,
            steps,
            until,
        };
        (post.message, answer)
    });
    Ok(answered.collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use conversations_contract::Principal;

    fn row(seq: u64, author: u64) -> MsgRow {
        MsgRow {
            message_id: format!("m{seq}"),
            seq,
            time: seq * 1_000,
            ..MsgRow::by(Principal::Account(author))
        }
    }

    fn begins(rows: &[(u64, u64)], agents: &[u64]) -> Begins {
        let rows: Vec<MsgRow> = rows.iter().map(|&(seq, by)| row(seq, by)).collect();
        Begins::of(rows.iter().map(|row| {
            let by = row.author.account();
            (row, by.filter(|by| agents.contains(by)))
        }))
    }

    fn time(at: u64) -> Begun {
        Begun {
            time: at * 1_000,
            since: Since::Time(at * 1_000),
        }
    }

    fn post(seq: u64) -> Begun {
        Begun {
            time: seq * 1_000,
            since: Since::Post(format!("m{seq}")),
        }
    }

    #[test]
    fn a_post_begins_at_the_first_of_what_it_answers_else_at_the_post_before_it() {
        let begins = begins(&[(1, 7), (2, 7), (3, 8), (4, 8), (5, 7)], &[8]);
        assert_eq!(begins.posts["m3"], time(1), "both were written to it");
        assert_eq!(begins.posts["m4"], post(3), "nobody wrote in between");
        assert_eq!(begins.now(8), Some(&time(5)));
        assert_eq!(begins.now(9), Some(&time(1)), "it has posted nothing yet");
    }

    #[test]
    fn a_post_with_nothing_above_it_is_led_to_by_nothing_known() {
        let begins = begins(&[(1, 8), (2, 8)], &[8]);
        assert_eq!(begins.posts.get("m1"), None);
        assert_eq!(begins.posts["m2"], post(1));
    }

    #[test]
    fn what_another_agent_writes_is_what_the_next_answers() {
        let begins = begins(&[(1, 8), (2, 9), (3, 8)], &[8, 9]);
        assert_eq!(begins.posts["m3"], time(2));
        assert_eq!(begins.posts["m2"], time(1));
    }
}
