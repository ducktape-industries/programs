//! The lane rule: what a conversation becomes on its way to a model, by who wrote each block of it and
//! who reads it now (README). A seal goes back only to who reads it, and what another account's server
//! tool found, or a text cites, goes as the words its writer's adapter gives it (`Plain`), asked before
//! (`unread`). Whoever asks an adapter fits the request first, so an adapter's author never meets a seal
//! that isn't its own.
use std::collections::{BTreeMap, BTreeSet};

use model_wire::{Block, Lane, Message, Request, Target, UserBlock};

use crate::{Json, Plain, Seals, json};

const GO_ON: &str =
    "Your turn above was cut off before it was done. Go on with it from where it stopped.";

/// Which block of a request: the message's place in it, and the block's in the message.
pub type Place = (usize, usize);

pub type Plains = BTreeMap<Place, Plain>;

/// Who is asked, at the account the request's target names.
#[derive(Clone, Copy, Debug)]
pub struct Reader<'a> {
    pub provider: &'a str,
    pub seals: Seals,
}

fn said_by_its_writer(block: &Block) -> bool {
    match block {
        Block::ServerToolUse { .. } | Block::ServerToolResult { .. } => true,
        Block::Text { citations, .. } => !citations.is_empty(),
        _ => false,
    }
}

/// The blocks whose words only their writers' adapters know, by the provider that wrote them.
pub fn unread(request: &Request) -> BTreeMap<String, Vec<(Place, Json)>> {
    let mut unread: BTreeMap<String, Vec<(Place, Json)>> = BTreeMap::new();
    for (at, message) in request.messages.iter().enumerate() {
        let Message::Assistant { lane, blocks } = message else {
            continue;
        };
        for (within, block) in blocks.iter().enumerate() {
            if said_by_its_writer(block) {
                let of_it = unread.entry(lane.provider.clone()).or_default();
                of_it.push(((at, within), json(block)));
            }
        }
    }
    unread
}

struct Fitting<'a> {
    reader: Reader<'a>,
    model: &'a str,
    target: &'a Target,
    plains: &'a Plains,
    uses: ServerUses,
}

#[derive(Default)]
struct ServerUses {
    sent_sealed: BTreeSet<String>,
    answered: BTreeSet<String>,
}

impl Fitting<'_> {
    fn same_model(&self, lane: &Lane) -> bool {
        lane.provider == self.reader.provider && lane.model == self.model
    }

    fn asks_the_account_of(&self, lane: &Lane) -> bool {
        let Target::Pinned { service, account } = self.target else {
            return false;
        };
        let asked =
            lane.service.as_ref() == Some(service) && lane.account.as_ref() == Some(account);
        lane.provider == self.reader.provider && asked
    }

    fn reads_reasoning(&self, lane: &Lane, sealed: bool) -> bool {
        let read = match self.reader.seals {
            Seals::Model => sealed,
            Seals::Account => sealed && self.asks_the_account_of(lane),
            Seals::Nobody => !sealed,
            Seals::Other(_) => false,
        };
        read && self.same_model(lane)
    }

    fn answers(&self, place: Place) -> Option<&String> {
        self.plains.get(&place)?.answers.as_ref()
    }

    fn words(&self, place: Place) -> Option<Block> {
        let text = self.plains.get(&place)?.words.clone();
        let text = text.filter(|text| !text.is_empty())?;
        Some(Block::Text {
            text,
            citations: Vec::new(),
        })
    }

    fn server_uses(&self, messages: &[Message]) -> ServerUses {
        let mut uses = ServerUses::default();
        let mut readable = BTreeSet::new();
        let mut in_newest_turn = BTreeSet::new();
        for (at, message) in messages.iter().enumerate() {
            let Message::Assistant { lane, blocks } = message else {
                continue;
            };
            in_newest_turn.clear();
            let own = self.asks_the_account_of(lane);
            for (within, block) in blocks.iter().enumerate() {
                match block {
                    Block::ServerToolUse { id, .. } if own => {
                        readable.insert(id.clone());
                        in_newest_turn.insert(id.clone());
                    }
                    Block::ServerToolResult { .. } => {
                        let Some(id) = self.answers((at, within)) else {
                            continue;
                        };
                        let pairs_with_a_readable_use = own && readable.contains(id);
                        if pairs_with_a_readable_use {
                            uses.sent_sealed.insert(id.clone());
                        }
                        uses.answered.insert(id.clone());
                    }
                    _ => {}
                }
            }
        }
        uses.sent_sealed.extend(in_newest_turn);
        uses
    }

    fn goes_sealed(&self, block: &Block, place: Place, lane: &Lane) -> bool {
        let paired = match block {
            Block::ServerToolUse { id, .. } => self.uses.sent_sealed.contains(id),
            Block::ServerToolResult { .. } => self
                .answers(place)
                .is_none_or(|id| self.uses.sent_sealed.contains(id)),
            _ => true,
        };
        paired && self.asks_the_account_of(lane)
    }

    fn runs_nowhere(&self, block: &Block, place: Place, lane: &Lane) -> bool {
        let unanswered = match block {
            Block::ServerToolUse { id, .. } => !self.uses.answered.contains(id),
            _ => false,
        };
        unanswered && !self.goes_sealed(block, place, lane)
    }

    fn fitted(&self, block: &Block, place: Place, lane: &Lane) -> Option<Block> {
        match block {
            Block::Text { citations, .. }
                if citations.is_empty() || self.asks_the_account_of(lane) =>
            {
                Some(block.clone())
            }
            Block::Text { .. } => self.words(place),
            Block::Reasoning { sealed, .. } => self
                .reads_reasoning(lane, sealed.is_some())
                .then(|| block.clone()),
            Block::Redacted { .. } => self.reads_reasoning(lane, true).then(|| block.clone()),
            Block::ToolUse { .. } => Some(block.clone()),
            Block::ServerToolUse { .. } if self.runs_nowhere(block, place, lane) => None,
            Block::ServerToolUse { .. } | Block::ServerToolResult { .. }
                if self.goes_sealed(block, place, lane) =>
            {
                Some(block.clone())
            }
            Block::ServerToolUse { .. } | Block::ServerToolResult { .. } => self.words(place),
            Block::Summary {
                sealed: Some(_), ..
            } if self.same_model(lane) && self.asks_the_account_of(lane) => Some(block.clone()),
            Block::Summary { text, .. } => Some(Block::Summary {
                text: text.clone(),
                sealed: None,
            }),
            Block::Image { .. } | Block::Kept { .. } | Block::Undrawn { .. } | Block::Unknown => {
                None
            }
        }
    }

    fn turn(&self, at: usize, blocks: &[Block], lane: &Lane) -> Vec<Block> {
        let placed = || {
            let places = blocks.iter().enumerate();
            places.map(|(within, block)| ((at, within), block))
        };
        let sent = placed()
            .filter_map(|(place, block)| self.fitted(block, place, lane))
            .collect();
        let leaves_a_use_out = placed().any(|(place, block)| self.runs_nowhere(block, place, lane));
        match leaves_a_use_out {
            true => without_reasoning_at_its_end(sent),
            false => sent,
        }
    }

    fn ends_in_a_turn_another_account_paused(&self, messages: &[Message]) -> bool {
        let Some(Message::Assistant { lane, blocks }) = messages.last() else {
            return false;
        };
        let ran_a_server_tool = blocks.iter().any(|block| {
            matches!(
                block,
                Block::ServerToolUse { .. } | Block::ServerToolResult { .. }
            )
        });
        ran_a_server_tool && !self.asks_the_account_of(lane)
    }
}

fn without_reasoning_at_its_end(mut blocks: Vec<Block>) -> Vec<Block> {
    let is_reasoning =
        |block: &Block| matches!(block, Block::Reasoning { .. } | Block::Redacted { .. });
    let spoken = blocks.iter().rposition(|block| !is_reasoning(block));
    blocks.truncate(spoken.map_or(0, |last| last + 1));
    blocks
}

fn asked_to_go_on(mut messages: Vec<Message>) -> Vec<Message> {
    if let Some(Message::Assistant { lane, blocks }) = messages.pop() {
        let blocks = without_reasoning_at_its_end(blocks);
        if !blocks.is_empty() {
            messages.push(Message::Assistant { lane, blocks });
        }
    }
    let ends_in_a_turn = matches!(messages.last(), Some(Message::Assistant { .. }));
    if ends_in_a_turn {
        let text = GO_ON.to_owned();
        messages.push(Message::User {
            blocks: vec![UserBlock::Text { text }],
        });
    }
    messages
}

/// The request as its reader is asked it. `plains` holds what each block of `unread` was answered; one
/// that is missing, as its provider has no adapter here, says nothing.
pub fn fit(request: &Request, reader: Reader, plains: &Plains) -> Request {
    let mut fitting = Fitting {
        reader,
        model: &request.model,
        target: &request.target,
        plains,
        uses: ServerUses::default(),
    };
    fitting.uses = fitting.server_uses(&request.messages);
    let messages = request.messages.iter().enumerate();
    let messages = messages.map(|(at, message)| match message {
        Message::User { .. } => message.clone(),
        Message::Assistant { lane, blocks } => Message::Assistant {
            lane: lane.clone(),
            blocks: fitting.turn(at, blocks, lane),
        },
    });
    let messages = messages.collect();
    let messages = match fitting.ends_in_a_turn_another_account_paused(&request.messages) {
        true => asked_to_go_on(messages),
        false => messages,
    };
    Request {
        messages,
        ..request.clone()
    }
}
