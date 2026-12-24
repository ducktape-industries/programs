//! A page's history as the side shows it: its runs and versions, the shapes they name, the run
//! opened to its blocks, the blocks changed since a version with who changed each, and Freeze.
use std::collections::{BTreeMap, BTreeSet};

use pages_contract::{
    After, Before, BlockId, FrozenBlock, Hash, Op, PageId, PageRequest, Run, Shape, Version,
    shape_hash,
};
use view::Paged;
use view::design;
use view::host::Ended;
use view::methods::{Submit, Submitted};
use view::prelude::*;
use view::{Reading, TextField};

use crate::sync::{Node, Tree};
use crate::{Pages, Side};

/// The open page's history and what the side does with it.
#[derive(Default)]
pub(crate) struct History {
    pub(crate) runs: Option<Paged<Run, Pages>>,
    pub(crate) versions: Option<Paged<Version, Pages>>,
    pub(crate) shapes: BTreeMap<Hash, Shape>,
    pub(crate) expanded: Option<u64>,
    pub(crate) unseen: BTreeSet<u64>,
    pub(crate) since: Option<u64>,
    pub(crate) frozen: Loadable<Vec<FrozenBlock>>,
    pub(crate) changed: BTreeMap<BlockId, Option<u64>>,
    pub(crate) settled_for: Option<(u64, u64, usize, usize)>,
    pub(crate) note: TextField,
    pub(crate) viewing: Option<u64>,
    pub(crate) viewed: Loadable<Vec<FrozenBlock>>,
    pub(crate) read_through: Option<u64>,
    pub(crate) run_unread: Option<Error>,
    reads_run: Option<Task<()>>,
    reads_version: Option<Task<()>>,
    marks_read: Option<Task<()>>,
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
                by: None,
            };
            Some((kept.block, node))
        })
        .collect();
    let tree = Tree { nodes };
    let title = tree
        .nodes
        .get(&pages_contract::TITLE)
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

async fn shapes(host: Host, hashes: Vec<Hash>) -> Result<Vec<pages_contract::KeptShape>, Error> {
    host.query_all(|after| pages_contract::ask::Shapes {
        hashes: hashes.clone(),
        list: PageRequest {
            after,
            ..PageRequest::every()
        },
    })
    .await
}

async fn frozen(host: Host, page: PageId, n: u64) -> Result<Vec<FrozenBlock>, Error> {
    host.query_all(|after| pages_contract::ask::Frozen {
        page,
        n,
        list: PageRequest {
            after,
            ..PageRequest::every()
        },
    })
    .await
}

async fn seen(host: &Host, page: PageId, seq: u64) -> Result<bool, Error> {
    let told = (host.unfelt()).ask::<Submit<pages_contract::Contract>>(Op::Seen { page, seq });
    match told.await? {
        Submitted::Applied { .. } => Ok(true),
        Submitted::InDoubt { .. } => Ok(false),
        Submitted::Refused { refusal, .. } => Err(refusal),
    }
}

async fn unseen(host: Host, account: u64, page: PageId) -> Result<Vec<Run>, Error> {
    let answered = host
        .query(pages_contract::ask::Unseen {
            account,
            page,
            list: PageRequest::default(),
        })
        .await?;
    Ok(answered.items)
}

fn listed<T: Clone, V>(paged: &Option<Paged<T, V>>) -> Vec<T> {
    paged
        .as_ref()
        .map(|paged| paged.rows().to_vec())
        .unwrap_or_default()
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
                let answered = host.query(pages_contract::ask::Runs { page, list }).await?;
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
        if let Some(n) = self.open_page.history.since {
            let read = frozen(cx.host(), page, n);
            cx.load(self, read, |view| &mut view.open_page.history.frozen);
        }
    }

    pub(crate) fn more_runs(&mut self, cx: &mut Context<Self>) {
        let Some(runs) = &mut self.open_page.history.runs else {
            return;
        };
        runs.more(cx);
    }

    fn runs_slot(&mut self) -> Option<&mut Paged<Run, Pages>> {
        self.open_page.history.runs.as_mut()
    }

    fn versions_slot(&mut self) -> Option<&mut Paged<Version, Pages>> {
        self.open_page.history.versions.as_mut()
    }

    fn read_every_version(&mut self, cx: &mut Context<Self>) {
        let Some(versions) = &mut self.open_page.history.versions else {
            return;
        };
        versions.more(cx);
    }

    pub(crate) fn history_runs(&self) -> Vec<Run> {
        listed(&self.open_page.history.runs)
    }

    pub(crate) fn history_versions(&self) -> Vec<Version> {
        listed(&self.open_page.history.versions)
    }

    pub(crate) fn more_history(&self) -> bool {
        let runs = self.open_page.history.runs.as_ref();
        runs.is_some_and(Paged::goes_on)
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
            let unseen = unseen(host.clone(), me, page).await?;
            let read = match seq > 0 {
                true => seen(&host, page, seq).await,
                false => Ok(true),
            };
            Ok::<_, Error>((unseen, read))
        };
        let marks = cx.land(work, move |view, answer, cx| {
            let read = answer.and_then(|(runs, read)| {
                view.open_page.history.unseen = runs.iter().map(|run| run.run).collect();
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
        let Some(run) = self.open_page.history.expanded else {
            return;
        };
        let loaded = self.history_runs().iter().any(|found| found.run == run);
        match loaded {
            true => self.read_run(run, cx),
            false => self.more_runs(cx),
        }
    }

    pub(crate) fn expand(&mut self, run: u64, cx: &mut Context<Self>) {
        let same = self.open_page.history.expanded == Some(run);
        self.open_page.history.expanded = (!same).then_some(run);
        cx.notify();
        if !same {
            self.read_run(run, cx);
        }
    }

    fn read_run(&mut self, run: u64, cx: &mut Context<Self>) {
        self.open_page.history.run_unread = None;
        let runs = self.history_runs();
        let Some(found) = runs.iter().find(|found| found.run == run) else {
            return;
        };
        let missing: Vec<Hash> = named_hashes(found)
            .into_iter()
            .filter(|hash| !self.open_page.history.shapes.contains_key(hash))
            .collect();
        if missing.is_empty() {
            return;
        }
        let read = shapes(cx.host(), missing);
        let read = cx.land(read, |view, answer, cx| {
            match answer {
                Ok(kept) => {
                    for each in kept {
                        if let Some(shape) = each.shape {
                            view.open_page.history.shapes.insert(each.hash, shape);
                        }
                    }
                }
                Err(refusal) => view.open_page.history.run_unread = Some(refusal),
            }
            cx.notify();
        });
        self.open_page.history.reads_run = Some(read);
    }

    pub(crate) fn compare_with(&mut self, n: u64, cx: &mut Context<Self>) {
        let same = self.open_page.history.since == Some(n);
        self.open_page.history.since = (!same).then_some(n);
        self.open_page.history.frozen = Loadable::Idle;
        self.open_page.history.changed.clear();
        self.open_page.history.settled_for = None;
        if let (Some(doc), false) = (&self.doc, same) {
            let read = frozen(cx.host(), doc.page.id, n);
            cx.load(self, read, |view| &mut view.open_page.history.frozen);
        }
        cx.notify();
    }

    pub(crate) fn view_version(&mut self, n: Option<u64>, cx: &mut Context<Self>) {
        self.open_page.history.viewing = n;
        self.open_page.history.viewed = Loadable::Idle;
        self.open_page.history.reads_version = None;
        cx.notify();
        let (Some(doc), Some(n)) = (&self.doc, n) else {
            return;
        };
        let (host, page) = (cx.host(), doc.page.id);
        let known: BTreeSet<Hash> = self.open_page.history.shapes.keys().copied().collect();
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
        let read = cx.land(read, |view, answer, cx| {
            match answer {
                Ok((blocks, kept)) => {
                    for each in kept {
                        if let Some(shape) = each.shape {
                            view.open_page.history.shapes.insert(each.hash, shape);
                        }
                    }
                    view.open_page.history.viewed = Loadable::Ready(blocks);
                }
                Err(refusal) => view.open_page.history.viewed = Loadable::Failed(refusal),
            }
            cx.notify();
        });
        self.open_page.history.reads_version = Some(read);
    }

    pub(crate) fn settle_since(&mut self) {
        let Some(n) = self.open_page.history.since else {
            self.open_page.history.changed.clear();
            return;
        };
        let (Some(doc), Some(frozen)) = (&self.doc, self.open_page.history.frozen.ready()) else {
            return;
        };
        let runs = self.history_runs();
        let key = (n, doc.sync.seq, frozen.len(), runs.len());
        if self.open_page.history.settled_for == Some(key) {
            return;
        }
        let versions = self.history_versions();
        let Some(version) = versions.iter().find(|version| version.n == n) else {
            return;
        };
        self.open_page.history.changed = changed_since(&doc.sync.heard, frozen, &runs, version);
        self.open_page.history.settled_for = Some(key);
    }

    pub(crate) fn is_freezing(&self) -> bool {
        (self.shown_page()).is_some_and(|page| self.freezes.contains_key(&page))
    }

    pub(crate) fn freeze(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.shown_page().filter(|_| !self.is_freezing()) else {
            return;
        };
        let note = self.open_page.history.note.text().trim().to_owned();
        let sent = note.clone();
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
            match design::ended(&ended) {
                None => view.frozen_with(page, &sent),
                Some(said) => view.note = Some(said),
            }
            cx.notify();
        });
        self.freezes.insert(page, freeze);
        cx.notify();
    }

    fn frozen_with(&mut self, page: PageId, sent: &str) {
        let is_open = self.shown_page() == Some(page);
        let note = &mut self.open_page.history.note;
        let is_still_there = note.text().trim() == sent;
        if is_open & is_still_there {
            note.reset("");
        }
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
            by: None,
        }
    }

    fn tree(blocks: &[(BlockId, &str)]) -> Tree {
        Tree {
            nodes: blocks.iter().map(|(id, text)| (*id, node(text))).collect(),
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
