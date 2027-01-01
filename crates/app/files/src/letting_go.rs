//! The commit lets go of one page of lines that left the tree and books calls for the rest.
//! The rows kept by path follow a moved folder in those calls too.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, Range, Reply};
use borsh::BorshDeserialize;

use crate::extensions::Index;
use crate::folder::Folder;
use crate::lines::{self, Left, chunk, own};
use crate::objects::{At, FILE, FileObj, Folders, decoded};
use crate::paths::{join, segments};
use crate::state::{
    COUNT, HEAD, KEPT, KeptFor, LEAVING, Leaving, Place, SWEEPING, Sweeping, changed_after,
};
use crate::tree::TreeEdit;
use crate::{Node, Op};
use abi::open::Later;

pub(crate) const LET_GO_A_CALL: u64 = 64;

fn last_leaving(ctx: &QueryCtx) -> Result<Option<(Vec<u8>, Leaving)>, Error> {
    let last = Range::prefix(LEAVING.prefix()).reverse().limit(1);
    Ok(LEAVING.scan(ctx, last)?.pop())
}

fn holds_any_beneath(ctx: &QueryCtx, lines: &[u8]) -> bool {
    let mut beneath = LEAVING.key(&own(lines));
    let ends_a_key = LEAVING.key(&Vec::new()).len() - LEAVING.prefix().len();
    beneath.truncate(beneath.len() - ends_a_key);
    let key = &beneath[LEAVING.prefix().len()..];
    let busy = |prefix: &[u8]| {
        !ctx.scan(Range::prefix([prefix, key].concat()).limit(1))
            .is_empty()
    };
    busy(LEAVING.prefix().as_bytes()) || busy(KEPT.prefix().as_bytes())
}

/// What a commit or a call lets go, and has follow a folder that moved, as far as its page goes.
pub(crate) struct LetGo {
    left: u64,
    is_any_left: bool,
}

impl LetGo {
    pub(crate) fn a_page() -> LetGo {
        LetGo {
            left: LET_GO_A_CALL,
            is_any_left: false,
        }
    }

    pub(crate) fn follow(&mut self, ctx: &ExecCtx, since: u64, from: String, to: String) {
        crate::following::begin(ctx, since, from, to);
        self.is_any_left = true;
    }

    pub(crate) fn leave(
        &mut self,
        ctx: &ExecCtx,
        tree: &TreeEdit,
        path: &[String],
        Left { lines, node }: Left,
        is_written_over: bool,
    ) -> Result<(), Error> {
        let leaving = Leaving {
            path: join(path),
            node,
            next: Place::default(),
        };
        let is_over = self.go_on(ctx, tree, &lines, leaving, is_written_over)?;
        if !is_over {
            lines::went_out(ctx, &lines);
        }
        Ok(())
    }

    pub(crate) fn end(mut self, ctx: &ExecCtx) -> Result<(), Error> {
        if self.is_any_left {
            crate::following::go_on(ctx, &mut self.left)?;
        }
        let booked = SWEEPING.get(ctx)?.is_some_and(|state| state.at != 0);
        let goes_on = self.is_any_left || booked;
        if goes_on {
            book_while_any_is_left(ctx)?;
        }
        Ok(())
    }

    fn go_on(
        &mut self,
        ctx: &ExecCtx,
        tree: &TreeEdit,
        lines: &Vec<u8>,
        leaving: Leaving,
        is_written_over: bool,
    ) -> Result<bool, Error> {
        let mut walk = Walk {
            ctx,
            tree,
            path: segments(&leaving.path)?,
            left: self.left,
        };
        let from = leaving.next.clone();
        let next = walk.node(lines, &leaving.node, from, is_written_over)?;
        self.left = walk.left;
        let Some(next) = next else {
            return Ok(true);
        };
        LEAVING.put(ctx, lines, &Leaving { next, ..leaving });
        self.is_any_left = true;
        Ok(false)
    }
}

pub(crate) fn sweep_removed(ctx: &ExecCtx) -> Result<(), Error> {
    keep_what_another_build_wrote(ctx)?;
    let mut page = LetGo::a_page();
    crate::following::go_on(ctx, &mut page.left)?;
    let folders = Folders::of(ctx);
    let tree = TreeEdit::over(&folders, HEAD.get(ctx)?.map(|row| row.root));
    while page.left > 0 {
        let Some((lines, leaving)) = last_leaving(ctx)? else {
            break;
        };
        page.go_on(ctx, &tree, &lines, leaving, false)?;
    }
    let any_left = book_while_any_is_left(ctx)?;
    ctx.set_return_data(abi::encode(&any_left));
    Ok(())
}

fn book_while_any_is_left(ctx: &ExecCtx) -> Result<bool, Error> {
    let is_any_left = last_leaving(ctx)?.is_some() || crate::following::is_any_left(ctx)?;
    let sweeping = SWEEPING.get(ctx)?;
    if !is_any_left {
        if let Some(state) = sweeping.filter(|state| state.at != 0) {
            SWEEPING.put(ctx, &Sweeping { at: 0, ..state });
        }
        return Ok(false);
    }
    let height = ctx.env().height;
    let given = sweeping.as_ref().map_or(Later(0), |state| state.given);
    let at = match sweeping.filter(|sweeping| sweeping.at > height) {
        Some(sweeping) => sweeping.at,
        None => book_the_next_call(ctx)?,
    };
    let seen = COUNT.get(ctx)?.unwrap_or(0);
    SWEEPING.put(ctx, &Sweeping { at, seen, given });
    Ok(true)
}

fn book_the_next_call(ctx: &ExecCtx) -> Result<u64, Error> {
    let env = ctx.env();
    let height = env.height.saturating_add(1);
    let next = scheduler_role::Op::Book {
        when: scheduler_role::When::Height(height),
        target: env.program.clone(),
        payload: abi::encode(&Op::SweepRemoved),
        told: None,
    };
    ctx.emit(env.role(abi::role::SCHEDULER)?.clone(), &next, Reply::None);
    Ok(height)
}

pub(crate) fn keep_what_another_build_wrote(ctx: &ExecCtx) -> Result<(), Error> {
    let Some(Sweeping { seen, .. }) = SWEEPING.get(ctx)?.filter(|state| state.at != 0) else {
        return Ok(());
    };
    let newest = COUNT.get(ctx)?.unwrap_or(0);
    if seen == newest {
        return Ok(());
    }
    for (lines, leaving) in LEAVING.all(ctx)? {
        let path = segments(&leaving.path)?;
        let written_there = changed_after(ctx, &path, seen)?.is_some();
        if written_there {
            LEAVING.remove(ctx, &lines);
            lines::left_for_good(ctx, &lines)?;
        }
    }
    Ok(())
}

fn are_free(ctx: &ExecCtx, lines: &Vec<u8>) -> Result<(), Error> {
    LEAVING.remove(ctx, lines);
    let mut above: Vec<usize> = (lines::steps(lines).iter()).map(|step| step.ends).collect();
    above.pop();
    while let Some(ends) = above.pop() {
        let folder = lines[..ends].to_vec();
        let only_waits = KEPT.get(ctx, &folder)? == Some(KeptFor::WhatIsBeneath);
        let is_over = only_waits && !holds_any_beneath(ctx, &folder);
        if !is_over {
            break;
        }
        ctx.blob_release_lines(own(&folder));
        KEPT.remove(ctx, &folder);
    }
    Ok(())
}

struct Walk<'w, 'a> {
    ctx: &'w ExecCtx,
    tree: &'w TreeEdit<'a>,
    path: Vec<String>,
    left: u64,
}

impl Walk<'_, '_> {
    fn node(
        &mut self,
        lines: &Vec<u8>,
        node: &Node,
        from: Place,
        is_written_over: bool,
    ) -> Result<Option<Place>, Error> {
        let stopped = match node {
            Node::Symlink { .. } => None,
            Node::File { file, .. } => self.file(lines, file, from.chunk)?,
            Node::Dir { tree, .. } => self.folder(lines, tree, from)?,
        };
        if stopped.is_none() {
            if !is_written_over {
                self.forget(lines)?;
            }
            self.let_go(lines, node)?;
        }
        Ok(stopped)
    }

    fn forget(&self, lines: &[u8]) -> Result<(), Error> {
        Index::beside(self.ctx, self.tree).forget(&crate::places::spelled(lines))?;
        if !self.tree.holds(&self.path)? {
            crate::now::forget(self.ctx, &join(&self.path));
        }
        Ok(())
    }

    fn let_go(&mut self, lines: &Vec<u8>, node: &Node) -> Result<(), Error> {
        self.left = self.left.saturating_sub(1);
        let was_kept = KEPT.has(self.ctx, lines);
        if was_kept {
            lines::left_for_good(self.ctx, lines)?;
        }
        let is_a_folder = matches!(node, Node::Dir { .. });
        let has_to_wait = is_a_folder && holds_any_beneath(self.ctx, lines);
        if has_to_wait {
            LEAVING.remove(self.ctx, lines);
            KEPT.put(self.ctx, lines, &KeptFor::WhatIsBeneath);
            return Ok(());
        }
        self.ctx.blob_release_lines(own(lines));
        let was_busy = was_kept || LEAVING.has(self.ctx, lines);
        match was_busy {
            true => are_free(self.ctx, lines),
            false => Ok(()),
        }
    }

    fn file(&mut self, lines: &[u8], file: &BlobId, from: u64) -> Result<Option<Place>, Error> {
        let object: Option<FileObj> = self.held(FILE, file)?;
        let ids = object.map(|object| object.chunks).unwrap_or_default();
        for (n, id) in (0u64..).zip(&ids).skip(from as usize) {
            if self.left == 0 {
                return Ok(Some(Place {
                    beneath: Vec::new(),
                    chunk: n,
                }));
            }
            self.ctx.blob_release_lines(chunk(lines, id));
            self.left -= 1;
        }
        Ok(None)
    }

    fn folder(
        &mut self,
        lines: &[u8],
        tree: &BlobId,
        mut from: Place,
    ) -> Result<Option<Place>, Error> {
        if self.ctx.blob_stat(*tree).is_none() {
            return Ok(None);
        }
        let folder = Folder::read(self.ctx, tree, At::Head)?;
        let first = match from.beneath.is_empty() {
            true => String::new(),
            false => from.beneath.remove(0),
        };
        let mut nodes = folder.nodes_from(&first);
        while let Some(entry) = nodes.next() {
            self.release(nodes.passed(lines)?);
            let (name, node) = entry?;
            let from = match first == name {
                true => std::mem::take(&mut from),
                false => Place::default(),
            };
            if self.left == 0 {
                return Ok(Some(beneath(name, from)));
            }
            let its_lines = lines::child(self.ctx, lines, name)?;
            self.path.push(name.to_owned());
            let stopped = self.node(&its_lines, &node, from, false)?;
            self.path.pop();
            if let Some(stopped) = stopped {
                return Ok(Some(beneath(name, stopped)));
            }
            lines::end(self.ctx, lines, name)?;
        }
        self.release(nodes.passed(lines)?);
        Ok(None)
    }

    fn release(&mut self, pages: Vec<Vec<u8>>) {
        for line in pages {
            self.ctx.blob_release_lines(line);
            self.left = self.left.saturating_sub(1);
        }
    }

    fn held<T: BorshDeserialize>(&self, kind: &str, id: &BlobId) -> Result<Option<T>, Error> {
        let blob = self.ctx.blob_get(*id);
        blob.map(|blob| decoded(kind, id, &blob.body)).transpose()
    }
}

fn beneath(name: &str, mut place: Place) -> Place {
    place.beneath.insert(0, name.to_owned());
    place
}
