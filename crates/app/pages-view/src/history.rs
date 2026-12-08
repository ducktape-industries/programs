//! A page's history as the side shows it: its runs and versions, the shapes they name, the run
//! opened to its blocks, the blocks changed since a version with who changed each, and Freeze.
use std::collections::{BTreeMap, BTreeSet};

use pages::{
    After, Before, BlockId, FrozenBlock, Hash, Op, PageId, PageRequest, Run, RunState, Shape,
    Version, shape_hash,
};
use view::Paged;
use view::design;
use view::methods::Submit;
use view::prelude::*;
use view::{Pushed, Standing, TextField};

use crate::sync::{Node, Tree};
use crate::{Pages, Side};

/// The open page's history and what the side does with it.
#[derive(Default)]
pub(crate) struct History {
    pub(crate) runs: Option<Entity<Paged<Run>>>,
    pub(crate) versions: Option<Entity<Paged<Version>>>,
    _listened: Vec<Subscription>,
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

fn listed<T: Clone + 'static>(paged: &Option<Entity<Paged<T>>>) -> Vec<T> {
    paged
        .as_ref()
        .map(|paged| paged.read(|paged| paged.rows().to_vec()))
        .unwrap_or_default()
}

impl Pages {
    pub(crate) fn read_cursor(&mut self, cx: &mut Context<Self>) {
        let (Some(doc), Some(me)) = (&self.doc, self.me) else {
            return;
        };
        let page = doc.page.id;
        let asked = || pages::ask::Cursor { account: me, page };
        let held = self.cursor.as_ref().filter(|held| held.asks(asked()));
        match held.map(Standing::stands) {
            Some(true) => return,
            Some(false) => return self.read_cursor_once(page, me, cx),
            None => {}
        }
        let cursor = cx.watch(asked(), move |view, pushed, cx| match pushed {
            Pushed::Answer(seq) => {
                view.read_through(page, seq);
                cx.notify();
            }
            Pushed::Refused(refusal) => cx.log_refused("the page's read cursor", &refusal),
            Pushed::Moved | Pushed::Ended(_) => view.read_cursor_once(page, me, cx),
        });
        self.cursor = Some(cursor);
    }

    fn read_cursor_once(&mut self, page: PageId, me: u64, cx: &mut Context<Self>) {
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

    pub(crate) fn open_history(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let page = doc.page.id;
        let host = cx.host();
        let read_runs = move |after| {
            let host = host.clone();
            async move {
                let list = PageRequest { after, limit: None };
                let answered = host.query(pages::ask::Runs { page, list }).await?;
                Ok::<_, Error>((answered.items, answered.next))
            }
        };
        let by_seq = |run: &Run| (run.to_seq, std::cmp::Reverse(run.run));
        let runs = cx.new(|cx| Paged::newest_first(read_runs, by_seq, cx));
        let host = cx.host();
        let read_versions = move |after| {
            let host = host.clone();
            async move {
                let list = PageRequest {
                    after,
                    ..PageRequest::every()
                };
                let answered = host.query(pages::ask::Versions { page, list }).await?;
                Ok::<_, Error>((answered.items, answered.next))
            }
        };
        let by_number = |version: &Version| version.n;
        let versions = cx.new(|cx| Paged::newest_first(read_versions, by_number, cx));
        self.history._listened = vec![
            cx.observe(&runs, |view, _, cx| {
                view.reach_the_open_run(cx);
                cx.notify();
            }),
            cx.observe(&versions, |_, versions, cx| {
                versions.update(cx, |paged, cx| {
                    let held = paged.rows().len();
                    paged.show(held..held + 1, cx);
                });
                cx.notify();
            }),
        ];
        self.history.runs = Some(runs);
        self.history.versions = Some(versions);
        if let Some(n) = self.history.since {
            let read = frozen(cx.host(), page, n);
            cx.load(self, read, |view| &mut view.history.frozen);
        }
    }

    pub(crate) fn history_moved(&mut self, cx: &mut Context<Self>) {
        let (Some(runs), Some(versions)) =
            (self.history.runs.clone(), self.history.versions.clone())
        else {
            return self.open_history(cx);
        };
        runs.update(cx, |paged, cx| {
            let open = paged
                .rows()
                .iter()
                .rposition(|run| run.state == RunState::Open);
            paged.read_top(open.map_or(1, |deepest| deepest + 1), cx);
        });
        versions.update(cx, |paged, cx| paged.read_top(1, cx));
    }

    pub(crate) fn more_runs(&mut self, cx: &mut Context<Self>) {
        let Some(runs) = self.history.runs.clone() else {
            return;
        };
        runs.update(cx, |paged, cx| {
            let held = paged.rows().len();
            paged.show(held..held + 1, cx);
        });
    }

    pub(crate) fn history_runs(&self) -> Vec<Run> {
        listed(&self.history.runs)
    }

    pub(crate) fn history_versions(&self) -> Vec<Version> {
        listed(&self.history.versions)
    }

    pub(crate) fn more_history(&self) -> bool {
        let goes_on = |paged: &Paged<Run>| paged.count() > paged.rows().len();
        self.history
            .runs
            .as_ref()
            .is_some_and(|runs| runs.read(goes_on))
    }

    pub(crate) fn show_history(&mut self, cx: &mut Context<Self>) {
        let opening = self.side != Side::History;
        self.show_side(Side::History, cx);
        if opening {
            self.history_moved(cx);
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

    fn reach_the_open_run(&mut self, cx: &mut Context<Self>) {
        let Some(run) = self.history.expanded else {
            return;
        };
        let loaded = self.history_runs().iter().any(|found| found.run == run);
        match loaded {
            true => self.read_run(run, cx),
            false => self.more_runs(cx),
        }
    }

    pub(crate) fn expand(&mut self, run: u64, cx: &mut Context<Self>) {
        let same = self.history.expanded == Some(run);
        self.history.expanded = (!same).then_some(run);
        cx.notify();
        if !same {
            self.read_run(run, cx);
        }
    }

    fn read_run(&mut self, run: u64, cx: &mut Context<Self>) {
        let runs = self.history_runs();
        let Some(found) = runs.iter().find(|found| found.run == run) else {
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
        let runs = self.history_runs();
        let key = (n, doc.sync.seq, frozen.len(), runs.len());
        if self.history.settled_for == Some(key) {
            return;
        }
        let versions = self.history_versions();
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
            view.history_moved(cx);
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
