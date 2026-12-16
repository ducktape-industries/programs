//! What the view sends: each answer to the person's press as one async run of ops, ending in the
//! words of the first refusal, or nothing.
use ownership_contract::{Party, Writers};
use secrets::{Access, For, Op, SecretKind, To, Use};
use view::methods::{HostRandom, Submit, Submitted};
use view::prelude::*;

use crate::read::{self, Detail};
use crate::sealing;

pub(crate) type Done = Result<(), String>;

fn said(error: Error) -> String {
    design::sentence(&error)
}

fn output(answer: Result<Submitted, Error>) -> Result<Vec<u8>, String> {
    if let Some(refused) = design::failure(&answer) {
        return Err(refused);
    }
    match answer {
        Ok(Submitted::Applied { output, .. }) => Ok(output),
        Ok(Submitted::Refused { .. } | Submitted::InDoubt { .. }) | Err(_) => Ok(Vec::new()),
    }
}

async fn send(host: &Host, op: Op) -> Done {
    output(host.ask::<Submit<secrets::Secrets>>(op).await).map(|_| ())
}

async fn owned(host: &Host, op: ownership_contract::Op) -> Result<Vec<u8>, String> {
    output(host.ask::<Submit<ownership::Ownership>>(op).await)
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

pub(crate) async fn always(host: Host, owner: u64, name: String, id: u64, asker: u64) -> Done {
    let row = host
        .query(secrets::ask::Ref {
            owner,
            name: name.clone(),
        })
        .await
        .map_err(said)?
        .ok_or("the secret is gone")?;
    let asked = Party::Account(asker);
    match row.access.inject {
        Some(policy) => {
            let held = host
                .query(ownership_contract::ask::Policy { id: policy })
                .await
                .map_err(said)?
                .ok_or("the secret's inject policy is gone")?;
            let write = match held.write {
                Writers::Anyone => None,
                Writers::Owner => Some(Writers::Listed(vec![asked])),
                Writers::Listed(mut parties) => {
                    parties.push(asked);
                    Some(Writers::Listed(parties))
                }
            };
            if let Some(write) = write {
                let op = ownership_contract::Op::Edit {
                    policy,
                    name: held.name,
                    write,
                };
                owned(&host, op).await?;
            }
        }
        None => {
            let op = ownership_contract::Op::Create {
                name: format!("inject {name}"),
                write: Writers::Listed(vec![asked]),
            };
            let made = owned(&host, op).await?;
            let policy: u64 =
                abi::decode(&made).map_err(|_| "ownership answered Create without an id")?;
            let access = Access {
                inject: Some(policy),
                ..row.access
            };
            send(&host, Op::SetAccess { name, access }).await?;
        }
    }
    send(&host, Op::Approve { id }).await
}

fn inject(detail: &Detail, uses: Vec<Use>, trusted: Vec<String>) -> Op {
    Op::SetInject {
        name: detail.name.clone(),
        uses,
        trusted,
    }
}

fn uses_of(detail: &Detail) -> Vec<Use> {
    (detail.uses.iter())
        .map(|(dest, pin)| Use {
            dest: dest.clone(),
            pin: *pin,
        })
        .collect()
}

pub(crate) fn origin_use(typed: &str) -> Option<Use> {
    let (dest, pin) = egress_contract::destination(egress_contract::HTTP, typed, None)?;
    Some(Use { dest, pin })
}

pub(crate) async fn add_service(host: Host, detail: Detail, service: String) -> Done {
    let added = match origin_use(&service) {
        Some(origin) => origin,
        None => {
            let endpoint = host
                .query(egress_contract::ask::Endpoint {
                    service: service.clone(),
                })
                .await
                .map_err(said)?;
            let (dest, pin) = egress_contract::destination(&service, "", endpoint.as_ref())
                .ok_or("that is neither an egress service's name nor an https origin")?;
            Use { dest, pin }
        }
    };
    let mut uses = uses_of(&detail);
    uses.push(added);
    send(&host, inject(&detail, uses, detail.trusted.clone())).await
}

pub(crate) async fn add_compute(host: Host, detail: Detail) -> Done {
    let dest = ducklink::path(compute::PROGRAM, &[]).ok_or("compute has no chain path")?;
    let mut uses = uses_of(&detail);
    uses.push(Use { dest, pin: None });
    send(&host, inject(&detail, uses, detail.trusted.clone())).await
}

pub(crate) async fn remove_use(host: Host, detail: Detail, at: usize) -> Done {
    let mut uses = uses_of(&detail);
    if at < uses.len() {
        uses.remove(at);
    }
    send(&host, inject(&detail, uses, detail.trusted.clone())).await
}

pub(crate) async fn trust(host: Host, detail: Detail, label: String) -> Done {
    let mut trusted = detail.trusted.clone();
    trusted.push(label);
    send(&host, inject(&detail, uses_of(&detail), trusted)).await
}

pub(crate) async fn untrust(host: Host, detail: Detail, at: usize) -> Done {
    let mut trusted = detail.trusted.clone();
    if at < trusted.len() {
        trusted.remove(at);
    }
    send(&host, inject(&detail, uses_of(&detail), trusted)).await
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
