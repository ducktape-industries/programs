//! The faces a drawn block's lane carries: who wrote it, on the first block of each run one person
//! wrote, who else changed it since the last version, and who commented on it.
use std::collections::BTreeMap;
use std::rc::Rc;

use pages_contract::BlockId;

use crate::Pages;
use crate::discussion::Commenters;
use crate::history::Changed;
use crate::page_lines::Laid;
use crate::sync::Tree;

/// One block's faces: who wrote it, who else changed it since the version, who else commented.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Byline {
    pub(crate) author: u64,
    pub(crate) changer: Option<u64>,
    pub(crate) commenters: Vec<u64>,
}

/// The page's bylines and what they were told from: they stand until any of that moves.
#[derive(Default)]
pub(crate) struct Bylines {
    of: Option<Of>,
    told: Rc<BTreeMap<BlockId, Byline>>,
}

struct Of {
    laid: Rc<Laid>,
    came: Rc<()>,
    changed: Rc<Changed>,
    commenters: BTreeMap<BlockId, Commenters>,
}

impl Of {
    /// Who commented on each block, where it is known: a block asked about tells nothing yet.
    fn commented(&self) -> impl Iterator<Item = (&BlockId, &Vec<u64>)> {
        let known = self
            .commenters
            .iter()
            .map(|(block, known)| (block, &known.by));
        known.filter(|(_, by)| !by.is_empty())
    }

    fn is_as(&self, now: &Of) -> bool {
        Rc::ptr_eq(&self.laid, &now.laid)
            & Rc::ptr_eq(&self.came, &now.came)
            & Rc::ptr_eq(&self.changed, &now.changed)
            & self.commented().eq(now.commented())
    }
}

impl Bylines {
    pub(crate) fn told(&self) -> &Rc<BTreeMap<BlockId, Byline>> {
        &self.told
    }
}

impl Pages {
    pub(crate) fn settle_bylines(&mut self) {
        let Some(doc) = &self.doc else {
            return;
        };
        let now = Of {
            laid: doc.laid(),
            came: Rc::clone(doc.sync.heard.came()),
            changed: Rc::clone(&self.open_page.history.changed),
            commenters: self.open_page.talk.commenters.clone(),
        };
        let held = &mut self.open_page.bylines;
        if held.of.as_ref().is_some_and(|of| of.is_as(&now)) {
            return;
        }
        let told = bylines(&doc.order(), &doc.sync.heard, &now.changed, &now.commenters);
        held.of = Some(now);
        if *held.told != told {
            held.told = Rc::new(told);
        }
    }
}

fn bylines(
    drawn: &[BlockId],
    heard: &Tree,
    changed: &Changed,
    commented: &BTreeMap<BlockId, Commenters>,
) -> BTreeMap<BlockId, Byline> {
    let mut found = BTreeMap::new();
    let mut last_author = None;
    for block in drawn {
        let Some(author) = heard.nodes().get(block).and_then(|node| node.by) else {
            continue;
        };
        let changer = changed.get(block).copied().filter(|by| *by != author);
        let commenters: Vec<u64> = (commented.get(block).into_iter())
            .flat_map(|commented| commented.by.iter().copied())
            .filter(|by| *by != author)
            .collect();
        let starts_a_run = last_author != Some(author);
        last_author = Some(author);
        let shown = starts_a_run | changer.is_some() | !commenters.is_empty();
        if shown {
            let byline = Byline {
                author,
                changer,
                commenters,
            };
            found.insert(*block, byline);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::Node;

    fn tree(written: &[(BlockId, u64)]) -> Tree {
        let blocks = written
            .iter()
            .enumerate()
            .map(|(at, (id, by))| pages::PageBlock {
                id: *id,
                parent: None,
                pos: vec![at as u8 + 1],
                kind: pages::Kind::Paragraph,
                text: format!("words {id}"),
                marks: Vec::new(),
                checked: false,
                rev: 1,
                by: *by,
            });
        Tree::of(blocks.collect())
    }

    fn byline(author: u64, changer: Option<u64>, commenters: &[u64]) -> Byline {
        Byline {
            author,
            changer,
            commenters: commenters.to_vec(),
        }
    }

    #[test]
    fn each_run_one_person_wrote_shows_its_author_once_and_a_change_or_a_comment_by_another_shows_its_block()
     {
        let by_someone = tree(&[
            (1, 15),
            (2, 15),
            (3, 17),
            (4, 17),
            (5, 17),
            (6, 15),
            (7, 15),
        ]);
        let nodes = by_someone.nodes().iter().map(|(id, node)| {
            let by = node.by.filter(|_| *id != 7);
            let node = Node::clone(node);
            (*id, Node { by, ..node })
        });
        let heard: Tree = nodes.collect();
        let changed = [(2, 18), (4, 17)].into();
        let commented = [(
            5,
            Commenters {
                asked: 3,
                by: vec![19, 17, 15],
            },
        )]
        .into();
        let drawn = [1, 2, 3, 4, 5, 6, 7];
        let found = bylines(&drawn, &heard, &changed, &commented);
        let expected = [
            (1, byline(15, None, &[])),
            (2, byline(15, Some(18), &[])),
            (3, byline(17, None, &[])),
            (5, byline(17, None, &[19, 15])),
            (6, byline(15, None, &[])),
        ];
        assert_eq!(found, BTreeMap::from(expected));
    }

    #[test]
    fn a_run_follows_the_blocks_as_drawn_not_as_stored() {
        let heard = tree(&[(1, 15), (2, 17), (3, 15)]);
        let none = BTreeMap::new();
        let found = bylines(&[1, 3], &heard, &none, &BTreeMap::new());
        assert_eq!(found, BTreeMap::from([(1, byline(15, None, &[]))]));
    }
}
