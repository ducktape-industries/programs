//! What an entry is found by, under the path its lines spell: its extension, when it was made
//! and where to find it now. The same row gives its name to the word index.
use ::program::{Error, ExecCtx, QueryCtx, invalid, wrong_state};

use crate::names::Named;
use crate::now::Tree;
use crate::objects::{At, Folders};
use crate::paths::{join, segments};
use crate::places::{Places, named_at, path_in};
use crate::queries::info;
use crate::sight::Sight;
use crate::state::{
    BY_EXTENSION, COUNT, DATED_TO, DIFFS, DatedTo, EXTENSION_OF, EXTENSION_WALK, ExtensionWalk,
    Indexed, RECORDED_FROM, newest_first,
};
use crate::tour;
use crate::tree::{Met, TreeEdit};
use crate::{DiffKind, EntryInfo, Node, PageRequest, PageResponse};
use abi::open::Later;

const UNDATED: u64 = 0;
pub(crate) const ENTRIES_A_RUN: u64 = 25;

pub(crate) fn extension(name: &str) -> Option<&str> {
    let (stem, extension) = name.rsplit_once('.')?;
    let named = !stem.is_empty() && !extension.is_empty();
    named.then_some(extension)
}

fn extension_of_path(path: &str) -> Option<&str> {
    path.rsplit_once('/').and_then(|(_, name)| extension(name))
}

fn key(kept: &str, row: &Indexed) -> (String, u64, String) {
    (
        row.extension.clone(),
        newest_first(row.created),
        kept.to_owned(),
    )
}

fn named(kept: &str, row: &Indexed) -> Named {
    Named {
        at: named_at(kept, row),
        created: row.created,
    }
}

fn write(
    ctx: &ExecCtx,
    kept: &String,
    was: Option<&Indexed>,
    row: &Indexed,
    file: Option<Node>,
) -> Result<u64, Error> {
    let (before, now) = (was.map(|was| named(kept, was)), named(kept, row));
    let written = crate::names::change(ctx, kept, before.as_ref(), Some(&now));
    if let Some(before) = was.filter(|was| key(kept, was) != key(kept, row)) {
        BY_EXTENSION.remove(ctx, &key(kept, before));
    }
    if let Some(file) = file.filter(|_| !row.extension.is_empty()) {
        BY_EXTENSION.put(ctx, &key(kept, row), &file);
    }
    if was != Some(row) {
        EXTENSION_OF.put(ctx, kept, row);
    }
    Ok(written)
}

fn this_commit(ctx: &QueryCtx) -> Result<u64, Error> {
    Ok(COUNT.get(ctx)?.unwrap_or(0) + 1)
}

/// The rows entries are found by, written beside the tree that says where each of them stands.
pub(crate) struct Index<'i, 'a> {
    ctx: &'i ExecCtx,
    tree: &'i TreeEdit<'a>,
    places: Places<'i>,
}

impl<'i, 'a> Index<'i, 'a> {
    pub(crate) fn beside(ctx: &'i ExecCtx, tree: &'i TreeEdit<'a>) -> Index<'i, 'a> {
        Index {
            ctx,
            tree,
            places: Places::of(ctx),
        }
    }

    fn row(&self, at: &[String]) -> Result<Option<Indexed>, Error> {
        EXTENSION_OF.get(self.ctx, &self.places.kept_at(at)?)
    }

    pub(crate) fn created(&self, at: &[String], is_kept: bool) -> Result<u64, Error> {
        match is_kept {
            true => Ok(self.row(at)?.map_or(UNDATED, |row| row.created)),
            false => this_commit(self.ctx),
        }
    }

    pub(crate) fn put(&self, at: &[String], met: Met, created: u64) -> Result<u64, Error> {
        let path = join(at);
        let (extension, file) = match met {
            Met::File(file) => (extension_of_path(&path).unwrap_or_default(), Some(file)),
            Met::Another => ("", None),
        };
        let kept = self.places.kept_at(at)?;
        let row = Indexed {
            extension: extension.to_owned(),
            created,
            named_at: Later((path_in(&kept) != path).then(|| path.clone())),
        };
        let was = EXTENSION_OF.get(self.ctx, &kept)?;
        let written = write(self.ctx, &kept, was.as_ref(), &row, file)?;
        let before = was.map(|was| named_at(&kept, &was));
        if let Some(before) = before.filter(|before| *before != path) {
            self.forget_if_empty(&before)?;
        }
        Ok(written)
    }

    pub(crate) fn moved(&self, from: &[String], to: &[String]) -> Result<(), Error> {
        let Some(met) = self.tree.met(to)? else {
            return Ok(());
        };
        if let Met::Another = met {
            rewind(self.ctx, from, to)?;
        }
        self.put(to, met, self.created(to, true)?)?;
        Ok(())
    }

    fn forget_if_empty(&self, path: &str) -> Result<(), Error> {
        let at = segments(path)?;
        if self.tree.holds(&at)? {
            let kept = self.places.kept_at(&at)?;
            let row = EXTENSION_OF.get(self.ctx, &kept)?;
            if row.is_some_and(|row| named_at(&kept, &row) == path) {
                return Ok(());
            }
        }
        crate::names::forget_path(self.ctx, path);
        Ok(())
    }

    pub(crate) fn follow(&self, path: String) -> Result<(), Error> {
        let at = segments(&path)?;
        let kept = self.places.kept_at(&at)?;
        let Some(row) = EXTENSION_OF.get(self.ctx, &kept)? else {
            return Ok(());
        };
        let before = named_at(&kept, &row);
        if before != path {
            let followed = Indexed {
                named_at: Later((path_in(&kept) != path).then_some(path)),
                ..row.clone()
            };
            write(self.ctx, &kept, Some(&row), &followed, None)?;
            self.forget_if_empty(&before)?;
        } else {
            crate::names::keep_path(self.ctx, &path);
        }
        Ok(())
    }

    fn stands(&self, kept: &str) -> Result<bool, Error> {
        let Some(path) = self.places.path_of(kept)? else {
            return Ok(false);
        };
        let at = segments(&path)?;
        Ok(self.tree.holds(&at)? && self.places.kept_at(&at)? == kept)
    }

    pub(crate) fn forget(&self, kept: &String) -> Result<(), Error> {
        let Some(row) = EXTENSION_OF.get(self.ctx, kept)? else {
            return Ok(());
        };
        if self.stands(kept)? {
            return Ok(());
        }
        let was = named(kept, &row);
        BY_EXTENSION.remove(self.ctx, &key(kept, &row));
        EXTENSION_OF.remove(self.ctx, kept);
        crate::names::change(self.ctx, kept, Some(&was), None);
        self.forget_if_empty(&was.at)
    }

    pub(crate) fn replaced(&self, kept: &String, at: &[String]) -> Result<(), Error> {
        let Some(row) = EXTENSION_OF.get(self.ctx, kept)? else {
            return Ok(());
        };
        let was = named(kept, &row);
        BY_EXTENSION.remove(self.ctx, &key(kept, &row));
        EXTENSION_OF.remove(self.ctx, kept);
        crate::names::replaced(self.ctx, kept, &was);
        if was.at != join(at) {
            self.forget_if_empty(&was.at)?;
        }
        Ok(())
    }

    pub(crate) fn put_older(&self, at: &[String], node: Node) -> Result<u64, Error> {
        let Some(row) = self.row(at)? else {
            return self.put(at, Met::of(node), UNDATED);
        };
        let path = join(at);
        self.follow(path.clone())?;
        let named = Named {
            at: path,
            created: row.created,
        };
        Ok(crate::names::keep(
            self.ctx,
            &self.places.kept_at(at)?,
            &named,
        ))
    }
}

fn rewind(ctx: &ExecCtx, from: &[String], to: &[String]) -> Result<(), Error> {
    let back = match EXTENSION_WALK.get(ctx)? {
        Some(ExtensionWalk::Tree { next, until }) => {
            tour::taken_back(&next, from, to).map(|next| ExtensionWalk::Tree { next, until })
        }
        _ => None,
    };
    if let Some(back) = back {
        EXTENSION_WALK.put(ctx, &back);
    }
    crate::names::rewind(ctx, from, to)
}

pub(crate) fn index_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    let walk = match EXTENSION_WALK.get(ctx)? {
        Some(walk) => walk,
        None => ExtensionWalk::Tree {
            next: Vec::new(),
            until: COUNT.get(ctx)?.unwrap_or(0),
        },
    };
    let walk = match walk {
        ExtensionWalk::Done => ExtensionWalk::Done,
        ExtensionWalk::Tree { next, until } => match tour::index_past(ctx, next, limit)? {
            Some(next) => ExtensionWalk::Tree { next, until },
            None => history_from(ctx, until)?,
        },
        ExtensionWalk::History { next, until } => replay(ctx, next, until, limit)?,
    };
    let goes_on = walk != ExtensionWalk::Done;
    EXTENSION_WALK.put(ctx, &walk);
    Ok(goes_on)
}

fn history_from(ctx: &QueryCtx, until: u64) -> Result<ExtensionWalk, Error> {
    Ok(match RECORDED_FROM.get(ctx)? {
        Some(first) if first <= until => ExtensionWalk::History { next: first, until },
        _ => ExtensionWalk::Done,
    })
}

fn replay(ctx: &ExecCtx, mut next: u64, until: u64, limit: u64) -> Result<ExtensionWalk, Error> {
    let mut room = ENTRIES_A_RUN;
    for _ in 0..limit {
        if next > until {
            return Ok(ExtensionWalk::Done);
        }
        let dated_whole = date_commit(ctx, next, &mut room)?;
        if !dated_whole {
            break;
        }
        next += 1;
    }
    Ok(match next > until {
        true => ExtensionWalk::Done,
        false => ExtensionWalk::History { next, until },
    })
}

fn date_commit(ctx: &ExecCtx, commit: u64, room: &mut u64) -> Result<bool, Error> {
    let kept = DATED_TO.get(ctx)?;
    if kept.is_some() {
        DATED_TO.remove(ctx);
    }
    let its_own = kept.filter(|place| place.commit == commit);
    let mut place = its_own.unwrap_or(DatedTo {
        commit,
        entry: 0,
        after: None,
    });
    let entries = DIFFS.get(ctx, &commit)?.unwrap_or_default();
    while let Some(entry) = entries.get(place.entry as usize) {
        if matches!(entry.kind, DiffKind::Added) {
            if *room == 0 {
                DATED_TO.put(ctx, &place);
                return Ok(false);
            }
            place.after = date_added(ctx, &entry.path, commit, place.after.take(), room)?;
            if place.after.is_some() {
                continue;
            }
        }
        place.entry += 1;
    }
    Ok(true)
}

fn date_added(
    ctx: &ExecCtx,
    added: &str,
    commit: u64,
    after: Option<String>,
    room: &mut u64,
) -> Result<Option<String>, Error> {
    let Some(head) = crate::state::HEAD.get(ctx)? else {
        return Ok(None);
    };
    let places = Places::of(ctx);
    let folders = Folders::of(ctx);
    let root = segments(added)?;
    let mut past = match after {
        Some(path) => segments(&path)?,
        None => {
            if Tree::Of(head.root, At::Head)
                .node(&folders, &root)?
                .is_none()
            {
                *room -= 1;
                return Ok(None);
            }
            date_entry(ctx, &places.kept_at(&root)?, commit)?;
            *room -= 1;
            root.clone()
        }
    };
    while *room > 0 {
        let next = tour::entry_past(&folders, &head.root, &past, |_| Ok(false))?;
        let Some(entry) = next.filter(|entry| entry.path.starts_with(&root)) else {
            return Ok(None);
        };
        past = entry.path;
        date_entry(ctx, &places.kept_at(&past)?, commit)?;
        *room -= 1;
    }
    Ok(Some(join(&past)))
}

fn date_entry(ctx: &ExecCtx, kept: &String, commit: u64) -> Result<(), Error> {
    let Some(was) = EXTENSION_OF
        .get(ctx, kept)?
        .filter(|row| row.created < commit)
    else {
        return Ok(());
    };
    let file = BY_EXTENSION.get(ctx, &key(kept, &was))?;
    let row = Indexed {
        created: commit,
        ..was.clone()
    };
    write(ctx, kept, Some(&was), &row, file)?;
    Ok(())
}

pub(crate) fn find(
    ctx: &QueryCtx,
    extension: &str,
    page: &PageRequest,
) -> Result<PageResponse<EntryInfo>, Error> {
    let plain = !extension.is_empty() && !extension.contains(['.', '/']);
    if !plain {
        return Err(invalid(format!(
            "{extension:?} is no extension: the text after a name's last dot, not empty, without . or /"
        )));
    }
    let under = BY_EXTENSION.key(&(extension.to_owned(),));
    let listing = page.listing(ctx, under.clone())?;
    let filled = EXTENSION_WALK.get(ctx)? == Some(ExtensionWalk::Done);
    if !filled {
        return Err(wrong_state(
            "the files committed before this index are not all in it yet: the walk an upgrade starts brings them, a page at a time, and CarryOn starts it where no upgrade has",
        ));
    }
    let rows = BY_EXTENSION
        .scan(ctx, listing.scan_ahead(&under))?
        .into_iter()
        .map(|(key, node)| (BY_EXTENSION.key(&key), (key.2, node)));
    let mut found = listing.reply(rows);
    let sight = Sight::of(ctx);
    let (now, folders, places) = (Tree::now(ctx)?, Folders::of(ctx), Places::of(ctx));
    let mut seen = Vec::with_capacity(found.items.len());
    for (kept, node) in std::mem::take(&mut found.items) {
        let Some(path) = places.path_of(&kept)? else {
            continue;
        };
        let at = segments(&path)?;
        let is_a_file = matches!(now.node(&folders, &at)?, Some(Node::File { .. }));
        let is_there = is_a_file && places.kept_at(&at)? == kept;
        if is_there && !sight.hides(&at)? {
            seen.push(info(ctx, path, node, At::Head)?);
        }
    }
    Ok(PageResponse {
        height: found.height,
        items: seen,
        next: found.next,
    })
}
