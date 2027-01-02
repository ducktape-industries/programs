//! The objects one pack takes, read from forge: which the asker lacks, the order they are sent in, and
//! each one's entry, a delta only on a base sent before it and otherwise whole.
use std::collections::{BTreeMap, BTreeSet};

use forge_contract::{
    Bounds, CommitInfo, ObjectEntry, PageRequest, Query, Reply, Revision, StoredEntry,
};
use forge_sync::{HashKind, Pack};
use gitcore::pack::Stored;
use gitcore::walk::{Closed, Listing};
use gitcore::{Hash, Kind, Oid};
use program::{
    Ctx, Error, ProgramId, QueryCtx, code, invalid, not_found, unexpected_reply, wrong_state,
};

use crate::newest::Newest;
use crate::{hosted, order};

pub(crate) const PAGE: usize = 64;

pub(crate) struct Source {
    forge: ProgramId,
    repo: String,
    kind: HashKind,
    pub(crate) hash: Hash,
    pub(crate) bounds: Bounds,
}

#[derive(Clone, Debug)]
pub(crate) struct Held {
    pub(crate) base: Option<Oid>,
    pub(crate) entry: Vec<u8>,
}

pub(crate) fn git(error: gitcore::Error) -> Error {
    invalid(error.to_string())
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

fn loose(ctx: &QueryCtx, id: &Oid) -> Result<Held, Error> {
    let blob = ctx
        .blob_get(forge_contract::blob_id_of(id))
        .ok_or_else(|| not_found(format!("this node holds no blob of object {}", id.to_hex())))?;
    let kind = Kind::parse(blob.kind.as_bytes()).map_err(git)?;
    Ok(Held {
        base: None,
        entry: gitcore::pack::entry(kind, &blob.body),
    })
}

impl Source {
    pub(crate) async fn of(ctx: &Ctx, asked: &Pack) -> Result<Source, Error> {
        let kind = hash_of(asked)?;
        let forge = ctx.env().role(forge_contract::ROLE)?.clone();
        let bounds = match hosted::query(ctx, &forge, &Query::Bounds).await? {
            Reply::Bounds { bounds, .. } => bounds,
            other => return Err(unexpected_reply(&forge, "Bounds", &other)),
        };
        Ok(Source {
            forge,
            repo: asked.repo.clone(),
            kind,
            hash: forge_contract::hash_of(kind),
            bounds,
        })
    }

    pub(crate) async fn closure(
        &self,
        ctx: &Ctx,
        wants: &[String],
        haves: &[String],
    ) -> Result<Vec<Oid>, Error> {
        let listing = Listing::of(&oids(self.hash, wants)?, &oids(self.hash, haves)?);
        self.walked(ctx, listing).await
    }

    /// What goes for the commit wanted of a branch asked as it stands, `given` being a commit its asker was
    /// given before.
    pub(crate) async fn newest(
        &self,
        ctx: &Ctx,
        asked: &Pack,
        given: Option<&str>,
    ) -> Result<Newest, Error> {
        let Some(tip) = asked.wants.first() else {
            return Err(invalid("a pack wants at least one object"));
        };
        let goes_on = match (asked.haves.first(), given) {
            (Some(held), Some(given)) => self.after(ctx, tip, held, given).await?,
            _ => None,
        };
        if let Some(newest) = goes_on {
            return Ok(newest);
        }
        let tip = self.one_commit(ctx, tip).await?;
        let tip = tip.ok_or_else(|| not_found("forge holds the commit wanted no more"))?;
        Ok(Newest::alone(tip))
    }

    async fn after(
        &self,
        ctx: &Ctx,
        tip: &str,
        held: &str,
        given: &str,
    ) -> Result<Option<Newest>, Error> {
        let Some(given) = self.one_commit(ctx, given).await? else {
            return Ok(None);
        };
        let since = self.since(ctx, tip, &given.oid).await?;
        Ok(since.and_then(|since| Newest::after(held, &given, since)))
    }

    pub(crate) async fn objects_of(&self, ctx: &Ctx, newest: &Newest) -> Result<Vec<Oid>, Error> {
        let mut listing = Listing::of(&[], &[]);
        listing.receive(newest.begun(self.hash)?);
        self.walked(ctx, listing).await
    }

    async fn one_commit(&self, ctx: &Ctx, oid: &str) -> Result<Option<CommitInfo>, Error> {
        match self.log(ctx, oid, None, PageRequest::first(1)).await {
            Ok((commits, _)) => Ok(commits.into_iter().next()),
            Err(error) if error.code == code::NOT_FOUND => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// None where the branch got more since than forge walks at once.
    async fn since(
        &self,
        ctx: &Ctx,
        tip: &str,
        given: &str,
    ) -> Result<Option<Vec<CommitInfo>>, Error> {
        let mut commits = Vec::new();
        let mut after = None;
        loop {
            let page = PageRequest::resume(after, u64::MAX);
            let (more, next) = match self.log(ctx, tip, Some(given), page).await {
                Ok(read) => read,
                Err(error) if error.code == code::CAPACITY => return Ok(None),
                Err(error) => return Err(error),
            };
            commits.extend(more);
            if next.is_none() {
                return Ok(Some(commits));
            }
            after = next;
        }
    }

    async fn log(
        &self,
        ctx: &Ctx,
        from: &str,
        exclude: Option<&str>,
        page: PageRequest,
    ) -> Result<(Vec<CommitInfo>, Option<Vec<u8>>), Error> {
        let asked = Query::Log {
            repo: self.repo.clone(),
            from: Revision::Oid(from.to_owned()),
            exclude: exclude.map(|held| Revision::Oid(held.to_owned())),
            page,
        };
        match hosted::query(ctx, &self.forge, &asked).await? {
            Reply::Log { page, .. } => Ok((page.items, page.next)),
            other => Err(unexpected_reply(&self.forge, "Log", &other)),
        }
    }

    async fn walked(&self, ctx: &Ctx, mut listing: Listing) -> Result<Vec<Oid>, Error> {
        let foreign = || wrong_state("forge listed an id of another hash than the pack's");
        while let Some(walk) = listing.pending() {
            let asked = Query::Closure {
                repo: self.repo.clone(),
                walk: forge_contract::Walk::of(walk),
            };
            let (listed, next) = match hosted::query(ctx, &self.forge, &asked).await? {
                Reply::Closure { listed, next, .. } => (listed, next),
                other => return Err(unexpected_reply(&self.forge, "Closure", &other)),
            };
            let listed = listed
                .iter()
                .map(|item| item.parse(self.kind))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(foreign)?;
            let next = next.parse(self.kind).ok_or_else(foreign)?;
            listing.receive(Closed { listed, next });
        }
        Ok(listing.into_listed().iter().map(|item| item.id).collect())
    }

    pub(crate) async fn ordered(&self, ctx: &Ctx, listed: &[Oid]) -> Result<Vec<Oid>, Error> {
        let mut edges = self.edges(ctx, listed).await?;
        let knotted: Vec<u32> = order::groups(&edges)
            .into_iter()
            .filter(|group| group.len() > 1)
            .flatten()
            .collect();
        for ats in knotted.chunks(PAGE) {
            let ids: Vec<Oid> = ats.iter().map(|&at| listed[at as usize]).collect();
            for (&at, (_, held)) in ats.iter().zip(self.stored(ctx, &ids).await?) {
                let named = &mut edges[at as usize];
                let last = named.last().map(|&last| listed[last as usize]);
                if held.base.is_some_and(|base| last == Some(base)) {
                    named.pop();
                }
            }
        }
        let order = order::groups(&edges).into_iter().flatten();
        Ok(order.map(|at| listed[at as usize]).collect())
    }

    async fn edges(&self, ctx: &Ctx, listed: &[Oid]) -> Result<Vec<Vec<u32>>, Error> {
        let at: BTreeMap<&[u8], u32> = (0..)
            .zip(listed)
            .map(|(at, id)| (id.as_bytes(), at))
            .collect();
        let most = usize::try_from(self.bounds.push_walk).unwrap_or(usize::MAX);
        let mut edges = Vec::with_capacity(listed.len());
        while edges.len() < listed.len() {
            let rest = &listed[edges.len()..];
            let ids = &rest[..rest.len().min(most)];
            let asked = Query::Reaches {
                oids: ids.iter().map(|id| id.as_bytes().to_vec()).collect(),
            };
            let children = match hosted::query(ctx, &self.forge, &asked).await? {
                Reply::Reaches { children, .. } => children,
                other => return Err(unexpected_reply(&self.forge, "Reaches", &other)),
            };
            let some_of_them = (1..=ids.len()).contains(&children.len());
            if !some_of_them {
                return Err(wrong_state(format!(
                    "forge answered what {} objects name, of {} asked",
                    children.len(),
                    ids.len()
                )));
            }
            edges.extend(children.into_iter().map(|named| {
                named
                    .iter()
                    .filter_map(|id| at.get(id.as_slice()).copied())
                    .collect::<Vec<u32>>()
            }));
        }
        Ok(edges)
    }

    pub(crate) async fn entries(
        &self,
        ctx: &Ctx,
        ids: &[Oid],
        sent: &mut BTreeSet<Oid>,
    ) -> Result<Vec<Vec<u8>>, Error> {
        let mut known: BTreeMap<Oid, Held> = self.stored(ctx, ids).await?.into_iter().collect();
        let mut unbased = Vec::new();
        for id in ids {
            let base = known.get(id).and_then(|held| held.base);
            if base.is_some_and(|base| !sent.contains(&base)) {
                unbased.push(*id);
            }
            sent.insert(*id);
        }
        let mut lacked = lacked(&known, &unbased);
        while !lacked.is_empty() {
            for bases in lacked.chunks(PAGE) {
                known.extend(self.stored(ctx, bases).await?);
            }
            lacked = self::lacked(&known, &unbased);
        }
        let mut whole = BTreeMap::new();
        let most = usize::try_from(self.bounds.max_object_size).unwrap_or(usize::MAX);
        for id in &unbased {
            resolve(&known, self.hash, most, id, &mut whole)?;
        }
        let whole_of = |id: &Oid| {
            unbased.contains(id).then(|| {
                whole
                    .get(id)
                    .map(|(kind, body)| gitcore::pack::entry(*kind, body))
            })
        };
        ids.iter()
            .map(|id| match whole_of(id) {
                Some(entry) => entry.ok_or_else(|| unread(id)),
                None => known
                    .get(id)
                    .map(|held| held.entry.clone())
                    .ok_or_else(|| unread(id)),
            })
            .collect()
    }

    async fn entries_of(&self, ctx: &Ctx, asked: &Query) -> Result<Vec<ObjectEntry>, Error> {
        match hosted::query(ctx, &self.forge, asked).await? {
            Reply::Entries { entries, .. } => Ok(entries),
            other => Err(unexpected_reply(&self.forge, "Entries", &other)),
        }
    }

    async fn stored(&self, ctx: &Ctx, ids: &[Oid]) -> Result<Vec<(Oid, Held)>, Error> {
        let mut out = Vec::new();
        let mut at = 0;
        let mut cut = Vec::new();
        while let Some(&first) = ids.get(at) {
            let end = ids.len().min(at + PAGE);
            let asked = Query::Entries {
                repo: self.repo.clone(),
                oids: ids[at..end].iter().map(Oid::to_hex).collect(),
                first_entry_from: cut.len() as u64,
            };
            let before = (at, cut.len());
            for ObjectEntry { oid, stored } in self.entries_of(ctx, &asked).await? {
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
                        out.push((id, loose(ctx, &id)?));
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
                            .map(|hex| Oid::from_hex(self.hash, &hex).map_err(git))
                            .transpose()?;
                        let entry = gitcore::pack::standalone(&cut, self.hash, base.as_ref())
                            .map_err(git)?;
                        cut.clear();
                        out.push((id, Held { base, entry }));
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
}

fn unread(id: &Oid) -> Error {
    not_found(format!("forge answered no object {}", id.to_hex()))
}

pub(crate) fn lacked(known: &BTreeMap<Oid, Held>, ids: &[Oid]) -> Vec<Oid> {
    let mut walked = BTreeSet::new();
    let mut lacked = Vec::new();
    for id in ids {
        let mut at = Some(*id);
        while let Some(id) = at.filter(|id| walked.insert(*id)) {
            at = match known.get(&id) {
                Some(held) => held.base,
                None => {
                    lacked.push(id);
                    None
                }
            };
        }
    }
    lacked
}

pub(crate) fn resolve(
    known: &BTreeMap<Oid, Held>,
    hash: Hash,
    most: usize,
    id: &Oid,
    whole: &mut BTreeMap<Oid, (Kind, Vec<u8>)>,
) -> Result<(), Error> {
    let mut deltas: Vec<(Oid, Vec<u8>)> = Vec::new();
    let mut at = *id;
    let mut object = loop {
        if let Some(made) = whole.get(&at) {
            break made.clone();
        }
        let held = known.get(&at).ok_or_else(|| unread(&at))?;
        match gitcore::pack::stored(&held.entry, hash, most).map_err(git)? {
            Stored::Whole(kind, body) => {
                whole.insert(at, (kind, body.clone()));
                break (kind, body);
            }
            Stored::Delta(delta) => {
                deltas.push((at, delta));
                at = held.base.ok_or_else(|| unread(&at))?;
            }
        }
    };
    while let Some((id, delta)) = deltas.pop() {
        object.1 = gitcore::pack::apply_delta(&object.1, &delta, most).map_err(git)?;
        whole.insert(id, object.clone());
    }
    Ok(())
}
