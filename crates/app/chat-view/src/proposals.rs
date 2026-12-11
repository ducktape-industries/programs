//! An op a message proposes: the `application/vnd.ducktape.op+json` file it carries, `{program, op,
//! why}` (with `role`, sent as the validators' vote for that role), read by its program's schema and
//! told in its own words. Approve sends it as the reader, Decline declines; each answers in the thread.
use std::collections::BTreeMap;

use borsh_json::Interface;
use chat::Principal;
use conversations::message::{Attachment, Mark};
use conversations::{Block, MsgRow, Span};
use serde::Deserialize;
use view::Host;
use view::methods::{
    Call, Description, Field, HostId, NamedSubmit, ProgramDescribe, Submitted, Value,
};
use view::prelude::*;

use crate::attach::{FileKey, Unread};
use crate::compose::Sent;
use crate::composer::{Send, Target};
use crate::message::ChatMessage;
use crate::{Chat, Pane, queries, words};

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
    /// the op's program, the role whose vote carries it, what Approve sends to which target, its
    /// program's words and the proposer's reason
    Op {
        program: String,
        role: Option<String>,
        target: String,
        bytes: Vec<u8>,
        said: Description,
        why: String,
    },
    /// why the file is no op its program reads
    Unread(String),
}

/// The reader's own answer to a proposal, from the press until a read of its thread holds it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Mine {
    /// nothing pressed
    #[default]
    Unpressed,
    /// the host is signing and sending the op
    Sending,
    /// the host sent nothing: the reader cancelled its confirm, or it refused the op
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

/// Where a proposal's answers go: its thread's root, the link an outcome quotes, and who asked.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Asked {
    seq: u64,
    root: u64,
    link: String,
    asker: Option<u64>,
}

#[derive(Default)]
pub(crate) struct Proposals {
    read: BTreeMap<FileKey, Read>,
    answering: BTreeMap<(String, u64), Answering>,
}

pub(crate) fn proposed(blocks: &[Block]) -> Option<&Attachment> {
    conversations::every_block(blocks).find_map(|block| match block {
        Block::Attachment(file) if file.content_type == OP_FILE => Some(file),
        _ => None,
    })
}

fn addressed(blocks: &[Block]) -> Vec<u64> {
    let mentioned = (conversations::every_block(blocks).flat_map(Block::spans))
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

fn quoted_link(block: &Block) -> Option<&str> {
    let Block::Quote(spans) = block else {
        return None;
    };
    let [Span { marks, .. }] = spans.as_slice() else {
        return None;
    };
    let [Mark::Link(link)] = marks.as_slice() else {
        return None;
    };
    Some(link)
}

fn outcome(row: &MsgRow, asked: &Asked) -> Option<(u64, String)> {
    let Principal::Account(author) = &row.author else {
        return None;
    };
    if row.deleted {
        return None;
    }
    let answers = match row.blocks.iter().find_map(quoted_link) {
        Some(link) => link == asked.link,
        None => asked.root == asked.seq,
    };
    if !answers {
        return None;
    }
    let line = first_said(&row.blocks)?;
    words::is_outcome(&line).then_some((*author, line))
}

pub(crate) fn first_said(blocks: &[Block]) -> Option<String> {
    let said = blocks
        .iter()
        .find(|block| !matches!(block, Block::Quote(_)))?;
    let said = conversations::plain_text(std::slice::from_ref(said));
    Some(said.lines().next()?.trim().to_owned())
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

impl Chat {
    fn proposes_here(&self) -> bool {
        !self.sealed(&self.room_id())
    }

    pub(crate) fn proposal(&self, message: &ChatMessage) -> Option<Card> {
        let stands = !message.deleted && !message.pending && message.seq > 0;
        let drawn = stands && self.proposes_here();
        if !drawn {
            return None;
        }
        self.card(message.seq, &message.blocks)
    }

    fn asked(&self, row: &MsgRow) -> Option<Asked> {
        let link = self.message_link(row.seq)?;
        let asker = match &row.author {
            Principal::Account(author) if Some(*author) != self.my_account() => Some(*author),
            _ => None,
        };
        Some(Asked {
            seq: row.seq,
            root: row.thread.unwrap_or(row.seq),
            link,
            asker,
        })
    }

    pub(crate) fn drawn_by_card<'a>(&self, message: &'a ChatMessage) -> Option<&'a Attachment> {
        self.proposal(message).and(proposed(&message.blocks))
    }

    fn card(&self, seq: u64, blocks: &[Block]) -> Option<Card> {
        let file = proposed(blocks)?;
        let key = (file.path.clone(), file.snapshot);
        let unread = self.unread_files.get(&key).map(|(_, unread)| *unread);
        let read = match (self.proposals.read.get(&key), unread) {
            (Some(read), _) => read.clone(),
            (None, Some(Unread::Absent | Unread::Refused)) => {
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

    fn card_at(&self, pane: Pane, seq: u64) -> Option<(Card, Asked)> {
        let row = self.shown(pane).find(|row| row.seq == seq)?;
        let row = self.opened_row(row);
        let stands = !row.deleted && self.proposes_here();
        if !stands {
            return None;
        }
        Some((self.card(seq, &row.blocks)?, self.asked(&row)?))
    }

    pub(crate) fn settle_proposals(&mut self, cx: &mut Context<Self>) {
        if !self.proposes_here() {
            return;
        }
        let Some(room) = &self.room else {
            return;
        };
        let channel = room.id.clone();
        let loaded = |root: u64| -> u64 {
            let thread = room.threads.get(&root);
            let replies = thread.and_then(|thread| thread.replies.ready());
            replies.map_or(0, |replies| replies.len() as u64)
        };
        let timeline = room.messages.ready().into_iter().flatten();
        let threads = room.threads.values();
        let replies = threads.flat_map(|thread| thread.replies.ready().into_iter().flatten());
        let mut files: BTreeMap<FileKey, Option<String>> = BTreeMap::new();
        let mut reads: BTreeMap<u64, (Asked, u64)> = BTreeMap::new();
        for row in timeline.chain(replies).filter(|row| !row.deleted) {
            let row = self.opened_row(row);
            let Some(file) = proposed(&row.blocks) else {
                continue;
            };
            let key = (file.path.clone(), file.snapshot);
            let unread = !self.proposals.read.contains_key(&key);
            let shown = self.shown_files.get(&key);
            if let Some(shown) = shown.filter(|_| unread) {
                files.insert(key, shown.text.clone());
            }
            let Some(asked) = self.asked(&row) else {
                continue;
            };
            let replies = match row.thread {
                None => row.reply_count,
                Some(root) => loaded(root),
            };
            let answering = self.proposals.answering.get(&(channel.clone(), row.seq));
            let idle = answering.is_none_or(|answering| answering.reading.is_none());
            let read_at = answering.and_then(|answering| answering.read_at);
            let moved = idle && read_at != Some(replies);
            if moved {
                reads.insert(row.seq, (asked, replies));
            }
        }
        for (key, text) in files {
            self.read_proposal(key, text.as_deref(), cx);
        }
        for (asked, replies) in reads.into_values() {
            self.read_answers(channel.clone(), asked, replies, cx);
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

    fn read_answers(
        &mut self,
        channel: String,
        asked: Asked,
        replies: u64,
        cx: &mut Context<Self>,
    ) {
        let place = (channel.clone(), asked.seq);
        let answering = self.proposals.answering.entry(place.clone()).or_default();
        answering.reading = Some(replies);
        let host = cx.host();
        let viewer = self.viewer();
        let in_its_own_thread = asked.root == asked.seq;
        let from_the_proposal = (!in_its_own_thread)
            .then(|| queries::replies_after(&self.stored, &channel, asked.root, asked.seq));
        let read = async move {
            let mut answered: Vec<(u64, String)> = Vec::new();
            let mut after = from_the_proposal;
            loop {
                let root = asked.root;
                let thread =
                    queries::thread(host.clone(), channel.clone(), root, viewer.clone(), after);
                let (rows, next) = thread.await?;
                answered.extend(rows.iter().filter_map(|row| outcome(row, &asked)));
                match next {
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
        let Some((card, asked)) = self.card_at(pane, seq) else {
            return;
        };
        let Read::Op { target, bytes, .. } = card.read else {
            return;
        };
        if card.offer != (Offer::Open { sending: false }) {
            return;
        }
        let place = (self.room_id(), seq);
        self.set_mine(&place, Mine::Sending);
        let call = Call {
            target,
            body: bytes,
        };
        let ask = cx.host().ask::<NamedSubmit>(call);
        cx.land(ask, move |chat, answer, cx| {
            chat.proposal_sent(place, asked, answer, cx)
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn decline_proposal(&mut self, pane: Pane, seq: u64, cx: &mut Context<Self>) {
        let Some((card, asked)) = self.card_at(pane, seq) else {
            return;
        };
        if card.offer != (Offer::Open { sending: false }) {
            return;
        }
        let place = (self.room_id(), seq);
        self.post_outcome(place, asked, words::DECLINED.to_owned(), cx);
    }

    pub(crate) fn post_proposal_outcome(&mut self, pane: Pane, seq: u64, cx: &mut Context<Self>) {
        let Some((card, asked)) = self.card_at(pane, seq) else {
            return;
        };
        if card.offer != Offer::Post {
            return;
        }
        let place = (self.room_id(), seq);
        let mine = (self.proposals.answering.get(&place)).map(|answering| answering.mine.clone());
        let Some(Mine::Unposted { said, .. }) = mine else {
            return;
        };
        self.post_outcome(place, asked, said, cx);
    }

    fn proposal_sent(
        &mut self,
        place: (String, u64),
        asked: Asked,
        answer: Result<Submitted, Error>,
        cx: &mut Context<Self>,
    ) {
        let said = match answer {
            Ok(Submitted::Applied { frame, .. }) => words::approved_applied(&abi::hex(&frame)),
            Ok(Submitted::Refused { refusal, .. }) => {
                words::approved_refused(&design::sentence(&refusal))
            }
            Ok(Submitted::InDoubt { frame, .. }) => words::approved_in_doubt(&abi::hex(&frame)),
            Err(refusal) => {
                self.set_mine(&place, Mine::Unsent(design::sentence(&refusal)));
                cx.notify();
                return;
            }
        };
        self.post_outcome(place, asked, said, cx);
    }

    fn post_outcome(
        &mut self,
        place: (String, u64),
        asked: Asked,
        said: String,
        cx: &mut Context<Self>,
    ) {
        self.set_mine(&place, Mine::Posting(said.clone()));
        let target = Target::Post {
            channel: place.0.clone(),
            thread: Some(asked.root),
        };
        let route = self.route(&target, cx);
        let tag = asked.asker.map(|asker| {
            Block::Paragraph(vec![Span {
                text: format!("@{asker}"),
                marks: vec![Mark::Mention(Principal::Account(asker))],
            }])
        });
        let send = Send {
            body: said.clone(),
            quote: Some(asked.link),
            to_channel: false,
        };
        let host = cx.host();
        let post = async move {
            let id = host.ask::<HostId>("message".into()).await?;
            let mut op = crate::composer::op(id, &send, &[], &target)?;
            if let conversations::Op::Post { blocks, .. } = &mut op {
                blocks.extend(tag);
            }
            let mut unrecorded = |_: view::methods::Call| {};
            let mut handing = crate::compose::Handing(&mut unrecorded);
            Ok::<_, Error>(crate::compose::deliver(&host, &route, op, &mut handing).await)
        };
        cx.land(post, move |chat, sent, cx| {
            let mine = match sent {
                Ok(Sent::Landed) => Mine::Posted(said),
                Ok(Sent::Held(why) | Sent::Refused(why)) => Mine::Unposted { said, why },
                Err(refusal) => Mine::Unposted {
                    said,
                    why: design::sentence(&refusal),
                },
            };
            chat.set_mine(&place, mine);
            chat.refresh(cx);
            cx.notify();
        })
        .detach();
        cx.notify();
    }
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
    let (role, target, bytes) = match vote {
        None => (None, program.clone(), bytes),
        Some((role, voter)) => {
            let carried = serde_json::json!({ "role": role, "op": abi::hex(&bytes) });
            let vote = serde_json::json!({ "vote": { "role": carried } });
            let interface = crate::program_schema::read(host, &voter).await?;
            let vote = interface
                .encode_op(&vote)
                .map_err(|fault| fault.to_string())?;
            (Some(role), voter, vote)
        }
    };
    Ok(Read::Op {
        program,
        role,
        target,
        bytes,
        said,
        why,
    })
}

async fn voters(host: &Host, role: &str) -> Result<(String, String), String> {
    let roles = host.query(programs::ask::Roles).await;
    let roles = roles.map_err(|refusal| design::sentence(&refusal))?;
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
    fn an_outcome_answers_the_proposal_it_quotes_and_one_quoting_none_answers_its_threads_root() {
        let outcome_row = |seq: u64, quote: Option<&str>| {
            let mut blocks: Vec<Block> = quote.map(crate::quoting::block).into_iter().collect();
            blocks.push(Block::paragraph("Declined"));
            MsgRow {
                seq,
                thread: Some(1),
                blocks,
                ..MsgRow::by(Principal::Account(7))
            }
        };
        let asked = |seq: u64| Asked {
            seq,
            root: 1,
            link: format!("duck://c/chat/general/{seq}"),
            asker: Some(8),
        };
        let (root, reply) = (asked(1), asked(3));
        let unnamed = outcome_row(4, None);
        let naming_the_reply = outcome_row(5, Some("duck://c/chat/general/3"));
        let declined = Some((7, "Declined".to_owned()));
        assert_eq!(outcome(&unnamed, &root), declined);
        assert_eq!(outcome(&unnamed, &reply), None);
        assert_eq!(outcome(&naming_the_reply, &reply), declined);
        assert_eq!(outcome(&naming_the_reply, &root), None);
    }

    #[test]
    fn who_answered_is_not_known_until_the_thread_is_read() {
        let shown = answered(&Answering::default(), &[7], Some(7));
        assert_eq!(shown.offer, Offer::Nothing);
        let elsewhere = answered(&read(Vec::new()), &[9], Some(7));
        assert_eq!(elsewhere.offer, Offer::Nothing);
    }
}
