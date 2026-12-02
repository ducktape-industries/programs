//! This device's MLS member of chat's sealed rooms, which the view and the notifier share:
//! chat's `mls_view::Program`, a room's group read on in seq order, and a post opened from what
//! the member kept.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chat::Principal;
use conversations::{Block, Group, MlsRow, MsgRow, Op};
use mls_member::Heard;
use mls_view::ready_shared;
use view::prelude::*;

use crate::words;

pub(crate) const PAGE: u32 = 200;

pub(crate) struct Rooms;

#[derive(Default)]
pub(crate) struct Commits(RefCell<BTreeMap<String, Rc<futures::lock::Mutex<()>>>>);

impl Commits {
    pub(crate) fn turn(&self, channel: &str) -> Rc<futures::lock::Mutex<()>> {
        let mut turns = self.0.borrow_mut();
        turns.entry(channel.to_owned()).or_default().clone()
    }
}

impl mls_view::Program for Rooms {
    const PROGRAM: &'static str = chat::PROGRAM;
    const DEVICE_SECRET: &'static str = "seal/device";
    const STATE_KEY: &'static str = "mls/key";
    const STATE: &'static str = "mls/state";
    type Local = Commits;
    type Host = Host;

    fn group_id(chain: &[u8], place: &str) -> Vec<u8> {
        chat::group_id(chain, place)
    }

    async fn group(host: &Host, place: &str) -> Result<Option<Group>, Error> {
        host.query(asked_group(place)).await
    }

    async fn welcome(host: &Host, place: &str, epoch: u64) -> Result<Option<Vec<u8>>, Error> {
        let asked = conversations::ask::Welcome {
            resource: crate::place::resource(&place),
            epoch,
        };
        host.query(asked).await
    }

    async fn commits(
        host: &Host,
        place: &str,
        from: u64,
        limit: u32,
    ) -> Result<Vec<(u64, Vec<u8>)>, Error> {
        let asked = conversations::ask::Commits {
            resource: crate::place::resource(&place),
            from,
            limit,
        };
        host.query(asked).await
    }

    async fn key_packages(host: &Host, devices: Vec<Vec<u8>>) -> Result<Vec<mls_view::Add>, Error> {
        let offered = host
            .query(conversations::ask::KeyPackages {
                program: chat::PROGRAM.into(),
                devices,
            })
            .await?;
        Ok(offered
            .into_iter()
            .filter_map(|(device, package)| {
                let key_package = package?;
                Some(mls_view::Add {
                    device,
                    key_package,
                })
            })
            .collect())
    }

    async fn rejoin(host: &Host, place: &str) -> Result<(), Error> {
        let op = conversations::Op::Rejoin {
            resource: crate::place::resource(&place),
        };
        submit(host, op).await.map(|_| ())
    }

    async fn publish_key_packages(
        host: &Host,
        key_packages: Vec<Vec<u8>>,
        last_resort: Vec<u8>,
    ) -> Result<(), Error> {
        let op = conversations::Op::PublishKeyPackages {
            program: chat::PROGRAM.into(),
            key_packages,
            last_resort: Some(last_resort),
        };
        submit(host, op).await.map(|_| ())
    }
}

pub(crate) type Held = mls_view::Held<Rooms>;
pub(crate) type Slot = mls_view::Slot<Rooms>;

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

pub(crate) fn keep_blocks(
    host: &Host,
    held: &Held,
    label: &str,
    blocks: &[Block],
) -> Result<(), Error> {
    let plain = borsh::to_vec(blocks).map_err(fault)?;
    view::store::set(host, label, Some(&held.sealed(label, &plain)?));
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
    let plain = held.opened(label, &kept);
    Ok(plain.and_then(|plain| borsh::from_slice(&plain).ok()))
}

pub(crate) async fn read_on(
    host: &Host,
    held: &Held,
    channel: &str,
    group: &Group,
) -> Result<bool, Error> {
    let _turn = held.turn(host).await?;
    if !mls_view::join(host, held, channel, group).await? {
        return Ok(false);
    }
    loop {
        let after = held.member.borrow().cursor(channel);
        let asked = conversations::ask::MlsSealed {
            resource: crate::place::resource(&channel),
            after,
            limit: PAGE,
        };
        let rows = host.query(asked).await?;
        let more = rows.len() >= PAGE as usize;
        for row in &rows {
            let Some(mine) = held.member.borrow().epoch(channel) else {
                held.keep(host).await?;
                return Ok(false);
            };
            if row.epoch > mine && !mls_view::apply(host, held, channel, mine, row.epoch).await? {
                held.keep(host).await?;
                return Ok(false);
            }
            if held.member.borrow().epoch(channel) == Some(row.epoch) {
                hear_post(host, held, channel, row).await?;
            }
            held.member.borrow_mut().read_to(channel, row.seq);
        }
        held.keep(host).await?;
        if !more {
            break;
        }
    }
    let mine = held.member.borrow().epoch(channel);
    let reached = match mine {
        Some(mine) if mine < group.epoch => {
            mls_view::apply(host, held, channel, mine, group.epoch).await?
        }
        Some(_) => true,
        None => false,
    };
    held.keep(host).await?;
    Ok(reached && held.member.borrow().epoch(channel) == Some(group.epoch))
}

pub(crate) async fn opened_post(
    host: &Host,
    slot: &Slot,
    me: u64,
    channel: &str,
    seq: u64,
) -> Result<Option<Vec<Block>>, Error> {
    let Some(held) = ready_shared(host, slot, me).await? else {
        return Ok(None);
    };
    let Some(group) = host.query(asked_group(channel)).await? else {
        return Ok(None);
    };
    read_on(host, &held, channel, &group).await?;
    kept_blocks(host, &held, &post_key(channel, seq)).await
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
    if author == Some(held.account)
        && let Some(blocks) = kept_blocks(host, held, &sent_key(channel, &row.message_id)).await?
    {
        view::store::remove(host, &sent_key(channel, &row.message_id));
        return keep_blocks(host, held, &label, &blocks);
    }
    let heard = held.member.borrow_mut().hear(channel, &row.message);
    let blocks = match heard {
        Ok(Heard::Said(plain, sender)) => borsh::from_slice::<Said>(&plain)
            .ok()
            .filter(|said| said.message_id == row.message_id)
            .filter(|_| {
                author.is_some_and(|author| sender == chat::credential(&held.chain, author))
            })
            .map(|said| said.blocks),
        _ => None,
    };
    let blocks = blocks.unwrap_or_else(|| vec![Block::paragraph(words::SEALED_UNOPENED)]);
    keep_blocks(host, held, &label, &blocks)
}

pub(crate) fn asked_group(channel: &str) -> conversations::ask::Group {
    conversations::ask::Group {
        resource: crate::place::resource(channel),
    }
}
