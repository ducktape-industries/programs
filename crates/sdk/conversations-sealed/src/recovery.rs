//! What the account's recovery words reach. Each pass of a device in its account's group leaves the
//! group's current archive key, sealed, to every recovery key that holds none of this epoch, before
//! anything is archived under it; and a device that joined by the words takes the archive keys they
//! opened as if it had been in those groups.
use error::Error;
use identity_contract::{PageRequest, RecoveryKey};
use mls_keys::Store as _;
use mls_view::recovery::{Opened, RANDOM, SCHEME, seal};
use mls_view::{Device, fault, mls_member};

use crate::{Archive, Client, Held, PAGE, kept, sealing_at};

pub(crate) async fn keep<C: Client>(host: &C::Host, held: &Held<C>) {
    let Some((devices, generation)) = held.local.devices.borrow().clone() else {
        return;
    };
    if !host.seals_to_recovery_keys().await {
        return;
    }
    if let Err(fault) = seal_to_each::<C>(host, held, &devices, generation).await {
        host.log(&format!(
            "recovery: nothing says which recovery keys wait for {devices}: {fault:?}"
        ));
    }
}

async fn seal_to_each<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    devices: &str,
    generation: u64,
) -> Result<(), Error> {
    let program = kept::<C>(host, held).await?;
    let mut page = PageRequest::first(PAGE.into());
    loop {
        let asked = identity_contract::ask::RecoveryKeysToSeal {
            program: program.clone(),
            account: held.account,
            page,
        };
        let waiting = host.query(asked).await?;
        for to in waiting.items {
            let place = (devices, generation);
            if let Err(fault) = seal_to::<C>(host, held, place, &program, to).await {
                host.log(&format!(
                    "recovery: {devices} is not left to one recovery key: {fault:?}"
                ));
            }
        }
        match waiting.next {
            Some(next) => page = PageRequest::resume(Some(next), PAGE.into()),
            None => return Ok(()),
        }
    }
}

async fn seal_to<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    (devices, generation): (&str, u64),
    program: &str,
    to: RecoveryKey,
) -> Result<(), Error> {
    if to.scheme != SCHEME {
        let unknown = format!("this version does not seal by {}", to.scheme);
        return Err(fault(unknown));
    }
    let (epoch, key) = sealing_at::<C>(host, held, devices).await?;
    let archive = Opened {
        generation,
        epoch,
        key,
    };
    let random =
        mls_member::random::bytes::<RANDOM>().ok_or_else(|| fault("no randomness seeded"))?;
    let sealed = seal(
        &to.sealing_key,
        &held.chain,
        held.account,
        program,
        &archive,
        random,
    )
    .map_err(|refused| fault(format!("a recovery key takes no seal: {refused:?}")))?;
    if !held.local.may_write() {
        return Ok(());
    }
    let op = identity_contract::Op::SealToRecoveryKey {
        key: to.key,
        program: program.to_owned(),
        generation,
        epoch,
        sealed,
    };
    host.submit(op).await
}

pub(crate) async fn opened<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    generation: u64,
) -> Result<Option<Archive>, Error> {
    if held.local.recovered.borrow().is_none() {
        let recovered = host.recovered().await?;
        *held.local.recovered.borrow_mut() = Some(recovered);
    }
    let recovered = held.local.recovered.borrow();
    let of = (recovered.iter().flatten()).filter(|opened| opened.generation == generation);
    Ok(of.map(|opened| (opened.epoch, opened.key)).max())
}
