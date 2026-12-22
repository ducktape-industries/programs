//! The faces a drawn block's lane carries: who wrote it, on the first block of each run one person
//! wrote, who else changed it since the last version, and who commented on it.
use std::collections::BTreeMap;

use pages_contract::BlockId;

use crate::discussion::Commenters;
use crate::sync::Tree;

/// One block's faces: who wrote it, who else changed it since the version, who else commented.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Byline {
    pub(crate) author: u64,
    pub(crate) changer: Option<u64>,
    pub(crate) commenters: Vec<u64>,
}

pub(crate) fn bylines(
    drawn: &[BlockId],
    heard: &Tree,
    changed: &BTreeMap<BlockId, Option<u64>>,
    commented: &BTreeMap<BlockId, Commenters>,
) -> BTreeMap<BlockId, Byline> {
    let mut found = BTreeMap::new();
    let mut last_author = None;
    for block in drawn {
        let Some(author) = heard.nodes.get(block).and_then(|node| node.by) else {
            continue;
        };
        let changer = (changed.get(block).copied().flatten()).filter(|by| *by != author);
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
        let mut heard = tree(&[
            (1, 15),
            (2, 15),
            (3, 17),
            (4, 17),
            (5, 17),
            (6, 15),
            (7, 15),
        ]);
        heard.nodes.entry(7).and_modify(|node| node.by = None);
        let changed = [(2, Some(18)), (4, Some(17)), (5, None)].into();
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
