//! Follow up's Waiting on you: the asks still open for the reader, read from chat's `Asks` as rooms'
//! heads move, one stack per asking thread, blocked stacks first, then the oldest, and stacks
//! waiting on their asker last; a stack's cards are answered one at a time and sent as one reply.
use std::collections::BTreeMap;

use chat::asking::{self, Choice};
use chat::{AskPlace, MsgRow, Principal};
use view::prelude::*;

use crate::Chat;

#[derive(Default)]
pub(crate) struct Desk {
    pub(crate) places: Loadable<Vec<AskPlace>>,
    pub(crate) now: u64,
    pub(crate) stacks: Vec<Stack>,
    pub(crate) selected: usize,
    pub(crate) card: usize,
    pub(crate) card_open: bool,
    pub(crate) draft: TextField,
    picks: BTreeMap<(String, u64), usize>,
    worded: BTreeMap<(String, u64), String>,
    later: Vec<String>,
    asked: Option<(Vec<(String, u64)>, u32)>,
}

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
}

/// One ask of a stack, with the thread hung under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Card {
    pub(crate) seq: u64,
    pub(crate) from: u64,
    pub(crate) question: String,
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
    pub(crate) text: String,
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

    pub(crate) fn picked(&self) -> usize {
        (self.cards.iter())
            .filter(|card| card.answer().is_some())
            .count()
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

impl Desk {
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

    pub(crate) fn asks_not_waiting_on_asker(&self) -> usize {
        (self.stacks.iter())
            .map(|stack| stack.cards.len() - stack.waiting_on_asker())
            .sum()
    }
}

fn stack_of(chat: &Chat, me: u64, place: &AskPlace) -> Option<Stack> {
    let root = place.thread;
    let first = place.asks.first()?;
    let names = chat.names.ready();
    let name = |who: &Principal| {
        names.map_or_else(|| crate::names::unnamed(who), |names| names.member(who))
    };
    let agent = |who: &Principal| names.is_some_and(|names| crate::message::agent(names, who));
    let held = (place.asks.iter().chain(&place.rows)).map(|row| (row.seq, row));
    let thread: BTreeMap<u64, &MsgRow> = held.filter(|(_, row)| !row.deleted).collect();
    let place_name = chat.room_name(&place.channel_id);
    let asked_in_a_reply = first.seq != root;
    let thread_name = (place.root.as_ref())
        .filter(|_| asked_in_a_reply)
        .map(|row| row.text.lines().next().unwrap_or_default().to_owned());
    let mut cards = Vec::new();
    for row in &place.asks {
        let Some(ask) = asking::read(&row.blocks) else {
            continue;
        };
        let key = (place.channel_id.clone(), row.seq);
        let after = thread.range(row.seq + 1..).map(|(_, reply)| *reply);
        let replies = after
            .map(|reply| Reply {
                from: reply.author.account().unwrap_or_default(),
                author: name(&reply.author),
                agent: agent(&reply.author),
                text: reply.text.clone(),
                at: reply.time,
                asks_back: reply.author == Principal::Account(me),
            })
            .collect();
        cards.push(Card {
            seq: row.seq,
            from: row.author.account().unwrap_or_default(),
            question: ask.question,
            options: ask.options,
            default: ask.default,
            asked_at: row.time,
            picked: chat.desk.picks.get(&key).copied(),
            worded: chat.desk.worded.get(&key).cloned(),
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
    })
}

#[cfg(not(feature = "notifier"))]
impl Chat {
    pub(crate) fn desk_now(&self) -> u64 {
        let block = self.widgets.now.unwrap_or_default();
        block.max(self.desk.now)
    }

    pub(crate) fn settle_asks(&mut self, touch: bool, cx: &mut Context<Self>) {
        let (Some(account), Some(rooms)) = (self.my_account(), self.channels.ready()) else {
            return;
        };
        let heads: Vec<(String, u64)> = (rooms.iter())
            .map(|info| (info.channel.id.clone(), info.head_seq))
            .collect();
        let rows = crate::unreads::rows_shown(touch);
        let asked = Some((heads, rows));
        if self.desk.asked == asked {
            return;
        }
        self.desk.asked = asked;
        let task = self.read_asks(account, rows, None, Vec::new(), cx);
        self.desk.places = match self.desk.places.take() {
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
                limit: Some(crate::unreads::PAGE),
            },
        };
        cx.land(cx.host().query(ask), move |chat, answer, cx| {
            let page = match answer {
                Ok(page) => page,
                Err(refusal) => {
                    cx.log_refused("the asks waiting on the reader", &refusal);
                    chat.desk.places = Loadable::Failed(refusal);
                    cx.notify();
                    return;
                }
            };
            gathered.extend(page.items);
            if let Some(next) = page.next {
                let task = chat.read_asks(account, rows, Some(next), gathered, cx);
                chat.desk.places = match chat.desk.places.take() {
                    Loadable::Ready(places) | Loadable::Reloading(places, _) => {
                        Loadable::Reloading(places, task)
                    }
                    _ => Loadable::Loading(task),
                };
                return;
            }
            let before = chat.desk.stacks.clone();
            chat.desk.places = Loadable::Ready(gathered);
            chat.restack(account);
            if chat.desk.stacks != before {
                cx.notify();
            }
        })
    }

    fn restack(&mut self, me: u64) {
        let places = self.desk.places.ready().cloned().unwrap_or_default();
        let stacks = (places.iter())
            .filter_map(|place| stack_of(self, me, place))
            .collect();
        let held = places
            .iter()
            .flat_map(|place| place.asks.iter().chain(&place.rows));
        self.desk.now = held.map(|row| row.time).max().unwrap_or_default();
        self.desk.stacks = stacks;
        let last = self.desk.stacks.len().saturating_sub(1);
        self.desk.selected = self.desk.selected.min(last);
    }
}

#[cfg(not(feature = "notifier"))]
impl Chat {
    pub(crate) fn point_desk_stack(&mut self, shown_at: usize) {
        let last = self.desk.stacks.len().saturating_sub(1);
        self.desk.selected = shown_at.min(last);
        self.desk.card = 0;
        self.desk.draft = TextField::default();
    }

    pub(crate) fn select_desk_stack(&mut self, shown_at: usize) {
        self.point_desk_stack(shown_at);
        self.desk.card_open = true;
    }

    pub(crate) fn close_desk_card(&mut self) {
        self.desk.card_open = false;
    }

    pub(crate) fn turn_desk_card(&mut self, card: usize) {
        let cards = (self.desk.selected_stack()).map_or(0, |stack| stack.cards.len());
        self.desk.card = card.min(cards.saturating_sub(1));
        self.desk.draft = TextField::default();
    }

    pub(crate) fn pick_desk_option(&mut self, option: usize) {
        let order = self.desk.blocked_first_then_oldest_waiting_last();
        let Some(&at) = order.get(self.desk.selected) else {
            return;
        };
        let stack = &mut self.desk.stacks[at];
        if let Some(card) = stack.cards.get_mut(self.desk.card) {
            card.picked = Some(option);
            card.worded = None;
            let picked = (stack.room.clone(), card.seq);
            self.desk.worded.remove(&picked);
            self.desk.picks.insert(picked, option);
        }
    }

    pub(crate) fn later_desk_stack(&mut self) {
        if let Some(stack) = self.desk.selected_stack() {
            let key = stack.key();
            self.desk.later.retain(|later| *later != key);
            self.desk.later.push(key);
        }
        self.desk.card_open = false;
        self.desk.card = 0;
    }

    pub(crate) fn send_desk_answers(&mut self, cx: &mut Context<Self>) {
        let Some(stack) = self.desk.selected_stack().cloned() else {
            return;
        };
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

    pub(crate) fn answer_desk_in_words(&mut self, cx: &mut Context<Self>) {
        let words = self.desk.draft.text().trim().to_owned();
        let order = self.desk.blocked_first_then_oldest_waiting_last();
        let at = order.get(self.desk.selected).copied();
        let (Some(at), false) = (at, words.is_empty()) else {
            return;
        };
        let stack = &mut self.desk.stacks[at];
        let Some(card) = stack.cards.get_mut(self.desk.card) else {
            return;
        };
        card.picked = None;
        card.worded = Some(words.clone());
        let key = (stack.room.clone(), card.seq);
        self.desk.picks.remove(&key);
        self.desk.worded.insert(key, words);
        self.desk.draft = TextField::default();
        let unanswered = (stack.cards.iter()).position(|card| card.answer().is_none());
        match unanswered {
            Some(next) => self.desk.card = next,
            None => self.send_desk_answers(cx),
        }
    }

    pub(crate) fn ask_desk_back(&mut self, cx: &mut Context<Self>) {
        let words = self
            .desk
            .draft
            .text()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let stack = self.desk.selected_stack().cloned();
        let (Some(stack), false) = (stack, words.is_empty()) else {
            return;
        };
        let Some(open) = stack.cards.get(self.desk.card) else {
            return;
        };
        let mut askers = vec![open.from];
        for card in &stack.cards {
            if !askers.contains(&card.from) {
                askers.push(card.from);
            }
        }
        let mentions: Vec<String> = (askers.into_iter())
            .map(|asker| crate::names::mention_token(&Principal::Account(asker)))
            .collect();
        let body = format!("{} **{words}** #{}", mentions.join(" "), chat::asking::TAG);
        self.desk.draft = TextField::default();
        self.post_in_thread(stack.room.clone(), stack.root, body, cx);
    }

    fn answer_desk_stack(&mut self, stack: &Stack, body: String, cx: &mut Context<Self>) {
        let key = stack.key();
        self.desk.stacks.retain(|held| held.key() != key);
        self.desk.later.retain(|later| *later != key);
        let answered = |(room, seq): &(String, u64)| {
            let in_stack = stack.cards.iter().any(|card| card.seq == *seq);
            *room == stack.room && in_stack
        };
        self.desk.picks.retain(|key, _| !answered(key));
        self.desk.worded.retain(|key, _| !answered(key));
        self.desk.draft = TextField::default();
        self.desk.card_open = false;
        self.desk.card = 0;
        let last = self.desk.stacks.len().saturating_sub(1);
        self.desk.selected = self.desk.selected.min(last);
        self.post_in_thread(stack.room.clone(), stack.root, body, cx);
        let read = vec![(stack.room.clone(), Some(stack.root), stack.last)];
        self.mark_unread_places(read, cx);
    }
}
