//! The asks still open for the reader, read from `Asks` as its rooms move, one stack per asking
//! thread, blocked stacks first, then the oldest, and stacks waiting on their asker last; a
//! stack's cards are answered one at a time and sent as one reply.
use std::collections::{BTreeMap, BTreeSet};

use chat::asking::{self, Choice};
use chat::{AskPlace, MsgRow, Principal};
use view::prelude::*;

use crate::inbox::Inbox;

/// The asks one thread puts to the reader, in the order its asker sent them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stack {
    pub(crate) room: String,
    pub(crate) root: u64,
    pub(crate) place: String,
    pub(crate) thread: Option<String>,
    pub(crate) from: u64,
    pub(crate) author: String,
    pub(crate) agent: bool,
    pub(crate) cards: Vec<Card>,
    pub(crate) last: u64,
    pub(crate) sealed: bool,
}

/// What the desk sent for a stack, on its way: its answers, words it asks back, or an ask dismissed.
pub(crate) enum Sent {
    Answers(Stack),
    AskBack { stack: String, words: String },
    Dismissal { stack: String, seq: u64 },
}

/// The post an ask answers, as short as its card shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Quoted {
    pub(crate) author: String,
    pub(crate) blocks: Vec<markdown::Block>,
}

const QUOTED_BLOCKS: usize = 3;

/// One ask of a stack, with the thread hung under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Card {
    pub(crate) seq: u64,
    pub(crate) from: u64,
    pub(crate) question: String,
    pub(crate) body: Vec<markdown::Block>,
    pub(crate) in_reply_to: Option<Quoted>,
    pub(crate) options: Vec<Choice>,
    pub(crate) default: Option<usize>,
    pub(crate) asked_at: u64,
    pub(crate) picked: Option<usize>,
    pub(crate) worded: Option<String>,
    pub(crate) replies: Vec<Reply>,
}

/// A reply in an ask's thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Reply {
    pub(crate) from: u64,
    pub(crate) author: String,
    pub(crate) agent: bool,
    pub(crate) said: Vec<markdown::Block>,
    pub(crate) at: u64,
    pub(crate) asks_back: bool,
}

impl Stack {
    pub(crate) fn key(&self) -> String {
        format!("{}-{}", self.room, self.root)
    }

    pub(crate) fn place(&self) -> String {
        match &self.thread {
            Some(root) => format!("{} › {root}", self.place),
            None => self.place.clone(),
        }
    }

    pub(crate) fn title(&self) -> String {
        self.place()
    }

    pub(crate) fn oldest_ask(&self) -> u64 {
        (self.cards.iter())
            .map(|card| card.asked_at)
            .min()
            .unwrap_or_default()
    }

    pub(crate) fn blocked(&self) -> bool {
        self.cards.iter().any(|card| card.default.is_none())
    }

    pub(crate) fn waiting_on_asker(&self) -> usize {
        (self.cards.iter())
            .filter(|card| card.waiting_on_asker())
            .count()
    }

    pub(crate) fn every_card_waits_on_asker(&self) -> bool {
        self.waiting_on_asker() == self.cards.len()
    }

    pub(crate) fn headers(&self) -> String {
        let headers: Vec<&str> = (self.cards.iter())
            .map(|card| card.question.as_str())
            .collect();
        headers.join(" · ")
    }
}

impl Card {
    pub(crate) fn answer(&self) -> Option<String> {
        let picked = || Some(self.options.get(self.picked?)?.label.clone());
        self.worded.clone().or_else(picked)
    }

    pub(crate) fn waiting_on_asker(&self) -> bool {
        self.replies.last().is_some_and(|reply| reply.asks_back)
    }
}

impl Inbox {
    pub(crate) fn blocked_first_then_oldest_waiting_last(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.stacks.len()).collect();
        order.sort_by_key(|&at| {
            let stack = &self.stacks[at];
            (
                stack.every_card_waits_on_asker(),
                self.later.contains(&stack.key()),
                !stack.blocked(),
                stack.oldest_ask(),
            )
        });
        order
    }

    pub(crate) fn stack(&self, shown_at: usize) -> Option<&Stack> {
        let order = self.blocked_first_then_oldest_waiting_last();
        order.get(shown_at).map(|&at| &self.stacks[at])
    }

    pub(crate) fn selected_stack(&self) -> Option<&Stack> {
        self.stack(self.selected)
    }

    pub(crate) fn threads_waiting_on_reader(&self) -> usize {
        (self.stacks.iter())
            .filter(|stack| !stack.every_card_waits_on_asker())
            .count()
    }

    pub(crate) fn asks_not_waiting_on_asker(&self) -> usize {
        (self.stacks.iter())
            .map(|stack| stack.cards.len() - stack.waiting_on_asker())
            .sum()
    }
}

fn document(blocks: &[chat::Block], names: &chat::view::Names) -> Vec<markdown::Block> {
    let read = chat::document::read(blocks, names, chat::document::Mentions::NameOnly);
    let blank = |block: &markdown::Block| matches!(block, markdown::Block::Paragraph(text) if text.text.trim().is_empty());
    read.into_iter().filter(|block| !blank(block)).collect()
}

fn stack_of(desk: &Inbox, me: u64, place: &AskPlace) -> Option<Stack> {
    let root = place.thread;
    let first = place.asks.first()?;
    let names = desk.names.ready();
    let name = |who: &Principal| {
        names.map_or_else(|| crate::inbox::unnamed(who), |names| names.member(who))
    };
    let agent = |who: &Principal| names.is_some_and(|names| crate::inbox::agent(names, who));
    let held: BTreeMap<u64, &MsgRow> = (place.asks.iter().chain(&place.rows))
        .map(|row| (row.seq, row))
        .collect();
    let thread: BTreeMap<u64, &MsgRow> = (held.iter())
        .filter(|(_, row)| !row.deleted)
        .map(|(seq, row)| (*seq, *row))
        .collect();
    let place_name = desk.room_name(&place.channel_id);
    let asked_in_a_reply = first.seq != root;
    let thread_name = (place.root.as_ref())
        .filter(|_| asked_in_a_reply)
        .map(|row| {
            chat::document::one_line(row.blocks.get(..1).unwrap_or_default(), desk.names_heard())
        });
    let mut cards = Vec::new();
    for row in &place.asks {
        let Some((ask, after)) = asking::split(&row.blocks) else {
            continue;
        };
        let body = document(after, desk.names_heard());
        let answered = match held.range(..row.seq).next_back() {
            Some((_, post)) => Some(*post).filter(|post| !post.deleted),
            None => (place.root.as_ref())
                .filter(|root| root.seq < row.seq)
                .filter(|root| !root.deleted),
        };
        let in_reply_to = answered.map(|post| Quoted {
            author: name(&post.author),
            blocks: (document(&post.blocks, desk.names_heard()).into_iter())
                .take(QUOTED_BLOCKS)
                .collect(),
        });
        let key = (place.channel_id.clone(), row.seq);
        let after = thread.range(row.seq + 1..).map(|(_, reply)| *reply);
        let replies = after
            .map(|reply| Reply {
                from: reply.author.account().unwrap_or_default(),
                author: name(&reply.author),
                agent: agent(&reply.author),
                said: document(&reply.blocks, desk.names_heard()),
                at: reply.time,
                asks_back: reply.author == Principal::Account(me),
            })
            .collect();
        cards.push(Card {
            seq: row.seq,
            from: row.author.account().unwrap_or_default(),
            question: ask.question,
            body,
            in_reply_to,
            options: ask.options,
            default: ask.default,
            asked_at: row.time,
            picked: desk.picks.get(&key).copied(),
            worded: desk.worded.get(&key).cloned(),
            replies,
        });
    }
    let asker = &first.author;
    let last = thread.keys().next_back().copied().unwrap_or(root).max(root);
    Some(Stack {
        room: place.channel_id.clone(),
        root,
        place: place_name,
        thread: thread_name,
        from: asker.account().unwrap_or_default(),
        author: name(asker),
        agent: agent(asker),
        cards,
        last,
        sealed: desk.sealed.contains(&place.channel_id),
    })
}

impl Inbox {
    pub(crate) fn shown_now(&self) -> u64 {
        let chain = self.chain_now.unwrap_or_default();
        chain.max(self.now)
    }

    pub(crate) fn reread(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.me else {
            return;
        };
        let rows = crate::inbox::rows_shown(self.touch);
        let task = self.read_asks(account, rows, None, Vec::new(), cx);
        self.places = match self.places.take() {
            Loadable::Ready(places) | Loadable::Reloading(places, _) => {
                Loadable::Reloading(places, task)
            }
            _ => Loadable::Loading(task),
        };
    }

    fn read_asks(
        &mut self,
        account: u64,
        rows: u32,
        after: Option<Vec<u8>>,
        mut gathered: Vec<AskPlace>,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let ask = chat::ask::Asks {
            account,
            rows,
            page: chat::PageRequest {
                after,
                limit: Some(crate::inbox::PAGE),
            },
        };
        cx.land(cx.host().query(ask), move |desk, answer, cx| {
            let page = match answer {
                Ok(page) => page,
                Err(refusal) => {
                    cx.log_refused("the asks waiting on the reader", &refusal);
                    desk.places = Loadable::Failed(refusal);
                    cx.notify();
                    return;
                }
            };
            gathered.extend(page.items);
            if let Some(next) = page.next {
                let task = desk.read_asks(account, rows, Some(next), gathered, cx);
                desk.places = match desk.places.take() {
                    Loadable::Ready(places) | Loadable::Reloading(places, _) => {
                        Loadable::Reloading(places, task)
                    }
                    _ => Loadable::Loading(task),
                };
                return;
            }
            let before = desk.stacks.clone();
            let first = !matches!(desk.places, Loadable::Reloading(..));
            desk.places = Loadable::Ready(gathered);
            desk.restack(account);
            desk.read_sealed(cx);
            if first || desk.stacks != before {
                cx.notify();
            }
        })
    }

    pub(crate) fn read_sealed(&mut self, cx: &mut Context<Self>) {
        let rooms: BTreeSet<String> = (self.places.ready().into_iter().flatten())
            .map(|place| place.channel_id.clone())
            .collect();
        if rooms.is_empty() {
            return;
        }
        let ask = chat::ask::Sealing {
            channel_ids: rooms.into_iter().collect(),
        };
        cx.land(cx.host().query(ask), |desk, sealed, cx| match sealed {
            Ok(sealed) => {
                let sealed: BTreeSet<String> = sealed.into_iter().map(|(room, _)| room).collect();
                if desk.sealed != sealed {
                    desk.sealed = sealed;
                    if let Some(me) = desk.me {
                        desk.restack(me);
                    }
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("which rooms are sealed", &refusal),
        })
        .detach();
    }

    pub(crate) fn restack(&mut self, me: u64) {
        let places = self.places.ready().cloned().unwrap_or_default();
        let stacks = (places.iter())
            .filter_map(|place| stack_of(self, me, place))
            .collect();
        let held = places
            .iter()
            .flat_map(|place| place.asks.iter().chain(&place.rows));
        self.now = held.map(|row| row.time).max().unwrap_or_default();
        self.stacks = stacks;
        let last = self.stacks.len().saturating_sub(1);
        self.selected = self.selected.min(last);
    }
}

impl Inbox {
    pub(crate) fn point_desk_stack(&mut self, shown_at: usize) {
        let last = self.stacks.len().saturating_sub(1);
        self.selected = shown_at.min(last);
        self.card = 0;
        self.draft = TextField::default();
    }

    pub(crate) fn select_desk_stack(&mut self, shown_at: usize) {
        self.point_desk_stack(shown_at);
        self.card_open = true;
    }

    pub(crate) fn close_desk_card(&mut self) {
        self.card_open = false;
    }

    pub(crate) fn turn_desk_card(&mut self, card: usize) {
        let cards = (self.selected_stack()).map_or(0, |stack| stack.cards.len());
        self.card = card.min(cards.saturating_sub(1));
        self.draft = TextField::default();
    }

    pub(crate) fn pick_desk_option(&mut self, option: usize) {
        let order = self.blocked_first_then_oldest_waiting_last();
        let Some(&at) = order.get(self.selected) else {
            return;
        };
        let stack = &mut self.stacks[at];
        if let Some(card) = stack.cards.get_mut(self.card) {
            card.picked = Some(option);
            card.worded = None;
            let picked = (stack.room.clone(), card.seq);
            self.worded.remove(&picked);
            self.picks.insert(picked, option);
        }
    }

    pub(crate) fn later_desk_stack(&mut self) {
        if let Some(stack) = self.selected_stack() {
            let key = stack.key();
            self.later.retain(|later| *later != key);
            self.later.push(key);
        }
        self.card_open = false;
        self.card = 0;
    }

    pub(crate) fn dismiss_desk_card(&mut self, cx: &mut Context<Self>) {
        let Some(stack) = self.selected_stack().cloned() else {
            return;
        };
        let Some(card) = stack.cards.get(self.card) else {
            return;
        };
        let key = stack.key();
        if self.sending.contains(&key) {
            return;
        }
        self.sending.insert(key.clone());
        self.refused.remove(&key);
        let op = chat::Op::DismissAsk {
            channel_id: stack.room.clone(),
            seq: card.seq,
        };
        let sent = Sent::Dismissal {
            stack: key,
            seq: card.seq,
        };
        let submit = cx.host().ask::<Submit<chat::Chat>>(op);
        cx.land(submit, move |desk, result, cx| {
            desk.landed(sent, design::failure(&result), cx)
        })
        .detach();
    }

    pub(crate) fn answers_ready(&self, stack: &Stack) -> usize {
        let drafted = !self.draft.text().trim().is_empty();
        (stack.cards.iter().enumerate())
            .filter(|(at, card)| card.answer().is_some() || (drafted && *at == self.card))
            .count()
    }

    pub(crate) fn send_desk_answers(&mut self, cx: &mut Context<Self>) {
        self.keep_desk_draft();
        let Some(stack) = self.selected_stack().cloned() else {
            return;
        };
        let unsendable = stack.sealed || self.sending.contains(&stack.key());
        if unsendable {
            return;
        }
        let answers: Option<Vec<(&Card, String)>> = (stack.cards.iter())
            .map(|card| Some((card, card.answer()?)))
            .collect();
        let body = match answers.as_deref() {
            None | Some([]) => return,
            Some([(_, answer)]) => answer.clone(),
            Some(many) => (many.iter())
                .map(|(card, answer)| format!("{}: {answer}", card.question))
                .collect::<Vec<_>>()
                .join("\n"),
        };
        self.answer_desk_stack(&stack, body, cx);
    }

    pub(crate) fn answer_desk_in_words(&mut self) {
        if !self.keep_desk_draft() {
            return;
        }
        let unanswered = (self.selected_stack())
            .and_then(|stack| stack.cards.iter().position(|card| card.answer().is_none()));
        if let Some(next) = unanswered {
            self.card = next;
        }
    }

    fn keep_desk_draft(&mut self) -> bool {
        let words = self.draft.text().trim().to_owned();
        let order = self.blocked_first_then_oldest_waiting_last();
        let at = order.get(self.selected).copied();
        let (Some(at), false) = (at, words.is_empty()) else {
            return false;
        };
        let stack = &mut self.stacks[at];
        let Some(card) = stack.cards.get_mut(self.card) else {
            return false;
        };
        card.picked = None;
        card.worded = Some(words.clone());
        let key = (stack.room.clone(), card.seq);
        self.picks.remove(&key);
        self.worded.insert(key, words);
        self.draft = TextField::default();
        true
    }

    pub(crate) fn ask_desk_back(&mut self, cx: &mut Context<Self>) {
        let words = self
            .draft
            .text()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let stack = self.selected_stack().cloned();
        let (Some(stack), false) = (stack, words.is_empty()) else {
            return;
        };
        let Some(open) = stack.cards.get(self.card) else {
            return;
        };
        let mut askers = vec![open.from];
        for card in &stack.cards {
            if !askers.contains(&card.from) {
                askers.push(card.from);
            }
        }
        let mentions: Vec<String> = (askers.into_iter())
            .map(|asker| crate::inbox::mention_token(&Principal::Account(asker)))
            .collect();
        let body = format!("{} **{words}** #{}", mentions.join(" "), chat::asking::TAG);
        let key = stack.key();
        let unsendable = stack.sealed || self.sending.contains(&key);
        if unsendable {
            return;
        }
        self.sending.insert(key.clone());
        self.refused.remove(&key);
        self.draft = TextField::default();
        let sent = Sent::AskBack { stack: key, words };
        self.post_in_thread(stack.room.clone(), stack.root, body, sent, cx);
    }

    fn answer_desk_stack(&mut self, stack: &Stack, body: String, cx: &mut Context<Self>) {
        let key = stack.key();
        self.sending.insert(key.clone());
        self.refused.remove(&key);
        let sent = Sent::Answers(stack.clone());
        self.post_in_thread(stack.room.clone(), stack.root, body, sent, cx);
    }

    pub(crate) fn landed(&mut self, sent: Sent, failure: Option<String>, cx: &mut Context<Self>) {
        match (sent, failure) {
            (Sent::Answers(stack), None) => {
                self.sending.remove(&stack.key());
                self.take_off_desk(&stack);
            }
            (Sent::Answers(stack), Some(said)) => {
                let key = stack.key();
                self.sending.remove(&key);
                self.refused.insert(key, super::words::not_sent(&said));
            }
            (Sent::AskBack { stack, .. }, None) => {
                self.sending.remove(&stack);
            }
            (Sent::AskBack { stack, words }, Some(said)) => {
                self.sending.remove(&stack);
                self.refused.insert(stack, super::words::not_sent(&said));
                if self.draft.text().is_empty() {
                    self.draft = TextField::new(words);
                }
            }
            (Sent::Dismissal { stack, seq }, None) => {
                self.sending.remove(&stack);
                self.dismissed(&stack, seq);
            }
            (Sent::Dismissal { stack, .. }, Some(said)) => {
                self.sending.remove(&stack);
                self.refused
                    .insert(stack, super::words::not_dismissed(&said));
            }
        }
        cx.notify();
    }

    fn dismissed(&mut self, key: &str, seq: u64) {
        let Some(at) = self.stacks.iter().position(|held| held.key() == key) else {
            return;
        };
        let room = self.stacks[at].room.clone();
        self.stacks[at].cards.retain(|card| card.seq != seq);
        self.picks.remove(&(room.clone(), seq));
        self.worded.remove(&(room, seq));
        if self.stacks[at].cards.is_empty() {
            let emptied = self.stacks[at].clone();
            self.take_off_desk(&emptied);
            return;
        }
        let showing = (self.selected_stack()).is_some_and(|shown| shown.key() == key);
        if showing {
            self.turn_desk_card(self.card);
        }
    }

    fn take_off_desk(&mut self, stack: &Stack) {
        let key = stack.key();
        let showing = (self.selected_stack()).is_some_and(|shown| shown.key() == key);
        self.stacks.retain(|held| held.key() != key);
        self.later.retain(|later| *later != key);
        let answered = |(room, seq): &(String, u64)| {
            let in_stack = stack.cards.iter().any(|card| card.seq == *seq);
            *room == stack.room && in_stack
        };
        self.picks.retain(|key, _| !answered(key));
        self.worded.retain(|key, _| !answered(key));
        if showing {
            self.draft = TextField::default();
            self.card_open = false;
            self.card = 0;
        }
        let last = self.stacks.len().saturating_sub(1);
        self.selected = self.selected.min(last);
    }
}
