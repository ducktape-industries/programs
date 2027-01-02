//! What the view sends, each answer to the person's press as one async run, ending in the words of the
//! first refusal, or nothing. A value leaves the device only sealed (secrets-sealed).
use secrets_contract::{Op, SecretRef};
use secrets_sealed::{Entering, New, Reader, Shut, Unput};
use view::methods::Submit;
use view::prelude::*;

use crate::Slot;
use crate::open::{AgentPicked, Value};
use crate::words;

pub(crate) type Done = Result<(), String>;

/// This device, as the account it acts for keeps it.
#[derive(Clone)]
pub(crate) struct Device {
    pub(crate) host: Host,
    pub(crate) slot: Slot,
    pub(crate) me: u64,
    pub(crate) signer: Vec<u8>,
}

fn said(error: Error) -> String {
    design::sentence(&error)
}

/// Sends `op`; one that is refused is said by `refused`, which is given why.
async fn send(host: &Host, op: Op, refused: impl FnOnce(&str) -> String) -> Done {
    let answer = host.ask::<Submit<secrets_contract::Contract>>(op).await;
    design::failure_as(&answer, refused).map_or(Ok(()), Err)
}

/// Makes a secret with its value in it, or neither.
pub(crate) async fn make(device: Device, name: String, label: String, value: String) -> Done {
    let of = SecretRef {
        owner: device.me,
        name,
    };
    let named = secrets_contract::ask::Ref {
        owner: of.owner,
        name: of.name.clone(),
    };
    if device.host.query(named).await.map_err(said)?.is_some() {
        return Err(words::already_yours(&of.name));
    }
    let new = New {
        over: None,
        label: Some(&label),
        readers: &[],
        value: value.as_bytes(),
    };
    seals(&device, &of, new).await
}

/// Puts a value in place of the one a secret has, sealed to everyone who may read it.
pub(crate) async fn put(device: Device, name: String, value: String) -> Done {
    let of = SecretRef {
        owner: device.me,
        name,
    };
    let stands = secrets_sealed::stands(&device.host, &of).await;
    let stands = stands.map_err(said)?;
    let stands = stands.ok_or_else(|| say!(secret_not_found).to_owned())?;
    let new = New {
        over: Some(&stands),
        label: None,
        readers: &[],
        value: value.as_bytes(),
    };
    seals(&device, &of, new).await
}

/// This device is brought into the account first, so that the account has a key to seal a value to.
async fn seals(device: &Device, of: &SecretRef, new: New<'_>) -> Done {
    let Device {
        host,
        slot,
        me,
        signer,
    } = device;
    let entered = secrets_sealed::enter(host, slot, *me, signer, true).await;
    match Entering::of(&entered) {
        Entering::Unsupported => return Err(say!(update_the_app).to_owned()),
        Entering::Refused(why) => return Err(why),
        Entering::Unread | Entering::Within | Entering::Waiting | Entering::Taken => {}
    }
    let put = secrets_sealed::put(host, of, new).await;
    put.map(drop).map_err(|unput| match unput {
        Unput::OwnerHasNoKey | Unput::NobodyHasAKey => {
            say!(not_saved_open_elsewhere_first).to_owned()
        }
        Unput::Failed(refused) => said(refused),
        Unput::Unlanded(ended) => ended.message,
    })
}

/// Whom letting an account in lets in beside it, where that is to be agreed to first; none for a
/// person. One that could open nothing is refused.
pub(crate) async fn whom(host: Host, account: u64) -> Result<Option<AgentPicked>, String> {
    let reader = secrets_sealed::reader(&host, account).await.map_err(said)?;
    match reader {
        Some(Reader::Person) => Ok(None),
        Some(Reader::Agent { manager, on }) => Ok(Some(AgentPicked {
            account,
            manager,
            on,
        })),
        Some(Reader::Nobody) | None => Err(say!(it_cant_open_secrets).to_owned()),
    }
}

pub(crate) async fn let_in(device: Device, name: String, account: u64, who: String) -> Done {
    let Device { host, slot, me, .. } = device;
    let shared = secrets_sealed::share(&host, &slot, me, &name, &[account]).await;
    shared.map(drop).map_err(|why| {
        let said = words::shut(&why, &name, None);
        match why {
            Shut::Unlanded(_) => said,
            _ => words::not_let_in(&who, &said),
        }
    })
}

pub(crate) async fn take_off(host: Host, name: String, account: u64, who: String) -> Done {
    let accounts = vec![account];
    let withdraw = Op::Withdraw { name, accounts };
    send(&host, withdraw, |why| words::not_taken_off(&who, why)).await
}

pub(crate) async fn delete(host: Host, name: String) -> Done {
    let remove = Op::Remove { name: name.clone() };
    send(&host, remove, |why| words::not_deleted(&name, why)).await
}

pub(crate) async fn open(device: Device, of: SecretRef) -> Result<Value, Shut> {
    let Device { host, slot, me, .. } = device;
    let opened = secrets_sealed::open(&host, &slot, me, &of).await?;
    let text = String::from_utf8(opened.value.to_vec());
    let text = text.map_err(|_| Error::new("invalid_input", say!(value_is_not_text)))?;
    Ok(Value {
        number: opened.number,
        text,
    })
}
