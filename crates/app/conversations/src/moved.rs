//! A resource program's older history handed over: the rows it still holds, a page at a time in
//! its own order, written as conversations keeps them, with the indexes a post builds rebuilt.
use ::program::{AccountNumber, Error, ExecCtx, Principal, already_exists, invalid, not_found};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use mls_groups::{COMMITS, DEVICE_GROUPS, GROUPS, WELCOMES};

use crate::state::{
    ANSWERED, Authored, Body, CLIENTS, HANDING, HEADS, HOOKS, LISTENERS, LISTENING, MESSAGE_IDS,
    MLS_BODIES, NOTICES, PARTICIPANTS, REACTIONS, REPLIES, ROOM_EPOCHS, ROOTS, SAVED, SAVED_AT,
    SEALED_BODIES, SEALED_READERS, WATCHERS, WATCHING, WRAPS, Wrapping, newest_first, put_message,
};
use crate::{MsgRow, Notices, Resource};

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
            Moved::KeyPackage { .. } => None,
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
    if held.through.is_empty() {
        HANDING.remove(ctx, &program.to_owned());
        return Ok(());
    }
    let mut adopted = Vec::new();
    for row in held.rows {
        if let Some(resource) = row.resource()
            && resource.program != program
        {
            return Err(invalid(format!(
                "{program} handed over a row of {}: a program hands only its own",
                resource.program
            )));
        }
        write(ctx, program, row, &mut adopted)?;
    }
    if !adopted.is_empty() {
        let role = ctx.env().role(abi::role::OWNERSHIP)?.clone();
        let adopt = ownership::Op::Adopt { items: adopted };
        ctx.emit(role, &adopt, ::program::Reply::None);
    }
    let mut handed = vec![hand.handed];
    handed.extend(abi::encode(&held.through));
    ctx.emit_raw(program.to_owned(), handed, ::program::Reply::None);
    Ok(())
}

fn owned(key: Vec<u8>, kind: &str, owner: &Principal) -> Option<ownership::Adopted> {
    let Principal::Account(account) = owner else {
        return None;
    };
    Some(ownership::Adopted {
        key,
        kind: Some(kind.to_owned()),
        owner: ownership::Party::Account(*account),
        rule: ownership::Rule::Open,
    })
}

fn write(
    ctx: &ExecCtx,
    program: &str,
    row: Moved,
    adopted: &mut Vec<ownership::Adopted>,
) -> Result<(), Error> {
    match row {
        Moved::Message {
            row,
            in_timeline,
            client,
        } => message(ctx, row, in_timeline, client, adopted)?,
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
    }
    Ok(())
}

fn message(
    ctx: &ExecCtx,
    row: MsgRow,
    in_timeline: bool,
    client: Option<String>,
    adopted: &mut Vec<ownership::Adopted>,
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
            REPLIES.insert(ctx, &(root_key.clone(), root, seq));
            let taking_part = (root_key.clone(), root, row.author.clone());
            if !PARTICIPANTS.has(ctx, &taking_part) {
                PARTICIPANTS.put(ctx, &taking_part, &seq);
            }
        }
        None => {
            if let Some(last) = row.last_reply_seq {
                let answered = (root_key.clone(), row.author.clone(), newest_first(last));
                ANSWERED.put(ctx, &answered, &seq);
            }
        }
    }
    if row.thread.is_none() || in_timeline {
        ROOTS.insert(ctx, &(root_key.clone(), newest_first(seq)));
    }
    put_message(ctx, &row)?;
    if let Some(client) = client {
        CLIENTS.put(ctx, &(root_key.clone(), seq), &client);
    }
    let key = MESSAGE_IDS.key(&row.message_id);
    ctx.set(key.clone(), abi::encode(&(root_key.clone(), seq)));
    adopted.extend(owned(key, <Authored as store::Kind>::KIND, &row.author));
    if HEADS.get(ctx, &root_key)?.unwrap_or(0) < seq {
        HEADS.put(ctx, &root_key, &seq);
    }
    if !row.deleted {
        crate::listen::note(ctx, &row);
    }
    Ok(())
}
