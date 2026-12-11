//! What conversations tells attribution as a message is posted, edited or deleted: who it is for
//! (mentioned, a direct message's counterpart, a thread's people, listeners, a notice's concerns,
//! and who takes its turn), none where they turned it off (a direct room's agent aside), who watches.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, Reply, unexpected_reply};
use attribution::{Actor, Object, Reason, Relation, Update};
use borsh::{BorshDeserialize, BorshSerialize};
use store::{PageRequest, PageResponse};

use crate::hearing::{Hearing, TopLevel};
use crate::listen::{InRoom, in_room, listeners, manager, watchers};
use crate::state::{MENTIONED, MESSAGE_IDS, PARTICIPANTS, TURNS, message};
use crate::turn::{Hears, Said, Who};
use crate::{AccountNumber, Block, Kind, Mark, MsgRow, Principal, RoomMention};

pub const MESSAGE: &str = "message";
pub const DIRECT: &str = "direct";
pub const THREAD: &str = "thread";
pub const LISTEN: &str = "listen";
pub const WATCH: &str = "watch";
pub const AGENTS: &str = "agents";
pub const CHANNEL: &str = "channel";
pub const HERE: &str = "here";
pub const NOTICE: &str = "notice";
pub const REACTION: &str = "reaction";
pub const TURN: &str = "turn";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Reacted {
    pub message_id: String,
    pub emoji: String,
}

pub fn mentioned(blocks: &[Block]) -> impl Iterator<Item = AccountNumber> + '_ {
    crate::every_block(blocks)
        .flat_map(Block::spans)
        .flat_map(|span| &span.marks)
        .filter_map(|mark| match mark {
            Mark::Mention(Principal::Account(number)) => Some(*number),
            _ => None,
        })
}

pub fn room_mentions(blocks: &[Block]) -> impl Iterator<Item = RoomMention> + '_ {
    crate::every_block(blocks)
        .flat_map(Block::spans)
        .flat_map(|span| &span.marks)
        .filter_map(|mark| match mark {
            Mark::RoomMention(mention) => Some(*mention),
            _ => None,
        })
}

fn tagged(row: &MsgRow) -> Vec<AccountNumber> {
    let named: Vec<AccountNumber> = match row.notice() {
        Some(notice) => notice.concerns.clone(),
        None => mentioned(&row.blocks).collect(),
    };
    let mut tags = Vec::new();
    for account in named {
        if !tags.contains(&account) {
            tags.push(account);
        }
    }
    tags
}

pub fn calls_agents(row: &MsgRow) -> bool {
    let top_level = row.thread.is_none();
    let calls = room_mentions(&row.blocks).any(RoomMention::wakes_agents);
    top_level && calls
}

pub fn calls_people(row: &MsgRow) -> Option<&'static str> {
    let calls: Vec<RoomMention> = room_mentions(&row.blocks).collect();
    let everyone =
        |mention: &RoomMention| matches!(mention, RoomMention::Channel | RoomMention::All);
    match (
        calls.iter().any(everyone),
        calls.contains(&RoomMention::Here),
    ) {
        (true, _) => Some(CHANNEL),
        (false, true) => Some(HERE),
        (false, false) => None,
    }
}

fn thread_before(ctx: &QueryCtx, row: &MsgRow) -> Result<Vec<AccountNumber>, Error> {
    let Some(root) = row.thread else {
        return Ok(Vec::new());
    };
    let opened = message(ctx, &row.root_key, root)?;
    let thread = (crate::state::seq_key(&row.root_key), root);
    let repliers = PARTICIPANTS
        .scan(ctx, PARTICIPANTS.prefix_of(&thread))?
        .into_iter()
        .filter(|(_, first)| *first < row.seq)
        .map(|((_, _, author), _)| author);
    let named = MENTIONED
        .scan(ctx, MENTIONED.prefix_of(&thread))?
        .into_iter()
        .filter(|(_, first)| *first < row.seq)
        .map(|((_, _, named), _)| named);
    Ok(std::iter::once(opened.author)
        .chain(repliers)
        .chain(named)
        .filter_map(|principal| principal.account())
        .chain(mentioned(&opened.blocks))
        .collect())
}

pub(crate) fn relations(
    row: &MsgRow,
    peers: &[AccountNumber],
    thread: &[AccountNumber],
    listeners: &[AccountNumber],
    room: &InRoom,
    watchers: &[AccountNumber],
    muted: &BTreeSet<AccountNumber>,
) -> Vec<Relation> {
    if row.deleted {
        return Vec::new();
    }
    let mut held = BTreeSet::new();
    match row.notice() {
        Some(notice) => {
            for number in &notice.concerns {
                held.insert((*number, Reason::Defined(NOTICE.into())));
            }
        }
        None => {
            for number in thread {
                held.insert((*number, Reason::Defined(THREAD.into())));
            }
            for number in mentioned(&row.blocks) {
                held.insert((number, Reason::Mention));
            }
            for &peer in peers {
                held.insert((peer, Reason::Defined(DIRECT.into())));
            }
            if let Some(called) = calls_people(row) {
                for number in &room.people {
                    let related = held.iter().any(|(account, _)| account == number);
                    if !related {
                        held.insert((*number, Reason::Defined(called.into())));
                    }
                }
            }
            if calls_agents(row) {
                for number in &room.agents {
                    let related = held.iter().any(|(account, _)| account == number);
                    if !related {
                        held.insert((*number, Reason::Defined(AGENTS.into())));
                    }
                }
            }
            for number in listeners {
                let related = held.iter().any(|(account, _)| account == number);
                if !related {
                    held.insert((*number, Reason::Defined(LISTEN.into())));
                }
            }
        }
    }
    held.retain(|(number, _)| !muted.contains(number));
    for number in watchers {
        let related = held.iter().any(|(account, _)| account == number);
        if !related {
            held.insert((*number, Reason::Defined(WATCH.into())));
        }
    }
    held.into_iter()
        .filter(|(number, _)| *number != 0 && row.author != Principal::Account(*number))
        .map(|(recipient, reason)| Relation {
            recipient,
            reason,
            detail: Vec::new(),
        })
        .collect()
}

pub fn revision(row: &MsgRow) -> u64 {
    2 * u64::from(row.rev) + u64::from(row.deleted)
}

pub(crate) fn report(
    ctx: &ExecCtx,
    sender: &Principal,
    old: Option<&MsgRow>,
    row: &MsgRow,
) -> Result<(), Error> {
    let turn = turned_to(ctx, row)?;
    let after = reached(ctx, old, row, turn)?;
    let unrelated = after.is_empty() && (old.is_none() || !held(ctx, row)?);
    if unrelated {
        return Ok(());
    }
    let actor = match sender {
        Principal::Account(number) => Actor::Account(*number),
        Principal::Root => Actor::System,
    };
    let update = Update {
        object: Object {
            kind: MESSAGE.into(),
            id: row.message_id.clone(),
        },
        revision: revision(row),
        actor,
        relations: after,
        transfers: Vec::new(),
    };
    ctx.emit(
        attribution::PROGRAM,
        &attribution::Op::Attribute(update),
        Reply::Wanted,
    );
    Ok(())
}

fn reached(
    ctx: &QueryCtx,
    old: Option<&MsgRow>,
    row: &MsgRow,
    turn: Vec<AccountNumber>,
) -> Result<Vec<Relation>, Error> {
    let thread = thread_before(ctx, row)?;
    let listening = listeners(ctx, row)?;
    let watching = watchers(ctx, row)?;
    let calls = |row: &MsgRow| calls_agents(row) || calls_people(row).is_some();
    let either_calls = calls(row) || old.is_some_and(calls);
    let room = match either_calls {
        true => in_room(ctx, row)?,
        false => InRoom::default(),
    };
    let peers = crate::opened::peers(ctx, &row.root_key)?.unwrap_or_default();
    let related = |row: &MsgRow, muted: &BTreeSet<AccountNumber>| {
        relations(row, &peers, &thread, &listening, &room, &watching, muted)
    };
    let peer_agents = peer_agents(ctx, &peers)?;
    let asked: BTreeSet<AccountNumber> = related(row, &BTreeSet::new())
        .into_iter()
        .map(|relation| relation.recipient)
        .chain(turn.iter().copied())
        .filter(|recipient| !peer_agents.contains(recipient))
        .collect();
    let muted = crate::hearing::muted(ctx, &row.root_key, &asked)?;
    let mut after = related(row, &muted);
    let heard_turn = turn.into_iter().filter(|taker| !muted.contains(taker));
    after.extend(heard_turn.map(|recipient| Relation {
        recipient,
        reason: Reason::Defined(TURN.into()),
        detail: Vec::new(),
    }));
    Ok(after)
}

fn turned_to(ctx: &ExecCtx, row: &MsgRow) -> Result<Vec<AccountNumber>, Error> {
    let key = (row.root_key.clone(), row.seq);
    if row.deleted {
        TURNS.remove(ctx, &key);
        return Ok(Vec::new());
    }
    Ok(TURNS.get(ctx, &key)?.unwrap_or_default())
}

pub(crate) fn reached_by(
    ctx: &QueryCtx,
    message_id: &str,
    page: &PageRequest,
) -> Result<PageResponse<AccountNumber>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&message_id.to_owned()))?;
    let accounts = reached_accounts(ctx, message_id)?;
    Ok(listing.reply(
        accounts
            .into_iter()
            .map(|account| (account.to_be_bytes().to_vec(), account)),
    ))
}

fn reached_accounts(ctx: &QueryCtx, message_id: &str) -> Result<BTreeSet<AccountNumber>, Error> {
    let mut accounts = BTreeSet::new();
    let Some((root_key, seq)) = MESSAGE_IDS.get(ctx, &message_id.to_owned())? else {
        return Ok(accounts);
    };
    let row = message(ctx, &root_key, seq)?;
    let turn = TURNS.get(ctx, &(root_key, seq))?.unwrap_or_default();
    let turn_reason = Reason::Defined(TURN.into());
    for relation in reached(ctx, None, &row, turn)? {
        let took_its_turn = relation.reason == turn_reason;
        let tagged = relation.reason == Reason::Mention;
        let is_person = matches!(
            crate::listen::kind(ctx, relation.recipient)?,
            Some(Kind::User)
        );
        let reaches = took_its_turn || tagged || is_person;
        if reaches {
            accounts.insert(relation.recipient);
        }
    }
    Ok(accounts)
}

pub(crate) fn pass_turn(ctx: &ExecCtx, row: &MsgRow, author: Option<&Kind>) -> Result<(), Error> {
    let tags = tagged(row);
    let direct_peers = crate::opened::peers(ctx, &row.root_key)?;
    let said = Said {
        author: row.author.account(),
        by_person: matches!(author, Some(Kind::User)),
        top_level: row.thread.is_none(),
        tags: &tags,
        notice: row.notice().is_some(),
        calls_agents: room_mentions(&row.blocks).any(RoomMention::wakes_agents),
        direct_peers: direct_peers.as_deref(),
    };
    let place = Gathered {
        ctx,
        row,
        stated: crate::hearing::stated(ctx, &row.root_key)?,
    };
    let passed = crate::turn::passed(&said, &place)?;
    if said.by_person
        && let crate::turn::Turn::Tagged(agent) = passed
    {
        crate::listen::tagged(ctx, row, agent)?;
    }
    let takers = passed.takers();
    if !takers.is_empty() {
        TURNS.put(ctx, &(row.root_key.clone(), row.seq), &takers);
    }
    Ok(())
}

struct Gathered<'a> {
    ctx: &'a QueryCtx,
    row: &'a MsgRow,
    stated: Option<Hearing>,
}

impl crate::turn::Place for Gathered<'_> {
    fn who(&self, account: AccountNumber) -> Result<Who, Error> {
        Ok(match crate::listen::kind(self.ctx, account)? {
            Some(Kind::User) => Who::Person,
            Some(Kind::Program { .. }) => Who::Agent(self.hears(account)?),
            Some(Kind::System(_) | Kind::Foreign { .. }) | None => Who::Other,
        })
    }

    fn listening(&self) -> Result<Vec<AccountNumber>, Error> {
        crate::hearing::listening(
            self.ctx,
            &self.row.root_key,
            self.row.height,
            self.stated.as_ref(),
        )
    }

    fn last_responder(&self) -> Result<Option<AccountNumber>, Error> {
        crate::listen::last_responder(self.ctx, self.row)
    }

    fn agents(&self) -> Result<Vec<AccountNumber>, Error> {
        Ok(in_room(self.ctx, self.row)?.agents)
    }

    fn top_level_as_thread(&self) -> Result<bool, Error> {
        let top_level = crate::hearing::top_level(self.ctx, &self.row.root_key)?;
        Ok(top_level == TopLevel::AsThread)
    }

    fn answering(&self) -> Result<crate::turn::Answering, Error> {
        crate::answering::at(self.ctx, &self.row.root_key, self.row.thread)
    }
}

impl Gathered<'_> {
    fn hears(&self, agent: AccountNumber) -> Result<Hears, Error> {
        crate::hearing::hears(self.ctx, agent, &self.row.root_key, self.stated.as_ref())
    }
}

fn peer_agents(ctx: &QueryCtx, peers: &[AccountNumber]) -> Result<Vec<AccountNumber>, Error> {
    let mut agents = Vec::new();
    for &peer in peers {
        if manager(ctx, peer)?.is_some() {
            agents.push(peer);
        }
    }
    Ok(agents)
}

fn held(ctx: &QueryCtx, row: &MsgRow) -> Result<bool, Error> {
    let source = attribution::Source {
        program: ctx.env().program.clone(),
        object: Object {
            kind: MESSAGE.into(),
            id: row.message_id.clone(),
        },
    };
    let asked = attribution::Query::Relations { source };
    match ctx.query(attribution::PROGRAM, &asked) {
        Ok(attribution::Reply::Relations(held)) => {
            Ok(held.is_some_and(|held| !held.relations.is_empty()))
        }
        Ok(other) => Err(unexpected_reply(attribution::PROGRAM, "Relations", &other)),
        Err(_) => Ok(false),
    }
}

pub fn reaction_id(root_key: &str, seq: u64, reactor: AccountNumber, emoji: &str) -> String {
    let emoji: String = emoji.bytes().map(|byte| format!("{byte:02x}")).collect();
    format!("{root_key}:{seq}:{reactor}:{emoji}")
}

pub(crate) fn reaction(
    ctx: &QueryCtx,
    reactor: &Principal,
    row: &MsgRow,
    emoji: &str,
    on: bool,
) -> Result<Option<Update>, Error> {
    let (Principal::Account(reactor), Principal::Account(author)) = (reactor, &row.author) else {
        return Ok(None);
    };
    if reactor == author {
        return Ok(None);
    }
    let object = Object {
        kind: REACTION.into(),
        id: reaction_id(&row.root_key, row.seq, *reactor, emoji),
    };
    let source = attribution::Source {
        program: ctx.env().program.clone(),
        object: object.clone(),
    };
    let asked = attribution::Query::Relations { source };
    let held = match ctx.query(attribution::PROGRAM, &asked) {
        Ok(attribution::Reply::Relations(held)) => held,
        Ok(other) => return Err(unexpected_reply(attribution::PROGRAM, "Relations", &other)),
        Err(_) => return Ok(None),
    };
    let related = held.as_ref().is_some_and(|held| !held.relations.is_empty());
    let author_hears =
        !crate::hearing::muted(ctx, &row.root_key, &BTreeSet::from([*author]))?.contains(author);
    let relates = on && author_hears;
    if related == relates {
        return Ok(None);
    }
    let reacted = Reacted {
        message_id: row.message_id.clone(),
        emoji: emoji.to_owned(),
    };
    let relations = match relates {
        true => vec![Relation {
            recipient: *author,
            reason: Reason::Defined(REACTION.into()),
            detail: abi::encode(&reacted),
        }],
        false => Vec::new(),
    };
    Ok(Some(Update {
        object,
        revision: held.map_or(0, |held| held.revision) + 1,
        actor: Actor::Account(*reactor),
        relations,
        transfers: Vec::new(),
    }))
}

pub(crate) fn reacted(ctx: &ExecCtx, updates: Vec<Update>) {
    if updates.is_empty() {
        return;
    }
    ctx.emit(
        attribution::PROGRAM,
        &attribution::Op::AttributeBatch { updates },
        Reply::Wanted,
    );
}
