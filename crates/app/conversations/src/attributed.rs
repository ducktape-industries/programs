//! What conversations tells the notifications role as a message is posted, edited or deleted: who
//! it is for (mentioned, a direct message's counterpart, a thread's people, listeners, a notice's
//! concerns), none where they turned it off (a direct room's agent aside), and who watches.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, ProgramId, QueryCtx, Reply, unexpected_reply};
use borsh::{BorshDeserialize, BorshSerialize};
use notifications_contract::{Actor, Noted, Object, Reason, Relation, Report, Source, Strength};
use store::{PageRequest, PageResponse};

use crate::listen::{InRoom, in_room, listeners, manager, watchers};
use crate::state::{MESSAGE_IDS, message};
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

pub fn addressed(reason: &Reason) -> bool {
    match reason {
        Reason::Mention => true,
        Reason::Defined(reason) => [DIRECT, CHANNEL, HERE, NOTICE].contains(&reason.as_str()),
        _ => false,
    }
}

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

fn taking_part_before(ctx: &QueryCtx, row: &MsgRow) -> Result<Vec<AccountNumber>, Error> {
    let discussion = crate::discussion::of(ctx, row)?;
    crate::discussion::participants_before(ctx, &discussion, row.seq)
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
                    let called_already = (held.iter())
                        .any(|(account, reason)| account == number && addressed(reason));
                    if !called_already {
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
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let after = reached(ctx, old, row)?;
    let unrelated = after.is_empty() && (old.is_none() || !held(ctx, &seat, row)?);
    if unrelated {
        return Ok(());
    }
    let actor = match sender {
        Principal::Account(number) => Actor::Account(*number),
        Principal::Root => Actor::System,
    };
    let relations = after.into_iter().map(|told| noted(told, &actor)).collect();
    let report = Report {
        object: Object {
            kind: MESSAGE.into(),
            id: row.message_id.clone(),
        },
        revision: revision(row),
        actor,
        relations,
        transfers: Vec::new(),
    };
    let op = notifications_contract::Op::Report(report);
    ctx.emit(&seat, &op, Reply::Wanted);
    Ok(())
}

fn noted(told: Relation, actor: &Actor) -> Noted {
    let here = told.reason == Reason::Defined(HERE.into());
    let strength = match (Strength::of_act_by(actor, addressed(&told.reason)), here) {
        (Strength::Alert, true) => Strength::Present,
        (made, _) => made,
    };
    told.noted(Some(strength))
}

fn reached(ctx: &QueryCtx, old: Option<&MsgRow>, row: &MsgRow) -> Result<Vec<Relation>, Error> {
    let thread = taking_part_before(ctx, row)?;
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
        .filter(|recipient| !peer_agents.contains(recipient))
        .collect();
    let muted = crate::hearing::muted(ctx, &row.root_key, &asked)?;
    let readers = crate::opened::access(ctx, &row.root_key)?.map(|access| access.readers);
    let may_read = |relation: &Relation| {
        let readers = readers.as_ref();
        readers.is_none_or(|readers| readers.admit(relation.recipient))
    };
    Ok(related(row, &muted).into_iter().filter(may_read).collect())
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
    for relation in reached(ctx, None, &row)? {
        let tagged = relation.reason == Reason::Mention;
        let is_person = matches!(
            crate::listen::kind(ctx, relation.recipient)?,
            Some(Kind::User)
        );
        let reaches = tagged || is_person;
        if reaches {
            accounts.insert(relation.recipient);
        }
    }
    Ok(accounts)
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

fn held(ctx: &QueryCtx, seat: &ProgramId, row: &MsgRow) -> Result<bool, Error> {
    let source = Source {
        program: ctx.env().program.clone(),
        object: Object {
            kind: MESSAGE.into(),
            id: row.message_id.clone(),
        },
    };
    let asked = notifications_contract::Query::Relations { source };
    match ctx.query(seat, &asked) {
        Ok(notifications_contract::Reply::Relations(held)) => {
            Ok(held.is_some_and(|held| !held.relations.is_empty()))
        }
        Ok(other) => Err(unexpected_reply(seat, "Relations", &other)),
        Err(_) => Ok(false),
    }
}

pub fn reaction_id(root_key: &str, seq: u64, reactor: AccountNumber, emoji: &str) -> String {
    let hex = |text: &str| -> String { text.bytes().map(|byte| format!("{byte:02x}")).collect() };
    let place = match root_key.contains('/') {
        true => hex(root_key),
        false => root_key.to_owned(),
    };
    format!("{place}:{seq}:{reactor}:{}", hex(emoji))
}

pub(crate) fn reaction(
    ctx: &QueryCtx,
    reactor: &Principal,
    row: &MsgRow,
    emoji: &str,
    on: bool,
) -> Result<Option<Report>, Error> {
    let (Principal::Account(reactor), Principal::Account(author)) = (reactor, &row.author) else {
        return Ok(None);
    };
    if reactor == author {
        return Ok(None);
    }
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        return Ok(None);
    };
    let object = Object {
        kind: REACTION.into(),
        id: reaction_id(&row.root_key, row.seq, *reactor, emoji),
    };
    let source = Source {
        program: ctx.env().program.clone(),
        object: object.clone(),
    };
    let asked = notifications_contract::Query::Relations { source };
    let held = match ctx.query(&seat, &asked) {
        Ok(notifications_contract::Reply::Relations(held)) => held,
        Ok(other) => return Err(unexpected_reply(&seat, "Relations", &other)),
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
        true => vec![Noted {
            recipient: *author,
            reason: Reason::Defined(REACTION.into()),
            detail: abi::encode(&reacted),
            strength: Some(Strength::Quiet),
        }],
        false => Vec::new(),
    };
    Ok(Some(Report {
        object,
        revision: held.map_or(0, |held| held.revision) + 1,
        actor: Actor::Account(*reactor),
        relations,
        transfers: Vec::new(),
    }))
}

pub(crate) fn reacted(ctx: &ExecCtx, reports: Vec<Report>) {
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        return;
    };
    if reports.is_empty() {
        return;
    }
    let told = notifications_contract::Op::ReportBatch { reports };
    ctx.emit(&seat, &told, Reply::Wanted);
}
