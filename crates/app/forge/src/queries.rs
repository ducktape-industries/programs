//! The repository answers [`Forge::query`](crate::Forge) names, and git's
//! own bytes for a git client.

use ::program::Error;
use ::program::{QueryCtx, Range, invalid, stale};
use gitcore::wire::receive::advertise_refs;
use gitcore::wire::smart_http_service_header;
use gitcore::wire::upload::{Command, capability_advertisement, ls_refs_response, parse_command};
use store::Listing;

use gitcore::walk::{Closed, closure as close, history as walk_history, shallow_history};
use gitcore::{Hash, Link, Objects, Oid};

use crate::objects::{Held, ObjectStore, object_not_held, oid_of};
use crate::ops::{cap, refusal_of};
use crate::state::{
    ACTIVITY, ARCHIVED, PROTECTED, REFS, load_bounds, load_refs, load_repo, parse_oid, ref_key,
    refs_starting, repo_hash, storage, writes,
};
use crate::*;

const AGENT: &[u8] = b"ducktape-forge";

/// Repositories, the most recently active first.
pub(crate) fn repos(ctx: &QueryCtx, listing: &Listing) -> Result<PageResponse<RepoInfo>, Error> {
    ACTIVITY.page_of(ctx, &(), listing)?.try_map(|(_, name)| {
        Ok(RepoInfo {
            repo: load_repo(ctx, &name)?,
            name,
        })
    })
}

// Whether the repository `name` is archived; a name no repository has is not found.
pub(crate) fn archived(ctx: &QueryCtx, name: &str) -> Result<bool, Error> {
    load_repo(ctx, name)?;
    Ok(crate::state::archived(ctx, name))
}

// The archived repositories, in name order.
pub(crate) fn archived_repos(
    ctx: &QueryCtx,
    listing: &Listing,
) -> Result<PageResponse<RepoInfo>, Error> {
    ARCHIVED.page_of(ctx, &(), listing)?.try_map(|name| {
        Ok(RepoInfo {
            repo: load_repo(ctx, &name)?,
            name,
        })
    })
}

// Which of `oids` are commits held without a parent: the boundaries a shallow push left.
pub(crate) fn boundaries(
    ctx: &QueryCtx,
    repo: &str,
    oids: &[String],
) -> Result<Vec<String>, Error> {
    let hash = repo_hash(&load_repo(ctx, repo)?);
    let bounds = load_bounds(ctx)?;
    let page_size = bounds.page_size;
    let asked_more_than_a_page = oids.len() > page_size as usize;
    if asked_more_than_a_page {
        return Err(invalid(format!(
            "Boundaries asks of at most {page_size} commits, the founded page size; ask the rest in another query"
        )));
    }
    let store = ObjectStore::querying(ctx, &bounds, bounds.tree_walk);
    let mut held_without_a_parent = Vec::new();
    for text in oids {
        let id = parse_oid(hash, text)?;
        let Some(Link::Commit(commit)) = store.link(&id).map_err(refusal_of)? else {
            continue;
        };
        let shallow_boundary =
            gitcore::walk::held_without_parents(&store, &commit.parents).map_err(refusal_of)?;
        if shallow_boundary {
            held_without_a_parent.push(text.clone());
        }
    }
    Ok(held_without_a_parent)
}

/// A repository's refs in byte-name order.
pub(crate) fn refs(
    ctx: &QueryCtx,
    name: &str,
    listing: &Listing,
) -> Result<PageResponse<RefInfo>, Error> {
    let hash = repo_hash(&load_repo(ctx, name)?);
    REFS.page_of(ctx, &name.to_owned(), listing)?
        .try_map(|((_, name), target)| ref_of(hash, name, &target))
}

// A repository's protected branches in byte-name order; its head is protected besides.
pub(crate) fn protected_branches(
    ctx: &QueryCtx,
    name: &str,
    listing: &Listing,
) -> Result<PageResponse<Vec<u8>>, Error> {
    load_repo(ctx, name)?;
    Ok(PROTECTED
        .page_of(ctx, &name.to_owned(), listing)?
        .map(|(_, branch)| branch))
}

fn ref_of(hash: gitcore::Hash, name: Vec<u8>, target: &[u8]) -> Result<RefInfo, Error> {
    let oid = gitcore::Oid::from_bytes(hash, target).map_err(|e| storage(e.to_string()))?;
    Ok(RefInfo {
        name,
        target: oid.to_hex(),
    })
}

pub(crate) fn refs_under(
    ctx: &QueryCtx,
    name: &str,
    prefix: &[u8],
    listing: &Listing,
) -> Result<PageResponse<RefInfo>, Error> {
    let hash = repo_hash(&load_repo(ctx, name)?);
    let under = listing.scan_ahead(&refs_starting(name, prefix));
    Ok(listing.reply(read_refs(ctx, hash, under)?))
}

pub(crate) fn refs_back(
    ctx: &QueryCtx,
    name: &str,
    prefix: &[u8],
    listing: &Listing,
) -> Result<PageResponse<RefInfo>, Error> {
    let hash = repo_hash(&load_repo(ctx, name)?);
    let mut under = Range::prefix(refs_starting(name, prefix));
    let answered_from = listing.after().map(<[u8]>::to_vec);
    under.end = answered_from.or(under.end);
    let ahead = listing.limit().saturating_add(1);
    let rows = read_refs(ctx, hash, under.reverse().limit(ahead))?;
    Ok(listing.reply_descending(rows))
}

fn read_refs(ctx: &QueryCtx, hash: Hash, range: Range) -> Result<Vec<(Vec<u8>, RefInfo)>, Error> {
    REFS.scan(ctx, range)?
        .into_iter()
        .map(|(key, target)| Ok((REFS.key(&key), ref_of(hash, key.1, &target)?)))
        .collect()
}

pub(crate) fn ref_names(
    ctx: &QueryCtx,
    name: &str,
    prefix: &str,
    listing: &Listing,
) -> Result<PageResponse<RefName>, Error> {
    let under = refs_under(ctx, name, prefix.as_bytes(), listing)?;
    Ok(under.map(|info| RefName {
        name: String::from_utf8_lossy(&info.name).into_owned(),
        target: info.target,
    }))
}

pub(crate) fn refs_named(
    ctx: &QueryCtx,
    name: &str,
    asked: &[Vec<u8>],
) -> Result<Vec<RefInfo>, Error> {
    let hash = repo_hash(&load_repo(ctx, name)?);
    let mut found = Vec::new();
    for reference in asked {
        if let Some(target) = REFS.get(ctx, &ref_key(name, reference))? {
            found.push(ref_of(hash, reference.clone(), &target)?);
        }
    }
    Ok(found)
}

/// Repositories in the order of their last activity: an op moves the one it names to the front, past
/// a cursor handed out before it, so a cursor is pinned to the count of ops accepted when it was
/// answered and is good until forge next writes: a walk crosses the blocks that wrote nothing here,
/// and a push mid-walk restarts it, even one in the block that answered the cursor (the preconfirmed
/// layer answers at the height its ops run at, so a height alone would not tell). Every other
/// listing's rows stay where they are, so its cursor is no more than the row it stands at.
pub(crate) fn by_activity(
    ctx: &QueryCtx,
    page: PageRequest,
    scope: Vec<u8>,
) -> Result<Listing, Error> {
    let writes = writes(ctx)?;
    let listing = page.listing(ctx, scope)?.pinned(writes);
    if listing.cursor_pin.is_some_and(|pinned| pinned != writes) {
        return Err(stale("the listing changed; restart it"));
    }
    Ok(listing)
}

/// What is listed is read down from `commits`, which a ref may have named: the cursor is bound to
/// them, so it is stale once the ref names another.
pub(crate) fn down_from(
    ctx: &QueryCtx,
    page: PageRequest,
    mut scope: Vec<u8>,
    commits: &[Oid],
) -> Result<Listing, Error> {
    for commit in commits {
        scope.extend_from_slice(commit.as_bytes());
    }
    page.listing(ctx, scope)
}

pub(crate) fn advertise(ctx: &QueryCtx, name: &str, service: Service) -> Result<Vec<u8>, Error> {
    let repo = load_repo(ctx, name)?;
    let hash = repo_hash(&repo);
    let body = match service {
        Service::ReceivePack => {
            let refs = load_refs(ctx, name, hash)?;
            let object_format = format!("object-format={}", hash.name());
            let agent = format!("agent={}", String::from_utf8_lossy(AGENT));
            advertise_refs(
                &refs,
                hash,
                &[
                    b"report-status",
                    b"delete-refs",
                    b"side-band-64k",
                    b"ofs-delta",
                    object_format.as_bytes(),
                    agent.as_bytes(),
                ],
            )
        }
        Service::UploadPack => {
            let mut body = smart_http_service_header(b"git-upload-pack");
            body.extend_from_slice(&capability_advertisement(hash, AGENT));
            body
        }
    };
    Ok(body)
}

pub(crate) fn upload(ctx: &QueryCtx, name: &str, request: &[u8]) -> Result<Vec<u8>, Error> {
    let repo = load_repo(ctx, name)?;
    let bounds = load_bounds(ctx)?;
    let hash = repo_hash(&repo);
    let refs = load_refs(ctx, name, hash)?;
    let objects = ObjectStore::new(ctx);
    let Some(command) = parse_command(request, hash).map_err(refusal_of)? else {
        return Ok(Vec::new());
    };
    match command {
        Command::LsRefs(command) => ls_refs_response(
            &objects,
            &refs,
            Some(&repo.settings.head),
            &command,
            cap(bounds.fetch_walk),
        )
        .map_err(refusal_of),
        Command::Fetch(_) => Err(invalid(
            "a fetch lists its commits with History, or Shallow for a depth, and reads their objects from the node's blobs",
        )),
    }
}

pub(crate) fn closure(
    ctx: &QueryCtx,
    height: u64,
    bounds: &Bounds,
    name: &str,
    walk: &Walk,
) -> Result<Reply, Error> {
    walked(ctx, height, bounds, name, walk, true)
}

// `Closure` less the trees, which the client expands from tree bodies it reads itself.
pub(crate) fn history(
    ctx: &QueryCtx,
    height: u64,
    bounds: &Bounds,
    name: &str,
    walk: &Walk,
) -> Result<Reply, Error> {
    walked(ctx, height, bounds, name, walk, false)
}

fn walked(
    ctx: &QueryCtx,
    height: u64,
    bounds: &Bounds,
    name: &str,
    walk: &Walk,
    trees: bool,
) -> Result<Reply, Error> {
    let repo = load_repo(ctx, name)?;
    let store = ObjectStore::querying(ctx, bounds, bounds.tree_walk);
    let Some(asked) = walk.parse(repo.hash) else {
        return Err(invalid(
            "a walk names an id that is not an object id of this repository",
        ));
    };
    let closed = if trees {
        close(&store, asked, usize::MAX)
    } else {
        walk_history(&store, asked, usize::MAX)
    };
    let Closed { listed, next } = closed.map_err(refusal_of)?;
    Ok(Reply::Closure {
        height,
        listed: listed.into_iter().map(Listed::of).collect(),
        next: Walk::of(next),
    })
}

// `History` cut `deepen` commits below each want, and the boundary that leaves.
pub(crate) fn shallow(
    ctx: &QueryCtx,
    height: u64,
    bounds: &Bounds,
    name: &str,
    walk: &DeepWalk,
) -> Result<Reply, Error> {
    let repo = load_repo(ctx, name)?;
    let store = ObjectStore::querying(ctx, bounds, bounds.tree_walk);
    let Some(asked) = walk.parse(repo.hash) else {
        return Err(invalid(
            "a walk names an id that is not an object id of this repository",
        ));
    };
    let no_depth = asked.deepen == Some(0);
    if no_depth {
        return Err(invalid("a shallow walk deepens by one commit at least"));
    }
    let deepened = shallow_history(&store, asked, usize::MAX).map_err(refusal_of)?;
    Ok(Reply::Shallow {
        height,
        listed: deepened.listed.into_iter().map(Listed::of).collect(),
        next: DeepWalk::of(deepened.next),
        shallow: deepened.shallow.iter().map(gitcore::Oid::to_hex).collect(),
        unshallow: deepened
            .unshallow
            .iter()
            .map(gitcore::Oid::to_hex)
            .collect(),
    })
}

pub(crate) fn entries(
    ctx: &QueryCtx,
    height: u64,
    bounds: &Bounds,
    name: &str,
    oids: &[String],
    first_entry_from: u64,
) -> Result<Reply, Error> {
    let repo = load_repo(ctx, name)?;
    let hash = repo_hash(&repo);
    let store = ObjectStore::querying(ctx, bounds, bounds.tree_walk);
    let mut room = bounds.diff_bytes;
    let mut from = first_entry_from;
    let mut entries = Vec::new();
    for hex in oids.iter().take(cap(bounds.tree_walk)) {
        let id = parse_oid(hash, hex)?;
        let stored = stored_entry(&store, &id, from, room);
        let page_spent = !entries.is_empty() && store.is_spent();
        if page_spent {
            break;
        }
        let stored = stored?;
        from = 0;
        if let StoredEntry::Packed { bytes, .. } = &stored {
            room -= bytes.len() as u64;
        }
        entries.push(ObjectEntry {
            oid: id.to_hex(),
            stored,
        });
        if room == 0 {
            break;
        }
    }
    Ok(Reply::Entries { height, entries })
}

fn stored_entry(
    store: &ObjectStore,
    id: &gitcore::Oid,
    from: u64,
    room: u64,
) -> Result<StoredEntry, Error> {
    let place = match store.held(id).map_err(refusal_of)? {
        Some(Held::Packed(place)) => place,
        Some(Held::Loose(_)) => return Ok(StoredEntry::Loose),
        None => return Err(object_not_held(id)),
    };
    let entry_len = place.end.saturating_sub(place.offset);
    let from = from.min(entry_len);
    let wanted = (entry_len - from).min(room);
    let bytes = store
        .in_a_pack(place.pack, place.offset + from, wanted)
        .map_err(refusal_of)?
        .ok_or_else(|| object_not_held(id))?;
    Ok(StoredEntry::Packed {
        kind: place.kind,
        len: place.len,
        base: place.base.map(|base| oid_of(&base).to_hex()),
        entry_len,
        from,
        bytes,
    })
}

// A repository's refs after the name `after` in byte-name order, and whether more follow: a cursor
// that is a ref name, so a walk resumes where it stood across forge's writes.
pub(crate) fn refs_after(
    ctx: &QueryCtx,
    height: u64,
    bounds: &Bounds,
    name: &str,
    after: Option<&str>,
    limit: u64,
) -> Result<Reply, Error> {
    let hash = repo_hash(&load_repo(ctx, name)?);
    let limit = limit.clamp(1, u64::from(bounds.page_size));
    let mut scan = REFS.prefix_of(&name.to_owned());
    if let Some(after) = after {
        scan = scan.after(REFS.key(&(name.to_owned(), after.as_bytes().to_vec())));
    }
    let rows = REFS.scan(ctx, scan.limit(limit + 1))?;
    let more = rows.len() as u64 > limit;
    let refs = rows
        .into_iter()
        .take(limit as usize)
        .map(|((_, named), bytes)| {
            let oid = gitcore::Oid::from_bytes(hash, &bytes).map_err(|e| storage(e.to_string()))?;
            Ok(RefName {
                name: String::from_utf8_lossy(&named).into_owned(),
                target: oid.to_hex(),
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    Ok(Reply::RefsAfter { height, refs, more })
}
