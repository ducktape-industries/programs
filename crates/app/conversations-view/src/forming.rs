//! The answers agents are writing in the open room, each drawn as the message it becomes. Its words
//! are heard as they are written (`working_view::Heard`), or told by the `agents` trait's Drafts where nothing is
//! heard. What becomes of it whoever runs the agents alone tells (`Fates`): its row stands until its message
//! takes it, however late that is read, and leaves only once it is said that it becomes none. Words their
//! agent may yet replace (`Draft::may_give_way`) are grey, and what it says next takes their row once
//! it has a word to show, so that the row is never empty between the two.
use std::collections::{BTreeMap, BTreeSet};

use abi::open::Open;
use agents_trait::{ActivityState, Draft, DraftHeld, LiveFeed, LivePost, PostFate, PostHeard};
use conversations_contract::message::code_left_open;
use conversations_contract::{Block, MsgRow, Principal, Span, parse_message};
use view::prelude::*;
use view::stamped::Stamped;
use working_view::{Doing, Heard, Hears};

use crate::message::Unlisted;
use crate::room::room_of;
use crate::{Conversation, Pane, Room};

const MARKS: [(&str, &str); 3] = [("`", "`"), ("**", "**"), ("<@", ">")];

/// The answers of one room, who the chain says is writing one, and what it told of them last. What
/// became no message is kept while it may still be heard, or told by a chain that is behind what is
/// heard, so that it isn't taken up again.
#[derive(Default)]
pub(crate) struct Answers {
    pub(crate) forming: Stamped<Vec<Forming>>,
    pub(crate) writers: BTreeMap<u64, u64>,
    gone: Vec<PostHeard>,
    told: Reread<Told>,
}

/// An answer under way, its row's seq 0 until it is posted.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Forming {
    conversation: u64,
    pub(crate) row: MsgRow,
    /// What its last line said before the newest piece of it came.
    stood: Vec<Span>,
    may_give_way: bool,
    heard: Option<LiveFeed>,
}

/// What the chain says of the answers held as it was asked: what is written of them and of any other,
/// the messages some became, and those that become none.
#[derive(Clone, Debug, Default, PartialEq)]
struct Told {
    drafts: Vec<Draft>,
    posted: Vec<MsgRow>,
    left: Vec<PostHeard>,
}

impl Forming {
    fn begun(conversation: u64, message: String, root: Option<u64>, author: Principal) -> Forming {
        Forming {
            conversation,
            stood: Vec::new(),
            may_give_way: false,
            heard: None,
            row: MsgRow {
                message_id: message,
                thread: root,
                ..MsgRow::by(author)
            },
        }
    }

    /// Puts `more` after the first `kept` bytes of its text.
    fn says(&mut self, kept: usize, more: &str) {
        if !self.row.text.is_char_boundary(kept) {
            return;
        }
        self.row.text.truncate(kept);
        self.row.text.push_str(more);
        let blocks = parse_message(settled(&self.row.text));
        if self.row.blocks != blocks {
            self.stood = what_stood(&self.row.blocks, &blocks);
            self.row.blocks = blocks;
        }
    }

    fn is_written(&self) -> bool {
        self.row.seq == 0
    }

    pub(crate) fn is_by(&self, conversation: u64) -> bool {
        self.conversation == conversation
    }

    fn as_heard(&self) -> PostHeard {
        PostHeard {
            message: self.row.message_id.clone(),
            feed: self.heard.clone(),
        }
    }

    fn holds(&self) -> DraftHeld {
        DraftHeld {
            conversation: self.conversation,
            message: Some(self.row.message_id.clone()),
            bytes: self.row.text.len() as u64,
        }
    }

    /// Whether a draft of it tells what is not held: one heard is ahead of what lands of it.
    fn lacks(&self, draft: &Draft) -> bool {
        let told = draft.from + draft.text.len() as u64;
        let held = self.row.text.len() as u64;
        let is_ahead = self.heard.is_some() && told <= held;
        self.is_written() && !draft.text.is_empty() && !is_ahead
    }

    fn says_something(&self) -> bool {
        !self.is_written() || !settled(&self.row.text).trim().is_empty()
    }

    /// Whether its row is taken by `next`, which the same agent says in the same place.
    fn gives_way_to(&self, next: &Forming) -> bool {
        let is_there = next.is_by(self.conversation) && next.row.thread == self.row.thread;
        self.may_give_way && self.is_written() && is_there
    }

    pub(crate) fn unlisted(&self) -> Unlisted {
        match self.is_written() {
            true => Unlisted::Written {
                stood: self.stood.clone(),
                may_give_way: self.may_give_way,
            },
            false => Unlisted::Posted,
        }
    }
}

/// Puts each answer in the row of the words that give way to it, and says which words those were. One
/// with nothing to show yet takes no row, so the words before it stand until it has.
fn take_rows(forming: &mut Vec<Forming>) -> Vec<Forming> {
    let mut given = Vec::new();
    while let Some((row, at)) = next_to_take_a_row(forming) {
        let one = forming.remove(at);
        given.push(std::mem::replace(&mut forming[row], one));
    }
    given
}

fn next_to_take_a_row(forming: &[Forming]) -> Option<(usize, usize)> {
    let speaks = forming.iter().enumerate().rev();
    let mut speaks = speaks.filter(|(_, one)| one.says_something());
    speaks.find_map(|(at, one)| {
        let row = forming[..at].iter().position(|held| held.gives_way_to(one));
        row.map(|row| (row, at))
    })
}

impl Answers {
    fn at(&self, message: &str) -> Option<usize> {
        let mut forming = self.forming.iter();
        forming.position(|one| one.row.message_id == message)
    }

    /// Lets go of what was heard of `reply` and is not among its posts, said by a model that answers
    /// it no more, and says whether there was any.
    fn let_go_unsaid(&mut self, conversation: u64, reply: u64, posts: &[LivePost]) -> bool {
        let is_unsaid = |one: &Forming| {
            let is_of_it = one.is_by(conversation) && one.is_written();
            let heard = one.heard.as_ref();
            let is_heard_there = heard.is_some_and(|heard| heard.reply == reply);
            let mut said = posts.iter().map(|post| post.message.as_str());
            is_of_it && is_heard_there && !said.any(|said| said == one.row.message_id)
        };
        let any = self.forming.iter().any(is_unsaid);
        if any {
            self.forming.retain(|one| !is_unsaid(one));
        }
        any
    }

    /// Takes up what is new of a post heard at `feed`, and says what that changed.
    fn hear(&mut self, feed: &LiveFeed, post: LivePost, agent: u64) -> Took {
        let mut gone = self.gone.iter();
        if gone.any(|gone| gone.message == post.message && gone.feed.as_ref() == Some(feed)) {
            return Took::default();
        }
        let at = self.at(&post.message);
        let is_new = at.is_none();
        let at = at.unwrap_or_else(|| {
            let author = Principal::Account(agent);
            let root = post.at.thread();
            let one = Forming::begun(feed.conversation, post.message, root, author);
            self.forming.push(one);
            self.forming.len() - 1
        });
        let one = &self.forming[at];
        let more = post.text.get(one.row.text.len()..).unwrap_or_default();
        let is_heard_anew = one.heard.as_ref() != Some(feed);
        let is_news = one.is_written() && (is_heard_anew || !more.is_empty());
        if !is_news {
            return Took::default();
        }
        let took = Took {
            grew: !is_new && !more.is_empty(),
            drew: is_new || !more.is_empty(),
            asks: is_heard_anew,
        };
        let one = &mut self.forming[at];
        if is_heard_anew {
            one.heard = Some(feed.clone());
        }
        if !more.is_empty() {
            one.says(one.row.text.len(), more);
        }
        let given = take_rows(&mut self.forming);
        self.gone.extend(given.into_iter().map(|given| PostHeard {
            message: given.row.message_id,
            feed: Some(feed.clone()),
        }));
        took
    }
}

/// What hearing more of an answer changed: whether its words grew, whether its row is drawn anew, and
/// whether the chain is to say what becomes of it.
#[derive(Clone, Copy, Default)]
struct Took {
    grew: bool,
    drew: bool,
    asks: bool,
}

impl Took {
    fn and(self, other: Took) -> Took {
        Took {
            grew: self.grew || other.grew,
            drew: self.drew || other.drew,
            asks: self.asks || other.asks,
        }
    }
}

impl Room {
    fn has_listed(&self, one: &Forming) -> bool {
        let thread = one.row.thread.map(|root| self.threads.get(root));
        let listed = match &thread {
            Some(thread) => thread.as_ref().map(|thread| &thread.replies),
            None => Some(&self.messages),
        };
        let rows = listed.and_then(|rows| rows.ready());
        let mut rows = rows.into_iter().flat_map(|rows| rows.iter());
        match one.is_written() {
            true => rows.any(|row| row.message_id == one.row.message_id),
            false => rows.next_back().is_some_and(|row| row.seq >= one.row.seq),
        }
    }

    /// The answers held that no pane lists as messages yet.
    pub(crate) fn unlisted(&self) -> impl Iterator<Item = &Forming> {
        let forming = self.answers.forming.iter();
        forming.filter(|one| !self.has_listed(one))
    }

    /// Each conversation writing an answer to the timeline, and that message's id.
    pub(crate) fn writing(&self) -> impl Iterator<Item = (u64, &str)> {
        let here = self.unlisted().filter(|one| one.row.thread.is_none());
        here.filter(|one| one.says_something())
            .map(|one| (one.conversation, one.row.message_id.as_str()))
    }

    /// The conversations whose words here are no message yet and will be one, however far their reply
    /// was heard.
    fn writing_to_the_end(&self) -> impl Iterator<Item = u64> {
        let will_be_one = |one: &&Forming| one.is_written() && !one.may_give_way;
        let written = self.unlisted().filter(will_be_one);
        written
            .filter(|one| one.says_something())
            .map(|one| one.conversation)
    }

    /// Lets go of every answer the room lists, once it is heard no more.
    fn let_go_listed(&mut self, heard: &Heard) {
        let is_heard = |feed: Option<&LiveFeed>| {
            feed.is_some_and(|feed| heard.feed(feed.conversation) == Some(feed))
        };
        let gone = &mut self.answers.gone;
        gone.retain(|gone| is_heard(gone.feed.as_ref()));
        let listed: BTreeSet<String> = (self.answers.forming.iter())
            .filter(|one| !is_heard(one.heard.as_ref()) && self.has_listed(one))
            .map(|one| one.row.message_id.clone())
            .collect();
        if !listed.is_empty() {
            let forming = &mut self.answers.forming;
            forming.retain(|one| !listed.contains(&one.row.message_id));
        }
    }

    /// Takes in what the chain told, and says what that changed.
    fn take_told(&mut self) -> Took {
        let here = crate::place::address(&self.id);
        let Answers {
            forming,
            writers,
            gone,
            told,
        } = &mut self.answers;
        let Some(told) = told.ready() else {
            return Took::default();
        };
        let mut took = Took::default();
        for draft in &told.drafts {
            let mut held = forming.iter();
            let at = held.position(|one| one.row.message_id == draft.message);
            let at = match at {
                Some(at) => at,
                None => {
                    let mut held = forming.iter();
                    let held = held.find(|one| one.is_by(draft.conversation));
                    let writer = writers.get(&draft.conversation).copied();
                    let author = (writer.map(Principal::Account))
                        .or_else(|| held.map(|one| one.row.author.clone()));
                    let stands_here = draft.at.threaded(None) == here;
                    let gave_way =
                        draft.may_give_way && gone.iter().any(|gone| gone.message == draft.message);
                    let Some(author) = author.filter(|_| stands_here && !gave_way) else {
                        continue;
                    };
                    let message = draft.message.clone();
                    let root = draft.at.thread();
                    forming.push(Forming::begun(draft.conversation, message, root, author));
                    forming.len() - 1
                }
            };
            if forming[at].may_give_way != draft.may_give_way {
                forming[at].may_give_way = draft.may_give_way;
                took.drew = true;
            }
            if !forming[at].lacks(draft) {
                continue;
            }
            let is_new = forming[at].row.text.is_empty();
            let kept = usize::try_from(draft.from).unwrap_or(usize::MAX);
            forming[at].says(kept, &draft.text);
            took.drew = true;
            took.grew |= !is_new;
        }
        for row in &told.posted {
            let mut held = forming.iter();
            let at = held.position(|one| one.row.message_id == row.message_id && one.row != *row);
            if let Some(at) = at {
                forming[at].row = row.clone();
                took.drew = true;
            }
        }
        if took.drew {
            take_rows(forming);
        }
        let is_left = |one: &Forming| one.is_written() && told.left.contains(&one.as_heard());
        let is_awaited = |one: &Forming| !one.says_something() && !is_left(one);
        let gives_way_later = |one: &Forming| {
            let mut awaited = forming.iter().filter(|next| is_awaited(next));
            awaited.any(|next| one.gives_way_to(next))
        };
        let leaves: Vec<String> = (forming.iter())
            .filter(|one| is_left(one) && !gives_way_later(one))
            .map(|one| one.row.message_id.clone())
            .collect();
        if !leaves.is_empty() {
            forming.retain(|one| !leaves.contains(&one.row.message_id));
            took.drew = true;
        }
        let new = told.left.iter().filter(|left| !gone.contains(left));
        let new: Vec<PostHeard> = new.cloned().collect();
        gone.extend(new);
        took
    }
}

impl Hears for Conversation {
    fn replies_heard(&mut self) -> &mut Heard {
        &mut self.heard
    }

    fn went_on(&mut self, conversation: u64, cx: &mut Context<Self>) {
        self.take_up_heard(conversation, cx);
        self.tell_heard(cx);
    }

    fn went_silent(&mut self, cx: &mut Context<Self>) {
        self.tell_heard(cx);
    }
}

impl Conversation {
    fn tell_heard(&self, cx: &mut Context<Self>) {
        let mut heard = self.heard.being_said();
        let written = self.room.iter().flat_map(Room::writing_to_the_end);
        heard.extend(written.map(|conversation| (conversation, Doing::Writing)));
        self.work().update(cx, |work, cx| work.hears(heard, cx));
    }

    /// Hears the replies of everyone at work here, and asks what becomes of the answers held. Only a
    /// reply still being said is taken up: what is left of one said no more is the chain's to tell.
    pub(crate) fn follow_forming(&mut self, cx: &mut Context<Self>) {
        let at_work: BTreeSet<u64> = (self.work().get().marks().iter())
            .map(|work| work.conversation)
            .collect();
        working_view::hear(self, at_work, cx);
        for conversation in self.heard.being_said().into_keys() {
            self.take_up_heard(conversation, cx);
        }
        self.tell_heard(cx);
        let writers = writers(self);
        let Some(room) = &mut self.room else { return };
        if room.answers.writers == writers {
            return;
        }
        room.answers.writers = writers;
        self.read_forming(cx);
    }

    fn agent_of(&self, conversation: u64) -> Option<u64> {
        let working = self.work().get();
        let mut marks = working.marks().iter();
        let mark = marks.find(|work| work.conversation == conversation);
        mark.map(|work| work.agent)
    }

    /// Takes up what is new of the posts heard of one conversation.
    fn take_up_heard(&mut self, conversation: u64, cx: &mut Context<Self>) {
        let agent = self.agent_of(conversation);
        let heard = &self.heard;
        let heard = heard.feed(conversation).zip(heard.reply(conversation));
        let (Some(agent), Some((feed, reply)), Some(room)) = (agent, heard, &mut self.room) else {
            return;
        };
        let here = crate::place::address(&room.id);
        let posts: Vec<LivePost> = reply.posts().collect();
        let mut took = Took {
            drew: (room.answers).let_go_unsaid(conversation, reply.number, &posts),
            ..Took::default()
        };
        for post in posts {
            let stands_here = post.at.threaded(None) == here;
            if stands_here {
                took = took.and(room.answers.hear(feed, post, agent));
            }
        }
        self.took(took, cx);
        if took.asks {
            self.read_forming(cx);
        }
    }

    fn took(&mut self, took: Took, cx: &mut Context<Self>) {
        if took.drew {
            self.hold_forming_open();
            self.tell_heard(cx);
            cx.notify();
        }
        let is_felt = took.grew && self.feels_writing && self.reads.visible;
        if is_felt {
            cx.haptic(Haptic::Murmur);
        }
    }

    fn read_forming(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |chat| &mut room_of(chat).answers.told,
            |chat, reading| {
                if let Some(room) = &mut chat.room {
                    room.let_go_listed(&chat.heard);
                }
                let room = room_of(chat);
                let held = room.answers.forming.iter().filter(|one| one.is_written());
                let held = held.cloned().collect();
                tell(reading.host(), room.answers.writers.clone(), held)
            },
            Self::read_forming,
            Self::take_told,
        );
    }

    fn take_told(&mut self, cx: &mut Context<Self>) {
        let Some(room) = &mut self.room else { return };
        let took = room.take_told();
        self.took(took, cx);
    }

    fn hold_forming_open(&mut self) {
        let written: Vec<(Pane, String)> = (self.room.as_ref().into_iter())
            .flat_map(Room::unlisted)
            .filter(|one| one.is_written())
            .map(|one| {
                let pane = one.row.thread.map_or(Pane::Timeline, Pane::Thread);
                (pane, one.row.message_id.clone())
            })
            .collect();
        let room = self.room_id();
        for (pane, id) in written {
            self.folds.stays_as_written(&room, pane, &id);
        }
    }

    pub(crate) fn forming(&self, pane: Pane) -> Vec<&Forming> {
        let Some(room) = self.room.as_ref().filter(|room| self.at_newest(room, pane)) else {
            return Vec::new();
        };
        (room.unlisted())
            .filter(|one| one.row.thread == pane.root())
            .filter(|one| one.says_something())
            .collect()
    }

    /// Whether the pane lists the answer this conversation was last heard to write.
    pub(crate) fn lists_its_answer(&self, pane: Pane, conversation: u64) -> bool {
        let heard = self.heard.feed(conversation);
        self.room.as_ref().is_some_and(|room| {
            let mut answers = room.answers.forming.iter();
            answers.any(|one| {
                let is_here = one.is_by(conversation) && one.row.thread == pane.root();
                is_here && one.heard.as_ref() == heard && room.has_listed(one)
            })
        })
    }

    fn at_newest(&self, room: &Room, pane: Pane) -> bool {
        match pane {
            Pane::Timeline => !room.landed && room.filter.is_none() && self.inline_post().is_none(),
            Pane::Thread(root) => (room.threads.get(root)).is_some_and(|thread| !thread.has_newer),
        }
    }
}

fn writers(chat: &Conversation) -> BTreeMap<u64, u64> {
    (chat.work().get().marks().iter())
        .filter(|work| work.state == ActivityState::Answering)
        .map(|work| (work.conversation, work.agent))
        .collect()
}

/// Asks the chain what it has of the answers `held` and of what `writers` write. Each program's answers
/// come by themselves, so conversations having no message of an answer never says that there is none.
async fn tell(host: Host, writers: BTreeMap<u64, u64>, held: Vec<Forming>) -> Result<Told, Error> {
    let mut asked: BTreeMap<u64, DraftHeld> = (writers.into_keys())
        .map(|conversation| {
            let nothing = DraftHeld {
                conversation,
                message: None,
                bytes: 0,
            };
            (conversation, nothing)
        })
        .collect();
    asked.extend(held.iter().map(|one| (one.conversation, one.holds())));
    let mut told = Told::default();
    if asked.is_empty() {
        return Ok(told);
    }
    let posts: Vec<PostHeard> = held.iter().map(Forming::as_heard).collect();
    let fates = match posts.is_empty() {
        true => Vec::new(),
        false => {
            let posts = posts.clone();
            host.query(agents_trait::ask::Fates { posts }).await?
        }
    };
    let drafts = agents_trait::ask::Drafts {
        held: asked.into_values().collect(),
    };
    let drafts = host.query(drafts).await?;
    told.drafts = drafts.iter().filter_map(Open::read).collect();
    for (post, fate) in posts.into_iter().zip(fates) {
        let mut drafts = told.drafts.iter();
        if drafts.any(|draft| draft.message == post.message) {
            continue;
        }
        match fate {
            PostFate::Posted => {
                let message_id = post.message;
                let posted = conversations_contract::ask::MessageById { message_id };
                told.posted.extend(host.query(posted).await?);
            }
            PostFate::Failed | PostFate::Withdrawn | PostFate::BrokeOff => told.left.push(post),
            PostFate::Forms | PostFate::Other(_) => {}
        }
    }
    Ok(told)
}

/// What the last line of `now` said in `held`: nothing where it is a line of its own by now.
fn what_stood(held: &[Block], now: &[Block]) -> Vec<Span> {
    let goes_on = held.len() == now.len();
    match held.last().zip(now.last()).filter(|_| goes_on) {
        Some((Block::Paragraph(held), Block::Paragraph(now))) => {
            let item = |spans| conversations_contract::list_item(spans).map(|(_, item)| item);
            match item(now) {
                Some(_) => item(held).unwrap_or_default(),
                None => held.clone(),
            }
        }
        Some((Block::Details { blocks: held, .. }, Block::Details { blocks: now, .. })) => {
            what_stood(held, now)
        }
        _ => Vec::new(),
    }
}

fn settled(text: &str) -> &str {
    if let Some(opens) = code_left_open(text) {
        let code = text[opens..].split_once('\n').map_or("", |(_, code)| code);
        return match code.trim().is_empty() {
            true => &text[..opens],
            false => text,
        };
    }
    let mut at = text.rfind('\n').map_or(0, |end| end + 1);
    while let Some((opens, closes)) = next_mark(&text[at..]) {
        match closes {
            Some(closes) => at += closes,
            None => return &text[..at + opens],
        }
    }
    text
}

fn next_mark(rest: &str) -> Option<(usize, Option<usize>)> {
    let marks = MARKS.iter().filter_map(|(opens, closes)| {
        let from = rest.find(opens)?;
        let inside = from + opens.len();
        let end = rest[inside..].find(closes);
        Some((from, end.map(|end| inside + end + closes.len())))
    });
    let link = rest.find('[').map(|from| (from, link_end(rest, from)));
    marks.chain(link).min_by_key(|(from, _)| *from)
}

fn link_end(rest: &str, from: usize) -> Option<usize> {
    let named = from + rest[from..].find(']')? + 1;
    let after = &rest[named..];
    match after.starts_with('(') {
        true => after.find(')').map(|end| named + end + 1),
        false => (!after.is_empty()).then_some(named),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_waits_until_it_closes_and_plain_text_never_does() {
        assert_eq!(settled("plain words so f"), "plain words so f");
        assert_eq!(settled("it is **very go"), "it is ");
        assert_eq!(
            settled("it is **very good** and"),
            "it is **very good** and"
        );
        assert_eq!(settled("run `cargo te"), "run ");
        assert_eq!(settled("ask <@2"), "ask ");
        assert_eq!(settled("see [the page](duck://duck"), "see ");
        assert_eq!(
            settled("see [the page](duck://duck/1) n"),
            "see [the page](duck://duck/1) n"
        );
        assert_eq!(settled("rows[0] is"), "rows[0] is");
        assert_eq!(settled("a **line\nand the next"), "a **line\nand the next");
        assert_eq!(settled("```\nlet a = `b"), "```\nlet a = `b");
        assert_eq!(settled("so:\n```rust"), "so:\n");
        assert_eq!(settled("so:\n```rust\n"), "so:\n");
        assert_eq!(settled("````\n```\n`b"), "````\n```\n`b");
        assert_eq!(settled("```ls```\nrun `it"), "```ls```\nrun ");
    }

    #[test]
    fn an_answer_goes_on_from_the_text_held() {
        let author = Principal::Account(8);
        let mut answer = Forming::begun(41, "harness-41-toolu_p".into(), None, author);
        answer.says(0, "Two words ");
        answer.says(10, "then more");
        assert_eq!(answer.row.text, "Two words then more");
        assert_eq!(answer.stood, [Span::plain("Two words")]);
        answer.says(19, "\n\nBelow");
        assert_eq!(answer.row.blocks.len(), 2);
        assert!(answer.stood.is_empty(), "a line of its own");
        answer.says(26, "\n\n- one\n- two th");
        answer.says(42, "ree");
        assert_eq!(answer.stood, [Span::plain("two th")], "an item");
        answer.says(0, "<details>\nIn a fold");
        answer.says(19, " it goes on");
        assert_eq!(answer.stood, [Span::plain("In a fold")]);
        answer.says(0, "Anew");
        assert_eq!(answer.row.text, "Anew");
    }
}
