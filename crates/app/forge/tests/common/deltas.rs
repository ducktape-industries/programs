//! A pack whose lines of objects are chains of deltas, and a pack's entries placed as forge keeps
//! them.
use forge::tables::{PLACES, Place};
use forge::{ObjectKind, PACK_KIND};
use gitcore::pack::{Indexed, PackWriter, entry, index};

use super::*;

const CHAIN: usize = 50;
const REF_DELTA: u8 = 7;

fn sized(out: &mut Vec<u8>, mut size: usize) {
    while size > 0x7f {
        out.push((size & 0x7f) as u8 | 0x80);
        size >>= 7;
    }
    out.push(size as u8);
}

// `target` as the bytes it starts with alike `base`, copied, then its own.
fn delta(base: &[u8], target: &[u8]) -> Vec<u8> {
    let alike = base.iter().zip(target).take_while(|(a, b)| a == b).count();
    let mut out = Vec::new();
    sized(&mut out, base.len());
    sized(&mut out, target.len());
    if alike > 0 {
        let [low, high] = u16::try_from(alike).unwrap().to_le_bytes();
        out.extend_from_slice(&[0xb0, low, high]);
    }
    for own in target[alike..].chunks(0x7f) {
        out.push(own.len() as u8);
        out.extend_from_slice(own);
    }
    out
}

fn ref_delta(base: &Oid, delta: &[u8]) -> Vec<u8> {
    let whole = entry(Kind::Blob, delta);
    let header = 1 + whole.iter().position(|byte| byte & 0x80 == 0).unwrap();
    let mut out = whole[..header].to_vec();
    out[0] = (out[0] & 0x8f) | (REF_DELTA << 4);
    out.extend_from_slice(base.as_bytes());
    out.extend_from_slice(&whole[header..]);
    out
}

/// Every object of `store` in one pack: each of `lines` as chains of deltas, one object against the
/// one before it, and the rest whole.
pub fn delta_pack(store: &MemoryObjects, lines: &[&[Oid]]) -> Vec<u8> {
    let object = |id: &Oid| store.get(id).unwrap().unwrap();
    let chained: BTreeSet<Oid> = lines.iter().flat_map(|line| line.iter().copied()).collect();
    let whole = store.ids().filter(|id| !chained.contains(id)).copied();
    let mut entries: Vec<Vec<u8>> = whole
        .map(|id| object(&id))
        .map(|object| entry(object.kind, &object.body))
        .collect();
    for chain in lines.iter().flat_map(|line| line.chunks(CHAIN)) {
        let first = object(&chain[0]);
        entries.push(entry(first.kind, &first.body));
        for pair in chain.windows(2) {
            let delta = delta(&object(&pair[0]).body, &object(&pair[1]).body);
            entries.push(ref_delta(&pair[0], &delta));
        }
    }
    let mut out = Vec::new();
    let mut sink = |bytes: &[u8]| out.extend_from_slice(bytes);
    let mut writer = PackWriter::new(&mut sink, store.hash(), entries.len() as u32);
    for entry in &entries {
        writer.add_entry(entry);
    }
    writer.finish().unwrap();
    out
}

/// `bytes` held as one pack, and each of its entries placed in it.
pub fn placed(sandbox: &MemorySandbox, bytes: &[u8]) -> Vec<Indexed> {
    let pack = held_blob(sandbox, PACK_KIND, bytes);
    let indexed = index(bytes, Hash::Sha1, &Limits::generous(), |_| Ok(None)).unwrap();
    let ctx = sandbox.exec(1);
    for entry in &indexed {
        let place = Place {
            pack,
            offset: entry.offset as u64,
            end: entry.end as u64,
            kind: ObjectKind::from(entry.object.kind),
            len: entry.object.body.len() as u64,
            base: entry.base.as_ref().map(forge::blob_id_of),
            depth: entry.depth as u64,
        };
        PLACES.put(&ctx, &entry.id.as_bytes().to_vec(), &place);
    }
    indexed
}
