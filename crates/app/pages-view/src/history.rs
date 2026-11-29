//! A page's history as the side shows it: its runs and versions, the shapes they name, the run
//! opened to its blocks, the blocks changed since a version with who changed each, and Freeze.
use std::collections::{BTreeMap, BTreeSet};

use pages::{
    After, Before, BlockId, FrozenBlock, Hash, Op, PageId, PageRequest, Run, Shape, Version,
    shape_hash,
};
use view::TextField;
use view::design;
use view::methods::Submit;
use view::prelude::*;

use crate::sync::{Node, Tree};
use crate::{Pages, Side};

/// The open page's history and what the side does with it.
#[derive(Default)]
pub(crate) struct History {
    pub(crate) runs: Loadable<Vec<Run>>,
    pub(crate) more: Option<Vec<u8>>,
    pub(crate) versions: Loadable<Vec<Version>>,
    pub(crate) shapes: BTreeMap<Hash, Shape>,
    pub(crate) expanded: Option<u64>,
    pub(crate) unseen: BTreeSet<u64>,
    pub(crate) since: Option<u64>,
    pub(crate) frozen: Loadable<Vec<FrozenBlock>>,
    pub(crate) changed: BTreeMap<BlockId, Option<u64>>,
    pub(crate) settled_for: Option<(u64, u64, usize, usize)>,
    pub(crate) note: TextField,
    pub(crate) freezing: bool,
    pub(crate) viewing: Option<u64>,
    pub(crate) viewed: Loadable<Vec<FrozenBlock>>,
    pub(crate) read_through: Option<u64>,
    pub(crate) tinted: BTreeMap<BlockId, Option<String>>,
}

/// A run of a block's words against what the reader last read: kept, cut, or added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Kept,
    Cut,
    Added,
}

fn tokens(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = 0;
    let mut spacing = None;
    for (at, character) in text.char_indices() {
        let space = character.is_whitespace();
        if spacing.is_some_and(|was| was != space) {
            found.push(&text[start..at]);
            start = at;
        }
        spacing = Some(space);
    }
    if start < text.len() {
        found.push(&text[start..]);
    }
    found
}

fn pushed(runs: &mut Vec<(Change, String)>, change: Change, said: &str) {
    match runs.last_mut() {
        Some((last, text)) if *last == change => text.push_str(said),
        _ => runs.push((change, said.to_owned())),
    }
}

pub(crate) fn word_diff(before: &str, after: &str) -> Vec<(Change, String)> {
    let (was, is) = (tokens(before), tokens(after));
    let same_start = (was.iter().zip(&is)).take_while(|(a, b)| a == b).count();
    let same_end = (was[same_start..].iter().rev())
        .zip(is[same_start..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let cut = &was[same_start..was.len() - same_end];
    let added = &is[same_start..is.len() - same_end];
    let mut longest = vec![vec![0usize; added.len() + 1]; cut.len() + 1];
    for i in (0..cut.len()).rev() {
        for j in (0..added.len()).rev() {
            longest[i][j] = match cut[i] == added[j] {
                true => longest[i + 1][j + 1] + 1,
                false => longest[i + 1][j].max(longest[i][j + 1]),
            };
        }
    }
    let mut runs = Vec::new();
    for said in &was[..same_start] {
        pushed(&mut runs, Change::Kept, said);
    }
    let (mut i, mut j) = (0, 0);
    loop {
        match (cut.get(i), added.get(j)) {
            (None, None) => break,
            (Some(said), None) => {
                pushed(&mut runs, Change::Cut, said);
                i += 1;
            }
            (None, Some(said)) => {
                pushed(&mut runs, Change::Added, said);
                j += 1;
            }
            (Some(gone), Some(new)) => {
                let cutting_keeps_more = longest[i + 1][j] >= longest[i][j + 1];
                match (gone == new, cutting_keeps_more) {
                    (true, _) => {
                        pushed(&mut runs, Change::Kept, gone);
                        i += 1;
                        j += 1;
                    }
                    (false, true) => {
                        pushed(&mut runs, Change::Cut, gone);
                        i += 1;
                    }
                    (false, false) => {
                        pushed(&mut runs, Change::Added, new);
                        j += 1;
                    }
                }
            }
        }
    }
    for said in &was[was.len() - same_end..] {
        pushed(&mut runs, Change::Kept, said);
    }
    runs
}

/// One block of a run as the side draws it: its text before and after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Line {
    pub(crate) block: BlockId,
    pub(crate) before: Option<String>,
    pub(crate) after: Option<String>,
}

pub(crate) fn shape_of(node: &Node) -> Shape {
    Shape {
        parent: node.parent,
        pos: node.pos.clone(),
        kind: node.kind.clone(),
        text: node.text.clone(),
        marks: node.marks.clone(),
        checked: node.checked,
    }
}

pub(crate) fn named_hashes(run: &Run) -> Vec<Hash> {
    let mut hashes = Vec::new();
    for (_, before, after) in &run.blocks {
        if let Before::Shape(hash) = before {
            hashes.push(*hash);
        }
        if let After::Shape(hash) = after {
            hashes.push(*hash);
        }
    }
    hashes
}

pub(crate) fn lines(run: &Run, shapes: &BTreeMap<Hash, Shape>, now: &Tree) -> Vec<Line> {
    let text_of = |hash: &Hash| shapes.get(hash).map(|shape| shape.text.clone());
    run.blocks
        .iter()
        .map(|(block, before, after)| Line {
            block: *block,
            before: match before {
                Before::New => None,
                Before::Shape(hash) => text_of(hash),
            },
            after: match after {
                After::Open => now.nodes.get(block).map(|node| node.text.clone()),
                After::Removed => None,
                After::Shape(hash) => text_of(hash),
            },
        })
        .collect()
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

pub(crate) fn changed_since(
    now: &Tree,
    frozen: &[FrozenBlock],
    runs: &[Run],
    version: &Version,
) -> BTreeMap<BlockId, Option<u64>> {
    let kept: BTreeMap<BlockId, Hash> = frozen.iter().map(|kept| (kept.block, kept.hash)).collect();
    let mut changed = BTreeMap::new();
    for (block, node) in &now.nodes {
        let same = kept.get(block) == Some(&shape_hash(&shape_of(node)));
        if same {
            continue;
        }
        let by = runs
            .iter()
            .filter(|run| run.to_seq > version.seq)
            .find(|run| run.blocks.iter().any(|(touched, ..)| touched == block))
            .map(|run| run.by);
        changed.insert(*block, by);
    }
    changed
}

pub(crate) fn version_lines(
    blocks: &[FrozenBlock],
    shapes: &BTreeMap<Hash, Shape>,
) -> (String, Vec<(usize, String)>) {
    let nodes = blocks
        .iter()
        .filter_map(|kept| {
            let shape = shapes.get(&kept.hash)?;
            let node = Node {
                parent: shape.parent,
                pos: shape.pos.clone(),
                kind: shape.kind.clone(),
                text: shape.text.clone(),
                marks: shape.marks.clone(),
                checked: shape.checked,
                rev: 0,
            };
            Some((kept.block, node))
        })
        .collect();
    let tree = Tree { nodes };
    let title = tree
        .nodes
        .get(&pages::TITLE)
        .map(|node| node.text.clone())
        .unwrap_or_default();
    let mut lines = Vec::new();
    let mut stack: Vec<(BlockId, usize)> = tree
        .children(None)
        .into_iter()
        .rev()
        .map(|block| (block, 0))
        .collect();
    while let Some((block, depth)) = stack.pop() {
        if let Some(node) = tree.nodes.get(&block) {
            lines.push((depth, node.text.clone()));
        }
        stack.extend(
            tree.children(Some(block))
                .into_iter()
                .rev()
                .map(|child| (child, depth + 1)),
        );
    }
    (title, lines)
}

async fn shapes(host: Host, hashes: Vec<Hash>) -> Result<Vec<pages::KeptShape>, Error> {
    host.query_all(|after| pages::ask::Shapes {
        hashes: hashes.clone(),
        list: PageRequest {
            after,
            ..PageRequest::every()
        },
    })
    .await
}

async fn frozen(host: Host, page: PageId, n: u64) -> Result<Vec<FrozenBlock>, Error> {
    host.query_all(|after| pages::ask::Frozen {
        page,
        n,
        list: PageRequest {
            after,
            ..PageRequest::every()
        },
    })
    .await
}

async fn unseen(host: Host, account: u64, page: PageId) -> Result<Vec<Run>, Error> {
    let answered = host
        .query(pages::ask::Unseen {
            account,
            page,
            list: PageRequest::default(),
        })
        .await?;
    Ok(answered.items)
}

async fn before_read(
    host: Host,
    page: PageId,
    blocks: Vec<BlockId>,
    through: u64,
) -> Result<BTreeMap<BlockId, Option<String>>, Error> {
    let mut before: BTreeMap<BlockId, Before> = BTreeMap::new();
    for block in blocks {
        let mut list = PageRequest::default();
        loop {
            let answered = host
                .query(pages::ask::BlockRuns { page, block, list })
                .await?;
            let read = answered.items.len();
            let past_the_cursor: Vec<pages::BlockRun> = (answered.items.into_iter())
                .take_while(|part| part.to_seq > through)
                .collect();
            let reached_the_cursor = past_the_cursor.len() < read;
            if let Some(earliest) = past_the_cursor.last() {
                before.insert(block, earliest.before.clone());
            }
            match answered.next.filter(|_| !reached_the_cursor) {
                Some(next) => {
                    list = PageRequest {
                        after: Some(next),
                        limit: None,
                    }
                }
                None => break,
            }
        }
    }
    let hashes: Vec<Hash> = (before.values())
        .filter_map(|was| match was {
            Before::Shape(hash) => Some(*hash),
            Before::New => None,
        })
        .collect();
    let kept = match hashes.is_empty() {
        true => Vec::new(),
        false => shapes(host, hashes).await?,
    };
    let texts: BTreeMap<Hash, String> = (kept.into_iter())
        .filter_map(|each| Some((each.hash, each.shape?.text)))
        .collect();
    Ok((before.into_iter())
        .map(|(block, was)| {
            let text = match was {
                Before::New => None,
                Before::Shape(hash) => texts.get(&hash).cloned(),
            };
            (block, text)
        })
        .collect())
}

impl Pages {
    pub(crate) fn read_cursor(&mut self, cx: &mut Context<Self>) {
        let (Some(doc), Some(me)) = (&self.doc, self.me) else {
            return;
        };
        let page = doc.page.id;
        let host = cx.host();
        let read = async move { host.query(pages::ask::Cursor { account: me, page }).await };
        cx.land(read, move |view, answer, cx| {
            match answer {
                Ok(seq) => view.read_through(page, seq),
                Err(refusal) => cx.log_refused("the page's read cursor", &refusal),
            }
            cx.notify();
        })
        .detach();
    }

    fn read_through(&mut self, page: PageId, seq: u64) {
        let same_page = self.doc.as_ref().is_some_and(|doc| doc.page.id == page);
        if same_page {
            let kept = self.history.read_through.unwrap_or_default();
            self.history.read_through = Some(kept.max(seq));
        }
    }

    pub(crate) fn tint_changes(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.doc.as_ref().map(|doc| doc.page.id) else {
            return;
        };
        let Some(through) = self.history.read_through else {
            return;
        };
        let blocks = crate::sections::unread_on_page(&self.sections());
        let read = before_read(cx.host(), page, blocks, through);
        cx.land(read, move |view, answer, cx| {
            let same_page = view.doc.as_ref().is_some_and(|doc| doc.page.id == page);
            if !same_page {
                return;
            }
            match answer {
                Ok(before) => {
                    view.history.tinted.extend(before);
                    view.mark_read(cx);
                }
                Err(refusal) => cx.log_refused("what changed since you last read", &refusal),
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn read_history(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let page = doc.page.id;
        let host = cx.host();
        let runs = async move {
            host.query(pages::ask::Runs {
                page,
                list: PageRequest::default(),
            })
            .await
        };
        cx.land(runs, move |view, answer, cx| {
            let wanted = view.doc.as_ref().is_some_and(|doc| doc.page.id == page);
            if !wanted {
                return;
            }
            match answer {
                Ok(answered) => {
                    view.history.more = answered.next;
                    view.history.runs = Loadable::Ready(answered.items);
                }
                Err(refusal) => cx.log_refused("the page's history", &refusal),
            }
            cx.notify();
        })
        .detach();
        let host = cx.host();
        let versions = async move {
            host.query_all(|after| pages::ask::Versions {
                page,
                list: PageRequest {
                    after,
                    ..PageRequest::every()
                },
            })
            .await
        };
        cx.load(self, versions, |view| &mut view.history.versions);
        if let Some(n) = self.history.since {
            let read = frozen(cx.host(), page, n);
            cx.load(self, read, |view| &mut view.history.frozen);
        }
    }

    pub(crate) fn more_runs(&mut self, cx: &mut Context<Self>) {
        let (Some(doc), Some(next)) = (&self.doc, self.history.more.clone()) else {
            return;
        };
        let page = doc.page.id;
        let host = cx.host();
        let read = async move {
            host.query(pages::ask::Runs {
                page,
                list: PageRequest {
                    after: Some(next),
                    limit: None,
                },
            })
            .await
        };
        cx.land(read, |view, answer, cx| {
            match answer {
                Ok(answered) => {
                    view.history.more = answered.next;
                    let mut runs = view.history.runs.ready().cloned().unwrap_or_default();
                    runs.extend(answered.items);
                    view.history.runs = Loadable::Ready(runs);
                }
                Err(refusal) => cx.log_refused("the page's history", &refusal),
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn show_history(&mut self, cx: &mut Context<Self>) {
        let opening = self.side != Side::History;
        self.show_side(Side::History, cx);
        if opening {
            self.read_history(cx);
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
            let unseen = unseen(host.clone(), me, page).await?;
            if seq > 0 {
                host.ask::<Submit<pages::Pages>>(Op::Seen { page, seq })
                    .await?;
            }
            Ok::<_, Error>(unseen)
        };
        cx.land(work, move |view, answer, cx| {
            match answer {
                Ok(runs) => {
                    view.history.unseen = runs.iter().map(|run| run.run).collect();
                    view.read_through(page, seq);
                }
                Err(refusal) => cx.log_refused("the page's read cursor", &refusal),
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn leave_page(&mut self, cx: &mut Context<Self>) {
        let (Some(doc), Some(_)) = (&self.doc, self.me) else {
            return;
        };
        let (page, seq) = (doc.page.id, doc.sync.seq);
        let read = self
            .history
            .read_through
            .is_some_and(|through| through >= seq);
        if (seq == 0) | read {
            return;
        }
        let host = cx.host();
        let work = async move {
            host.ask::<Submit<pages::Pages>>(Op::Seen { page, seq })
                .await
        };
        cx.land(work, |_, answer, cx| {
            if let Err(refusal) = answer {
                cx.log_refused("the page's read cursor", &refusal);
            }
        })
        .detach();
    }

    pub(crate) fn expand(&mut self, run: u64, cx: &mut Context<Self>) {
        let same = self.history.expanded == Some(run);
        self.history.expanded = (!same).then_some(run);
        cx.notify();
        let runs = self.history.runs.ready().cloned().unwrap_or_default();
        let Some(found) = runs.iter().find(|found| found.run == run).filter(|_| !same) else {
            return;
        };
        let missing: Vec<Hash> = named_hashes(found)
            .into_iter()
            .filter(|hash| !self.history.shapes.contains_key(hash))
            .collect();
        if missing.is_empty() {
            return;
        }
        let read = shapes(cx.host(), missing);
        cx.land(read, |view, answer, cx| {
            match answer {
                Ok(kept) => {
                    for each in kept {
                        if let Some(shape) = each.shape {
                            view.history.shapes.insert(each.hash, shape);
                        }
                    }
                }
                Err(refusal) => cx.log_refused("the run's blocks", &refusal),
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn compare_with(&mut self, n: u64, cx: &mut Context<Self>) {
        let same = self.history.since == Some(n);
        self.history.since = (!same).then_some(n);
        self.history.frozen = Loadable::Idle;
        self.history.changed.clear();
        self.history.settled_for = None;
        if let (Some(doc), false) = (&self.doc, same) {
            let read = frozen(cx.host(), doc.page.id, n);
            cx.load(self, read, |view| &mut view.history.frozen);
        }
        cx.notify();
    }

    pub(crate) fn view_version(&mut self, n: Option<u64>, cx: &mut Context<Self>) {
        self.history.viewing = n;
        self.history.viewed = Loadable::Idle;
        cx.notify();
        let (Some(doc), Some(n)) = (&self.doc, n) else {
            return;
        };
        let (host, page) = (cx.host(), doc.page.id);
        let known: BTreeSet<Hash> = self.history.shapes.keys().copied().collect();
        let read = async move {
            let blocks = frozen(host.clone(), page, n).await?;
            let missing: Vec<Hash> = blocks
                .iter()
                .map(|kept| kept.hash)
                .filter(|hash| !known.contains(hash))
                .collect();
            let kept = match missing.is_empty() {
                true => Vec::new(),
                false => shapes(host, missing).await?,
            };
            Ok::<_, Error>((blocks, kept))
        };
        cx.land(read, move |view, answer, cx| {
            if view.history.viewing != Some(n) {
                return;
            }
            match answer {
                Ok((blocks, kept)) => {
                    for each in kept {
                        if let Some(shape) = each.shape {
                            view.history.shapes.insert(each.hash, shape);
                        }
                    }
                    view.history.viewed = Loadable::Ready(blocks);
                }
                Err(refusal) => cx.log_refused("the version", &refusal),
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn settle_since(&mut self) {
        let Some(n) = self.history.since else {
            self.history.changed.clear();
            return;
        };
        let (Some(doc), Some(frozen)) = (&self.doc, self.history.frozen.ready()) else {
            return;
        };
        let runs = self.history.runs.ready().cloned().unwrap_or_default();
        let key = (n, doc.sync.seq, frozen.len(), runs.len());
        if self.history.settled_for == Some(key) {
            return;
        }
        let versions = self.history.versions.ready().cloned().unwrap_or_default();
        let Some(version) = versions.iter().find(|version| version.n == n) else {
            return;
        };
        self.history.changed = changed_since(&doc.sync.heard, frozen, &runs, version);
        self.history.settled_for = Some(key);
    }

    pub(crate) fn freeze(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        if self.history.freezing {
            return;
        }
        let note = self.history.note.text().trim().to_owned();
        let op = Op::Freeze {
            page: doc.page.id,
            marks: crate::discussion::marked(&note, &self.names),
            note,
        };
        self.history.freezing = true;
        let host = cx.host();
        let work = async move { host.ask::<Submit<pages::Pages>>(op).await };
        cx.land(work, |view, answer, cx| {
            view.history.freezing = false;
            match answer {
                Ok(_) => view.history.note.reset(""),
                Err(refusal) => view.note = Some(design::sentence(&refusal)),
            }
            view.read_history(cx);
            cx.notify();
        })
        .detach();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pages::{Kind, RunState};

    fn node(text: &str) -> Node {
        Node {
            parent: None,
            pos: vec![128],
            kind: Kind::Paragraph,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
            rev: 3,
        }
    }

    fn tree(blocks: &[(BlockId, &str)]) -> Tree {
        Tree {
            nodes: blocks.iter().map(|(id, text)| (*id, node(text))).collect(),
        }
    }

    #[test]
    fn a_blocks_words_read_against_what_was_read_as_kept_cut_and_added_runs() {
        use super::Change::{Added, Cut, Kept};
        let runs = super::word_diff;
        let said = |change, text: &str| (change, text.to_owned());
        assert_eq!(
            runs("the quick fox", "the slow fox jumps"),
            [
                said(Kept, "the "),
                said(Cut, "quick"),
                said(Added, "slow"),
                said(Kept, " fox"),
                said(Added, " jumps"),
            ]
        );
        assert_eq!(runs("", "all new"), [said(Added, "all new")]);
        assert_eq!(runs("same", "same"), [said(Kept, "same")]);
        assert_eq!(runs("gone words", ""), [said(Cut, "gone words")]);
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

    #[test]
    fn a_block_changed_since_a_version_is_marked_with_the_last_author_after_it() {
        let then = tree(&[(1, "same"), (2, "old")]);
        let frozen: Vec<FrozenBlock> = then
            .nodes
            .iter()
            .map(|(block, node)| FrozenBlock {
                block: *block,
                hash: shape_hash(&shape_of(node)),
            })
            .collect();
        let now = tree(&[(1, "same"), (2, "new"), (3, "added")]);
        let version = Version {
            n: 1,
            seq: 4,
            by: 9,
            height: 10,
            note: String::new(),
            marks: Vec::new(),
        };
        let run = |run: u64, by: u64, to_seq: u64, block: BlockId| Run {
            run,
            by,
            from_seq: to_seq,
            to_seq,
            height: 0,
            state: RunState::Closed,
            blocks: vec![(block, Before::New, After::Open)],
        };
        let runs = vec![run(3, 7, 6, 2), run(2, 8, 5, 3), run(1, 9, 3, 2)];
        let changed = changed_since(&now, &frozen, &runs, &version);
        assert_eq!(changed, BTreeMap::from([(2, Some(7)), (3, Some(8))]));
    }

    #[test]
    fn a_version_reads_back_as_its_title_and_its_blocks_in_reading_order() {
        let shape = |parent: Option<BlockId>, pos: u8, kind: Kind, text: &str| Shape {
            parent,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
        };
        let rows = [
            (pages::TITLE, shape(None, 0, Kind::Title, "Plan")),
            (5, shape(None, 200, Kind::Paragraph, "second")),
            (6, shape(None, 100, Kind::Toggle { open: true }, "first")),
            (7, shape(Some(6), 100, Kind::Paragraph, "inside")),
        ];
        let mut shapes = BTreeMap::new();
        let mut blocks = Vec::new();
        for (block, shape) in rows {
            let hash = shape_hash(&shape);
            shapes.insert(hash, shape);
            blocks.push(FrozenBlock { block, hash });
        }
        let (title, lines) = version_lines(&blocks, &shapes);
        assert_eq!(title, "Plan");
        assert_eq!(
            lines,
            vec![
                (0, "first".to_owned()),
                (1, "inside".to_owned()),
                (0, "second".to_owned())
            ]
        );
    }

    #[test]
    fn a_run_draws_its_blocks_before_and_after_with_an_open_one_as_it_stands() {
        let before = Shape {
            parent: None,
            pos: vec![128],
            kind: Kind::Paragraph,
            text: "was".into(),
            marks: Vec::new(),
            checked: false,
        };
        let hash = shape_hash(&before);
        let shapes = BTreeMap::from([(hash, before)]);
        let run = Run {
            run: 1,
            by: 7,
            from_seq: 1,
            to_seq: 2,
            height: 0,
            state: RunState::Open,
            blocks: vec![
                (1, Before::Shape(hash), After::Open),
                (2, Before::New, After::Removed),
            ],
        };
        let drawn = lines(&run, &shapes, &tree(&[(1, "is")]));
        assert_eq!(
            drawn,
            vec![
                Line {
                    block: 1,
                    before: Some("was".into()),
                    after: Some("is".into())
                },
                Line {
                    block: 2,
                    before: None,
                    after: None
                }
            ]
        );
        assert_eq!(named_hashes(&run), vec![hash]);
    }
}
