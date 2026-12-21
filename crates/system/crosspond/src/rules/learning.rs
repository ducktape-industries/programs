//! What another network speaks in a protocol role, ported here or not, as this network asks it,
//! and the record of each version a link proves, awaited from that link and kept by its sha256.
use ::program::{Error, ExecCtx, invalid, not_found};

use super::carriage::{our_halo, protocol_role};
use super::open_link;
use crate::state::{HEARD, HEARING, RECORDING, RECORDS, UNRECORDED, UNSPOKEN};
use crate::{LinkId, Version};

pub(crate) fn learn(ctx: &ExecCtx, link: LinkId, role: String) -> Result<(), Error> {
    protocol_role(&role)?;
    open_link(ctx, link)?;
    let key = (link, role);
    let heard = HEARD.get(ctx, &key)?.map(|heard| heard.versions);
    for version in heard.unwrap_or_default() {
        let wait = (link, version);
        if UNRECORDED.has(ctx, &wait) {
            UNRECORDED.remove(ctx, &wait);
            RECORDING.put(ctx, &wait, &key.1);
        }
    }
    UNSPOKEN.remove(ctx, &key);
    HEARING.insert(ctx, &key);
    Ok(())
}

pub(crate) fn heard_versions(
    ctx: &ExecCtx,
    link: LinkId,
    role: &str,
    before: &[Version],
    versions: &[Version],
) {
    for version in before.iter().filter(|version| !versions.contains(*version)) {
        RECORDING.remove(ctx, &(link, *version));
        UNRECORDED.remove(ctx, &(link, *version));
    }
    for version in versions {
        let wait = (link, *version);
        let settled = RECORDS.has(ctx, version) || UNRECORDED.has(ctx, &wait);
        if !settled {
            RECORDING.put(ctx, &wait, &role.to_owned());
        }
    }
}

pub(crate) fn recorded(
    ctx: &ExecCtx,
    link: LinkId,
    version: Version,
    record: String,
) -> Result<(), Error> {
    let wait = (link, version);
    if !RECORDING.has(ctx, &wait) {
        return Err(not_found(format!(
            "this network waits for no record of {} from link {link}: it waits only for the records of versions a link proved it speaks",
            abi::hex(version.as_slice())
        )));
    }
    let hashed = ctx.sha256(record.as_bytes());
    if hashed != version {
        return Err(invalid(format!(
            "the record hashes to {}, not to version {}",
            abi::hex(hashed.as_slice()),
            abi::hex(version.as_slice())
        )));
    }
    if !RECORDS.has(ctx, &version) {
        RECORDS.put(ctx, &version, &record);
    }
    RECORDING.remove(ctx, &wait);
    Ok(())
}

pub(crate) fn unrecorded(ctx: &ExecCtx, link: LinkId, version: Version) -> Result<(), Error> {
    our_halo(ctx)?;
    let wait = (link, version);
    if !RECORDING.has(ctx, &wait) {
        return Err(not_found(format!(
            "this network waits for no record of {} from link {link}",
            abi::hex(version.as_slice())
        )));
    }
    RECORDING.remove(ctx, &wait);
    UNRECORDED.insert(ctx, &wait);
    Ok(())
}
