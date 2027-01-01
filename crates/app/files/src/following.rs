//! A folder moves in one step. Until the rows kept by path follow it, the tree answers for them.
//! Each call takes one page from the new tree or lets go of rows under the old path.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, Range};

use crate::Node;
use crate::extensions::Index;
use crate::now::{self, Tree};
use crate::objects::{At, Folders};
use crate::paths::{join, segments};
use crate::state::{FOLLOWING, HEAD, STANDS};
use crate::tables::{Following, Follows, Standing};
use crate::tour::entry_past;
use crate::tree::TreeEdit;

pub(crate) fn begin(ctx: &ExecCtx, since: u64, from: String, to: String) {
    let next = Follows::Entries(Vec::new());
    FOLLOWING.put(ctx, &(to, since), &Following { from, next });
}

type Landing = ((String, u64), Following);

fn first(ctx: &QueryCtx) -> Result<Option<Landing>, Error> {
    let first = Range::prefix(FOLLOWING.prefix()).limit(1);
    Ok(FOLLOWING.scan(ctx, first)?.pop())
}

pub(crate) fn is_any_left(ctx: &QueryCtx) -> Result<bool, Error> {
    Ok(first(ctx)?.is_some())
}

pub(crate) fn is_beside(ctx: &QueryCtx, folder: &str) -> Result<bool, Error> {
    let below = Range::prefix(FOLLOWING.starting(folder)).limit(1);
    if !ctx.scan(below).is_empty() {
        return Ok(true);
    }
    let folders = folder.match_indices('/').skip(1);
    for (end, _) in folders {
        let at = FOLLOWING.prefix_of(&(folder[..end].to_owned(),)).limit(1);
        if !ctx.scan(at).is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn go_on(ctx: &ExecCtx, left: &mut u64) -> Result<(), Error> {
    while *left > 0 {
        let Some((key, Following { from, next })) = first(ctx)? else {
            break;
        };
        let (to, since) = &key;
        let before = *left;
        let next = match next {
            Follows::Entries(past) => Some(entries(ctx, to, *since, past, left)?),
            Follows::Left(past) => what_it_left(ctx, &from, past, left)?,
        };
        if before == *left {
            *left -= 1;
        }
        match next {
            Some(next) => FOLLOWING.put(ctx, &key, &Following { from, next }),
            None => FOLLOWING.remove(ctx, &key),
        }
    }
    Ok(())
}

fn entries(
    ctx: &ExecCtx,
    to: &String,
    since: u64,
    past: Vec<String>,
    left: &mut u64,
) -> Result<Follows, Error> {
    let over = Follows::Left(String::new());
    let folders = Folders::of(ctx);
    let Some(root) = standing(&folders, to, since)? else {
        return Ok(over);
    };
    let landed = segments(to)?;
    let tree = TreeEdit::over(&folders, Some(root));
    let index = Index::beside(ctx, &tree);
    let has_its_own = |path: &[String]| {
        Ok(path.len() > landed.len() && now::has_landed(ctx, &join(path), since)?)
    };
    let mut past = match past.is_empty() {
        true => landed.clone(),
        false => past,
    };
    while *left > 0 {
        let next = entry_past(&folders, &root, &past, has_its_own)?;
        let Some(entry) = next.filter(|entry| entry.path.starts_with(&landed)) else {
            now::has_followed(ctx, to)?;
            return Ok(over);
        };
        past = entry.path.clone();
        now::follow(ctx, entry, since)?;
        index.follow(join(&past))?;
        *left -= 1;
    }
    Ok(Follows::Entries(past))
}

fn standing(folders: &Folders, to: &String, since: u64) -> Result<Option<BlobId>, Error> {
    let ctx = folders.ctx();
    let Some(head) = HEAD.get(ctx)? else {
        return Ok(None);
    };
    let row = STANDS.get(ctx, to)?.filter(|row| row.since == since);
    let is_its_own = row.is_some_and(|row| row.is == Standing::Landed);
    let node = Tree::Of(head.root, At::Head).node(folders, &segments(to)?)?;
    let stands = is_its_own && matches!(node, Some(Node::Dir { .. }));
    Ok(stands.then_some(head.root))
}

fn what_it_left(
    ctx: &ExecCtx,
    from: &str,
    past: String,
    left: &mut u64,
) -> Result<Option<Follows>, Error> {
    let folders = Folders::of(ctx);
    let tree = TreeEdit::over(&folders, HEAD.get(ctx)?.map(|row| row.root));
    let beneath = Range::prefix(STANDS.starting(&format!("{from}/")));
    let next = match past.is_empty() {
        true => beneath,
        false => beneath.after(STANDS.key(&past)),
    };
    let rows = STANDS.scan(ctx, next.limit(*left))?;
    let may_go_on = rows.len() as u64 == *left;
    *left -= rows.len() as u64;
    let last = rows.last().map(|(path, _)| path.clone());
    for (path, _) in rows {
        if !tree.holds(&segments(&path)?)? {
            now::forget(ctx, &path);
        }
    }
    Ok(last.filter(|_| may_go_on).map(Follows::Left))
}
