//! What a placement answers a node: a body it has, which of the bodies asked of it it has once it took
//! the others, and which it deleted. It takes and deletes by the network's state, whoever asks, and
//! gives a body to whom the network answers.
use std::collections::BTreeMap;

use abi::stowed::Stowed;
use abi::{BLOCK_BYTES, Blob};
use blob::contract::storage::{Answer, Ask, Kept, Label, reason};
use program::unauthorized;
use storage_words::State;

use super::object::{framed, labelled, name_of, whole};
use super::{Bodies, Error, Seat, Trouble};

const UNSET: &str = "this node keeps no bodies by this program";
const UNTRIED: &str = "this node has not tried its place yet";
const OVER: &str = "the network keeps this blob no more";
const STANDS: &str = "the network still keeps this blob";
const OUTSIDER: &str = "this network answers its own accounts and computers alone, and the asker is none of its computers";
const UNGIVEN: &str = "no member and no other storage has its body";
const GARBLED: &str = "its body came to this computer with other bytes";

/// Why each blob is not as asked, for those that are not.
type WhyNot = BTreeMap<Kept, String>;

/// The place set on this node, as it is asked to give, take and delete.
struct Place<'a, S: Seat> {
    seat: &'a S,
    bodies: S::Bodies,
    label: Label,
}

pub(crate) async fn answered<S: Seat>(seat: &S, asker: &[u8], ask: Ask) -> Result<Answer, Error> {
    let (seen, blobs, takes) = match ask {
        Ask::Get(blob) => {
            if !seat.network_answers(asker).await? {
                return Err(unauthorized(OUTSIDER));
            }
            return Ok(given(seat, &blob).await.unwrap_or_else(stopped));
        }
        Ask::Have { seen, blobs } => (seen, blobs, true),
        Ask::Drop { seen, blobs } => (seen, blobs, false),
    };
    let kept = seat.stowed(seen, &blobs).await?;
    seat.alone().await?;
    Ok(match done(seat, &blobs, &kept, takes).await {
        Ok(why_not) => {
            let each = blobs
                .iter()
                .map(|blob| why_not.get(blob).cloned().map(reason));
            Answer::Each(each.collect())
        }
        Err(why) => stopped(why),
    })
}

fn stopped(why: String) -> Answer {
    Answer::Stopped(reason(why))
}

/// The label is read only where the body is not there: a place that has it is the right one.
async fn given<S: Seat>(seat: &S, blob: &Kept) -> Result<Answer, String> {
    let place = Place::of(seat).await?;
    let read = place.bodies.get(&place.name(blob)).await;
    let read = read.map_err(Trouble::why)?;
    match read.filter(|framed| whole(&blob.id, framed)) {
        Some(framed) => Ok(Answer::Body(framed)),
        None => place.is_ours().await.map(|()| Answer::Lacks),
    }
}

/// The label is read again once the bodies are in. A disk that goes away leaves the folder it stood in, which takes
/// bodies too, and the validators delete theirs of what this answers for.
async fn done<S: Seat>(
    seat: &S,
    blobs: &[Kept],
    kept: &[Option<Stowed>],
    takes: bool,
) -> Result<WhyNot, String> {
    let place = Place::of(seat).await?;
    place.is_ours().await?;
    let mut standing = Vec::new();
    let mut over = Vec::new();
    for (blob, kept) in blobs.iter().zip(kept) {
        match kept.as_ref().filter(|kept| blob.stands(Some(kept))) {
            Some(kept) => standing.push((*blob, kept.len)),
            None => over.push(*blob),
        }
    }
    let mut why_not = WhyNot::new();
    if takes {
        why_not.extend(over.into_iter().map(|blob| (blob, OVER.to_owned())));
        place.take(standing, &mut why_not).await?;
        place.is_ours().await?;
    } else {
        let standing = standing.into_iter();
        why_not.extend(standing.map(|(blob, _)| (blob, STANDS.to_owned())));
        place.delete(&over, &mut why_not).await?;
    }
    Ok(why_not)
}

/// Notes one body's own trouble, and answers the place's.
fn noted<T>(
    blob: &Kept,
    did: Result<T, Trouble>,
    why_not: &mut WhyNot,
) -> Result<Option<T>, String> {
    match did {
        Ok(did) => Ok(Some(did)),
        Err(Trouble::Object(why)) => {
            why_not.insert(*blob, why);
            Ok(None)
        }
        Err(Trouble::Place(why)) => Err(why),
    }
}

/// Bodies in order, as many at once as fit a block.
pub(crate) fn batches(wanted: Vec<(Kept, u64)>) -> Vec<Vec<Kept>> {
    let mut batches: Vec<Vec<Kept>> = Vec::new();
    let mut room = 0;
    for (blob, len) in wanted {
        match batches.last_mut().filter(|_| len <= room) {
            Some(batch) => batch.push(blob),
            None => {
                batches.push(vec![blob]);
                room = BLOCK_BYTES as u64;
            }
        }
        room = room.saturating_sub(len);
    }
    batches
}

impl<'a, S: Seat> Place<'a, S> {
    /// A place that failed when it was tried is asked again: a disk may be back.
    async fn of(seat: &'a S) -> Result<Place<'a, S>, String> {
        let kept = seat.place().await.map_err(|error| error.message)?;
        let kept = kept.ok_or(UNSET)?;
        let Some(label) = kept.label else {
            return Err(match kept.state {
                State::Fails(why) => why,
                State::Untried | State::Works => UNTRIED.to_owned(),
            });
        };
        let bodies = seat.reach(&kept).await?;
        Ok(Place {
            seat,
            bodies,
            label,
        })
    }

    fn name(&self, blob: &Kept) -> String {
        name_of(&self.seat.network(), blob)
    }

    async fn is_ours(&self) -> Result<(), String> {
        labelled(&self.bodies, &self.seat.network(), &self.label).await
    }

    async fn delete(&self, over: &[Kept], why_not: &mut WhyNot) -> Result<(), String> {
        let deleted = over.iter().map(|blob| async move {
            let name = self.name(blob);
            self.bodies.delete(&name).await
        });
        let deleted = program::all(deleted).await;
        for (blob, deleted) in over.iter().zip(deleted) {
            noted(blob, deleted, why_not)?;
        }
        Ok(())
    }

    /// A node lets go of a body once this place says it has it, so only the blob's own bytes go in.
    async fn take(&self, wanted: Vec<(Kept, u64)>, why_not: &mut WhyNot) -> Result<(), String> {
        let there = wanted.iter().map(|(blob, _)| async move {
            let name = self.name(blob);
            self.bodies.has(&name).await
        });
        let there = program::all(there).await;
        let mut lacked = Vec::new();
        for ((blob, len), has) in wanted.into_iter().zip(there) {
            if noted(&blob, has, why_not)? == Some(false) {
                lacked.push((blob, len));
            }
        }
        for batch in batches(lacked) {
            let given = self.gathered(&batch).await;
            let put = batch.iter().zip(given).map(|(blob, given)| async move {
                let framed = framed(given.map_err(Trouble::Object)?);
                if !whole(&blob.id, &framed) {
                    return Err(Trouble::Object(GARBLED.to_owned()));
                }
                self.bodies.put(&self.name(blob), framed).await
            });
            let put = program::all(put).await;
            for (blob, put) in batch.iter().zip(put) {
                noted(blob, put, why_not)?;
            }
        }
        Ok(())
    }

    /// Each body of the batch as the network gives it. One it refuses is asked alone, so no other
    /// goes without for it.
    async fn gathered(&self, batch: &[Kept]) -> Vec<Result<Blob, String>> {
        let ids = batch.iter().map(|blob| blob.id).collect();
        match self.seat.bodies(ids).await {
            Ok(bodies) => {
                let given = bodies.into_iter();
                given.map(|body| body.ok_or(UNGIVEN.to_owned())).collect()
            }
            Err(why) if batch.len() == 1 => vec![Err(why.message)],
            Err(_) => {
                let mut given = Vec::new();
                for blob in batch {
                    given.extend(Box::pin(self.gathered(&[*blob])).await);
                }
                given
            }
        }
    }
}
