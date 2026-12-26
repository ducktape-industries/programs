//! A page's history as the side shows it: its runs and versions, the blocks of the run opened, read
//! as far as they are scrolled, a version whole, the blocks changed since one with who changed each,
//! and Freeze.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use pages_contract::{
    After, Before, BlockId, ChangedBlock, FrozenBlock, Hash, Op, PageId, PageRequest, RunBlock,
    RunHead, Shape, Version,
};
use view::Paged;
use view::design::{self, Further};
use view::host::Ended;
use view::methods::{Submit, Submitted, decode};
use view::prelude::*;
use view::{Reading, TextField};

use crate::block::Kind;
use crate::sync::{Node, Says, Tree};
use crate::{Pages, Side};

/// The blocks that say something else than in the version compared with, and who changed each.
pub(crate) type Changed = BTreeMap<BlockId, u64>;

/// The open page's history and what the side does with it.
#[derive(Default)]
pub(crate) struct History {
    pub(crate) runs: Option<Paged<RunHead, Pages>>,
    pub(crate) versions: Option<Paged<Version, Pages>>,
    pub(crate) opened: Option<Opened>,
    pub(crate) rows: Rows,
    pub(crate) unseen: BTreeSet<u64>,
    pub(crate) since: Option<u64>,
    pub(crate) compared: Reread<Rc<Changed>>,
    pub(crate) changed: Rc<Changed>,
    pub(crate) note: TextField,
    /// The version last frozen from here, which its op tells before the list is read again.
    frozen: Option<u64>,
    pub(crate) viewing: Option<u64>,
    pub(crate) viewed: Loadable<Viewed>,
    pub(crate) viewed_lines: ListState,
    pub(crate) read_through: Option<u64>,
    marks_read: Option<Task<()>>,
}

/// A version this reader asked for: which it is at the least, its note, and the op on its way.
pub(crate) struct Freezing {
    n: u64,
    note: String,
    _sent: Task<()>,
}

/// The run opened to its blocks.
pub(crate) struct Opened {
    pub(crate) run: u64,
    pub(crate) lines: Paged<Line, Pages>,
}

/// One block of a run as the side draws it: what it held before, and how the run left it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Line {
    pub(crate) block: BlockId,
    pub(crate) before: Option<Content>,
    pub(crate) left: Left,
}

/// What a block was at one moment: its kind and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Content {
    pub(crate) kind: Kind,
    pub(crate) text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Left {
    /// The run is open: the block reads as it stands.
    Open,
    Removed,
    Content(Content),
}

impl Line {
    pub(crate) fn after(&self, now: &Tree) -> Option<Content> {
        match &self.left {
            Left::Open => now.nodes().get(&self.block).map(|node| Content {
                kind: node.kind.clone(),
                text: node.text.clone(),
            }),
            Left::Removed => None,
            Left::Content(content) => Some(content.clone()),
        }
    }
}

/// A version whole: its title and what stands under it, as a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Viewed {
    pub(crate) n: u64,
    pub(crate) title: String,
    pub(crate) blocks: Vec<markdown::Block>,
}

/// One row of the side's list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    /// The list's top, where a narrow side keeps Freeze.
    Top,
    Version(u64),
    Run(u64),
    /// A block of the run opened, by its number in it, read or not.
    Line(usize),
    /// The runs before these, not read yet.
    More,
    /// Nobody has edited the page.
    Nothing,
}

/// The side's rows and the list that draws those on screen.
#[derive(Default)]
pub(crate) struct Rows {
    held: Vec<Row>,
    pub(crate) list: ListState,
}

impl Rows {
    pub(crate) fn at(&self, index: usize) -> Option<Row> {
        self.held.get(index).copied()
    }

    /// Brings the list to `now`, telling it only of the rows between those that stay.
    fn bring(&mut self, now: Vec<Row>) {
        let alike = |(was, now): &(&Row, &Row)| was == now;
        let above = self.held.iter().zip(&now).take_while(alike).count();
        let (was, is) = (&self.held[above..], &now[above..]);
        let below = was.iter().rev().zip(is.iter().rev()).take_while(alike);
        let below = below.count();
        let (gone, come) = (was.len() - below, is.len() - below);
        if gone + come > 0 {
            self.list.splice(above..above + gone, come);
        }
        self.held = now;
    }
}

fn read<T, V>(paged: &Option<Paged<T, V>>) -> &[T] {
    paged.as_ref().map_or(&[][..], Paged::rows)
}

/// How many blocks the run opened is drawn with: all it counts while they are read on, so that the
/// list is as long as it will be, and where they could not be, one more that says why.
fn lines_drawn(run: &RunHead, lines: &Paged<Line, Pages>) -> usize {
    let read = lines.rows().len();
    if lines.failed().or(lines.refused()).is_some() {
        return read + 1;
    }
    match lines.is_loading() | lines.goes_on() {
        true => (run.blocks as usize).max(read + 1),
        false => read,
    }
}

impl History {
    pub(crate) fn runs(&self) -> &[RunHead] {
        read(&self.runs)
    }

    pub(crate) fn versions(&self) -> &[Version] {
        read(&self.versions)
    }

    fn newest_listed(&self) -> u64 {
        self.versions().first().map_or(0, |version| version.n)
    }

    fn lists_what_was_frozen(&self) -> bool {
        self.frozen
            .is_none_or(|frozen| frozen <= self.newest_listed())
    }

    pub(crate) fn next_version(&self) -> u64 {
        self.newest_listed().max(self.frozen.unwrap_or_default()) + 1
    }

    /// The version asked for, once it is read: until then the list it was asked from stays.
    pub(crate) fn viewing_read(&self) -> Option<u64> {
        let viewed = self.viewed.ready()?;
        self.viewing.filter(|n| *n == viewed.n)
    }

    /// Whether the page may have been edited since `version`, once its runs are read or refused.
    pub(crate) fn may_be_edited_since(&self, version: &Version) -> Option<bool> {
        let runs = self.runs.as_ref().filter(|runs| !runs.is_loading())?;
        let is_edited = runs.rows().iter().any(|run| run.to_seq > version.seq);
        Some(is_edited | runs.failed().is_some())
    }

    pub(crate) fn further(&self) -> Further<'_> {
        self.runs.as_ref().map_or(Further::Ended, Paged::further)
    }

    pub(crate) fn opened_run(&self) -> Option<u64> {
        self.opened.as_ref().map(|opened| opened.run)
    }

    /// Every version and run read, the newest first, the opened run's blocks under it.
    fn rows_now(&self) -> Vec<Row> {
        let versions = self.versions().iter();
        let runs = self.runs().iter();
        let mut told: Vec<((u64, u8, u64), Row)> = versions
            .map(|version| ((version.seq, 1, version.n), Row::Version(version.n)))
            .chain(runs.map(|run| ((run.to_seq, 0, run.run), Row::Run(run.run))))
            .collect();
        told.sort_by_key(|(key, _)| std::cmp::Reverse(*key));
        let opened = self.opened.as_ref().and_then(|opened| {
            let run = self.runs().iter().find(|run| run.run == opened.run)?;
            Some((Row::Run(run.run), lines_drawn(run, &opened.lines)))
        });
        let mut rows = vec![Row::Top];
        for (_, row) in told {
            rows.push(row);
            if let Some((_, lines)) = opened.filter(|(run, _)| *run == row) {
                rows.extend((0..lines).map(Row::Line));
            }
        }
        let is_read = |loading: Option<bool>| loading == Some(false);
        let are_read = is_read(self.runs.as_ref().map(Paged::is_loading))
            & is_read(self.versions.as_ref().map(Paged::is_loading))
            & self.lists_what_was_frozen();
        rows.extend((are_read & (rows.len() == 1)).then_some(Row::Nothing));
        let goes_on = self.runs.as_ref().is_some_and(Paged::goes_on);
        rows.extend(goes_on.then_some(Row::More));
        rows
    }
}

pub(crate) fn difference<'a>(
    before: &'a str,
    after: &'a str,
) -> (&'a str, &'a str, &'a str, &'a str) {
    let prefix = before
        .char_indices()
        .zip(after.chars())
        .find(|((_, was), is)| was != is)
        .map_or(before.len().min(after.len()), |((at, _), _)| at);
    let prefix = (0..=prefix)
        .rev()
        .find(|at| before.is_char_boundary(*at) & after.is_char_boundary(*at))
        .unwrap_or(0);
    let (was, is) = (&before[prefix..], &after[prefix..]);
    let suffix = was
        .chars()
        .rev()
        .zip(is.chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum::<usize>();
    (
        &before[..prefix],
        &was[..was.len() - suffix],
        &is[..is.len() - suffix],
        &was[was.len() - suffix..],
    )
}

fn viewed(n: u64, blocks: &[FrozenBlock], shapes: &BTreeMap<Hash, Shape>) -> Viewed {
    let nodes = blocks.iter().filter_map(|kept| {
        let shape = shapes.get(&kept.hash)?;
        let says = Says {
            kind: shape.kind.clone(),
            text: shape.text.clone(),
            marks: shape.marks.clone(),
            checked: shape.checked,
        };
        let node = Node {
            parent: shape.parent,
            pos: shape.pos.clone(),
            says: says.into(),
            rev: 0,
            by: None,
        };
        Some((kept.block, node))
    });
    let tree: Tree = nodes.collect();
    let title = tree
        .nodes()
        .get(&pages_contract::TITLE)
        .map(|node| node.text.clone())
        .unwrap_or_default();
    let blocks = crate::frozen::document(&tree);
    Viewed { n, title, blocks }
}

async fn shapes(host: &Host, hashes: Vec<Hash>) -> Result<BTreeMap<Hash, Shape>, Error> {
    if hashes.is_empty() {
        return Ok(BTreeMap::new());
    }
    let kept = host.query_all(|list| pages_contract::ask::Shapes {
        hashes: hashes.clone(),
        list,
    });
    let kept = kept.await?.into_iter();
    Ok(kept.filter_map(|it| Some((it.hash, it.shape?))).collect())
}

async fn lines_of(
    host: Host,
    page: PageId,
    run: u64,
    after: Option<Vec<u8>>,
) -> Result<(Vec<Line>, Option<Vec<u8>>), Error> {
    let list = PageRequest { after, limit: None };
    let asked = pages_contract::ask::RunBlocks { page, run, list };
    let read = host.query(asked).await?;
    let shapes = shapes(&host, named_hashes(&read.items)).await?;
    let lines = read.items.into_iter().map(|block| line_of(block, &shapes));
    Ok((lines.collect(), read.next))
}

async fn version(host: Host, page: PageId, n: u64) -> Result<Viewed, Error> {
    let blocks = host.query_all(|list| pages_contract::ask::Frozen { page, n, list });
    let blocks = blocks.await?;
    let hashes = blocks.iter().map(|kept| kept.hash).collect();
    let shapes = shapes(&host, hashes).await?;
    Ok(viewed(n, &blocks, &shapes))
}

async fn changed(
    host: Host,
    page: Option<PageId>,
    since: Option<u64>,
) -> Result<Rc<Changed>, Error> {
    let Some((page, n)) = page.zip(since) else {
        return Ok(Rc::default());
    };
    let blocks = host.query_all(|list| pages_contract::ask::ChangedSince { page, n, list });
    let by = |ChangedBlock { block, by }| (block, by);
    Ok(Rc::new(blocks.await?.into_iter().map(by).collect()))
}

async fn seen(host: &Host, page: PageId, seq: u64) -> Result<bool, Error> {
    let told = (host.unfelt()).ask::<Submit<pages_contract::Contract>>(Op::Seen { page, seq });
    match told.await? {
        Submitted::Applied { .. } => Ok(true),
        Submitted::InDoubt { .. } => Ok(false),
        Submitted::Refused { refusal, .. } => Err(refusal),
    }
}

async fn unseen(host: &Host, account: u64, page: PageId) -> Result<BTreeSet<u64>, Error> {
    let cursor = pages_contract::ask::Cursor { account, page };
    let through = host.query(cursor).await?;
    let list = PageRequest::default();
    let newest = host.query(pages_contract::ask::RunHeads { page, list });
    let newest = newest.await?.items.into_iter();
    let others = newest.filter(|run| run.by != account);
    let after = others.filter(|run| run.to_seq > through);
    Ok(after.map(|run| run.run).collect())
}

fn named_hashes(blocks: &[RunBlock]) -> Vec<Hash> {
    let mut hashes = Vec::new();
    for block in blocks {
        if let Before::Shape(hash) = block.before {
            hashes.push(hash);
        }
        if let After::Shape(hash) = block.after {
            hashes.push(hash);
        }
    }
    hashes
}

fn line_of(block: RunBlock, shapes: &BTreeMap<Hash, Shape>) -> Line {
    let content_of = |hash: &Hash| {
        shapes.get(hash).map(|shape| Content {
            kind: shape.kind.clone(),
            text: shape.text.clone(),
        })
    };
    Line {
        block: block.block,
        before: match &block.before {
            Before::New => None,
            Before::Shape(hash) => content_of(hash),
        },
        left: match &block.after {
            After::Open => Left::Open,
            After::Removed => Left::Removed,
            After::Shape(hash) => content_of(hash).map_or(Left::Removed, Left::Content),
        },
    }
}

impl Pages {
    pub(crate) fn read_cursor(&mut self, cx: &mut Context<Self>) {
        let (Some(doc), Some(me)) = (&self.doc, self.me) else {
            return;
        };
        let page = doc.page.id;
        let asked = || pages_contract::ask::Cursor { account: me, page };
        if (self.open_page.cursor.as_ref()).is_some_and(|held| held.asks(asked())) {
            return;
        }
        let cursor = cx.watch(asked(), move |view, answer, cx| match answer {
            Ok(seq) => {
                view.read_through(seq);
                cx.notify();
            }
            Err(refusal) => cx.log_refused("the page's read cursor", &refusal),
        });
        self.open_page.cursor = Some(cursor);
    }

    fn read_through(&mut self, seq: u64) {
        let kept = self.open_page.history.read_through.unwrap_or_default();
        self.open_page.history.read_through = Some(kept.max(seq));
    }

    pub(crate) fn open_history(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        if self.open_page.history.runs.is_some() {
            return;
        }
        let page = doc.page.id;
        let read_runs = move |reading: &Reading, after| {
            let host = reading.host();
            async move {
                let list = PageRequest { after, limit: None };
                let asked = pages_contract::ask::RunHeads { page, list };
                let answered = host.query(asked).await?;
                Ok::<_, Error>((answered.items, answered.next))
            }
        };
        let runs = Paged::new(read_runs, Pages::runs_slot, cx).on_moved(Pages::reach_the_open_run);
        let read_versions = move |reading: &Reading, after| {
            let host = reading.host();
            async move {
                let list = PageRequest {
                    after,
                    ..PageRequest::every()
                };
                let answered = host
                    .query(pages_contract::ask::Versions { page, list })
                    .await?;
                Ok::<_, Error>((answered.items, answered.next))
            }
        };
        let versions =
            Paged::new(read_versions, Pages::versions_slot, cx).on_moved(Pages::read_every_version);
        self.open_page.history.runs = Some(runs);
        self.open_page.history.versions = Some(versions);
        if self.open_page.history.since.is_some() {
            self.read_changed(cx);
        }
    }

    pub(crate) fn more_runs(&mut self, cx: &mut Context<Self>) {
        let Some(runs) = &mut self.open_page.history.runs else {
            return;
        };
        runs.more(cx);
    }

    fn runs_slot(&mut self) -> Option<&mut Paged<RunHead, Pages>> {
        self.open_page.history.runs.as_mut()
    }

    fn versions_slot(&mut self) -> Option<&mut Paged<Version, Pages>> {
        self.open_page.history.versions.as_mut()
    }

    fn read_every_version(&mut self, cx: &mut Context<Self>) {
        self.freezes_until_listed();
        let Some(versions) = &mut self.open_page.history.versions else {
            return;
        };
        versions.more(cx);
    }

    fn lines_slot(&mut self) -> Option<&mut Paged<Line, Pages>> {
        let opened = self.open_page.history.opened.as_mut();
        opened.map(|opened| &mut opened.lines)
    }

    /// Brings the side's lists to what is read, once it is shown.
    pub(crate) fn settle_history(&mut self, cx: &mut Context<Self>) {
        if self.side != Side::History {
            return;
        }
        let history = &mut self.open_page.history;
        let rows = history.rows_now();
        history.rows.bring(rows);
        let viewed = history.viewed.ready();
        let blocks = viewed.map_or(0, |viewed| viewed.blocks.len());
        let (list, count) = (&history.viewed_lines, 1 + blocks);
        if list.item_count() != count {
            list.splice(0..list.item_count(), count);
            self.settle_labels(cx);
        }
    }

    pub(crate) fn show_history(&mut self, cx: &mut Context<Self>) {
        let opening = self.side != Side::History;
        self.show_side(Side::History, cx);
        if opening {
            self.open_history(cx);
            self.mark_read(cx);
        }
    }

    fn mark_read(&mut self, cx: &mut Context<Self>) {
        let (Some(doc), Some(me)) = (&self.doc, self.me) else {
            return;
        };
        let (page, seq) = (doc.page.id, doc.sync.seq);
        let host = cx.host();
        let work = async move {
            let unseen = unseen(&host, me, page).await?;
            let read = match seq > 0 {
                true => seen(&host, page, seq).await,
                false => Ok(true),
            };
            Ok::<_, Error>((unseen, read))
        };
        let marks = cx.land(work, move |view, answer, cx| {
            let read = answer.and_then(|(unseen, read)| {
                view.open_page.history.unseen = unseen;
                read
            });
            match read {
                Ok(true) => view.read_through(seq),
                Ok(false) => {}
                Err(refusal) => cx.log_refused("the page's read cursor", &refusal),
            }
            cx.notify();
        });
        self.open_page.history.marks_read = Some(marks);
    }

    pub(crate) fn leave_page(&mut self, cx: &mut Context<Self>) {
        let (Some(doc), Some(_)) = (&self.doc, self.me) else {
            return;
        };
        let (page, seq) = (doc.page.id, doc.sync.seq);
        let read = self
            .open_page
            .history
            .read_through
            .is_some_and(|through| through >= seq);
        if (seq == 0) | read {
            return;
        }
        let host = cx.host();
        let work = async move { seen(&host, page, seq).await };
        cx.land(work, |_, answer, cx| {
            if let Err(refusal) = answer {
                cx.log_refused("the page's read cursor", &refusal);
            }
        })
        .detach();
    }

    fn reach_the_open_run(&mut self, cx: &mut Context<Self>) {
        let history = &self.open_page.history;
        let Some(run) = history.opened_run() else {
            return;
        };
        let is_read = history.runs().iter().any(|head| head.run == run);
        if !is_read {
            self.more_runs(cx);
        }
    }

    pub(crate) fn expand(&mut self, run: u64, cx: &mut Context<Self>) {
        let is_open = self.open_page.history.opened_run() == Some(run);
        match is_open {
            true => self.open_page.history.opened = None,
            false => self.open_run(run, cx),
        }
        cx.notify();
    }

    pub(crate) fn is_in_page(&self, block: BlockId) -> bool {
        let doc = self.doc.as_ref();
        doc.is_some_and(|doc| doc.sync.heard.nodes().contains_key(&block))
    }

    pub(crate) fn go_to_change(&mut self, block: BlockId, cx: &mut Context<Self>) {
        let lies_over_the_page = cx.touch();
        if lies_over_the_page {
            self.show_side(Side::None, cx);
        }
        self.reveal_block(block, cx);
        cx.notify();
    }

    pub(crate) fn open_run(&mut self, run: u64, cx: &mut Context<Self>) {
        let Some(page) = self.shown_page() else {
            return;
        };
        let read = move |reading: &Reading, after| lines_of(reading.host(), page, run, after);
        let lines = Paged::new(read, Pages::lines_slot, cx);
        self.open_page.history.opened = Some(Opened { run, lines });
    }

    pub(crate) fn compare_with(&mut self, n: u64, cx: &mut Context<Self>) {
        let same = self.open_page.history.since == Some(n);
        self.open_page.history.since = (!same).then_some(n);
        self.open_page.history.compared = Reread::default();
        self.open_page.history.changed = Rc::default();
        if !same {
            self.read_changed(cx);
        }
        cx.notify();
    }

    fn read_changed(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.open_page.history.compared,
            |view, reading| {
                let since = view.open_page.history.since;
                changed(reading.host(), view.shown_page(), since)
            },
            Self::read_changed,
            |view, cx| {
                let history = &mut view.open_page.history;
                let changed = history.compared.ready().cloned().unwrap_or_default();
                if history.changed != changed {
                    history.changed = changed;
                    cx.notify();
                }
            },
        );
    }

    pub(crate) fn view_version(&mut self, n: Option<u64>, cx: &mut Context<Self>) {
        self.open_page.history.viewing = n;
        cx.notify();
        let Some((page, n)) = self.shown_page().zip(n) else {
            return;
        };
        let history = &mut self.open_page.history;
        history.viewed_lines = ListState::default();
        let is_read = (history.viewed.ready()).is_some_and(|viewed| viewed.n == n);
        if is_read {
            return;
        }
        history.viewed = Loadable::Idle;
        let read = version(cx.host(), page, n);
        cx.load(self, read, |view| &mut view.open_page.history.viewed);
    }

    pub(crate) fn is_freezing(&self) -> bool {
        (self.shown_page()).is_some_and(|page| self.freezes.contains_key(&page))
    }

    pub(crate) fn freeze(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.shown_page().filter(|_| !self.is_freezing()) else {
            return;
        };
        let n = self.open_page.history.next_version();
        let note = self.open_page.history.note.text().trim().to_owned();
        let (sent, noted) = (note.clone(), note.clone());
        let host = cx.host();
        let work = async move {
            let marks = crate::discussion::marked(&host, &note).await?;
            let op = Op::Freeze { page, marks, note };
            let answer = host.ask::<Submit<pages_contract::Contract>>(op).await;
            Ok::<_, Error>(host.ended(pages_contract::PROGRAM, answer).await)
        };
        let freeze = cx.land(work, move |view, ended, cx| {
            let ended = ended.unwrap_or_else(Ended::Unsent);
            view.freezes.remove(&page);
            let made = match &ended {
                Ended::Applied(output) => decode(output).ok(),
                _ => None,
            };
            match design::ended(&ended) {
                None => view.frozen_with(page, made, &sent),
                Some(said) => view.note = Some(said),
            }
            cx.notify();
        });
        let asked = Freezing {
            n,
            note: noted,
            _sent: freeze,
        };
        self.freezes.insert(page, asked);
        cx.notify();
    }

    /// The list tells of the version asked for before the op's own end does: it is frozen then.
    fn freezes_until_listed(&mut self) {
        let asked = (self.shown_page()).and_then(|page| Some((page, self.freezes.get(&page)?)));
        let Some((page, asked)) = asked else { return };
        let is_the_one = |version: &&Version| {
            (version.n >= asked.n) & (Some(version.by) == self.me) & (version.note == asked.note)
        };
        let listed = self.open_page.history.versions().iter().find(is_the_one);
        let Some(n) = listed.map(|version| version.n) else {
            return;
        };
        if let Some(asked) = self.freezes.remove(&page) {
            self.frozen_with(page, Some(n), &asked.note);
        }
    }

    fn frozen_with(&mut self, page: PageId, made: Option<u64>, sent: &str) {
        if self.shown_page() != Some(page) {
            return;
        }
        let history = &mut self.open_page.history;
        history.frozen = made;
        if history.note.text().trim() == sent {
            history.note.reset("");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use markdown::{Block, Marker, Marks, Text};
    use pages::{Kind, Marked, Style};

    fn node(text: &str) -> Node {
        let says = Says {
            kind: Kind::Paragraph,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
        };
        Node {
            parent: None,
            pos: vec![128],
            says: says.into(),
            rev: 3,
            by: None,
        }
    }

    fn shape(parent: Option<BlockId>, pos: u8, kind: Kind, text: &str) -> Shape {
        Shape {
            parent,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
        }
    }

    #[test]
    fn a_word_typed_reads_as_the_part_that_changed_between_what_stayed() {
        assert_eq!(
            difference("the fox", "the red fox"),
            ("the ", "", "red ", "fox")
        );
        assert_eq!(difference("abc", "abc"), ("abc", "", "", ""));
        assert_eq!(difference("한글", "한국어"), ("한", "글", "국어", ""));
        assert_eq!(difference("", "new"), ("", "", "new", ""));
    }

    fn read_back(rows: Vec<(BlockId, Shape)>) -> Viewed {
        let mut shapes = BTreeMap::new();
        let mut blocks = Vec::new();
        for (block, shape) in rows {
            let hash = pages::shape_hash(&shape);
            shapes.insert(hash, shape);
            blocks.push(FrozenBlock { block, hash });
        }
        viewed(4, &blocks, &shapes)
    }

    fn words(said: &str) -> Text {
        let mut text = Text::default();
        text.push(said, Marks::default());
        text
    }

    fn said(said: &str) -> Block {
        Block::Paragraph(words(said))
    }

    fn item(sign: &str, body: Vec<Block>) -> Block {
        Block::Item(Marker::Sign(sign.to_owned()), body)
    }

    #[test]
    fn a_version_reads_back_as_its_title_and_its_blocks_in_reading_order() {
        let read = read_back(vec![
            (pages::TITLE, shape(None, 0, Kind::Title, "Plan")),
            (5, shape(None, 200, Kind::Paragraph, "second")),
            (6, shape(None, 100, Kind::Toggle { open: true }, "first")),
            (7, shape(Some(6), 100, Kind::Paragraph, "inside")),
        ]);
        let expected = Viewed {
            n: 4,
            title: "Plan".to_owned(),
            blocks: vec![
                item("•", vec![said("first"), said("inside")]),
                said("second"),
            ],
        };
        assert_eq!(read, expected);
    }

    #[test]
    fn a_version_keeps_a_list_in_a_list_a_table_and_a_link_as_they_stood() {
        let numbered = Kind::Numbered {
            indent: 0,
            number: 3,
        };
        let table = Kind::Table {
            aligns: vec![String::new(), String::new()],
        };
        let linked = Shape {
            marks: vec![Marked {
                start: 4,
                end: 8,
                style: Style::Link("https://a.test".to_owned()),
            }],
            ..shape(None, 40, Kind::Paragraph, "See this")
        };
        let read = read_back(vec![
            (5, shape(None, 10, numbered, "Pack")),
            (6, shape(None, 20, Kind::Bullet { indent: 1 }, "cups")),
            (7, shape(None, 30, table, "")),
            (8, shape(Some(7), 10, Kind::Row, "")),
            (9, shape(Some(8), 10, Kind::Cell, "Day")),
            (10, shape(Some(8), 20, Kind::Cell, "Who")),
            (11, linked),
        ]);
        let mut see = words("See ");
        let link = Some("https://a.test".to_owned());
        see.push(
            "this",
            Marks {
                link,
                ..Marks::default()
            },
        );
        let expected = vec![
            item("3.", vec![said("Pack"), item("•", vec![said("cups")])]),
            Block::Table(vec![vec![words("Day"), words("Who")]]),
            Block::Paragraph(see),
        ];
        assert_eq!(read.blocks, expected);
    }

    #[test]
    fn a_run_draws_its_blocks_before_and_after_with_an_open_one_as_it_stands() {
        let before = shape(None, 128, Kind::Paragraph, "was");
        let hash = pages::shape_hash(&before);
        let shapes = BTreeMap::from([(hash, before)]);
        let blocks = [
            RunBlock {
                block: 1,
                before: Before::Shape(hash),
                after: After::Open,
            },
            RunBlock {
                block: 2,
                before: Before::New,
                after: After::Removed,
            },
            RunBlock {
                block: 3,
                before: Before::New,
                after: After::Shape(hash),
            },
        ];
        assert_eq!(named_hashes(&blocks), vec![hash, hash]);
        let now: Tree = [(1, node("is")), (2, node("there again"))]
            .into_iter()
            .collect();
        let drawn = blocks.map(|block| {
            let line = line_of(block, &shapes);
            let after = line.after(&now);
            (line.before, after)
        });
        let said = |text: &str| {
            Some(Content {
                kind: Kind::Paragraph,
                text: text.to_owned(),
            })
        };
        assert_eq!(
            drawn,
            [(said("was"), said("is")), (None, None), (None, said("was"))]
        );
    }

    #[test]
    fn the_list_is_told_only_of_the_rows_between_those_that_stay() {
        let mut rows = Rows::default();
        rows.bring(vec![Row::Top, Row::Run(9), Row::Run(5), Row::More]);
        assert_eq!(rows.list.item_count(), 4);
        rows.list.scroll_to(ListOffset {
            item_ix: 2,
            offset_in_item: px(3.),
        });
        let mut opened = vec![Row::Top, Row::Run(9)];
        opened.extend((0..20).map(Row::Line));
        opened.extend([Row::Run(5), Row::More]);
        rows.bring(opened);
        assert_eq!(rows.list.item_count(), 24);
        let top = rows.list.logical_scroll_top();
        assert_eq!(rows.at(top.item_ix), Some(Row::Run(5)), "it stays in sight");
        assert_eq!(top.offset_in_item, px(3.));
    }
}
