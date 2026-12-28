//! A custom section of a program's code, read out of its blob a section header at a time, so
//! a reader finds one section, or where each lies, without reading the whole module.
use std::collections::BTreeMap;

use abi::BlobId;

use crate::{Error, QueryCtx, not_found};

pub const MODULE: &[u8] = b"\0asm\x01\0\0\0";
pub const CUSTOM: u8 = 0;
const LEB_U32: u64 = 5;

pub struct Custom {
    pub name: String,
    pub offset: u64,
    pub len: u64,
}

pub fn read(ctx: &QueryCtx, code: BlobId, name: &str) -> Result<Option<Vec<u8>>, Error> {
    let mut found = read_each(ctx, code, &[name])?;
    Ok(found.remove(name))
}

/// The payload of each section of `names` the code carries, all in one walk of it.
pub fn read_each<'n>(
    ctx: &QueryCtx,
    code: BlobId,
    names: &[&'n str],
) -> Result<BTreeMap<&'n str, Vec<u8>>, Error> {
    let read = reader(ctx, code);
    let blob_len = code_len(ctx, code)?;
    let mut found = BTreeMap::new();
    customs(&read, blob_len, |name_at, length, (offset, len)| {
        let may_be_asked = names.iter().any(|name| name.len() as u64 == length);
        if !may_be_asked {
            return Ok(false);
        }
        let named = read(name_at, length)?;
        let asked = names.iter().find(|name| name.as_bytes() == named);
        if let Some(name) = asked.filter(|name| !found.contains_key(**name)) {
            found.insert(*name, read(offset, len)?);
        }
        Ok(found.len() == names.len())
    })?;
    Ok(found)
}

/// The payload that lies at `offset` in the code, as [`list`] says.
pub fn at(ctx: &QueryCtx, code: BlobId, offset: u64, len: u64) -> Result<Vec<u8>, Error> {
    reader(ctx, code)(offset, len)
}

pub fn find<'m>(module: &'m [u8], name: &str) -> Option<&'m [u8]> {
    let mut rest = module.strip_prefix(MODULE)?;
    while let Some((&id, after)) = rest.split_first() {
        let (size, used) = leb(after)?;
        let after = after.get(used as usize..)?;
        let body = after.get(..size as usize)?;
        rest = &after[size as usize..];
        if id == CUSTOM {
            let (length, used) = leb(body)?;
            let named = &body[used as usize..];
            if named.get(..length as usize)? == name.as_bytes() {
                return Some(&named[length as usize..]);
            }
        }
    }
    None
}

pub fn list(ctx: &QueryCtx, code: BlobId) -> Result<Option<Vec<Custom>>, Error> {
    let read = reader(ctx, code);
    let blob_len = code_len(ctx, code)?;
    let mut listed = Vec::new();
    let walked = customs(&read, blob_len, |name_at, length, (offset, len)| {
        let name = String::from_utf8(read(name_at, length)?)
            .map_err(|_| crate::invalid("custom section name is not UTF-8"))?;
        listed.push(Custom { name, offset, len });
        Ok(false)
    })?;
    Ok(walked.then_some(listed))
}

fn reader(ctx: &QueryCtx, code: BlobId) -> impl Fn(u64, u64) -> Result<Vec<u8>, Error> + '_ {
    move |offset, len| {
        ctx.blob_read(code, offset, len)
            .ok_or_else(|| missing(code))
    }
}

fn code_len(ctx: &QueryCtx, code: BlobId) -> Result<u64, Error> {
    ctx.blob_stat(code)
        .map(|header| header.len)
        .ok_or_else(|| missing(code))
}

fn missing(code: BlobId) -> Error {
    let id = abi::hex(code.digest());
    not_found(format!(
        "code {id} is not held here: put it as a blob of kind program first"
    ))
}

fn customs(
    read: &impl Fn(u64, u64) -> Result<Vec<u8>, Error>,
    blob_len: u64,
    mut each: impl FnMut(u64, u64, (u64, u64)) -> Result<bool, Error>,
) -> Result<bool, Error> {
    if read(0, MODULE.len() as u64)? != MODULE {
        return Ok(false);
    }
    let mut offset = MODULE.len() as u64;
    loop {
        if offset == blob_len {
            return Ok(true);
        }
        let head = read(offset, (1 + LEB_U32).min(blob_len - offset))?;
        let Some((&id, rest)) = head.split_first() else {
            return Ok(true);
        };
        let Some((size, used)) = leb(rest) else {
            return Ok(false);
        };
        let body = offset + 1 + used;
        let Some(end) = body.checked_add(size).filter(|end| *end <= blob_len) else {
            return Ok(false);
        };
        if id == CUSTOM {
            let named = read(body, LEB_U32.min(size))?;
            let Some((length, used)) = leb(&named) else {
                return Ok(false);
            };
            let name_at = body + used;
            let payload_at = name_at + length;
            let Some(payload) = end.checked_sub(payload_at) else {
                return Ok(false);
            };
            if each(name_at, length, (payload_at, payload))? {
                return Ok(true);
            }
        }
        offset = end;
    }
}

fn leb(bytes: &[u8]) -> Option<(u64, u64)> {
    let mut value = 0u64;
    for (index, byte) in bytes.iter().take(LEB_U32 as usize).enumerate() {
        let overflow = index == 4 && byte & 0xf0 != 0;
        if overflow {
            return None;
        }
        value |= u64::from(byte & 0x7f) << (7 * index);
        if byte & 0x80 == 0 {
            return Some((value, index as u64 + 1));
        }
    }
    None
}
