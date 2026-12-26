//! What a request becomes on its way to a model: a seal goes back only to what reads it, a server tool's use
//! still to run is left out where its reader can't run it, other server blocks and citations go as words, other
//! reasoning is left out, a call's id fits, and changed tools go as the model takes them (README, the lane rule).
use std::collections::BTreeSet;

use crate::{Block, Lane, Message, Request, Target, Tool, UserBlock, anthropic, codex, google};

const GO_ON: &str =
    "Your turn above was cut off before it was done. Go on with it from where it stopped.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    Model,
    Account,
}

fn reasoning_scope(provider: &str) -> Option<Scope> {
    match provider {
        anthropic::PROVIDER => Some(Scope::Model),
        codex::PROVIDER | google::PROVIDER => Some(Scope::Account),
        _ => None,
    }
}

struct Reader<'a> {
    provider: &'a str,
    model: &'a str,
    target: &'a Target,
}

impl Reader<'_> {
    fn same_model(&self, lane: &Lane) -> bool {
        lane.provider == self.provider && lane.model == self.model
    }

    fn asks_the_account_of(&self, lane: &Lane) -> bool {
        let (Target::Pinned { service, account } | Target::Preferred { service, account }) =
            self.target
        else {
            return false;
        };
        let asked =
            lane.service.as_ref() == Some(service) && lane.account.as_ref() == Some(account);
        lane.provider == self.provider && asked
    }

    fn same_account(&self, lane: &Lane) -> bool {
        let judged = self.target == &Target::Unnamed && lane.provider == self.provider;
        judged || self.asks_the_account_of(lane)
    }

    fn reads_reasoning(&self, lane: &Lane) -> bool {
        match reasoning_scope(&lane.provider) {
            Some(Scope::Model) => self.same_model(lane),
            Some(Scope::Account) => self.same_model(lane) && self.asks_the_account_of(lane),
            None => false,
        }
    }

    fn takes_tool_changes(&self) -> bool {
        self.provider == anthropic::PROVIDER && anthropic::takes_tool_changes(self.model)
    }
}

pub fn tool_id(provider: &str, id: &str) -> String {
    match provider {
        anthropic::PROVIDER => anthropic::tool_id(id),
        _ => id.to_owned(),
    }
}

fn words(lane: &Lane, block: &Block) -> Option<Block> {
    let text = match lane.provider.as_str() {
        anthropic::PROVIDER => anthropic::plain(block),
        codex::PROVIDER => codex::plain(block),
        google::PROVIDER => google::plain(block),
        _ => match block {
            Block::Text { text, .. } => Some(text.clone()),
            _ => None,
        },
    };
    let text = text.filter(|text| !text.is_empty())?;
    Some(Block::Text {
        text,
        citations: Vec::new(),
    })
}

#[derive(Default)]
struct ServerUses {
    sent_sealed: BTreeSet<String>,
    answered: BTreeSet<String>,
}

fn server_uses(messages: &[Message], reader: &Reader) -> ServerUses {
    let mut uses = ServerUses::default();
    let mut readable = BTreeSet::new();
    let mut in_newest_turn = BTreeSet::new();
    for message in messages {
        let Message::Assistant { lane, blocks } = message else {
            continue;
        };
        in_newest_turn.clear();
        let own = reader.same_account(lane);
        for block in blocks {
            match block {
                Block::ServerToolUse { id, .. } if own => {
                    readable.insert(id.clone());
                    in_newest_turn.insert(id.clone());
                }
                Block::ServerToolResult { sealed } => {
                    let Some(id) = anthropic::answers(sealed) else {
                        continue;
                    };
                    let pairs_with_a_readable_use = own && readable.contains(&id);
                    if pairs_with_a_readable_use {
                        uses.sent_sealed.insert(id.clone());
                    }
                    uses.answered.insert(id);
                }
                _ => {}
            }
        }
    }
    uses.sent_sealed.extend(in_newest_turn);
    uses
}

fn goes_sealed(block: &Block, lane: &Lane, reader: &Reader, uses: &ServerUses) -> bool {
    let paired = match block {
        Block::ServerToolUse { id, .. } => uses.sent_sealed.contains(id),
        Block::ServerToolResult { sealed } => {
            anthropic::answers(sealed).is_none_or(|id| uses.sent_sealed.contains(&id))
        }
        _ => true,
    };
    paired && reader.same_account(lane)
}

fn runs_nowhere(block: &Block, lane: &Lane, reader: &Reader, uses: &ServerUses) -> bool {
    let unanswered = match block {
        Block::ServerToolUse { id, .. } => !uses.answered.contains(id),
        _ => false,
    };
    unanswered && !goes_sealed(block, lane, reader, uses)
}

fn fitted(block: &Block, lane: &Lane, reader: &Reader, uses: &ServerUses) -> Option<Block> {
    match block {
        Block::Text { citations, .. } if citations.is_empty() || reader.same_account(lane) => {
            Some(block.clone())
        }
        Block::Text { .. } => words(lane, block),
        Block::Reasoning {
            sealed: Some(_), ..
        }
        | Block::Redacted { .. }
            if reader.reads_reasoning(lane) =>
        {
            Some(block.clone())
        }
        Block::Reasoning { .. } | Block::Redacted { .. } => None,
        Block::ToolUse { id, name, input } => Some(Block::ToolUse {
            id: tool_id(reader.provider, id),
            name: name.clone(),
            input: input.clone(),
        }),
        Block::ServerToolUse { .. } if runs_nowhere(block, lane, reader, uses) => None,
        Block::ServerToolUse { .. } | Block::ServerToolResult { .. }
            if goes_sealed(block, lane, reader, uses) =>
        {
            Some(block.clone())
        }
        Block::ServerToolUse { .. } | Block::ServerToolResult { .. } => words(lane, block),
        Block::Summary {
            sealed: Some(_), ..
        } if reader.same_model(lane) && reader.same_account(lane) => Some(block.clone()),
        Block::Summary { text, .. } => Some(Block::Summary {
            text: text.clone(),
            sealed: None,
        }),
        Block::Image { .. } | Block::Kept { .. } | Block::Undrawn { .. } | Block::Unknown => None,
    }
}

fn without_reasoning_at_its_end(mut blocks: Vec<Block>) -> Vec<Block> {
    let is_reasoning =
        |block: &Block| matches!(block, Block::Reasoning { .. } | Block::Redacted { .. });
    let spoken = blocks.iter().rposition(|block| !is_reasoning(block));
    blocks.truncate(spoken.map_or(0, |last| last + 1));
    blocks
}

fn assistant(blocks: &[Block], lane: &Lane, reader: &Reader, uses: &ServerUses) -> Vec<Block> {
    let sent = blocks
        .iter()
        .filter_map(|block| fitted(block, lane, reader, uses))
        .collect();
    let leaves_a_use_out = blocks
        .iter()
        .any(|block| runs_nowhere(block, lane, reader, uses));
    match leaves_a_use_out {
        true => without_reasoning_at_its_end(sent),
        false => sent,
    }
}

fn ends_in_a_turn_another_account_paused(messages: &[Message], reader: &Reader) -> bool {
    let Some(Message::Assistant { lane, blocks }) = messages.last() else {
        return false;
    };
    let ran_a_server_tool = blocks.iter().any(|block| {
        matches!(
            block,
            Block::ServerToolUse { .. } | Block::ServerToolResult { .. }
        )
    });
    ran_a_server_tool && !reader.same_account(lane)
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

fn user(block: &UserBlock, reader: &Reader) -> Option<UserBlock> {
    match block {
        UserBlock::Result {
            call,
            failed,
            content,
        } => Some(UserBlock::Result {
            call: tool_id(reader.provider, call),
            failed: *failed,
            content: content.clone(),
        }),
        UserBlock::Tools { .. } if !reader.takes_tool_changes() => None,
        other => Some(other.clone()),
    }
}

fn changed(request: &Request) -> Vec<Tool> {
    let mut tools = request.tools.clone();
    for message in &request.messages {
        let Message::User { blocks } = message else {
            continue;
        };
        for block in blocks {
            let UserBlock::Tools { defined, withdrawn } = block else {
                continue;
            };
            tools.retain(|tool| !withdrawn.contains(&tool.name));
            for tool in defined {
                match tools.iter_mut().find(|now| now.name == tool.name) {
                    Some(now) => *now = tool.clone(),
                    None => tools.push(tool.clone()),
                }
            }
        }
    }
    tools
}

pub fn fit(request: &Request, provider: &str) -> Request {
    let reader = Reader {
        provider,
        model: &request.model,
        target: &request.target,
    };
    let uses = server_uses(&request.messages, &reader);
    let messages = request
        .messages
        .iter()
        .map(|message| match message {
            Message::User { blocks } => Message::User {
                blocks: blocks
                    .iter()
                    .filter_map(|block| user(block, &reader))
                    .collect(),
            },
            Message::Assistant { lane, blocks } => Message::Assistant {
                lane: lane.clone(),
                blocks: assistant(blocks, lane, &reader, &uses),
            },
        })
        .collect();
    let messages = match ends_in_a_turn_another_account_paused(&request.messages, &reader) {
        true => asked_to_go_on(messages),
        false => messages,
    };
    let tools = match reader.takes_tool_changes() {
        true => request.tools.clone(),
        false => changed(request),
    };
    Request {
        model: request.model.clone(),
        max_tokens: request.max_tokens,
        thinking: request.thinking,
        system: request.system.clone(),
        tools,
        server_tools: request.server_tools.clone(),
        messages,
        target: request.target.clone(),
        cache_key: request.cache_key.clone(),
        compaction_instruction: request.compaction_instruction.clone(),
    }
}
