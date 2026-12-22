//! Read-only public resident loader. No owner-home writes, fallbacks, or URLs.
use crate::{
    resident::{MAX_MANIFEST_BYTES, Manifest},
    town_assets::{self, Resolved},
};
use files_contract::{BlobId, Node};
use view::Host;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub path: String,
    pub file: BlobId,
    pub size: u64,
}
#[derive(Clone)]
pub struct Head {
    pub snapshot: BlobId,
    pub stamp: Stamp,
}
/// Public Stat only; the scoped identity came from the last identity event,
/// initial membership, or explicit refresh. Files writes never query identity.
pub async fn head(host: &Host, resolved: &Resolved) -> Result<Option<Head>, String> {
    if resolved.role() != town_assets::Role::Resident {
        return Err("Resident requires Resident identity resolution".into());
    }
    let path = resolved.path();
    let (snapshot, entry) = host
        .query(files_contract::ask::Stat {
            path: path.clone(),
            at: None,
        })
        .await
        .map_err(|e| e.to_string())?;
    let Some(entry) = entry else {
        return Ok(None);
    };
    if entry.path != path {
        return Err("Resident path resolves elsewhere".into());
    }
    let Node::File { file, size, exec } = entry.node else {
        return Err("Resident manifest is not a file".into());
    };
    if exec || size > MAX_MANIFEST_BYTES as u64 {
        return Err("Resident file executable or oversized".into());
    }
    Ok(Some(Head {
        snapshot: snapshot.ok_or("Resident snapshot missing")?,
        stamp: Stamp { path, file, size },
    }))
}
pub async fn metadata(host: &Host, resolved: &Resolved, head: &Head) -> Result<Manifest, String> {
    if resolved.role() != town_assets::Role::Resident {
        return Err("Resident requires Resident identity resolution".into());
    }
    let checked = town_assets::inspect_resolved(host, resolved, Some(head.snapshot)).await?;
    if checked.file != Some(head.stamp.file) || checked.snapshot != head.snapshot {
        return Err("Resident changed while loading".into());
    }
    let bytes = checked.bytes.ok_or("Resident disappeared while loading")?;
    if bytes.len() as u64 != head.stamp.size {
        return Err("Resident length changed while loading".into());
    }
    Manifest::parse(&bytes, resolved.account())
}
