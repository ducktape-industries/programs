//! A device's pass into its account's group: its entry in identity, the group founded, joined or
//! brought up to the account's devices, one window at a time.
use error::Error;
use mls_keys::{Keys as _, Store as _};

use crate::{
    Ended, Groups, Held, KEY, Targets, device_group, device_packages, devices_place, found, keep,
    offer, share_row,
};

const PASS: &str = "account/pass";

/// Publishes this device's entry for the program where it is not there, unless another app on the same
/// signing key took it and nobody pressed for it back.
pub async fn enroll<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    signer: &[u8],
    pressed: bool,
) -> Result<Ended, Error> {
    let local = P::shared(&held.local);
    if !mls_view::enrolled(host, held, signer).await? {
        let had_entered = local.enrolled.borrow().as_deref() == Some(signer);
        let another_app_took_the_entry = had_entered && !pressed;
        if another_app_took_the_entry || !local.may_write() {
            *local.devices.borrow_mut() = None;
            return Ok(match another_app_took_the_entry {
                true => Ended::Taken,
                false => Ended::Waits,
            });
        }
        mls_view::publish_entry(host, held).await?;
    }
    *local.enrolled.borrow_mut() = Some(signer.to_vec());
    Ok(Ended::Within)
}

/// As [`enroll`] with nobody looking: an entry another app on the same signing key stands in is left
/// to it.
pub async fn enroll_unseen<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    signer: &[u8],
) -> Result<Ended, Error> {
    match mls_view::entry(host, held, signer).await? {
        mls_view::Entry::AnotherApps => Ok(Ended::Taken),
        mls_view::Entry::Unkept | mls_view::Entry::Mine => {
            enroll::<P>(host, held, signer, false).await
        }
    }
}

/// Brings this device into its account's group and the group up to the account's devices.
pub async fn devices<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    pressed: bool,
) -> Result<Ended, Error> {
    let kept = P::named(host, held).await?;
    let kinds = [identity_contract::DeviceKind::Person];
    let targets = mls_view::targets_of::<P>(host, &[held.account], &kinds).await?;
    let ended = match device_group(host, &kept, held.account).await? {
        Some(now) => keep::<P>(host, held, &kept, pressed, now, &targets).await?,
        None => migrate::<P>(host, held, &kept, &targets).await?,
    };
    if let Err(fault) = offer::<P>(host, held, &kept, &targets).await {
        host.log(&format!("device group: no KeyPackage offered: {fault:?}"));
    }
    Ok(ended)
}

/// What [`devices`] keeps an account's device group by: while it stays as it was read, there is
/// nothing new to keep, nor anything of the account's this device could open since.
#[derive(Clone, Debug, PartialEq)]
pub struct KeptBy {
    key: [u8; KEY],
    targets: Targets,
    group: Option<identity_contract::DeviceGroup>,
    before_identity: Option<(u64, u64)>,
    offered: Vec<Vec<u8>>,
    /// Which of the group's earlier generations another device shared the archive key of.
    shared: Vec<bool>,
}

impl KeptBy {
    pub fn is_founded(&self) -> bool {
        self.group.is_some() | self.before_identity.is_some()
    }

    /// Whether the account's devices share keys for the program already, and there is another of them
    /// than this one, or one that left the account and is in their group still.
    pub fn is_shared(&self) -> bool {
        let Some(group) = &self.group else {
            return false;
        };
        let devices = self.targets.values().flatten();
        let seated = group.leaves.iter().flatten();
        (devices.map(|device| device.mls_signature_key))
            .chain(seated.map(|leaf| leaf.mls_signature_key))
            .any(|key| key != self.key)
    }
}

pub async fn kept_by<P: Groups>(host: &P::Host, held: &Held<P>) -> Result<KeptBy, Error> {
    let key = held.keys(host).signature_key().await?;
    let kept = P::named(host, held).await?;
    let kinds = [identity_contract::DeviceKind::Person];
    let targets = mls_view::targets_of::<P>(host, &[held.account], &kinds).await?;
    let group = device_group(host, &kept, held.account).await?;
    let before_identity = match &group {
        Some(_) => None,
        None => P::group_elsewhere(host, held.account)
            .await?
            .map(|(generation, group)| (generation, group.epoch)),
    };
    let devices = (targets.values().flatten())
        .map(|target| target.device.clone())
        .collect();
    let earlier = 0..group.as_ref().map_or(0, |group| group.generation);
    let shared = earlier.map(|generation| {
        let place = devices_place(&kept, held.account, generation);
        let kept = &kept;
        async move { share_row::<P>(host, held, kept, place.as_bytes()).await }
    });
    let shared = futures::future::try_join_all(shared).await?;
    Ok(KeptBy {
        key,
        offered: device_packages(host, &kept, devices).await?,
        shared: shared.iter().map(Option::is_some).collect(),
        targets,
        group,
        before_identity,
    })
}

async fn migrate<P: Groups>(
    host: &P::Host,
    held: &Held<P>,
    kept: &str,
    targets: &Targets,
) -> Result<Ended, Error> {
    let Some((generation, group)) = P::group_elsewhere(host, held.account).await? else {
        return found::<P>(host, held, kept, 0, targets).await;
    };
    let place = devices_place(kept, held.account, generation);
    if let Err(fault) = mls_view::follow(host, held, &place, &group).await {
        host.log(&format!(
            "device group: {place} is not followed to its end: {fault:?}"
        ));
    }
    found::<P>(host, held, kept, generation + 1, targets).await
}

/// One pass at a time: a second one waits here until the first is over.
pub async fn alone<P: Groups>(held: &Held<P>) -> futures::lock::MutexGuard<'_, ()> {
    P::shared(&held.local).pass.lock().await
}

/// Runs a pass that sends nothing where other windows of this device may be at it too, and once more,
/// sending, in this device's turn where that one found something owed.
pub async fn turns<P: Groups, T>(
    host: &P::Host,
    held: &Held<P>,
    pass: impl AsyncFn() -> Result<T, Error>,
) -> Result<T, Error> {
    let local = P::shared(&held.local);
    let mut turn = None;
    if host.shares_turns().await {
        local.writes.set(false);
        local.owes.set(false);
        let read = pass().await;
        if !local.owes.get() {
            return read;
        }
        turn = Some(host.turn(PASS).await?);
    }
    local.writes.set(true);
    let kept = sending::<P, T>(host, held, pass).await;
    drop(turn);
    kept
}

/// Runs a pass that sends. What it sends is sealed under the newest key of the account's device group,
/// which any device of the account moves on, and the network refuses what another's op overtook: so a
/// refusal stands only where the group stood still while the pass ran.
async fn sending<P: Groups, T>(
    host: &P::Host,
    held: &Held<P>,
    pass: impl AsyncFn() -> Result<T, Error>,
) -> Result<T, Error> {
    let kept = P::named(host, held).await?;
    let stands = async || {
        let group = device_group(host, &kept, held.account).await?;
        Ok::<_, Error>(group.map(|group| (group.generation, group.epoch)))
    };
    loop {
        let before = stands().await?;
        let ended = pass().await;
        if ended.is_ok() || stands().await? == before {
            return ended;
        }
    }
}
