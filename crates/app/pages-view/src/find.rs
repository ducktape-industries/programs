//! Find in the open page (Cmd/Ctrl+F) on the view SDK's find: the places each drawn block's field
//! and cells are, laid in page order and seen again as the doc's edits move them, and where landing
//! on one scrolls and closing focuses.
use view::find::{Find, Step, asks_to_find};
use view::prelude::*;
use view::wire::TextRange;
use view::{ElementId, Window};

use crate::block::{Kind, Shape};
use crate::doc::{Doc, Row, cell_id, field_id};
use crate::{Cx, Pages};

pub(crate) const FIELD: &str = "pages-find";

/// Where a found span lies: a block's own field, or a table's cell by its line and column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Place {
    Block(u64),
    Cell(u64, usize, usize),
}

impl Place {
    fn row(self) -> u64 {
        match self {
            Place::Block(row) | Place::Cell(row, _, _) => row,
        }
    }

    fn field(self) -> String {
        match self {
            Place::Block(row) => field_id(row),
            Place::Cell(row, line, column) => cell_id(row, line, column),
        }
    }
}

pub(crate) type PageFind = Find<Place>;

fn places(row: &Row) -> Vec<(Place, String)> {
    match &row.block.kind {
        Kind::Divider | Kind::Image { .. } | Kind::Embed { .. } => Vec::new(),
        kind if kind.is_table() => (row.cells.iter().enumerate())
            .flat_map(|(line, cells)| {
                (cells.iter().enumerate())
                    .map(move |(column, cell)| (Place::Cell(row.id, line, column), cell.text()))
            })
            .collect(),
        _ => vec![(Place::Block(row.id), row.field.text())],
    }
}

fn drawn<'a>(rows: &'a [Row], into: &mut Vec<&'a Row>) {
    for row in rows {
        into.push(row);
        let open = matches!(row.block.kind, Kind::Toggle { open: true });
        if open {
            drawn(&row.children, into);
        }
    }
}

fn lay(find: &mut PageFind, doc: &Doc) {
    let mut rows = Vec::new();
    drawn(&doc.rows, &mut rows);
    let laid: Vec<_> = (rows.into_iter())
        .flat_map(places)
        .map(|(place, text)| (place, find.spans(&text)))
        .collect();
    find.lay(laid);
}

impl Pages {
    pub(crate) fn learn_hosted(&self, cx: Cx) {
        let hosted = cx.host().hosted();
        cx.spawn(async move |view, cx| {
            let hosted = hosted.await;
            let _ = view.update(cx, |view, cx| {
                view.host_draws_found =
                    (hosted.as_ref()).is_some_and(|hosted| hosted.draws_found_marks());
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn find_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: Cx) {
        let opens = asks_to_find(window, &event.keystroke) & self.doc.is_some();
        if opens {
            self.find.get_or_insert_with(PageFind::default);
            window.focus(ElementId::Name(FIELD.into()));
            cx.notify();
        }
    }

    pub(crate) fn find_close(&mut self, window: &mut Window, cx: Cx) {
        let landed = (self.find.take()).and_then(|find| find.landed().map(|(place, _)| *place));
        match landed {
            Some(place) => {
                self.focus = Some(place.row());
                window.focus(ElementId::Name(place.field().into()));
            }
            None => window.focus("pages-paper"),
        }
        cx.notify();
    }

    pub(crate) fn find_changed(&mut self, cx: Cx) {
        let (Some(find), Some(doc)) = (self.find.as_mut(), self.doc.as_ref()) else {
            return;
        };
        if find.retyped() {
            lay(find, doc);
            self.find_step(true, cx);
        }
    }

    pub(crate) fn find_step(&mut self, forward: bool, cx: Cx) {
        let Some(find) = self.find.as_mut() else {
            return;
        };
        if let Step::Landed(place) = find.step(forward) {
            self.scroll_to_block(place.row());
        }
        cx.notify();
    }

    pub(crate) fn find_fresh(&mut self) {
        let Some(doc) = self.doc.as_mut() else {
            return;
        };
        let moved = doc.take_moved();
        let (Some(find), Some(doc)) = (self.find.as_mut(), self.doc.as_ref()) else {
            return;
        };
        if find.terms().is_empty() {
            return;
        }
        let seen: Option<Vec<_>> = match moved.shape {
            true => None,
            false => (moved.rows.iter())
                .map(|id| match places(doc.row(*id)?).as_slice() {
                    [(place @ Place::Block(_), text)] if find.knows(place) => {
                        Some((*place, text.clone()))
                    }
                    _ => None,
                })
                .collect(),
        };
        match seen {
            Some(seen) => {
                for (place, text) in seen {
                    let spans = find.spans(&text);
                    find.seen(&place, spans);
                }
            }
            None => lay(find, doc),
        }
    }

    pub(crate) fn find_said(&self) -> Option<String> {
        self.find.as_ref()?.said()
    }

    pub(crate) fn found_at(&self, place: Place) -> Vec<(TextRange, bool)> {
        let find = self.find.as_ref().filter(|_| self.host_draws_found);
        find.map_or_else(Vec::new, |find| find.found(&place))
    }

    pub(crate) fn found_on(&self, row: &Row) -> Vec<(Place, TextRange, bool)> {
        (places(row).into_iter())
            .flat_map(|(place, _)| {
                (self.found_at(place).into_iter())
                    .map(move |(range, current)| (place, range, current))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use view::prelude::*;
    use view::testing::TestAppContext;
    use view::wire::{Mark, Node};

    use super::FIELD;
    use crate::Pages;
    use crate::doc::{Doc, cell_id, field_id};
    use crate::sync::{Sync, Tree};

    fn page() -> pages::Page {
        pages::Page {
            id: 1,
            place: pages::Place::Shared,
            parent: None,
            by: 15,
            made: 0,
            seq: 0,
        }
    }

    fn tree() -> Tree {
        let block = |id, parent, kind, text: &str, pos| pages::PageBlock {
            id,
            parent,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 15,
        };
        let table = pages::Kind::Table {
            aligns: vec![String::new(); 2],
        };
        let sized = pages::Kind::SizedTable {
            aligns: vec![String::new(); 2],
            widths: vec![120, 80],
        };
        Tree::of(vec![
            block(pages::TITLE, None, pages::Kind::Title, "Notes", 1),
            block(5, None, pages::Kind::Paragraph, "the cat sat on the mat", 2),
            block(
                6,
                None,
                pages::Kind::Toggle { open: false },
                "a closed toggle",
                3,
            ),
            block(7, Some(6), pages::Kind::Paragraph, "a cat folded away", 1),
            block(
                8,
                None,
                pages::Kind::Paragraph,
                "one Cat, then another cat",
                4,
            ),
            block(9, None, table, "", 5),
            block(10, Some(9), pages::Kind::Row, "", 1),
            block(11, Some(10), pages::Kind::Cell, "Cat food", 1),
            block(12, Some(10), pages::Kind::Cell, "dog food", 2),
            block(13, None, sized, "", 6),
            block(14, Some(13), pages::Kind::Row, "", 1),
            block(15, Some(14), pages::Kind::Cell, "fish", 1),
            block(16, Some(14), pages::Kind::Cell, "a sized cat", 2),
        ])
    }

    fn opened() -> (TestAppContext, Entity<Pages>) {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity::Identity>>();
        host.never::<view::methods::Query<chat::Chat>>();
        host.never::<view::methods::Submit<pages::Pages>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1800., 1000.);
        cx.memo_checks(true);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, tree()), 100));
            cx.notify();
        });
        cx.run_until_parked();
        (cx, pages)
    }

    fn found(cx: &TestAppContext, field: &str) -> Vec<(u32, u32, bool)> {
        let Node::Field { marks, .. } = cx.node(field) else {
            panic!("{field} is a field");
        };
        (marks.iter())
            .filter_map(|mark| match mark.mark {
                Mark::Found { current } => Some((mark.range.start, mark.range.end, current)),
                _ => None,
            })
            .collect()
    }

    fn revealed(cx: &mut TestAppContext, pages: &Entity<Pages>) -> Option<u64> {
        cx.update(pages, |view, _, _| view.reveal.map(|(row, _)| row))
    }

    fn typed(cx: &mut TestAppContext, words: &str) {
        cx.simulate_focus(FIELD);
        cx.simulate_input(FIELD, words);
        cx.run_until_parked();
    }

    fn pressed(cx: &mut TestAppContext, keystroke: &str) {
        cx.simulate_field_key(FIELD, keystroke);
        cx.run_until_parked();
    }

    fn asked_in(cx: &mut TestAppContext, key: &str, keystroke: &str) {
        cx.simulate_focus(key);
        cx.simulate_key_down(key, keystroke);
        cx.run_until_parked();
    }

    #[test]
    fn ctrl_f_in_a_block_marks_every_drawn_match_and_enter_steps_through_them() {
        let (mut cx, pages) = opened();
        let (first, second, cell, sized) = (
            field_id(5),
            field_id(8),
            cell_id(9, 0, 0),
            cell_id(13, 0, 1),
        );
        assert!(cx.find(FIELD).is_none());
        asked_in(&mut cx, &first, "ctrl-f");
        assert!(
            cx.find(FIELD).is_some(),
            "Ctrl+F in a block opens the find bar"
        );
        typed(&mut cx, "CAT");
        assert_eq!(found(&cx, &first), [(4, 7, true)]);
        assert_eq!(found(&cx, &second), [(4, 7, false), (22, 25, false)]);
        assert_eq!(found(&cx, &cell), [(0, 3, false)]);
        assert!(found(&cx, &cell_id(9, 0, 1)).is_empty());
        assert_eq!(
            found(&cx, &sized),
            [(8, 11, false)],
            "a resized table's cell"
        );
        assert!(found(&cx, &field_id(6)).is_empty());
        assert!(
            cx.find(&field_id(7)).is_none(),
            "a closed toggle's block is not drawn"
        );
        assert!(cx.has_text("1 of 5"), "{:?}", cx.texts());
        assert_eq!(revealed(&mut cx, &pages), Some(5));
        pressed(&mut cx, "enter");
        assert_eq!(found(&cx, &first), [(4, 7, false)]);
        assert_eq!(found(&cx, &second), [(4, 7, true), (22, 25, false)]);
        assert!(cx.has_text("2 of 5"));
        assert_eq!(revealed(&mut cx, &pages), Some(8));
        pressed(&mut cx, "enter");
        pressed(&mut cx, "enter");
        assert_eq!(found(&cx, &cell), [(0, 3, true)]);
        assert_eq!(revealed(&mut cx, &pages), Some(9));
        pressed(&mut cx, "enter");
        assert_eq!(found(&cx, &sized), [(8, 11, true)]);
        assert!(cx.has_text("5 of 5"));
        assert_eq!(revealed(&mut cx, &pages), Some(13));
        pressed(&mut cx, "enter");
        assert_eq!(
            found(&cx, &first),
            [(4, 7, true)],
            "past the last it goes round"
        );
        pressed(&mut cx, "shift-enter");
        assert_eq!(found(&cx, &sized), [(8, 11, true)], "Shift+Enter goes back");
        pressed(&mut cx, "escape");
        assert!(cx.find(FIELD).is_none(), "Escape closes it");
        assert!(found(&cx, &first).is_empty());
        assert!(found(&cx, &second).is_empty());
        assert!(found(&cx, &cell).is_empty());
        assert!(found(&cx, &sized).is_empty());
    }

    #[test]
    fn cmd_f_on_a_mac_page_opens_it_and_words_no_block_holds_say_so() {
        let (mut cx, _) = opened();
        cx.simulate_command_keys(true);
        asked_in(&mut cx, "pages-paper", "cmd-f");
        assert!(
            cx.find(FIELD).is_some(),
            "Cmd+F on the page opens the find bar"
        );
        typed(&mut cx, "cat zebra");
        assert!(cx.has_text("No matches"), "{:?}", cx.texts());
        assert!(found(&cx, &field_id(5)).is_empty());
        typed(&mut cx, "cat sat");
        assert_eq!(found(&cx, &field_id(5)), [(4, 7, true), (8, 11, false)]);
        assert!(
            found(&cx, &field_id(8)).is_empty(),
            "a block holding only some words"
        );
        assert!(cx.has_text("1 of 2"));
    }

    #[test]
    fn on_a_mac_ctrl_f_stays_the_blocks_and_off_one_cmd_f_is_the_blocks() {
        let (mut cx, _) = opened();
        cx.simulate_command_keys(true);
        asked_in(&mut cx, &field_id(5), "ctrl-f");
        assert!(cx.find(FIELD).is_none(), "Ctrl+F moves the caret on a Mac");
        cx.simulate_command_keys(false);
        asked_in(&mut cx, &field_id(5), "cmd-f");
        assert!(
            cx.find(FIELD).is_none(),
            "off a Mac the command key is Ctrl"
        );
        asked_in(&mut cx, &field_id(5), "ctrl-f");
        assert!(cx.find(FIELD).is_some());
    }

    #[test]
    fn a_block_edited_while_the_find_is_open_moves_its_count_and_marks() {
        let (mut cx, _) = opened();
        asked_in(&mut cx, &field_id(5), "ctrl-f");
        typed(&mut cx, "cat");
        assert!(cx.has_text("1 of 5"), "{:?}", cx.texts());
        cx.simulate_focus(&field_id(8));
        cx.simulate_input(&field_id(8), "no more of that");
        cx.run_until_parked();
        assert!(cx.has_text("1 of 3"), "{:?}", cx.texts());
        assert!(found(&cx, &field_id(8)).is_empty());
        assert_eq!(found(&cx, &field_id(5)), [(4, 7, true)]);
    }

    #[test]
    fn an_older_host_is_sent_no_found_marks_and_find_still_steps() {
        let (mut cx, pages) = opened();
        cx.update(&pages, |view, _, cx| {
            view.host_draws_found = false;
            cx.notify();
        });
        cx.run_until_parked();
        let first = field_id(5);
        asked_in(&mut cx, &first, "ctrl-f");
        typed(&mut cx, "cat");
        assert!(cx.has_text("1 of 5"));
        assert!(found(&cx, &first).is_empty());
        pressed(&mut cx, "enter");
        assert_eq!(revealed(&mut cx, &pages), Some(8));
        assert!(found(&cx, &field_id(8)).is_empty());
    }
}
