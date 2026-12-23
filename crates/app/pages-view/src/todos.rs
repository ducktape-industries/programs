//! Where a to-do goes that is ticked: to the end of its run with the deeper blocks under it, and
//! back above the finished ones once it is not done.
use std::ops::Range;

use pages_contract::BlockId;

use crate::block::{Kind, Shape};
use crate::doc::Row;

fn is_todo(row: &Row) -> bool {
    matches!(row.block.kind, Kind::Todo { .. })
}

fn is_under(row: &Row, indent: u8) -> bool {
    let kind = &row.block.kind;
    kind.is_list() && kind.indent() > indent
}

fn is_beside(row: &Row, indent: u8) -> bool {
    is_todo(row) && row.block.kind.indent() == indent
}

pub(crate) fn held(rows: &[Row], at: usize) -> Range<usize> {
    let indent = rows[at].block.kind.indent();
    let under = rows[at + 1..].iter();
    at..at + 1 + under.take_while(|row| is_under(row, indent)).count()
}

pub(crate) fn sinks(rows: &[Row], held: &Range<usize>) -> usize {
    let indent = rows[held.start].block.kind.indent();
    let after = rows[held.end..].iter();
    let in_run = |row: &&Row| is_beside(row, indent) || is_under(row, indent);
    held.end + after.take_while(in_run).count()
}

pub(crate) fn rises(rows: &[Row], held: &Range<usize>, stood_before: Option<BlockId>) -> usize {
    let indent = rows[held.start].block.kind.indent();
    let above = rows[..held.start].iter().rev();
    let in_run = |row: &&Row| is_beside(row, indent) || is_under(row, indent);
    let start = held.start - above.take_while(in_run).count();
    let beside = |at: &usize| is_beside(&rows[*at], indent);
    let mut its_place = (start..held.start).filter(beside);
    let own = its_place.clone().find(|at| {
        let row = &rows[*at];
        Some(row.id) == stood_before && !row.block.checked
    });
    own.or_else(|| its_place.find(|at| rows[*at].block.checked))
        .unwrap_or(held.start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Doc;
    use crate::sync::{Sync, Tree};

    const TODO: Kind = Kind::Todo { indent: 0 };
    const DEEPER: Kind = Kind::Todo { indent: 1 };
    const NOTE: Kind = Kind::Bullet { indent: 1 };

    fn doc(kinds: &[(BlockId, Kind)]) -> Doc {
        let title = (pages::TITLE, Kind::Title);
        let blocks = std::iter::once(title).chain(kinds.iter().cloned());
        let blocks = blocks.enumerate().map(|(at, (id, kind))| pages::PageBlock {
            id,
            parent: None,
            pos: vec![at as u8 + 1],
            kind,
            text: format!("words {id}"),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 15,
        });
        let page = pages::Page {
            id: 1,
            place: pages::Place::Shared,
            parent: None,
            by: 15,
            made: 0,
            seq: 0,
        };
        Doc::of(page, Sync::of(1, 0, Tree::of(blocks.collect())), 100)
    }

    fn order(doc: &Doc) -> Vec<BlockId> {
        doc.rows.iter().skip(1).map(|row| row.id).collect()
    }

    #[test]
    fn a_ticked_todo_goes_to_its_runs_end_and_back_where_it_stood_when_it_is_not_done() {
        let mut doc = doc(&[(2, TODO), (3, TODO), (4, TODO), (5, Kind::Paragraph)]);
        assert_eq!(doc.check(2), Some(true));
        assert_eq!(order(&doc), [3, 4, 2, 5], "it stops at the run's end");
        assert_eq!(doc.check(4), Some(true));
        assert_eq!(order(&doc), [3, 2, 4, 5]);
        assert_eq!(doc.check(2), Some(false));
        assert_eq!(
            order(&doc),
            [2, 3, 4, 5],
            "3, which it stood before, is open"
        );
    }

    #[test]
    fn one_whose_neighbour_is_done_too_goes_back_above_the_finished_ones() {
        let mut doc = doc(&[(2, TODO), (3, TODO), (4, TODO)]);
        doc.check(2);
        doc.check(3);
        assert_eq!(order(&doc), [4, 2, 3]);
        doc.check(2);
        assert_eq!(order(&doc), [4, 2, 3]);
        doc.check(3);
        assert_eq!(order(&doc), [3, 4, 2], "4, which it stood before, is open");
    }

    #[test]
    fn the_deeper_blocks_under_a_todo_go_with_it_and_a_deeper_one_stays_under_its_own() {
        let mut doc = doc(&[(2, TODO), (3, DEEPER), (4, NOTE), (5, DEEPER), (6, TODO)]);
        doc.check(3);
        assert_eq!(
            order(&doc),
            [2, 3, 4, 5, 6],
            "a bullet beside it ends its run"
        );
        doc.check(2);
        assert_eq!(order(&doc), [6, 2, 3, 4, 5]);
        doc.check(2);
        assert_eq!(order(&doc), [2, 3, 4, 5, 6]);
    }

    #[test]
    fn a_tick_sends_its_check_and_one_move_however_long_the_run_is() {
        let kinds: Vec<(BlockId, Kind)> = (2..60).map(|id| (id, TODO)).collect();
        let mut doc = doc(&kinds);
        doc.check(2);
        let sent = doc.send(1).expect("the tick is sent");
        assert_eq!(
            sent,
            [
                pages::BlockEdit::Move {
                    block: 2,
                    parent: None,
                    after: Some(59),
                },
                pages::BlockEdit::SetChecked {
                    block: 2,
                    checked: true,
                },
            ]
        );
    }

    #[test]
    fn nothing_but_a_todo_is_ticked_and_a_run_ends_at_the_first_block_that_is_not_in_it() {
        let mut doc = doc(&[
            (2, Kind::Paragraph),
            (3, TODO),
            (4, NOTE),
            (5, Kind::Bullet { indent: 0 }),
            (6, TODO),
        ]);
        assert_eq!(doc.check(2), None);
        assert_eq!(doc.check(3), Some(true));
        assert_eq!(order(&doc), [2, 3, 4, 5, 6]);
    }
}
