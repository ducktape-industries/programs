//! The keys of the account's own Files folders on this device: the one it keeps now, and those set
//! aside before it, each opened by the key its registrations hold in custody.
use error::Error;
use files_contract::delivery::State;
use files_contract::{PageRequest, ask};

use super::custody::{self, Custody, Device, Seat};
use super::envelope::Keys;
use crate::contents::{self, Contents};
use crate::{SecretHost, secret, set_secret};

/// Whether this device opens a folder the account set aside.
pub enum Earlier {
    Held,
    Asked,
    Lost,
}

pub async fn before<H: SecretHost>(host: &H, account: u64) -> Result<Vec<State>, Error> {
    let mut page = PageRequest::default();
    let mut folders = Vec::new();
    loop {
        let asked = ask::PersonalBefore {
            account,
            program: super::FILES.to_owned(),
            page: page.clone(),
        };
        let answered = host.query(asked).await?;
        folders.extend(answered.items.iter().filter_map(|state| state.read()));
        match answered.next {
            Some(after) => page.after = Some(after),
            None => return Ok(folders),
        }
    }
}

pub async fn hold_earlier<H: SecretHost>(
    host: &H,
    seat: Seat,
    state: State,
) -> Result<Earlier, Error> {
    let _turn = custody::turn(host, super::FILES).await?;
    let device = Device::of(host, seat).await?;
    match custody::hold_folder(host, &device, state, None).await? {
        Custody::Held(keys, _) => {
            open_user_files(host, &keys).await?;
            Ok(Earlier::Held)
        }
        Custody::Founded | Custody::Rotated(_) | Custody::Asked(_) => Ok(Earlier::Asked),
        Custody::Lost(_) | Custody::Taken(_) => Ok(Earlier::Lost),
    }
}

pub async fn open_user_files<H: SecretHost>(host: &H, keys: &Keys) -> Result<(), Error> {
    let slot = contents::slot(&keys.state);
    let kept = secret::<H, Contents>(host, &slot).await?;
    if kept.is_some_and(|kept| kept.opens(&keys.state)) {
        return Ok(());
    }
    let current = keys.key(keys.state.personal.epoch)?;
    let opened = Contents::for_folder(&keys.folder(), &keys.state, current)?;
    set_secret(host, &slot, Some(&opened)).await
}
