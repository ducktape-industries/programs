//! Whom a chat message or another program's placed note wakes among the agents harness runs: for a
//! person's top-level `@agents` every agent of its room, else at most one, the first agent it tags,
//! or for a person's untagged message the agent it answers; its other tags wait for a handoff.
use ::program::{Error, ExecCtx, Principal, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations::{Block, Mark, MsgRow};
use identity_contract::{AccountNumber, Kind};
use store::Map;

pub(crate) const FLOORS: Map<(String, u64), Floor> = Map::new("floor/");
pub(crate) const HELD_TAGS: Map<(AccountNumber, String, u64), Vec<HeldTag>> = Map::new("held-tag/");

/// The newest message of a thread harness heard, whom it tagged and whom it was said to.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Floor {
    pub seq: u64,
    pub author: Principal,
    pub tagged: Vec<AccountNumber>,
    pub said_to: Vec<AccountNumber>,
}

/// A message that tagged an agent while the agent it tagged first was the one woken.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct HeldTag {
    pub seq: u64,
    pub author: Principal,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Heard {
    Mention,
    Direct,
    Thread,
    Listen,
    Watch,
    Waited,
    Notice,
    Reaction,
    Agents,
}

impl Heard {
    pub(crate) fn addressed(self) -> bool {
        matches!(self, Heard::Mention | Heard::Direct)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wake {
    Now,
    Held,
    Not,
}

/// What decides a wake, read from the message itself whichever relation brought it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Facts {
    pub first_agent: Option<AccountNumber>,
    pub tags_recipient: bool,
    pub said_to_recipient: bool,
    pub reply: bool,
    pub by_person: bool,
    pub person_calls_agents: bool,
}

pub(crate) fn decide(heard: Heard, facts: &Facts, recipient: AccountNumber) -> Wake {
    let chat_talk = is_chat_talk(heard);
    if !chat_talk {
        return match heard {
            Heard::Direct | Heard::Notice => Wake::Now,
            _ => Wake::Not,
        };
    }
    if facts.person_calls_agents {
        return Wake::Now;
    }
    if heard == Heard::Agents {
        return Wake::Not;
    }
    if let Some(first) = facts.first_agent {
        return match (first == recipient, facts.tags_recipient) {
            (true, _) => Wake::Now,
            (false, true) => Wake::Held,
            (false, false) => Wake::Not,
        };
    }
    let answers_recipient = !facts.reply || facts.said_to_recipient;
    let wakes = facts.by_person && answers_recipient;
    match wakes {
        true => Wake::Now,
        false => Wake::Not,
    }
}

fn is_chat_talk(heard: Heard) -> bool {
    matches!(
        heard,
        Heard::Mention | Heard::Thread | Heard::Listen | Heard::Agents
    )
}

pub(crate) fn tagged(blocks: &[Block]) -> Vec<AccountNumber> {
    let mut tagged = Vec::new();
    let spans = conversations::every_block(blocks).flat_map(Block::spans);
    for mark in spans.flat_map(|span| &span.marks) {
        let Mark::Mention(Principal::Account(account)) = mark else {
            continue;
        };
        if !tagged.contains(account) {
            tagged.push(*account);
        }
    }
    tagged
}

fn is_call(blocks: &[Block]) -> bool {
    let mut mentions_someone = false;
    for block in conversations::every_block(blocks) {
        let speaks_in_spans = matches!(
            block,
            Block::Paragraph(_) | Block::Quote(_) | Block::Details { .. }
        );
        if !speaks_in_spans {
            return false;
        }
        for span in block.spans() {
            let mentions = (span.marks.iter())
                .any(|mark| matches!(mark, Mark::Mention(Principal::Account(_))));
            let says_words =
                (span.text.chars()).any(|c| !c.is_whitespace() && !c.is_ascii_punctuation());
            mentions_someone |= mentions;
            let says_more_than_tags = says_words && !mentions;
            if says_more_than_tags {
                return false;
            }
        }
    }
    mentions_someone
}

pub(crate) fn root(row: &MsgRow) -> u64 {
    row.thread.unwrap_or(row.seq)
}

fn said_to(
    before: Option<&Floor>,
    author: &Principal,
    tagged: &[AccountNumber],
) -> Vec<AccountNumber> {
    if !tagged.is_empty() {
        return tagged.to_vec();
    }
    let Some(before) = before else {
        return Vec::new();
    };
    let not_author = |account: &&AccountNumber| Principal::Account(**account) != *author;
    let others: Vec<AccountNumber> = before.tagged.iter().filter(not_author).copied().collect();
    if !others.is_empty() {
        return others;
    }
    if before.author == *author {
        return before.said_to.clone();
    }
    match before.author {
        Principal::Account(previous) => vec![previous],
        Principal::Root => Vec::new(),
    }
}

pub(crate) fn said_to_by(
    ctx: &ExecCtx,
    row: &MsgRow,
    unknown_before: Option<AccountNumber>,
) -> Result<Vec<AccountNumber>, Error> {
    let key = (crate::rooms::room(&row).clone(), root(row));
    let before = FLOORS.get(ctx, &key)?;
    let (said, moved) = floor_after(before.as_ref(), row, unknown_before);
    if let Some(floor) = moved {
        FLOORS.put(ctx, &key, &floor);
    }
    Ok(said)
}

fn floor_after(
    before: Option<&Floor>,
    row: &MsgRow,
    unknown_before: Option<AccountNumber>,
) -> (Vec<AccountNumber>, Option<Floor>) {
    if let Some(kept) = before.filter(|kept| kept.seq == row.seq) {
        return (kept.said_to.clone(), None);
    }
    let tagged = tagged(&row.blocks);
    let reply_to_an_unheard_thread = before.is_none() && tagged.is_empty() && row.thread.is_some();
    if reply_to_an_unheard_thread {
        let Some(claimant) = unknown_before else {
            return (Vec::new(), None);
        };
        let floor = Floor {
            seq: row.seq,
            author: row.author.clone(),
            tagged,
            said_to: vec![claimant],
        };
        return (vec![claimant], Some(floor));
    }
    let said = said_to(before, &row.author, &tagged);
    let newest = before.is_none_or(|kept| kept.seq < row.seq);
    let a_call_leaves_the_floor = before.is_some() && is_call(&row.blocks);
    let moves = newest && !a_call_leaves_the_floor;
    let moved = moves.then(|| Floor {
        seq: row.seq,
        author: row.author.clone(),
        tagged,
        said_to: said.clone(),
    });
    (said, moved)
}

/// How one recipient hears a chat message: its wake, and when it is the one woken for several
/// tagged agents, the others it may hand the message to.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Hearing {
    pub wake: Wake,
    pub also_tagged: Vec<AccountNumber>,
}

/// The agent a relation brought a message to, and whether its choices let the message reach it.
pub(crate) struct Hearer {
    pub agent: AccountNumber,
    pub will_be_told: bool,
}

pub(crate) fn hear(
    ctx: &ExecCtx,
    row: &MsgRow,
    heard: Heard,
    hearer: Hearer,
    takes_tag: impl Fn(AccountNumber) -> Result<bool, Error>,
) -> Result<Hearing, Error> {
    let chat_talk = is_chat_talk(heard);
    if !chat_talk {
        let facts = Facts::default();
        let wake = decide(heard, &facts, hearer.agent);
        let also_tagged = Vec::new();
        return Ok(Hearing { wake, also_tagged });
    }
    let recipient = hearer.agent;
    let claims_an_empty_floor = hearer.will_be_told.then_some(recipient);
    let said_to = said_to_by(ctx, row, claims_an_empty_floor)?;
    let tagged = tagged(&row.blocks);
    let agents = tagged_agents(&row.author, &tagged, takes_tag)?;
    let first_agent = agents.first().copied();
    let calls_agents = conversations::attributed::calls_agents(row);
    let asks_who_wrote = first_agent.is_none() || calls_agents;
    let written_by_person = match asks_who_wrote {
        true => person(ctx, &row.author)?,
        false => false,
    };
    let person_calls_agents = calls_agents && written_by_person;
    let by_person = first_agent.is_none() && written_by_person;
    let facts = Facts {
        first_agent,
        tags_recipient: tagged.contains(&recipient),
        said_to_recipient: said_to.contains(&recipient),
        reply: row.thread.is_some(),
        by_person,
        person_calls_agents,
    };
    let wake = decide(heard, &facts, recipient);
    let first = first_agent == Some(recipient) && !facts.person_calls_agents;
    let also_tagged = match first {
        true => agents.into_iter().skip(1).collect(),
        false => Vec::new(),
    };
    Ok(Hearing { wake, also_tagged })
}

fn tagged_agents(
    author: &Principal,
    tagged: &[AccountNumber],
    takes_tag: impl Fn(AccountNumber) -> Result<bool, Error>,
) -> Result<Vec<AccountNumber>, Error> {
    let mut agents = Vec::new();
    for account in tagged {
        let is_author = Principal::Account(*account) == *author;
        if is_author {
            continue;
        }
        if takes_tag(*account)? {
            agents.push(*account);
        }
    }
    Ok(agents)
}

fn person(ctx: &QueryCtx, author: &Principal) -> Result<bool, Error> {
    let Principal::Account(account) = author else {
        return Ok(false);
    };
    let profile = crate::agents::profile(ctx, *account)?;
    Ok(profile.is_some_and(|profile| profile.kind == Kind::User))
}

pub(crate) fn hear_placed(
    ctx: &QueryCtx,
    author: &Principal,
    placed: &attribution::Placed,
    heard: Heard,
    recipient: AccountNumber,
    takes_tag: impl Fn(AccountNumber) -> Result<bool, Error>,
) -> Result<Hearing, Error> {
    let agents = tagged_agents(author, &placed.mentioned, takes_tag)?;
    let by_person = match agents.first() {
        Some(_) => false,
        None => person(ctx, author)?,
    };
    Ok(placed_hearing(placed, heard, recipient, agents, by_person))
}

pub(crate) fn placed_hearing(
    placed: &attribution::Placed,
    heard: Heard,
    recipient: AccountNumber,
    agents: Vec<AccountNumber>,
    by_person: bool,
) -> Hearing {
    let first_agent = agents.first().copied();
    let facts = Facts {
        first_agent,
        tags_recipient: placed.mentioned.contains(&recipient),
        said_to_recipient: heard == Heard::Thread,
        reply: true,
        by_person,
        person_calls_agents: false,
    };
    let wake = match decide(heard, &facts, recipient) {
        Wake::Held => Wake::Not,
        decided => decided,
    };
    let also_tagged = match first_agent == Some(recipient) {
        true => agents.into_iter().skip(1).collect(),
        false => Vec::new(),
    };
    Hearing { wake, also_tagged }
}

pub(crate) fn hold(
    ctx: &ExecCtx,
    agent: AccountNumber,
    row: &MsgRow,
    text: String,
) -> Result<(), Error> {
    let key = (agent, crate::rooms::room(&row).clone(), root(row));
    let mut held = HELD_TAGS.get(ctx, &key)?.unwrap_or_default();
    let already = held.iter().any(|tag| tag.seq == row.seq);
    if !already {
        let author = row.author.clone();
        held.push(HeldTag {
            seq: row.seq,
            author,
            text,
        });
        HELD_TAGS.put(ctx, &key, &held);
    }
    Ok(())
}

pub(crate) fn take_held(
    ctx: &ExecCtx,
    agent: AccountNumber,
    row: &MsgRow,
) -> Result<Vec<HeldTag>, Error> {
    let key = (agent, crate::rooms::room(&row).clone(), root(row));
    let held = HELD_TAGS.get(ctx, &key)?.unwrap_or_default();
    if !held.is_empty() {
        HELD_TAGS.remove(ctx, &key);
    }
    Ok(held)
}

#[cfg(test)]
mod tests;
