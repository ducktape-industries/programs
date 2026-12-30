//! A folder of any width: one page of entries, or an index of its pages, of as many levels as they
//! take (`page.rs`). A question reads the pages on the way to its names and a change writes those
//! alone, cut where they are full and joined where they are scant, each held on its folder's lines.
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use ::program::{AccountNumber, BlobId, Error, ExecCtx, QueryCtx};

use crate::Node;
use crate::lines;
use crate::objects::{Access, At, blob, put_on};
use crate::page::{Count, Held, Page};

#[derive(Clone)]
pub(crate) struct Folder<'a> {
    ctx: &'a QueryCtx,
    at: At,
    top: Rc<Page>,
    read: Rc<Cell<Read>>,
}

/// How many pages were read, and how many entries stood on them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Read {
    pub(crate) pages: u64,
    pub(crate) entries: u64,
}

/// Which of a folder's entries are asked for: an index says where some stand, so a page of the
/// others alone is not read.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Only {
    All,
    Folders,
    NoFolders,
}

impl Only {
    fn holds(self, node: &Node) -> bool {
        match self {
            Only::All => true,
            Only::Folders => matches!(node, Node::Dir { .. }),
            Only::NoFolders => !matches!(node, Node::Dir { .. }),
        }
    }

    fn stand_among(self, count: Count) -> bool {
        match self {
            Only::All => true,
            Only::Folders => count.folders > 0,
            Only::NoFolders => count.folders < count.entries,
        }
    }
}

#[derive(Clone, Copy)]
enum Start<'n> {
    From(&'n str),
    After(&'n str),
}

impl Start<'_> {
    fn row(self, page: &Page) -> usize {
        match self {
            Start::From(name) | Start::After(name) if page.height() > 0 => page.reaching(name),
            Start::From(name) => page.first_from(name),
            Start::After(name) => page.first_after(name),
        }
    }
}

/// A folder's entries in the order of their names, each built and each page read as it is reached.
pub(crate) struct Nodes<'f> {
    folder: &'f Folder<'f>,
    start: Start<'f>,
    only: Only,
    pages: Vec<(&'f Page, usize)>,
    ended: Vec<&'f Page>,
}

impl<'f> Nodes<'f> {
    pub(crate) fn only(self, only: Only) -> Nodes<'f> {
        Nodes { only, ..self }
    }

    pub(crate) fn passed(&mut self, lines: &[u8]) -> Result<Vec<Vec<u8>>, Error> {
        self.ended.drain(..).map(|page| line(page, lines)).collect()
    }

    fn go_on(&mut self) -> Result<Option<(&'f str, Node)>, Error> {
        while let Some((page, next)) = self.pages.last_mut() {
            let (page, row) = (*page, *next);
            *next += 1;
            if row == page.len() {
                self.pages.pop();
                let below_the_top = !self.pages.is_empty();
                self.ended.extend(below_the_top.then_some(page));
                continue;
            }
            if page.height() == 0 {
                let (name, node) = page.node_at(row)?;
                if self.only.holds(&node) {
                    return Ok(Some((name, node)));
                }
                continue;
            }
            if self.only.stand_among(page.page_at(row)?.count) {
                let beneath = self.folder.beneath(page, row)?;
                self.pages.push((beneath, self.start.row(beneath)));
            }
        }
        Ok(None)
    }
}

impl<'f> Iterator for Nodes<'f> {
    type Item = Result<(&'f str, Node), Error>;

    fn next(&mut self) -> Option<Self::Item> {
        self.go_on().transpose()
    }
}

fn line(page: &Page, lines: &[u8]) -> Result<Vec<u8>, Error> {
    Ok(lines::page(lines, page.height(), page.name_at(0)?))
}

impl<'a> Folder<'a> {
    pub(crate) fn empty(ctx: &'a QueryCtx) -> Folder<'a> {
        Folder {
            ctx,
            at: At::Head,
            top: Rc::default(),
            read: Rc::default(),
        }
    }

    pub(crate) fn read(ctx: &'a QueryCtx, id: &BlobId, at: At) -> Result<Folder<'a>, Error> {
        Folder::read_counted(ctx, id, at, Rc::default())
    }

    pub(crate) fn read_counted(
        ctx: &'a QueryCtx,
        id: &BlobId,
        at: At,
        read: Rc<Cell<Read>>,
    ) -> Result<Folder<'a>, Error> {
        let top = Rc::new(counted_page(ctx, id, at, &read)?);
        Ok(Folder { ctx, at, top, read })
    }

    pub(crate) fn count(&self) -> u64 {
        self.top.count().entries
    }

    fn beneath<'p>(&self, index: &'p Page, row: usize) -> Result<&'p Page, Error> {
        let kept = index.beneath(row);
        if let Some(page) = kept.get() {
            return Ok(page);
        }
        let page = counted_page(self.ctx, &index.page_at(row)?.id, self.at, &self.read)?;
        Ok(kept.get_or_init(|| page))
    }

    fn page_with(&self, name: &str) -> Result<&Page, Error> {
        let mut page = &*self.top;
        while page.height() > 0 {
            page = self.beneath(page, page.reaching(name))?;
        }
        Ok(page)
    }

    pub(crate) fn node(&self, name: &str) -> Result<Option<Node>, Error> {
        self.page_with(name)?.node(name)
    }

    pub(crate) fn access(&self, name: &str) -> Result<Option<Access>, Error> {
        self.page_with(name)?.access(name)
    }

    pub(crate) fn creator(&self, name: &str) -> Result<Option<AccountNumber>, Error> {
        Ok(self.access(name)?.and_then(|access| access.creator))
    }

    pub(crate) fn nodes(&self) -> Nodes<'_> {
        self.nodes_from("")
    }

    pub(crate) fn nodes_from<'f>(&'f self, name: &'f str) -> Nodes<'f> {
        self.nodes_at(Start::From(name))
    }

    pub(crate) fn nodes_after<'f>(&'f self, name: &'f str) -> Nodes<'f> {
        self.nodes_at(Start::After(name))
    }

    fn nodes_at<'f>(&'f self, start: Start<'f>) -> Nodes<'f> {
        Nodes {
            folder: self,
            start,
            only: Only::All,
            pages: vec![(&*self.top, start.row(&self.top))],
            ended: Vec::new(),
        }
    }

    pub(crate) fn hold(&self, ctx: &ExecCtx, on: &[u8]) -> Result<(), Error> {
        put(ctx, &self.top, lines::own(on))?;
        self.hold_beneath(ctx, &self.top, on)
    }

    fn hold_beneath(&self, ctx: &ExecCtx, index: &Page, on: &[u8]) -> Result<(), Error> {
        let pages = match index.height() {
            0 => 0,
            _ => index.len(),
        };
        for row in 0..pages {
            let page = self.beneath(index, row)?;
            put(ctx, page, line(page, on)?)?;
            self.hold_beneath(ctx, page, on)?;
        }
        Ok(())
    }

    pub(crate) fn write(
        &self,
        ctx: &ExecCtx,
        lines: &[u8],
        changes: Changes,
    ) -> Result<(BlobId, u64), Error> {
        let writing = Writing {
            folder: self,
            ctx,
            lines,
        };
        let mut pages = writing.changed(&self.top, changes)?;
        while pages.len() > 1 {
            pages = writing.indexed(pages)?;
        }
        let mut top = pages.pop().unwrap_or_default();
        let mut taken_up = Vec::new();
        while let Some(only) = the_only_page_of(&top)? {
            top = page(ctx, &only.id, At::Head)?;
            taken_up.push(line(&top, lines)?);
        }
        let entries = top.count().entries;
        let id = put(ctx, &top, lines::own(lines))?;
        for line in taken_up {
            ctx.blob_release_lines(line);
        }
        Ok((id, entries))
    }
}

fn page(ctx: &QueryCtx, id: &BlobId, at: At) -> Result<Page, Error> {
    Page::read(id, blob(ctx, crate::page::TREE, id, at)?)
}

fn counted_page(ctx: &QueryCtx, id: &BlobId, at: At, counted: &Cell<Read>) -> Result<Page, Error> {
    let page = page(ctx, id, at)?;
    let Read { pages, entries } = counted.get();
    counted.set(Read {
        pages: pages + 1,
        entries: entries + page.len() as u64,
    });
    Ok(page)
}

fn put(ctx: &ExecCtx, page: &Page, line: Vec<u8>) -> Result<BlobId, Error> {
    put_on(ctx, page.kind(), page.bytes().to_vec(), line)
}

fn the_only_page_of(top: &Page) -> Result<Option<Held>, Error> {
    let holds_one_page = top.height() > 0 && top.len() == 1;
    match holds_one_page {
        true => Ok(Some(top.page_at(0)?)),
        false => Ok(None),
    }
}

/// What a commit puts in a folder, changes there or takes out, by name.
#[derive(Default)]
pub(crate) struct Changes {
    pub(crate) entries: BTreeMap<String, Option<Node>>,
    pub(crate) access: BTreeMap<String, Option<Access>>,
}

impl Changes {
    fn take_from(&mut self, name: &str) -> Changes {
        Changes {
            entries: self.entries.split_off(name),
            access: self.access.split_off(name),
        }
    }

    fn are_none(&self) -> bool {
        self.entries.is_empty() && self.access.is_empty()
    }
}

/// A page beneath an index being written: the one its row holds, or one put in a row's place.
enum Beneath {
    Kept(usize),
    Written(Page),
}

struct Writing<'w> {
    folder: &'w Folder<'w>,
    ctx: &'w ExecCtx,
    lines: &'w [u8],
}

impl Writing<'_> {
    fn changed(&self, page: &Page, changes: Changes) -> Result<Vec<Page>, Error> {
        let now = match page.height() {
            0 => page.with_entries(&changes.entries, &changes.access)?,
            _ => page.with_pages(&self.changed_beneath(page, changes)?)?,
        };
        match now.len() {
            0 => Ok(Vec::new()),
            _ => now.cut(),
        }
    }

    fn changed_beneath(
        &self,
        index: &Page,
        mut changes: Changes,
    ) -> Result<BTreeMap<String, Option<Held>>, Error> {
        let mut pages = Vec::with_capacity(index.len());
        for row in (0..index.len()).rev() {
            let theirs = match row {
                0 => std::mem::take(&mut changes),
                _ => changes.take_from(index.name_at(row)?),
            };
            if theirs.are_none() {
                pages.push(Beneath::Kept(row));
                continue;
            }
            let now = self.changed(self.folder.beneath(index, row)?, theirs)?;
            pages.extend(now.into_iter().rev().map(Beneath::Written));
        }
        pages.reverse();
        let mut rows = BTreeMap::new();
        for row in 0..index.len() {
            rows.insert(index.name_at(row)?.to_owned(), None);
        }
        for page in self.with_none_scant(index, pages)? {
            match page {
                Beneath::Kept(row) => {
                    rows.remove(index.name_at(row)?);
                }
                Beneath::Written(page) => {
                    let (first, held) = self.put(&page)?;
                    rows.insert(first, Some(held));
                }
            }
        }
        for (first, now) in &rows {
            if now.is_none() {
                let line = lines::page(self.lines, index.height() - 1, first);
                self.ctx.blob_release_lines(line);
            }
        }
        Ok(rows)
    }

    fn with_none_scant(
        &self,
        index: &Page,
        mut pages: Vec<Beneath>,
    ) -> Result<Vec<Beneath>, Error> {
        let mut at = 0;
        while at < pages.len() {
            let is_scant = matches!(&pages[at], Beneath::Written(page) if page.is_scant());
            let joins_another = is_scant && pages.len() > 1;
            if !joins_another {
                at += 1;
                continue;
            }
            let left = at.min(pages.len() - 2);
            let page = self.standing(index, &pages[left])?;
            let next = self.standing(index, &pages[left + 1])?;
            let joined = page.joined(next)?.cut()?;
            at = match joined.len() {
                1 => left,
                pages => left + pages,
            };
            pages.splice(left..left + 2, joined.into_iter().map(Beneath::Written));
        }
        Ok(pages)
    }

    fn standing<'p>(&self, index: &'p Page, page: &'p Beneath) -> Result<&'p Page, Error> {
        match page {
            Beneath::Kept(row) => self.folder.beneath(index, *row),
            Beneath::Written(page) => Ok(page),
        }
    }

    fn put(&self, page: &Page) -> Result<(String, Held), Error> {
        let id = put(self.ctx, page, line(page, self.lines)?)?;
        let count = page.count();
        Ok((page.name_at(0)?.to_owned(), Held { id, count }))
    }

    fn indexed(&self, pages: Vec<Page>) -> Result<Vec<Page>, Error> {
        let height = pages.first().map_or(0, Page::height) + 1;
        let mut rows = BTreeMap::new();
        for page in &pages {
            let (first, held) = self.put(page)?;
            rows.insert(first, Some(held));
        }
        Page::over(height, &rows)?.cut()
    }
}
