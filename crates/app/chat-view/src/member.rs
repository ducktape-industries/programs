//! This device's MLS member of chat's sealed rooms, which the view and the notifier share:
//! chat's `conversations_sealed::Client`, a room's group read on in seq order, and a post opened from what
//! the member kept.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chat::Principal;
use conversations::{Block, Group, MlsRow, MsgRow, Op};
use mls_view::mls_keys::{self, Ending, Heard, Keys};
use view::prelude::*;

use crate::words;

pub(crate) const PAGE: u32 = 200;

const NAMES: mls_keys::Names = mls_keys::Names {
    device_secret: "seal/device",
    state_key: "mls/key",
    state: "mls/state",
};

pub(crate) struct Rooms;

#[derive(Default)]
pub(crate) struct Commits(RefCell<BTreeMap<String, Rc<futures::lock::Mutex<()>>>>);

impl Commits {
    pub(crate) fn turn(&self, channel: &str) -> Rc<futures::lock::Mutex<()>> {
        let mut turns = self.0.borrow_mut();
        turns.entry(channel.to_owned()).or_default().clone()
    }
}

impl conversations_sealed::Client for Rooms {
    const PROGRAM: &'static str = chat::PROGRAM;
    type Local = Commits;
    type Host = Host;
    type Kept = mls_keys::Kept;
    type Keys<'a> = mls_keys::KeptAt<'a, Host>;

    async fn open(host: &Host, chain: Vec<u8>, account: u64) -> Result<mls_keys::Kept, Error> {
        let group_id = <Mls as mls_view::Program>::group_id;
        mls_keys::Kept::open(host, NAMES, chain, account, group_id).await
    }

    fn keys<'a>(host: &'a Host, kept: &'a mls_keys::Kept) -> mls_keys::KeptAt<'a, Host> {
        kept.at(host)
    }

    fn room_group_id(chain: &[u8], place: &str) -> Vec<u8> {
        chat::group_id(chain, place)
    }

    fn resource(place: &str) -> conversations::Resource {
        crate::place::resource(place)
    }

    async fn submit(host: &Host, op: Op) -> conversations_sealed::Sent {
        let asked = host.ask::<Submit<::conversations::Conversations>>(op).await;
        match asked {
            Ok(Submitted::Applied { .. }) => conversations_sealed::Sent::Taken,
            Ok(Submitted::Refused { refusal, .. }) => conversations_sealed::Sent::Refused(refusal),
            Ok(Submitted::InDoubt { .. }) => {
                conversations_sealed::Sent::Unknown(Error::new("in_doubt", "no answer came back"))
            }
            Err(fault) => conversations_sealed::Sent::Unknown(fault),
        }
    }
}

pub(crate) type Mls = conversations_sealed::Sealed<Rooms>;
pub(crate) type Held = mls_view::Held<Mls>;
pub(crate) type Slot = mls_view::Slot<Mls>;

pub(crate) async fn agreement(host: &Host, slot: &Slot) -> Result<mls_keys::Agreement, Error> {
    if let Some(held) = slot.lock().await.as_ref() {
        return Ok(held.kept.agreement);
    }
    let secret = mls_keys::Store::secret(host, NAMES.device_secret).await?;
    Ok(mls_keys::Agreement::of(secret))
}

pub(crate) fn sealed_row(row: &MsgRow) -> bool {
    !row.deleted
        && matches!(row.blocks.as_slice(), [block] if *block == Block::paragraph(conversations::SEALED))
}

pub(crate) fn fault(what: impl std::fmt::Display) -> Error {
    Error::new("wrong_state", format!("sealing: {what}"))
}

pub(crate) async fn submit(host: &Host, op: Op) -> Result<Vec<u8>, Error> {
    match host
        .ask::<Submit<::conversations::Conversations>>(op)
        .await?
    {
        Submitted::Applied { output, .. } => Ok(output),
        Submitted::Refused { refusal, .. } => Err(refusal),
        Submitted::InDoubt { .. } => Err(Error::new("in_doubt", "no answer came back")),
    }
}

pub(crate) fn post_key(channel: &str, seq: u64) -> String {
    format!("mls/post/{channel}/{seq}")
}

pub(crate) fn sent_key(channel: &str, message_id: &str) -> String {
    format!("mls/sent/{channel}/{message_id}")
}

pub(crate) async fn keep_blocks(
    host: &Host,
    held: &Held,
    label: &str,
    blocks: &[Block],
) -> Result<(), Error> {
    let plain = borsh::to_vec(blocks).map_err(fault)?;
    let sealed = held.keys(host).seal(label.to_owned(), plain).await?;
    view::store::set(host, label, Some(&sealed));
    Ok(())
}

pub(crate) async fn kept_blocks(
    host: &Host,
    held: &Held,
    label: &str,
) -> Result<Option<Vec<Block>>, Error> {
    let Some(kept) = view::store::get::<Vec<u8>>(host, label).await? else {
        return Ok(None);
    };
    let plain = held.keys(host).open(label.to_owned(), kept).await?;
    Ok(plain.and_then(|plain| borsh::from_slice(&plain).ok()))
}

pub(crate) async fn read_on(
    host: &Host,
    held: &Held,
    channel: &str,
    group: &Group,
) -> Result<bool, Error> {
    let keys = held.keys(host);
    let turn = keys.turn().await?;
    let read = read_in_turn(host, held, channel, group).await;
    turn.end().await?;
    read
}

async fn read_in_turn(
    host: &Host,
    held: &Held,
    channel: &str,
    group: &Group,
) -> Result<bool, Error> {
    if !mls_view::join(host, held, channel, group).await? {
        return Ok(false);
    }
    let keys = held.keys(host);
    loop {
        let after = keys.cursor(channel.to_owned()).await?;
        let asked = conversations::ask::MlsSealed {
            resource: crate::place::resource(channel),
            after,
            limit: PAGE,
        };
        let rows = host.query(asked).await?;
        let more = rows.len() >= PAGE as usize;
        for row in &rows {
            let Some(mine) = keys.epoch(channel.to_owned()).await? else {
                return Ok(false);
            };
            let caught_up = match row.epoch > mine {
                true => mls_view::apply(host, held, channel, mine, row.epoch).await?,
                false => true,
            };
            if !caught_up {
                return Ok(false);
            }
            if keys.epoch(channel.to_owned()).await? == Some(row.epoch) {
                hear_post(host, held, channel, row).await?;
            }
            keys.read_to(channel.to_owned(), row.seq).await?;
        }
        if !more {
            break;
        }
    }
    let reached = match keys.epoch(channel.to_owned()).await? {
        Some(mine) if mine < group.epoch => {
            mls_view::apply(host, held, channel, mine, group.epoch).await?
        }
        Some(_) => true,
        None => false,
    };
    Ok(reached && keys.epoch(channel.to_owned()).await? == Some(group.epoch))
}

#[derive(borsh::BorshSerialize, borsh::BorshDeserialize)]
pub(crate) struct Said {
    pub(crate) message_id: String,
    pub(crate) blocks: Vec<Block>,
}

async fn hear_post(host: &Host, held: &Held, channel: &str, row: &MlsRow) -> Result<(), Error> {
    let label = post_key(channel, row.seq);
    let author = match &row.author {
        Principal::Account(account) => Some(*account),
        _ => None,
    };
    let sent = sent_key(channel, &row.message_id);
    let own = match author == Some(held.account) {
        true => kept_blocks(host, held, &sent).await?,
        false => None,
    };
    if let Some(blocks) = own {
        view::store::remove(host, &sent);
        return keep_blocks(host, held, &label, &blocks).await;
    }
    let heard = held
        .keys(host)
        .hear(channel.to_owned(), row.message.clone())
        .await;
    let blocks = match heard {
        Ok(Heard::Said { plain, sender }) => said_blocks(held, row, &plain, &sender),
        _ => None,
    };
    let blocks = blocks.unwrap_or_else(|| vec![Block::paragraph(words::SEALED_UNOPENED)]);
    keep_blocks(host, held, &label, &blocks).await
}

pub(crate) fn said_blocks(
    held: &Held,
    row: &MlsRow,
    plain: &[u8],
    sender: &[u8],
) -> Option<Vec<Block>> {
    let Principal::Account(author) = &row.author else {
        return None;
    };
    let said = borsh::from_slice::<Said>(plain).ok()?;
    let theirs =
        said.message_id == row.message_id && sender == chat::credential(&held.chain, *author);
    theirs.then_some(said.blocks)
}

pub(crate) fn asked_group(channel: &str) -> conversations::ask::Group {
    conversations::ask::Group {
        resource: crate::place::resource(channel),
    }
}
