//! What the view sends: each answer to the person's press as one async run of ops, ending in the
//! words of the first refusal, or nothing.
use delivery::Seeds;
use secrets_contract::{Access, For, Op, SecretKind, To};
use view::methods::{HostRandom, Submit};
use view::prelude::*;

use crate::open::Opener;
use crate::read;
use crate::sealing;

pub(crate) type Done = Result<(), String>;

fn said(error: Error) -> String {
    design::sentence(&error)
}

async fn send(host: &Host, op: Op) -> Done {
    let answer = host.ask::<Submit<secrets_contract::Contract>>(op).await;
    match design::failure(&answer) {
        Some(refused) => Err(refused),
        None => Ok(()),
    }
}

pub(crate) async fn make(host: Host, owner: u64, name: String, label: String) -> Done {
    let op = Op::Create {
        name: name.clone(),
        kind: SecretKind::Value,
        label,
        access: Access::default(),
    };
    let Err(refused) = send(&host, op).await else {
        return Ok(());
    };
    let named = secrets_contract::ask::Ref {
        owner,
        name: name.clone(),
    };
    match host.query(named).await {
        Ok(Some(_)) => Err(crate::words::already_yours(&name)),
        _ => Err(refused),
    }
}

pub(crate) async fn put(host: Host, owner: u64, name: String, value: String) -> Done {
    let vault = host
        .query(secrets_contract::ask::Vault)
        .await
        .map_err(said)?;
    let node = vault.ok_or_else(|| say!(no_node_runs_vault_yet).to_owned())?;
    let drawn = host
        .ask::<HostRandom>(Seeds::DRAWN as u32)
        .await
        .map_err(said)?;
    let drawn: &[u8; Seeds::DRAWN] =
        (drawn.as_slice().try_into()).map_err(|_| say!(host_random_answered_too_few))?;
    let seeds = Seeds::of(drawn);
    let sealed = sealing::for_vault(&node, &seeds, (owner, &name), value.into_bytes())?;
    send(&host, Op::Store { name, node, sealed }).await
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

pub(crate) async fn let_in(host: Host, name: String, account: u64) -> Done {
    let accounts = vec![account];
    send(&host, Op::Offer { name, accounts }).await
}

pub(crate) async fn take_off(host: Host, name: String, reader: Opener) -> Done {
    let op = match reader {
        Opener::Account(account) => Op::Withdraw {
            name,
            accounts: vec![account],
        },
        Opener::Policy(_) => Op::SetAccess {
            name,
            access: Access::default(),
        },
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
