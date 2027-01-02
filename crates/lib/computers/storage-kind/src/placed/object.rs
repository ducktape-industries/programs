//! What a place has for one network, all under the network's id, so networks may share a place: its
//! label, the object it is tried with, and a body for each custody, framed as its id is taken over.
use abi::{Blob, BlobId};
use blob::contract::storage::{Kept, Label};

use super::{Bodies, Trouble};

pub(crate) const LABEL: &str = "label";
pub(crate) const PROBE: &str = "probe";

pub(super) const UNLABELLED: &str =
    "the place lacks the label this storage wrote there, so it is another one or is not attached";

pub(crate) fn name_of(network: &str, blob: &Kept) -> String {
    let (hash, digest) = match blob.id {
        BlobId::Sha256(digest) => ("sha256", abi::hex(&digest)),
        BlobId::Sha1(digest) => ("sha1", abi::hex(&digest)),
    };
    let since = blob.since;
    format!("{network}/bodies/{}/{hash}-{digest}.{since}", &digest[..2])
}

pub(crate) fn framed(blob: Blob) -> Vec<u8> {
    let mut framed = blob::header(&blob.kind, blob.body.len() as u64);
    framed.extend(blob.body);
    framed
}

pub(crate) fn whole(id: &BlobId, framed: &[u8]) -> bool {
    blob::id_of(id.kind(), framed).is_ok_and(|is| is == *id)
}

/// The label the place has for this network.
pub(crate) async fn label_in(bodies: &impl Bodies, network: &str) -> Result<Option<Label>, String> {
    let read = bodies.get(&format!("{network}/{LABEL}")).await;
    let Some(bytes) = read.map_err(Trouble::why)? else {
        return Ok(None);
    };
    let label = bytes.try_into();
    label.map(Some).map_err(|_| UNLABELLED.to_owned())
}

pub(crate) async fn labelled(
    bodies: &impl Bodies,
    network: &str,
    label: &Label,
) -> Result<(), String> {
    match label_in(bodies, network).await? {
        Some(read) if read == *label => Ok(()),
        _ => Err(UNLABELLED.to_owned()),
    }
}

/// Tries whether an object written there is read back and deleted.
pub(crate) async fn probed(bodies: &impl Bodies, network: &str) -> Result<(), String> {
    let name = format!("{network}/{PROBE}");
    let written = name.as_bytes().to_vec();
    bodies
        .put(&name, written.clone())
        .await
        .map_err(Trouble::why)?;
    if bodies.get(&name).await.map_err(Trouble::why)? != Some(written) {
        return Err("what was written there is not what is read back".to_owned());
    }
    bodies.delete(&name).await.map_err(Trouble::why)?;
    match bodies.get(&name).await.map_err(Trouble::why)? {
        None => Ok(()),
        Some(_) => Err("what was deleted there is still read back".to_owned()),
    }
}
