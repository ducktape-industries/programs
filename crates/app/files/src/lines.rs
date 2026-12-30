//! The lines a path's objects are held on, and how they are let go: what leaves the tree lets go
//! of a page of them in its own commit and of the rest in files' own booked calls, and a node put
//! at that path before those end has lines of its own, so nothing let go is what the head reads.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, Range, Reply};
use borsh::BorshDeserialize;

use crate::folder::Folder;
use crate::objects::{At, FILE, FileObj, Folders, decoded};
use crate::paths::{join, segments};
use crate::state::{
    COUNT, HEAD, LEAVING, LINED_AGAIN, Leaving, Place, SWEEPING, Sweeping, changed_after,
};
use crate::tree::{Left, TreeEdit};
use crate::{Node, Op};

pub(crate) const LET_GO_A_CALL: u64 = 64;

pub(crate) const ROOT: &[u8] = b"n";
const ITS_OWN: &[u8] = &[0];
const ITS_CHUNKS: &[u8] = &[0; 4];
const ITS_PAGES: &[u8] = &[0; 4];
const AGAIN: u8 = 0xff;

pub(crate) fn first_named(folder: &[u8], name: &str) -> Vec<u8> {
    let length = (name.len() as u32).to_be_bytes();
    [folder, &length, name.as_bytes()].concat()
}

pub(crate) fn own(lines: &[u8]) -> Vec<u8> {
    [lines, ITS_OWN].concat()
}

pub(crate) fn chunks(lines: &[u8]) -> Vec<u8> {
    [lines, ITS_CHUNKS].concat()
}

pub(crate) fn page(lines: &[u8], height: u8, first: &str) -> Vec<u8> {
    first_named(&[lines, ITS_PAGES, &[height]].concat(), first)
}

fn chunk(lines: &[u8], id: &BlobId) -> Vec<u8> {
    [chunks(lines), abi::encode(id)].concat()
}

pub(crate) fn child(ctx: &QueryCtx, folder: &[u8], name: &str) -> Result<Vec<u8>, Error> {
    let mut lines = first_named(folder, name);
    let times = LINED_AGAIN.get(ctx, &lines)?.unwrap_or(0);
    lines.resize(lines.len() + times as usize, AGAIN);
    Ok(lines)
}

pub(crate) fn of(ctx: &QueryCtx, path: &[String]) -> Result<Vec<u8>, Error> {
    let root = ROOT.to_vec();
    path.iter()
        .try_fold(root, |folder, name| child(ctx, &folder, name))
}

pub(crate) fn start(ctx: &ExecCtx, folder: &[u8], name: &str) -> Vec<u8> {
    let first = first_named(folder, name);
    let mut lines = first.clone();
    while LEAVING.has(ctx, &lines) {
        lines.push(AGAIN);
    }
    let times = lines.len() - first.len();
    if times > 0 {
        LINED_AGAIN.put(ctx, &first, &(times as u32));
    }
    lines
}

pub(crate) fn end(ctx: &ExecCtx, folder: &[u8], name: &str) -> Result<Vec<u8>, Error> {
    let lines = child(ctx, folder, name)?;
    let named_again = lines.len() > first_named(folder, name).len();
    if named_again {
        LINED_AGAIN.remove(ctx, &first_named(folder, name));
    }
    Ok(lines)
}

fn last_leaving(ctx: &QueryCtx) -> Result<Option<(Vec<u8>, Leaving)>, Error> {
    let last = Range::prefix(LEAVING.prefix()).reverse().limit(1);
    Ok(LEAVING.scan(ctx, last)?.pop())
}

fn any_leaving_beneath(ctx: &QueryCtx, lines: &[u8]) -> Result<bool, Error> {
    let mut beneath = LEAVING.key(&own(lines));
    let ends_a_key = LEAVING.key(&Vec::new()).len() - LEAVING.prefix().len();
    beneath.truncate(beneath.len() - ends_a_key);
    Ok(!LEAVING
        .scan(ctx, Range::prefix(beneath).limit(1))?
        .is_empty())
}

pub(crate) struct LetGo {
    left: u64,
    marked: bool,
}

impl LetGo {
    pub(crate) fn a_page() -> LetGo {
        LetGo {
            left: LET_GO_A_CALL,
            marked: false,
        }
    }

    pub(crate) fn leave(
        &mut self,
        ctx: &ExecCtx,
        tree: &TreeEdit,
        path: &[String],
        Left { lines, node }: Left,
        is_written_over: bool,
    ) -> Result<(), Error> {
        let waits = match node {
            Node::Dir { .. } => any_leaving_beneath(ctx, &lines)?,
            Node::File { .. } | Node::Symlink { .. } => false,
        };
        let leaving = Leaving {
            path: join(path),
            node,
            next: Place::default(),
        };
        let next = match waits {
            true => Some(Place::default()),
            false => {
                let stands = is_written_over | tree.holds(path)?;
                self.go_on(ctx, tree, &lines, &leaving, stands)?
            }
        };
        if let Some(next) = next {
            LEAVING.put(ctx, &lines, &Leaving { next, ..leaving });
            self.marked = true;
        }
        Ok(())
    }

    pub(crate) fn end(self, ctx: &ExecCtx) -> Result<(), Error> {
        let goes_on = self.marked || SWEEPING.get(ctx)?.is_some();
        if goes_on {
            book_while_any_is_left(ctx)?;
        }
        Ok(())
    }

    fn go_on(
        &mut self,
        ctx: &ExecCtx,
        tree: &TreeEdit,
        lines: &[u8],
        leaving: &Leaving,
        stands: bool,
    ) -> Result<Option<Place>, Error> {
        let mut walk = Walk {
            ctx,
            tree,
            path: segments(&leaving.path)?,
            left: self.left,
        };
        let next = walk.node(lines, &leaving.node, leaving.next.clone(), stands)?;
        self.left = walk.left;
        Ok(next)
    }
}

pub(crate) fn sweep_removed(ctx: &ExecCtx) -> Result<(), Error> {
    keep_what_another_build_wrote(ctx)?;
    let folders = Folders::of(ctx);
    let tree = TreeEdit::over(&folders, HEAD.get(ctx)?.map(|row| row.root));
    let mut page = LetGo::a_page();
    while page.left > 0 {
        let Some((lines, leaving)) = last_leaving(ctx)? else {
            break;
        };
        let stands = tree.holds(&segments(&leaving.path)?)?;
        match page.go_on(ctx, &tree, &lines, &leaving, stands)? {
            Some(next) => LEAVING.put(ctx, &lines, &Leaving { next, ..leaving }),
            None => LEAVING.remove(ctx, &lines),
        }
    }
    let any_left = book_while_any_is_left(ctx)?;
    ctx.set_return_data(abi::encode(&any_left));
    Ok(())
}

fn book_while_any_is_left(ctx: &ExecCtx) -> Result<bool, Error> {
    if last_leaving(ctx)?.is_none() {
        SWEEPING.remove(ctx);
        return Ok(false);
    }
    let height = ctx.env().height;
    let booked = SWEEPING.get(ctx)?.filter(|sweeping| sweeping.at > height);
    let at = match booked {
        Some(sweeping) => sweeping.at,
        None => book_the_next_call(ctx)?,
    };
    let seen = COUNT.get(ctx)?.unwrap_or(0);
    SWEEPING.put(ctx, &Sweeping { at, seen });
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
    let Some(Sweeping { seen, .. }) = SWEEPING.get(ctx)? else {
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
        }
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
        lines: &[u8],
        node: &Node,
        from: Place,
        stands: bool,
    ) -> Result<Option<Place>, Error> {
        let stopped = match node {
            Node::Symlink { .. } => None,
            Node::File { file, .. } => self.file(lines, file, from.chunk)?,
            Node::Dir { tree, .. } => self.folder(lines, tree, from)?,
        };
        if stopped.is_none() {
            if !stands {
                crate::extensions::forget(self.ctx, &self.path)?;
                crate::now::forget(self.ctx, &join(&self.path));
            }
            self.ctx.blob_release_lines(own(lines));
            self.left = self.left.saturating_sub(1);
        }
        Ok(stopped)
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
            let its_lines = child(self.ctx, lines, name)?;
            self.path.push(name.to_owned());
            let stands = self.tree.holds(&self.path)?;
            let stopped = self.node(&its_lines, &node, from, stands)?;
            self.path.pop();
            if let Some(stopped) = stopped {
                return Ok(Some(beneath(name, stopped)));
            }
            end(self.ctx, lines, name)?;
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
