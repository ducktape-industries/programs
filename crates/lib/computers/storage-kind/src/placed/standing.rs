//! How a place does, said on chain only as that changes: what a trial of its settings found, and to the
//! network, where it lists the place, that it stopped or works. The nodes ask it again as it works.
use abi::BlobId;
use blob::contract::storage::{Kept as Custody, Label, reason};
use storage_words::{Op, State};

use super::object::{LABEL, UNLABELLED, label_in, probed};
use super::{Bodies, Error, Seat, Trouble};
use crate::chain::Kept;

const ELSEWHERE: &str = "these settings lead to another storage than the one set here before";
const UNREADABLE: &str = "this computer can't read what the network keeps, so it would take no file: update ducktape on it";

/// Tries a place set anew, or any as the placement loads, and says what came of it.
pub(crate) async fn tried<S: Seat>(seat: &S, loaded: bool) -> Result<(), Error> {
    let Some(kept) = seat.place().await? else {
        return Ok(());
    };
    let again = loaded || kept.state == State::Untried;
    if !again {
        return Ok(());
    }
    let found = found(seat, &kept).await?.map_err(reason);
    let stopped = found.as_ref().err().cloned();
    let tried = Op::Tried {
        settings: seat.digest(kept.told()),
        label: found.as_ref().ok().copied(),
        why: stopped.clone(),
    };
    seat.land(&tried).await?;
    let Some(label) = kept.label.or(found.ok()) else {
        return Ok(());
    };
    match seat.heard_of(&label).await? {
        Some(_) => seat.land(&Op::Stand { label, stopped }).await,
        None => Ok(()),
    }
}

/// Has the network hear how the place did as it was asked, where it last heard otherwise. A place
/// that failed its trial and works now is tried whole again.
pub(crate) async fn says<S: Seat>(seat: &S, stopped: Option<String>) -> Result<(), Error> {
    let Some(kept) = seat.place().await? else {
        return Ok(());
    };
    let Some(label) = kept.label else {
        return Ok(());
    };
    let Some(standing) = seat.heard_of(&label).await? else {
        return Ok(());
    };
    let recovered = stopped.is_none() && matches!(kept.state, State::Fails(_));
    let heard = standing.is_some_and(|heard| heard.stopped.is_some() == stopped.is_some());
    let nothing_new = heard && !recovered;
    if nothing_new || !seat.speaks().await? {
        return Ok(());
    }
    if recovered {
        seat.alone().await?;
        return tried(seat, true).await;
    }
    seat.land(&Op::Stand { label, stopped }).await
}

/// Why this halo could act on no ask to take or delete. Each begins with what the network keeps of
/// its blobs, and a halo built before protocol version `Stowed` can't run that query.
async fn unreadable<S: Seat>(seat: &S) -> Option<String> {
    let any = Custody {
        id: BlobId::Sha256([0; 32]),
        since: 0,
    };
    let error = seat.stowed(0, &[any]).await.err()?;
    Some(format!("{UNREADABLE} ({})", error.message))
}

/// The label of a place that takes, gives and deletes, written there where nothing was ever kept.
async fn found<S: Seat>(seat: &S, kept: &Kept) -> Result<Result<Label, String>, Error> {
    if let Some(why) = unreadable(seat).await {
        return Ok(Err(why));
    }
    let bodies = match seat.reach(kept).await {
        Ok(bodies) => bodies,
        Err(why) => return Ok(Err(why)),
    };
    let network = seat.network();
    if let Err(why) = probed(&bodies, &network).await {
        return Ok(Err(why));
    }
    let read = match label_in(&bodies, &network).await {
        Ok(read) => read,
        Err(why) => return Ok(Err(why)),
    };
    Ok(match (read, kept.label) {
        (Some(read), Some(known)) if read != known => Err(ELSEWHERE.to_owned()),
        (Some(read), _) => Ok(read),
        (None, Some(_)) => Err(UNLABELLED.to_owned()),
        (None, None) => {
            let label = seat.random().await?;
            let name = format!("{network}/{LABEL}");
            let written = bodies.put(&name, label.to_vec()).await;
            written.map_err(Trouble::why).map(|()| label)
        }
    })
}
