//! A resource program's older history handed over: the rows it still holds, a page at a time in
//! its own order, written as conversations keeps them, with the indexes a post builds rebuilt.
use ::program::{
    AccountNumber, Error, ExecCtx, Principal, QueryCtx, already_exists, invalid, not_found,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use mls_groups::{COMMITS, DEVICE_GROUPS, GROUPS, WELCOMES};

use crate::state::{
    ANSWERED, Body, CLIENTS, EMOJIS, HANDING, HEADS, HOOKS, LISTENERS, LISTENING, MESSAGE_IDS,
    MLS_BODIES, NOTICES, PARTICIPANTS, REACTIONS, REPLIES, ROOM_EPOCHS, ROOTS, SAVED, SAVED_AT,
    SEALED_BODIES, SEALED_READERS, WATCHERS, WATCHING, WRAPS, Wrapping, newest_first, put_message,
};
use crate::{Emoji, MsgRow, Notices, Resource};

type Taken = Vec<(Vec<u8>, Vec<u8>)>;

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub rows: Vec<Moved>,
    pub through: Vec<u8>,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub enum Moved {
    Message {
        row: MsgRow,
        in_timeline: bool,
        client: Option<String>,
    },
    Reaction {
        resource: Resource,
        seq: u64,
        emoji: String,
        by: Principal,
    },
    Listener {
        resource: Resource,
        account: AccountNumber,
        since: u64,
    },
    Watcher {
        resource: Resource,
        account: AccountNumber,
        since: u64,
    },
    Notices {
        resource: Resource,
        account: AccountNumber,
        notices: Notices,
    },
    Saved {
        resource: Resource,
        account: AccountNumber,
        at: u64,
        seq: u64,
    },
    Epoch {
        resource: Resource,
        epoch: u64,
    },
    Wrap {
        resource: Resource,
        device: [u8; 32],
        epoch: u64,
        wrapped: Vec<u8>,
        unopenable: bool,
    },
    SealedBody {
        resource: Resource,
        seq: u64,
        epoch: u64,
        nonce: [u8; 24],
        ct: Vec<u8>,
    },
    SealedReader {
        resource: Resource,
        account: AccountNumber,
    },
    MlsBody {
        resource: Resource,
        seq: u64,
        message: Vec<u8>,
    },
    Group {
        resource: Resource,
        group: mls_groups::Group,
    },
    DeviceGroup {
        device: Vec<u8>,
        resource: Resource,
    },
    KeyPackage {
        device: Vec<u8>,
        bytes: Vec<u8>,
        last_resort: bool,
    },
    Commit {
        resource: Resource,
        epoch: u64,
        commit: Vec<u8>,
    },
    Welcome {
        resource: Resource,
        epoch: u64,
        welcome: Vec<u8>,
    },
    Emoji {
        emoji: Emoji,
    },
}

impl Moved {
    fn resource(&self) -> Option<Resource> {
        match self {
            Moved::Message { row, .. } => Resource::of_key(&row.root_key),
            Moved::Reaction { resource, .. }
            | Moved::Listener { resource, .. }
            | Moved::Watcher { resource, .. }
            | Moved::Notices { resource, .. }
            | Moved::Saved { resource, .. }
            | Moved::Epoch { resource, .. }
            | Moved::Wrap { resource, .. }
            | Moved::SealedBody { resource, .. }
            | Moved::SealedReader { resource, .. }
            | Moved::MlsBody { resource, .. }
            | Moved::Group { resource, .. }
            | Moved::DeviceGroup { resource, .. }
            | Moved::Commit { resource, .. }
            | Moved::Welcome { resource, .. } => Some(resource.clone()),
            Moved::KeyPackage { .. } | Moved::Emoji { .. } => None,
        }
    }

    fn name(&mut self, names: crate::names::Names) -> Result<(), Error> {
        match self {
            Moved::Message { row, .. } => names.key(&mut row.root_key),
            Moved::Reaction { resource, .. }
            | Moved::Listener { resource, .. }
            | Moved::Watcher { resource, .. }
            | Moved::Notices { resource, .. }
            | Moved::Saved { resource, .. }
            | Moved::Epoch { resource, .. }
            | Moved::Wrap { resource, .. }
            | Moved::SealedBody { resource, .. }
            | Moved::SealedReader { resource, .. }
            | Moved::MlsBody { resource, .. }
            | Moved::Group { resource, .. }
            | Moved::DeviceGroup { resource, .. }
            | Moved::Commit { resource, .. }
            | Moved::Welcome { resource, .. } => names.resource(resource),
            Moved::KeyPackage { .. } | Moved::Emoji { .. } => Ok(()),
        }
    }
}

pub(crate) fn run(ctx: &ExecCtx, program: &str, limit: u32) -> Result<(), Error> {
    let hooks = HOOKS
        .get(ctx, &program.to_owned())?
        .ok_or_else(|| not_found(format!("{program} has registered no discussable resources")))?;
    let Some(hand) = hooks.hand else {
        return Err(not_found(format!("{program} hands no history over")));
    };
    let held: Held = crate::opened::ask(ctx, program, &hand.held, abi::encode(&limit), "held")?;
    let ended = held.through.is_empty();
    ctx.set_return_data(abi::encode(&ended));
    if ended {
        HANDING.remove(ctx, &program.to_owned());
        return handed(ctx, program, hand.handed, held.through);
    }
    let mut taken = Taken::new();
    for mut row in held.rows {
        row.name(crate::names::Names::stored(ctx))?;
        if let Some(resource) = row.resource()
            && resource.program != program
        {
            return Err(invalid(format!(
                "{program} handed over a row of {}: a program hands only its own",
                resource.program
            )));
        }
        write(ctx, program, row, &mut taken)?;
    }
    if !taken.is_empty() {
        let role = ctx.env().role(abi::role::OWNERSHIP)?.clone();
        let take = ownership::Op::Take {
            from: crate::names::current(ctx, program)?.as_str().into(),
            keys: taken,
        };
        ctx.emit(role, &take, ::program::Reply::None);
    }
    handed(ctx, program, hand.handed, held.through)
}

fn handed(ctx: &ExecCtx, program: &str, tag: u8, through: Vec<u8>) -> Result<(), Error> {
    let mut handed = vec![tag];
    handed.extend(abi::encode(&through));
    let program = crate::names::current(ctx, program)?;
    ctx.emit_raw(program, handed, ::program::Reply::None);
    Ok(())
}

fn write(ctx: &ExecCtx, program: &str, row: Moved, taken: &mut Taken) -> Result<(), Error> {
    match row {
        Moved::Message {
            row,
            in_timeline,
            client,
        } => message(ctx, row, in_timeline, client, taken)?,
        Moved::Reaction {
            resource,
            seq,
            emoji,
            by,
        } => REACTIONS.insert(ctx, &(resource.key(), seq, emoji, by)),
        Moved::Listener {
            resource,
            account,
            since,
        } => {
            LISTENERS.put(ctx, &(resource.key(), account), &since);
            LISTENING.insert(ctx, &(account, resource.key()));
        }
        Moved::Watcher {
            resource,
            account,
            since,
        } => {
            WATCHERS.put(ctx, &(resource.key(), account), &since);
            WATCHING.insert(ctx, &(account, resource.key()));
        }
        Moved::Notices {
            resource,
            account,
            notices,
        } => NOTICES.put(ctx, &(account, resource.key()), &notices),
        Moved::Saved {
            resource,
            account,
            at,
            seq,
        } => {
            SAVED.insert(ctx, &(account, at, resource.key(), seq));
            SAVED_AT.put(ctx, &(account, resource.key(), seq), &at);
        }
        Moved::Epoch { resource, epoch } => ROOM_EPOCHS.put(ctx, &resource.key(), &epoch),
        Moved::Wrap {
            resource,
            device,
            epoch,
            wrapped,
            unopenable,
        } => WRAPS.put(
            ctx,
            &(resource.key(), device, epoch),
            &Wrapping {
                wrapped,
                unopenable,
            },
        ),
        Moved::SealedBody {
            resource,
            seq,
            epoch,
            nonce,
            ct,
        } => SEALED_BODIES.put(ctx, &(resource.key(), seq), &Body { epoch, nonce, ct }),
        Moved::SealedReader { resource, account } => {
            SEALED_READERS.insert(ctx, &(account, resource.key()))
        }
        Moved::MlsBody {
            resource,
            seq,
            message,
        } => MLS_BODIES.put(ctx, &(resource.key(), seq), &message),
        Moved::Group { resource, group } => GROUPS.put(ctx, &resource.key(), &group),
        Moved::DeviceGroup { device, resource } => {
            DEVICE_GROUPS.insert(ctx, &(device, resource.key()))
        }
        Moved::KeyPackage {
            device,
            bytes,
            last_resort,
        } => {
            mls_groups::adopt_key_package(
                ctx,
                &::program::ProgramId::from(program),
                device,
                bytes,
                last_resort,
                crate::sealed::PEOPLE,
            )?;
        }
        Moved::Commit {
            resource,
            epoch,
            commit,
        } => COMMITS.put(ctx, &(resource.key(), epoch), &commit),
        Moved::Welcome {
            resource,
            epoch,
            welcome,
        } => WELCOMES.put(ctx, &(resource.key(), epoch), &welcome),
        Moved::Emoji { emoji } => emoji_handed(ctx, program, emoji, taken)?,
    }
    Ok(())
}

fn message(
    ctx: &ExecCtx,
    row: MsgRow,
    in_timeline: bool,
    client: Option<String>,
    taken: &mut Taken,
) -> Result<(), Error> {
    crate::opened::opened(ctx, &row.root_key)?;
    if MESSAGE_IDS.has(ctx, &row.message_id) {
        return Err(already_exists(format!(
            "message {} is conversations' already: {} hands it again",
            row.message_id, row.root_key
        )));
    }
    let root_key = row.root_key.clone();
    let seq = row.seq;
    match row.thread {
        Some(root) => {
            let thread_key = crate::state::seq_key(&root_key);
            REPLIES.insert(ctx, &(thread_key.clone(), root, seq));
            let taking_part = (thread_key, root, row.author.clone());
            if !PARTICIPANTS.has(ctx, &taking_part) {
                PARTICIPANTS.put(ctx, &taking_part, &seq);
            }
        }
        None => {
            if let Some(last) = row.last_reply_seq {
                let answered = (
                    crate::state::seq_key(&root_key),
                    row.author.clone(),
                    newest_first(last),
                );
                ANSWERED.put(ctx, &answered, &seq);
            }
        }
    }
    if row.thread.is_none() || in_timeline {
        ROOTS.insert(ctx, &(root_key.clone(), newest_first(seq)));
    }
    crate::state::note_part(ctx, &root_key, seq, row.thread.is_none() || in_timeline)?;
    put_message(ctx, &row)?;
    if let Some(client) = client {
        CLIENTS.put(ctx, &(crate::state::seq_key(&root_key), seq), &client);
    }
    let key = MESSAGE_IDS.key(&row.message_id);
    ctx.set(key.clone(), abi::encode(&(root_key.clone(), seq)));
    taken.push((key.clone(), key));
    let head = crate::state::seq_key(&root_key);
    if HEADS.get(ctx, &head)?.unwrap_or(0) < seq {
        HEADS.put(ctx, &head, &seq);
    }
    if !row.deleted {
        crate::listen::note(ctx, &row);
    }
    let author = crate::listen::author_kind(ctx, &row)?;
    crate::listen::responded(ctx, &row, author.as_ref())?;
    Ok(())
}

fn emoji_handed(
    ctx: &ExecCtx,
    program: &str,
    emoji: Emoji,
    taken: &mut Taken,
) -> Result<(), Error> {
    if EMOJIS.has(ctx, &emoji.name) {
        return Err(already_exists(format!(
            ":{}: is conversations' already: {program} hands it again",
            emoji.name
        )));
    }
    let key = EMOJIS.key(&emoji.name);
    let recorded = recorded_owner(ctx, program, &key)?;
    let added_by_its_owner = match (&emoji.added_by, &recorded) {
        (Principal::Account(adder), Some(ownership::Party::Account(owner))) => adder == owner,
        _ => false,
    };
    if !added_by_its_owner {
        return Err(invalid(format!(
            "{program} hands :{}: as added by {:?}, and ownership records it as {recorded:?}'s",
            emoji.name, emoji.added_by
        )));
    }
    ctx.set(key.clone(), abi::encode(&emoji));
    taken.push((key.clone(), key));
    Ok(())
}

fn recorded_owner(
    ctx: &QueryCtx,
    program: &str,
    key: &[u8],
) -> Result<Option<ownership::Party>, Error> {
    let role = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = ownership::Query::Record {
        program: program.into(),
        key: key.to_vec(),
    };
    match ctx.query::<ownership::Query, ownership::Reply>(&role, &asked)? {
        ownership::Reply::Record(record) => Ok(record.map(|record| record.owner)),
        other => Err(::program::unexpected_reply(&role, "Record", &other)),
    }
}
