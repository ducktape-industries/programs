//! What the view sends: each answer to the person's press as one async run of ops, ending in the
//! words of the first refusal, or nothing.
use secrets::{Access, For, Op, SecretKind, To};
use view::methods::{HostRandom, Submit};
use view::prelude::*;

use crate::read;
use crate::sealing;

pub(crate) type Done = Result<(), String>;

fn said(error: Error) -> String {
    design::sentence(&error)
}

async fn send(host: &Host, op: Op) -> Done {
    let answer = host.ask::<Submit<secrets::Secrets>>(op).await;
    match design::failure(&answer) {
        Some(refused) => Err(refused),
        None => Ok(()),
    }
}

pub(crate) async fn make(host: Host, name: String, label: String) -> Done {
    let op = Op::Create {
        name,
        kind: SecretKind::Value,
        label,
        access: Access::default(),
    };
    send(&host, op).await
}

pub(crate) async fn put(host: Host, name: String, value: String) -> Done {
    let vault = host.query(secrets::ask::Vault).await.map_err(said)?;
    let node = vault.ok_or_else(|| crate::words::NO_VAULT.to_owned())?;
    let drawn = host
        .ask::<HostRandom>(sealing::DRAWN as u32)
        .await
        .map_err(said)?;
    let seeds = sealing::seeds(&drawn).ok_or("host.random answered too few bytes")?;
    let sealed = sealing::for_vault(&node, &seeds, value.as_bytes())?;
    send(&host, Op::Store { name, node, sealed }).await
}

pub(crate) async fn approve(host: Host, id: u64) -> Done {
    send(&host, Op::Approve { id }).await
}

pub(crate) async fn decline(host: Host, id: u64) -> Done {
    send(&host, Op::Decline { id }).await
}

pub(crate) async fn ask_here(host: Host, owner: u64, name: String) -> Done {
    let device = read::device(&host).await.map_err(said)?;
    let op = Op::Ask {
        owner,
        name,
        to: To::Device {
            recipient: sealing::recipient(&device),
        },
        why: For::Deliver,
    };
    send(&host, op).await
}

pub(crate) async fn close(host: Host, id: u64) -> Done {
    send(&host, Op::Close { id }).await
}

pub(crate) async fn open(host: Host, sealed: Vec<u8>) -> Result<String, String> {
    let device = read::device(&host).await.map_err(said)?;
    sealing::opened(&device, &sealed)
}
