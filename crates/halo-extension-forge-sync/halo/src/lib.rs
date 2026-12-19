//! forge-sync's placed code: on each head it builds each pack a linked network asked of this forge,
//! the objects forge's Closure lists and every delta base their Entries name, puts it as a blob
//! and reports it Built, or Unpackable with why.
use std::collections::BTreeSet;

use abi::role::halo::{BLOBS, BlobsAsk, Event, LOCK, Lock, LockAsk, QUERY, QueryAsk, SUBMIT};
use borsh::BorshDeserialize;
use forge_contract::{ObjectEntry, Query, Reply, StoredEntry};
use forge_sync::{BlobId, Code, HashKind, OPEN, Op, PACKS, Pack, Packing};
use gitcore::pack::PackWriter;
use gitcore::walk::{Closed, Listing};
use gitcore::{Hash, Kind, Oid};
use program::{
    Awaiting, Ctx, Error, Program, ProgramId, QueryCtx, invalid, not_found, unexpected_reply,
    wrong_state,
};

const PAGE: usize = 64;

pub const PACK_KIND: &str = "pack";

pub struct ForgeSyncHalo;

impl Program for ForgeSyncHalo {
    const NAME: &'static str = forge_sync::PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for ForgeSyncHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        match event {
            Event::Head { .. } => open(&ctx).await,
            _ => Ok(()),
        }
    }
}

fn decoded<T: BorshDeserialize>(bytes: &[u8]) -> Result<T, Error> {
    abi::decode(bytes).map_err(program::kernel::error_from)
}

async fn answer(ctx: &Ctx, program: &ProgramId, query: &Query) -> Result<Reply, Error> {
    let asked = QueryAsk {
        program: program.clone(),
        query: abi::encode(query),
    };
    decoded(&ctx.call_raw(QUERY, abi::encode(&asked)).await?)
}

fn git(error: gitcore::Error) -> Error {
    invalid(error.to_string())
}

async fn open(ctx: &Ctx) -> Result<(), Error> {
    let program = ctx.env().program.clone();
    let scan = OPEN.prefix_of(&()).limit(PAGE as u64);
    let mut ran = Vec::new();
    for n in OPEN.rows_of(ctx, &program, scan)? {
        ran.push(locked(ctx, &program, n).await);
    }
    ran.into_iter().collect()
}

async fn locked(ctx: &Ctx, program: &str, n: u64) -> Result<(), Error> {
    let name = format!("pack/{n}").into_bytes();
    let taken: Lock = decoded(
        &ctx.call_raw(LOCK, abi::encode(&LockAsk::Take { name: name.clone() }))
            .await?,
    )?;
    if taken == Lock::Busy {
        return Ok(());
    }
    let built = build(ctx, program, n).await;
    let release = LockAsk::Release { name };
    ctx.call_raw(LOCK, abi::encode(&release)).await?;
    built
}

async fn build(ctx: &Ctx, program: &str, n: u64) -> Result<(), Error> {
    let Some(asked) = PACKS.row_of(ctx, program, &n)? else {
        return Ok(());
    };
    if asked.state != Packing::Open {
        return Ok(());
    }
    let made = match packed(ctx, &asked).await {
        Ok(body) => put(ctx, body).await,
        Err(error) => Err(error),
    };
    let op = match made {
        Ok(pack) => Op::Built { n, pack },
        Err(error) => Op::Unpackable {
            n,
            why: error.message,
        },
    };
    let asked = (ctx.env().program.clone(), abi::encode(&op));
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
}

async fn put(ctx: &Ctx, body: Vec<u8>) -> Result<Code, Error> {
    let len = body.len() as u64;
    let ask = BlobsAsk {
        blobs: vec![(PACK_KIND.to_owned(), body)],
    };
    let put: Vec<BlobId> = decoded(&ctx.call_raw(BLOBS, abi::encode(&ask)).await?)?;
    let blob = put
        .first()
        .copied()
        .ok_or_else(|| wrong_state("blobs put no pack"))?;
    Ok(Code { blob, len })
}

fn hash_of(asked: &Pack) -> Result<HashKind, Error> {
    match asked.wants.first().map(String::len) {
        Some(40) => Ok(HashKind::Sha1),
        Some(64) => Ok(HashKind::Sha256),
        _ => Err(invalid(
            "a pack's wants are object ids of 40 or 64 hex digits",
        )),
    }
}

fn oids(hash: Hash, hexes: &[String]) -> Result<Vec<Oid>, Error> {
    hexes
        .iter()
        .map(|hex| Oid::from_hex(hash, hex).map_err(git))
        .collect()
}

pub async fn packed(ctx: &Ctx, asked: &Pack) -> Result<Vec<u8>, Error> {
    let kind = hash_of(asked)?;
    let hash = forge_contract::hash_of(kind);
    let forge = ctx.env().role(forge_contract::ROLE)?.clone();
    let wants = oids(hash, &asked.wants)?;
    let haves = oids(hash, &asked.haves)?;
    let listed = closure(ctx, &forge, &asked.repo, kind, &wants, &haves).await?;
    let mut sent: BTreeSet<Oid> = listed.iter().copied().collect();
    let mut asking = listed;
    let mut entries = Vec::new();
    while !asking.is_empty() {
        let mut bases = Vec::new();
        for (id, stored) in stored(ctx, &forge, &asked.repo, hash, &asking).await? {
            match stored {
                Stored::Loose => entries.push(loose(ctx, &id)?),
                Stored::Packed { base, bytes } => {
                    let entry =
                        gitcore::pack::standalone(&bytes, hash, base.as_ref()).map_err(git)?;
                    entries.push(entry);
                    bases.extend(base.filter(|base| sent.insert(*base)));
                }
            }
        }
        asking = bases;
    }
    let count =
        u32::try_from(entries.len()).map_err(|_| invalid("more objects than one pack holds"))?;
    let mut body = Vec::new();
    let mut sink = |bytes: &[u8]| body.extend_from_slice(bytes);
    let mut writer = PackWriter::new(&mut sink, hash, count);
    for entry in &entries {
        writer.add_entry(entry);
    }
    writer.finish().map_err(git)?;
    Ok(body)
}

async fn closure(
    ctx: &Ctx,
    forge: &ProgramId,
    repo: &str,
    kind: HashKind,
    wants: &[Oid],
    haves: &[Oid],
) -> Result<Vec<Oid>, Error> {
    let foreign = || wrong_state("forge listed an id of another hash than the pack's");
    let mut listing = Listing::of(wants, haves);
    while let Some(walk) = listing.pending() {
        let asked = Query::Closure {
            repo: repo.to_owned(),
            walk: forge_contract::Walk::of(walk),
        };
        let (listed, next) = match answer(ctx, forge, &asked).await? {
            Reply::Closure { listed, next, .. } => (listed, next),
            other => return Err(unexpected_reply(forge, "Closure", &other)),
        };
        let listed = listed
            .iter()
            .map(|item| item.parse(kind))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(foreign)?;
        let next = next.parse(kind).ok_or_else(foreign)?;
        listing.receive(Closed { listed, next });
    }
    Ok(listing.into_listed().iter().map(|item| item.id).collect())
}

enum Stored {
    Loose,
    Packed { base: Option<Oid>, bytes: Vec<u8> },
}

async fn entries_of(
    ctx: &Ctx,
    forge: &ProgramId,
    asked: &Query,
) -> Result<Vec<ObjectEntry>, Error> {
    match answer(ctx, forge, asked).await? {
        Reply::Entries { entries, .. } => Ok(entries),
        other => Err(unexpected_reply(forge, "Entries", &other)),
    }
}

async fn stored(
    ctx: &Ctx,
    forge: &ProgramId,
    repo: &str,
    hash: Hash,
    ids: &[Oid],
) -> Result<Vec<(Oid, Stored)>, Error> {
    let mut out = Vec::new();
    let mut at = 0;
    let mut cut = Vec::new();
    while let Some(&first) = ids.get(at) {
        let end = ids.len().min(at + PAGE);
        let asked = Query::Entries {
            repo: repo.to_owned(),
            oids: ids[at..end].iter().map(Oid::to_hex).collect(),
            first_entry_from: cut.len() as u64,
        };
        let before = (at, cut.len());
        for ObjectEntry { oid, stored } in entries_of(ctx, forge, &asked).await? {
            let Some(&id) = ids.get(at).filter(|id| id.to_hex() == oid) else {
                return Err(wrong_state(format!(
                    "forge answered the entry of {oid} out of order"
                )));
            };
            match stored {
                StoredEntry::Loose => {
                    if !cut.is_empty() {
                        return Err(wrong_state(format!(
                            "forge answered {oid} loose partway through its entry"
                        )));
                    }
                    out.push((id, Stored::Loose));
                }
                StoredEntry::Packed {
                    base,
                    entry_len,
                    from,
                    bytes,
                    ..
                } => {
                    if from != cut.len() as u64 {
                        return Err(wrong_state(format!(
                            "forge answered {oid}'s entry from byte {from}, not {}",
                            cut.len()
                        )));
                    }
                    cut.extend_from_slice(&bytes);
                    if (cut.len() as u64) < entry_len {
                        break;
                    }
                    if cut.len() as u64 > entry_len {
                        return Err(wrong_state(format!(
                            "forge answered {oid}'s entry past its {entry_len} bytes"
                        )));
                    }
                    let base = base
                        .map(|hex| Oid::from_hex(hash, &hex).map_err(git))
                        .transpose()?;
                    let bytes = std::mem::take(&mut cut);
                    out.push((id, Stored::Packed { base, bytes }));
                }
            }
            at += 1;
        }
        if (at, cut.len()) == before {
            return Err(wrong_state(format!(
                "forge answered no entry of {}",
                first.to_hex()
            )));
        }
    }
    Ok(out)
}

fn loose(ctx: &QueryCtx, id: &Oid) -> Result<Vec<u8>, Error> {
    let blob = ctx
        .blob_get(forge_contract::blob_id_of(id))
        .ok_or_else(|| not_found(format!("this node holds no blob of object {}", id.to_hex())))?;
    let kind = Kind::parse(blob.kind.as_bytes()).map_err(git)?;
    Ok(gitcore::pack::entry(kind, &blob.body))
}
