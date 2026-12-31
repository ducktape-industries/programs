//! An op a message proposes: the `application/vnd.ducktape.op+json` file it carries, `{program, op,
//! why}` (with `role`, sent as the validators' vote for that role), read by its program's schema and
//! told in its own words. Approve sends it as the reader, Decline declines; each answers in the thread.
use std::collections::BTreeMap;
use view::sentence;

use borsh_json::Interface;
use conversations_contract::Principal;
use conversations_contract::message::{Attachment, Mark};
use conversations_contract::reread::RowsHeld;
use conversations_contract::{Block, MsgRow};
use serde::Deserialize;
use view::methods::{Call, Description, Field, NamedSubmit, ProgramDescribe, Submitted, Value};
use view::prelude::*;
use view::{Ended, Host};

use crate::attach::{FileKey, Unread};
use crate::compose::Sent;
use crate::composer::{Send, Target};
use crate::message::ChatMessage;
use crate::{Conversation, Pane, queries, words};

pub(crate) const OP_FILE: &str = "application/vnd.ducktape.op+json";

#[derive(Deserialize)]
struct Proposed {
    #[serde(default)]
    program: Option<String>,
    op: serde_json::Value,
    #[serde(default)]
    role: Option<String>,
    #[serde(default)]
    why: String,
}

/// What a proposal file reads as.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Read {
    /// the file, its program's schema or its words are being read
    Reading,
    /// the op's program, the role whose vote carries it, what Approve sends to which target and
    /// whether that is a vote for a role's op, its program's words and the proposer's reason
    Op {
        program: String,
        role: Option<String>,
        target: String,
        bytes: Vec<u8>,
        votes: bool,
        said: Description,
        why: String,
    },
    /// why the file is no op its program reads
    Unread(String),
}

/// The reader's own answer to a proposal, from the press until a read of its thread holds it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mine {
    /// nothing pressed
    #[default]
    Unpressed,
    /// the host is signing and sending the op
    Sending,
    /// the op never ran and may be sent again: the host refused it, or no block took it
    Unsent(String),
    /// the outcome's reply is being posted
    Posting(String),
    /// the outcome's reply landed and no read of the thread holds it yet
    Posted(String),
    /// the outcome's reply was refused, and why
    Unposted { said: String, why: String },
}

/// Who answered one proposal: its thread's last read, the read out now, and the reader's answer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Answering {
    read_at: Option<u64>,
    reading: Option<u64>,
    answered: Option<Vec<(u64, String)>>,
    refused: Option<String>,
    mine: Mine,
}

/// What the reader may press on a proposal's card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Offer {
    /// nothing: the reader is not asked, has answered, or who answered is not read yet
    Nothing,
    /// Approve and Decline, Approve busy while it is sending
    Open { sending: bool },
    /// the op went and its outcome's reply was refused: post it again
    Post,
}

/// A proposal's card as the reader sees it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Card {
    pub(crate) read: Read,
    pub(crate) answered: Vec<(u64, String)>,
    pub(crate) problem: Option<String>,
    pub(crate) unposted: Option<String>,
    pub(crate) offer: Offer,
}

/// The parts of a card its thread and the reader's answer decide.
#[derive(Debug, PartialEq, Eq)]
struct Answered {
    lines: Vec<(u64, String)>,
    problem: Option<String>,
    unposted: Option<String>,
    offer: Offer,
}

#[derive(Default)]
pub(crate) struct Proposals {
    read: BTreeMap<FileKey, Read>,
    read_in: sentence::Spoken,
    answering: BTreeMap<(String, u64), Answering>,
}

pub(crate) fn proposed(blocks: &[Block]) -> Option<&Attachment> {
    conversations_contract::every_block(blocks).find_map(|block| match block {
        Block::Attachment(file) if file.content_type == OP_FILE => Some(file),
        _ => None,
    })
}

fn addressed(blocks: &[Block]) -> Vec<u64> {
    let mentioned = (conversations_contract::every_block(blocks).flat_map(Block::spans))
        .flat_map(|span| &span.marks)
        .filter_map(|mark| match mark {
            Mark::Mention(Principal::Account(account)) => Some(*account),
            _ => None,
        });
    let mut accounts: Vec<u64> = Vec::new();
    for account in mentioned {
        if !accounts.contains(&account) {
            accounts.push(account);
        }
    }
    accounts
}

fn outcome(row: &MsgRow) -> Option<(u64, String)> {
    let Principal::Account(author) = &row.author else {
        return None;
    };
    if row.deleted {
        return None;
    }
    let first = conversations_contract::first_line(&row.blocks);
    let line = first.trim();
    words::is_outcome(line).then(|| (*author, line.to_owned()))
}

fn answered(answering: &Answering, addressees: &[u64], asker: Option<u64>) -> Answered {
    let mine = match &answering.mine {
        Mine::Posting(said) | Mine::Posted(said) => asker.map(|me| (me, said.clone())),
        _ => None,
    };
    let mut lines: Vec<(u64, String)> = Vec::new();
    for (by, line) in answering.answered.iter().flatten().cloned().chain(mine) {
        let theirs = addressees.contains(&by);
        let first = lines.iter().all(|(kept, _)| *kept != by);
        let kept = theirs && first;
        if kept {
            lines.push((by, line));
        }
    }
    let asked = asker.filter(|me| addressees.contains(me));
    let answered_by_me = asked.is_some_and(|me| lines.iter().any(|(by, _)| *by == me));
    let known = answering.answered.is_some();
    let offer = match (asked, answered_by_me, &answering.mine) {
        (None, _, _) | (Some(_), true, _) => Offer::Nothing,
        (Some(_), false, Mine::Sending) => Offer::Open { sending: true },
        (Some(_), false, Mine::Unposted { .. }) => Offer::Post,
        (Some(_), false, Mine::Posting(_) | Mine::Posted(_)) => Offer::Nothing,
        (Some(_), false, Mine::Unpressed | Mine::Unsent(_)) if known => {
            Offer::Open { sending: false }
        }
        (Some(_), false, Mine::Unpressed | Mine::Unsent(_)) => Offer::Nothing,
    };
    let problem = match &answering.mine {
        Mine::Unsent(why) => Some(why.clone()),
        _ => answering
            .refused
            .as_ref()
            .map(|why| words::answers_unread(why)),
    };
    let unposted = match &answering.mine {
        Mine::Unposted { said, why } if !answered_by_me => Some(words::outcome_unposted(said, why)),
        _ => None,
    };
    Answered {
        lines,
        problem,
        unposted,
        offer,
    }
}

impl Conversation {
    fn proposes_here(&self) -> bool {
        self.unsealed(&self.room_id())
    }

    pub(crate) fn proposal(&self, message: &ChatMessage) -> Option<Card> {
        let stands = !message.deleted && !message.pending;
        let root = message.thread.is_none() && message.seq > 0;
        let live_root = stands && root && self.proposes_here();
        if !live_root {
            return None;
        }
        self.card(message.seq, &message.blocks)
    }

    pub(crate) fn drawn_by_card<'a>(&self, message: &'a ChatMessage) -> Option<&'a Attachment> {
        self.proposal(message).and(proposed(&message.blocks))
    }

    fn card(&self, seq: u64, blocks: &[Block]) -> Option<Card> {
        let file = proposed(blocks)?;
        let key = (file.path.clone(), file.snapshot);
        let unread = self.files().unread(file);
        let read = match (self.proposals.read.get(&key), unread) {
            (Some(read), _) => read.clone(),
            (None, Some(Unread::Absent | Unread::Failed)) => {
                Read::Unread(words::PROPOSAL_ABSENT.to_owned())
            }
            (None, _) => Read::Reading,
        };
        let place = (self.room_id(), seq);
        let none = Answering::default();
        let answering = self.proposals.answering.get(&place).unwrap_or(&none);
        let asker = self.my_account().filter(|_| self.may_write());
        let Answered {
            lines,
            problem,
            unposted,
            offer,
        } = answered(answering, &addressed(blocks), asker);
        Some(Card {
            read,
            answered: lines,
            problem,
            unposted,
            offer,
        })
    }

    fn card_at(&self, pane: Pane, seq: u64) -> Option<Card> {
        let row = self.shown(pane).row(seq)?.clone();
        let live_root = row.thread.is_none() && !row.deleted && self.proposes_here();
        live_root.then(|| self.card(seq, &row.blocks)).flatten()
    }

    fn keep_held_proposals(&mut self) {
        let held = self.room.as_ref().map(|room| room.held());
        let held: std::collections::BTreeSet<FileKey> = (held.iter())
            .flat_map(|held| held.rows())
            .filter_map(|row| proposed(&row.blocks))
            .map(|file| (file.path.clone(), file.snapshot))
            .collect();
        let spoken = sentence::spoken();
        let is_worded = std::mem::replace(&mut self.proposals.read_in, spoken) == spoken;
        let read = &mut self.proposals.read;
        read.retain(|key, _| is_worded && held.contains(key));
    }

    pub(crate) fn settle_proposals(&mut self, cx: &mut Context<Self>) {
        self.keep_held_proposals();
        if !self.proposes_here() {
            return;
        }
        let Some(room) = &self.room else {
            return;
        };
        let channel = room.id.clone();
        let held = room.held();
        let roots = (held.rows()).filter(|row| row.thread.is_none() && row.seq != 0);
        let mut files: BTreeMap<FileKey, Option<String>> = BTreeMap::new();
        let mut threads: Vec<(u64, u64)> = Vec::new();
        for row in roots.filter(|row| !row.deleted) {
            let Some(file) = proposed(&row.blocks) else {
                continue;
            };
            let key = (file.path.clone(), file.snapshot);
            let unread = !self.proposals.read.contains_key(&key);
            let text = self.files().shown(file).map(|shown| shown.text.clone());
            if let Some(text) = text.filter(|_| unread) {
                files.insert(key, text);
            }
            let answering = self.proposals.answering.get(&(channel.clone(), row.seq));
            let idle = answering.is_none_or(|answering| answering.reading.is_none());
            let read_at = answering.and_then(|answering| answering.read_at);
            let moved = idle && read_at != Some(row.reply_count);
            if moved {
                threads.push((row.seq, row.reply_count));
            }
        }
        drop(held);
        for (key, text) in files {
            self.read_proposal(key, text.as_deref(), cx);
        }
        for (seq, replies) in threads {
            self.read_answers(channel.clone(), seq, replies, cx);
        }
    }

    fn read_proposal(&mut self, key: FileKey, text: Option<&str>, cx: &mut Context<Self>) {
        let proposed = text
            .ok_or_else(|| words::PROPOSAL_NOT_TEXT.to_owned())
            .and_then(|text| {
                serde_json::from_str::<Proposed>(text)
                    .map_err(|error| words::proposal_not_json(&error.to_string()))
            });
        let proposed = match proposed {
            Ok(proposed) => proposed,
            Err(why) => {
                self.proposals.read.insert(key, Read::Unread(why));
                cx.notify();
                return;
            }
        };
        self.proposals.read.insert(key.clone(), Read::Reading);
        let host = cx.host();
        let read = async move { Ok::<_, Error>(read_op(&host, proposed).await) };
        cx.land(read, move |chat, read, cx| {
            let read = read.unwrap_or_else(|refusal| Read::Unread(design::sentence(&refusal)));
            chat.proposals.read.insert(key, read);
            cx.notify();
        })
        .detach();
    }

    fn read_answers(&mut self, channel: String, seq: u64, replies: u64, cx: &mut Context<Self>) {
        let place = (channel.clone(), seq);
        let answering = self.proposals.answering.entry(place.clone()).or_default();
        answering.reading = Some(replies);
        let host = cx.host();
        let (viewer, screenful) = (self.viewer(), crate::room::screenful(cx));
        let read = async move {
            let mut answered: Vec<(u64, String)> = Vec::new();
            let mut after = None;
            loop {
                let replies = queries::thread_page(&channel, seq, viewer.clone(), after, screenful);
                let page = queries::once(host.clone(), replies, RowsHeld::default()).await?;
                answered.extend(page.rows.iter().filter_map(outcome));
                match page.next {
                    Some(next) => after = Some(next),
                    None => return Ok::<_, Error>(answered),
                }
            }
        };
        cx.land(read, move |chat, read, cx| {
            let me = chat.my_account();
            let answering = chat.proposals.answering.entry(place).or_default();
            answering.reading = None;
            answering.read_at = Some(replies);
            match read {
                Ok(answered) => {
                    let holds_mine = me.is_some_and(|me| answered.iter().any(|(by, _)| *by == me));
                    let posted = matches!(answering.mine, Mine::Posted(_));
                    let settled = holds_mine && posted;
                    if settled {
                        answering.mine = Mine::Unpressed;
                    }
                    answering.answered = Some(answered);
                    answering.refused = None;
                }
                Err(refusal) => answering.refused = Some(design::sentence(&refusal)),
            }
            cx.notify();
        })
        .detach();
    }

    fn set_mine(&mut self, place: &(String, u64), mine: Mine) {
        let answering = self.proposals.answering.entry(place.clone()).or_default();
        answering.mine = mine;
    }

    pub(crate) fn approve_proposal(&mut self, pane: Pane, seq: u64, cx: &mut Context<Self>) {
        let Some(card) = self.card_at(pane, seq) else {
            return;
        };
        let Read::Op {
            target,
            bytes,
            votes,
            ..
        } = card.read
        else {
            return;
        };
        if card.offer != (Offer::Open { sending: false }) {
            return;
        }
        let place = (self.room_id(), seq);
        self.set_mine(&place, Mine::Sending);
        let vote = votes.then(|| bytes.clone());
        let host = cx.host();
        let ask = host.ask::<NamedSubmit>(Call {
            target: target.clone(),
            body: bytes,
        });
        cx.spawn(async move |this, cx| {
            let answer = ask.await;
            let reply = approval_reply(&host, &target, vote, answer).await;
            let _ = this.update(cx, |chat, cx| match reply {
                Ok(approved) => {
                    if approved.went_through {
                        cx.haptic(Haptic::Done);
                    }
                    chat.post_outcome(place, approved.said, cx);
                }
                Err(mine) => {
                    chat.set_mine(&place, mine);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn decline_proposal(&mut self, pane: Pane, seq: u64, cx: &mut Context<Self>) {
        let open = self.card_at(pane, seq).map(|card| card.offer);
        if open != Some(Offer::Open { sending: false }) {
            return;
        }
        let place = (self.room_id(), seq);
        self.post_outcome(place, words::DECLINED.to_owned(), cx);
    }

    pub(crate) fn post_proposal_outcome(&mut self, pane: Pane, seq: u64, cx: &mut Context<Self>) {
        let offered = self.card_at(pane, seq).map(|card| card.offer);
        if offered != Some(Offer::Post) {
            return;
        }
        let place = (self.room_id(), seq);
        let mine = (self.proposals.answering.get(&place)).map(|answering| answering.mine.clone());
        let Some(Mine::Unposted { said, .. }) = mine else {
            return;
        };
        self.post_outcome(place, said, cx);
    }

    fn post_outcome(&mut self, place: (String, u64), said: String, cx: &mut Context<Self>) {
        self.set_mine(&place, Mine::Posting(said.clone()));
        let target = Target::Post {
            channel: place.0.clone(),
            thread: Some(place.1),
        };
        let send = Send {
            body: said.clone(),
            quote: None,
            to_channel: false,
            over: None,
        };
        let host = cx.host();
        let post = async move {
            let id = host.fresh_id("message").await?;
            let op = crate::composer::op(id, &send, &[], &target)?;
            Ok::<_, Error>(crate::compose::submit(&host, op).await)
        };
        cx.land(post, move |chat, sent, cx| {
            let mine = match sent {
                Ok(Sent::Landed) => Mine::Posted(said),
                Ok(Sent::Refused(why)) => Mine::Unposted { said, why },
                Err(refusal) => Mine::Unposted {
                    said,
                    why: design::sentence(&refusal),
                },
            };
            chat.set_mine(&place, mine);
            cx.notify();
        })
        .detach();
        cx.notify();
    }
}

/// What an approval came to: the words posted for it, and whether what it approved went through.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Approved {
    pub said: String,
    pub went_through: bool,
}

/// How the op a reader approved ended, or, where it never ran and may be approved again, how that
/// leaves their answer: a no of their own on the app's question as it stood.
pub(crate) async fn approval_reply(
    host: &Host,
    target: &str,
    vote: Option<Vec<u8>>,
    answer: Result<Submitted, Error>,
) -> Result<Approved, Mine> {
    let taken = match &answer {
        Ok(
            Submitted::Applied { frame, until, .. }
            | Submitted::Refused { frame, until, .. }
            | Submitted::InDoubt { frame, until },
        ) => Some((*frame, *until)),
        Err(_) => None,
    };
    let was_refused = matches!(answer, Ok(Submitted::Refused { .. }));
    if let (Some(vote), Some((frame, until)), false) = (vote, taken, was_refused) {
        let vote = vote_view::resolve(host, target, &vote, frame, until).await;
        return Ok(Approved {
            said: words::approved_vote(&vote.message(), &abi::hex(&frame)),
            went_through: matches!(
                vote,
                vote_view::RoleVote::Counted { .. } | vote_view::RoleVote::Applied
            ),
        });
    }
    let frame = taken.map(|(frame, _)| abi::hex(&frame));
    let ended = host.ended(target, answer).await;
    let said = match &ended {
        Ended::Applied(_) => words::approved_applied(frame.as_deref()),
        Ended::Refused(refusal) => words::approved_refused(refusal),
        Ended::Unknown => words::approved_in_doubt(frame.as_deref()),
        _ if ended.is_declined() => return Err(Mine::Unpressed),
        Ended::Unsent(refusal) => return Err(Mine::Unsent(design::sentence(refusal))),
        Ended::Lost => return Err(Mine::Unsent(design::ended(&ended).unwrap_or_default())),
    };
    Ok(Approved {
        said,
        went_through: matches!(ended, Ended::Applied(_)),
    })
}

async fn read_op(host: &Host, proposed: Proposed) -> Read {
    proposal(host, proposed).await.unwrap_or_else(Read::Unread)
}

async fn proposal(host: &Host, proposed: Proposed) -> Result<Read, String> {
    let Proposed {
        program,
        op,
        role,
        why,
    } = proposed;
    let (program, vote) = match role {
        None => {
            let program = program.ok_or_else(|| words::PROPOSAL_NO_PROGRAM.to_owned())?;
            (program, None)
        }
        Some(role) => {
            let (bound, voter) = voters(host, &role).await?;
            if program.as_ref().is_some_and(|named| *named != bound) {
                return Err(words::role_fills(&role, &bound));
            }
            (bound, Some((role, voter)))
        }
    };
    let interface = crate::program_schema::read(host, &program).await?;
    let bytes = interface
        .encode_op(&op)
        .map_err(|fault| fault.to_string())?;
    let said = described(host, &program, &interface, &bytes).await?;
    let mut votes = true;
    let (role, target, bytes) = match vote {
        None => {
            votes = is_a_vote(host, &program, &bytes).await;
            (None, program.clone(), bytes)
        }
        Some((role, voter)) => {
            let interface = crate::program_schema::read(host, &voter).await?;
            let vote = role_vote(&interface, &role, &bytes)?;
            (Some(role), voter, vote)
        }
    };
    Ok(Read::Op {
        program,
        role,
        target,
        bytes,
        votes,
        said,
        why,
    })
}

/// Whether an op of `program` is itself a vote for a role's op, which only whoever counts votes takes.
async fn is_a_vote(host: &Host, program: &str, bytes: &[u8]) -> bool {
    let voter = host.seated(abi::role::VALIDATORS).await;
    let counts_votes = matches!(voter, Ok(Some(voter)) if voter == program);
    match abi::decode(bytes) {
        Ok(vote) if counts_votes => vote_view::is_for_a_role(vote),
        _ => false,
    }
}

pub(crate) fn role_vote(
    interface: &Interface,
    role: &str,
    bytes: &[u8],
) -> Result<Vec<u8>, String> {
    let carried = serde_json::json!({ "role": role, "op": abi::hex(bytes) });
    let vote = serde_json::json!({ "vote": { "role": carried } });
    interface
        .encode_op(&vote)
        .map_err(|fault| fault.to_string())
}

async fn voters(host: &Host, role: &str) -> Result<(String, String), String> {
    let filled = host.query(programs_role::ask::Filled).await;
    let filled = filled.map_err(|refusal| design::sentence(&refusal))?;
    let roles = programs_role::every_role(filled);
    let bound = |role: &str| (roles.get(role).cloned()).ok_or_else(|| words::role_unbound(role));
    Ok((bound(role)?, bound(abi::role::VALIDATORS)?))
}

async fn described(
    host: &Host,
    program: &str,
    interface: &Interface,
    bytes: &[u8],
) -> Result<Description, String> {
    let asked = host.ask::<ProgramDescribe>((program.to_owned(), bytes.to_vec()));
    match asked.await.ok().flatten() {
        Some(said) => Ok(said),
        None => schema_read(program, interface, bytes),
    }
}

fn schema_read(program: &str, interface: &Interface, bytes: &[u8]) -> Result<Description, String> {
    let decoded = interface
        .decode_op(bytes)
        .map_err(|fault| fault.to_string())?;
    let (variant, arguments) = match decoded {
        serde_json::Value::String(name) => (name, serde_json::Value::Null),
        serde_json::Value::Object(only) => only.into_iter().next().unwrap_or_default(),
        other => (String::new(), other),
    };
    let fields = match arguments {
        serde_json::Value::Null => Vec::new(),
        serde_json::Value::Object(named) => (named.into_iter())
            .map(|(label, value)| Field {
                label,
                value: Value::Text(argument(value)),
            })
            .collect(),
        whole => vec![Field {
            label: words::ARGUMENTS.to_owned(),
            value: Value::Text(argument(whole)),
        }],
    };
    Ok(Description {
        title: words::proposed_op(program, &variant),
        fields,
    })
}

fn argument(value: serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text,
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(answered: Vec<(u64, String)>) -> Answering {
        Answering {
            read_at: Some(1),
            answered: Some(answered),
            ..Answering::default()
        }
    }

    #[test]
    fn a_proposals_read_goes_once_the_view_holds_its_row_no_longer() {
        let mut chat = Conversation::default();
        chat.proposals
            .read
            .insert(("/proposals/gone".to_owned(), [0; 32]), Read::Reading);
        chat.keep_held_proposals();
        assert!(chat.proposals.read.is_empty());
    }

    #[test]
    fn an_outcome_is_an_answer_s_first_line_whatever_it_goes_on_to_say() {
        let row = MsgRow {
            blocks: conversations_contract::parse_message("Declined\n\nIt would close the room."),
            ..MsgRow::by(Principal::Account(9))
        };
        assert_eq!(outcome(&row), Some((9, "Declined".to_owned())));
    }

    #[test]
    fn a_re_read_keeps_the_last_reads_answers_and_the_readers_verbs() {
        let declined = vec![(9, "Declined".to_owned())];
        let answering = Answering {
            reading: Some(2),
            ..read(declined.clone())
        };
        let shown = answered(&answering, &[7, 9], Some(7));
        assert_eq!(shown.lines, declined);
        assert_eq!(shown.offer, Offer::Open { sending: false });
    }

    #[test]
    fn a_posted_outcome_answers_until_a_read_holds_it_and_post_is_never_offered() {
        let said = "Approved: applied (frame 00)".to_owned();
        for reading in [None, Some(2)] {
            let answering = Answering {
                reading,
                mine: Mine::Posted(said.clone()),
                ..read(Vec::new())
            };
            let shown = answered(&answering, &[7], Some(7));
            assert_eq!(shown.lines, vec![(7, said.clone())]);
            assert_eq!(shown.offer, Offer::Nothing);
            assert_eq!(shown.unposted, None);
        }
    }

    #[test]
    fn only_a_refused_outcome_offers_post() {
        let said = "Approved: applied (frame 00)".to_owned();
        let unposted = Mine::Unposted {
            said: said.clone(),
            why: "the node did not take the post".to_owned(),
        };
        let answering = Answering {
            mine: unposted,
            ..read(Vec::new())
        };
        let shown = answered(&answering, &[7], Some(7));
        assert_eq!(shown.offer, Offer::Post);
        assert!(shown.unposted.is_some_and(|line| line.contains(&said)));
        let posting = Answering {
            mine: Mine::Posting(said),
            ..read(Vec::new())
        };
        assert_eq!(answered(&posting, &[7], Some(7)).offer, Offer::Nothing);
    }

    #[test]
    fn a_refused_first_read_leaves_who_answered_unknown() {
        let refused = Answering {
            read_at: Some(1),
            refused: Some("the node did not answer".to_owned()),
            ..Answering::default()
        };
        let shown = answered(&refused, &[7], Some(7));
        assert_eq!(shown.offer, Offer::Nothing);
        assert!(shown.problem.is_some());
    }

    #[test]
    fn who_answered_is_not_known_until_the_thread_is_read() {
        let shown = answered(&Answering::default(), &[7], Some(7));
        assert_eq!(shown.offer, Offer::Nothing);
        let elsewhere = answered(&read(Vec::new()), &[9], Some(7));
        assert_eq!(elsewhere.offer, Offer::Nothing);
    }
}
