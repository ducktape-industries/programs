//! What one ⌘Z brings back, pressed where the keyboard is: the newest thing this writer did,
//! whatever it was, with what somebody else wrote meanwhile left as it stands.
use pages::{BlockEdit, BlockId, Kind, Style};
use view::methods::ClipboardFiles;
use view::wire::Node;

use super::two_writers::{ADA, BO, Desk, Net, copied, put, settle};
use crate::hand::field_id;
use crate::linking::FIELD;
use crate::sync::Tree;

const PAPER: &str = "pages-paper";
const UNDO: &str = "pages-bar-undo";
const UNDO_DELETE: &str = "pages-table-undo-delete";
const ADD_COLUMN: &str = "pages-table-add-column";
const DELETE_ROW: &str = "pages-table-delete-row";
const DELETE_COLUMN: &str = "pages-table-delete-column";

type Line = (BlockId, Option<BlockId>, Kind, String, Vec<Style>);

fn lines_under(page: &Tree, parent: Option<BlockId>) -> Vec<Line> {
    let blocks = page.children(parent).iter().flat_map(|id| {
        let node = &page.nodes()[id];
        let styles = node.marks.iter().map(|mark| mark.style.clone()).collect();
        let own = (*id, parent, node.kind.clone(), node.text.clone(), styles);
        std::iter::once(own).chain(lines_under(page, Some(*id)))
    });
    blocks.collect()
}

fn page_of(net: &Net) -> Vec<Line> {
    lines_under(&net.tree(), None)
}

fn a_table<const N: usize>(
    table: BlockId,
    after: BlockId,
    lines: [[&str; 2]; N],
) -> Vec<BlockEdit> {
    let kind = Kind::Table {
        aligns: vec![String::new(); 2],
    };
    let mut blocks = vec![put(table, None, Some(after), kind, "")];
    for (at, words) in (0..).zip(lines) {
        let line = table + 10 * (at + 1);
        let above = (at > 0).then(|| line - 10);
        blocks.push(put(line, Some(table), above, Kind::Row, ""));
        blocks.push(put(line + 1, Some(line), None, Kind::Cell, words[0]));
        blocks.push(put(
            line + 2,
            Some(line),
            Some(line + 1),
            Kind::Cell,
            words[1],
        ));
    }
    blocks
}

fn a_table_between_two_lines() -> (Net, Desk) {
    let mut blocks = vec![
        put(5, None, None, Kind::Paragraph, "Before"),
        put(6, None, Some(5), Kind::Paragraph, "The order for Tuesday"),
    ];
    blocks.extend(a_table(100, 6, [["What", "When"], ["tea", "four"]]));
    blocks.push(put(7, None, Some(100), Kind::Paragraph, "After"));
    let net = Net::holding(blocks);
    let desk = Desk::of(&net, ADA);
    (net, desk)
}

fn a_line_over_a_table<const N: usize>(lines: [[&str; 2]; N]) -> (Net, Desk) {
    let mut blocks = vec![put(5, None, None, Kind::Paragraph, "one")];
    blocks.extend(a_table(100, 5, lines));
    let net = Net::holding(blocks);
    let mut ada = Desk::of(&net, ADA);
    ada.writes_in(5);
    ada.types(5, "one two");
    (net, ada)
}

fn a_week() -> (Net, Desk) {
    a_line_over_a_table([["When", "What"], ["Tuesday", "keys"], ["Friday", "van"]])
}

fn a_cell(id: BlockId, row: BlockId, after: Option<BlockId>, words: &str) -> BlockEdit {
    put(id, Some(row), after, Kind::Cell, words)
}

fn laid_as(kind: Kind) -> BlockEdit {
    BlockEdit::SetKind { block: 100, kind }
}

fn plain(columns: usize) -> Kind {
    let aligns = vec![String::new(); columns];
    Kind::Table { aligns }
}

fn sized(columns: usize) -> Kind {
    let (aligns, widths) = (vec![String::new(); columns], vec![1200; columns]);
    Kind::SizedTable { aligns, widths }
}

fn on(words: &[&str]) -> (Net, Desk) {
    let net = Net::of(words);
    let desk = Desk::of(&net, ADA);
    (net, desk)
}

impl Desk {
    pub(super) fn undoes(&mut self) {
        self.cx.simulate_undo();
        self.cx.run_until_parked();
    }

    pub(super) fn makes_again(&mut self) {
        self.cx.simulate_redo();
        self.cx.run_until_parked();
    }

    pub(super) fn writes_in(&mut self, block: BlockId) {
        self.cx.simulate_focus(&field_id(block));
        self.cx.run_until_parked();
    }

    fn asks(&mut self, cell: BlockId, ask: &str) {
        self.writes_in(cell);
        self.cx.simulate_click(ask);
        self.cx.run_until_parked();
    }

    fn passes_over_the_table(&mut self, net: &Net, why: &str) {
        self.hears();
        let mut stands = page_of(net);
        self.writes_in(5);
        self.undoes();
        assert_eq!(stands[0].3, "one two", "{why}");
        stands[0].3 = "one".into();
        assert_eq!(page_of(net), stands, "{why}");
        self.stands_as(net);
    }

    fn deletes(&mut self, first: BlockId, more: usize) {
        self.writes_in(first);
        self.presses(first, "escape");
        for _ in 0..more {
            self.cx.simulate_key_down(PAPER, "shift-down");
            self.cx.run_until_parked();
        }
        self.cx.simulate_key_down(PAPER, "backspace");
        self.cx.run_until_parked();
    }

    pub(super) fn pastes(&mut self, block: BlockId, at: usize, text: &'static str) {
        (self.cx.host()).handle::<ClipboardFiles>(move |_| Ok(copied(text)));
        self.presses_at(block, at, "ctrl-v");
    }

    pub(super) fn chosen(&self) -> Vec<BlockId> {
        self.pages
            .read(|view| view.open_page.selected.ids().to_vec())
    }
}

#[test]
fn a_paragraph_and_a_table_deleted_together_come_back_at_one_press() {
    let (net, mut ada) = a_table_between_two_lines();
    let stood = page_of(&net);
    ada.deletes(6, 1);
    let left: Vec<BlockId> = page_of(&net).iter().map(|line| line.0).collect();
    assert_eq!(left, [5, 7]);
    ada.undoes();
    assert_eq!(page_of(&net), stood);
    assert_eq!(ada.chosen(), [6, 100]);
    ada.stands_as(&net);
    ada.makes_again();
    let left: Vec<BlockId> = page_of(&net).iter().map(|line| line.0).collect();
    assert_eq!(left, [5, 7]);
    ada.undoes();
    assert_eq!(page_of(&net), stood);
}

#[test]
fn deleted_blocks_come_back_beside_what_somebody_else_wrote_meanwhile() {
    let (net, mut ada) = a_table_between_two_lines();
    ada.deletes(6, 1);
    net.writes(5, 6, " noon");
    net.edits(BO, vec![put(30, None, Some(5), Kind::Paragraph, "Bo's")]);
    ada.hears();
    ada.undoes();
    let order: Vec<BlockId> = page_of(&net).iter().map(|line| line.0).collect();
    let tops = order
        .into_iter()
        .filter(|id| [5, 6, 7, 30, 100].contains(id));
    assert_eq!(tops.collect::<Vec<_>>(), [5, 6, 100, 30, 7]);
    assert_eq!(net.tree().nodes()[&5].text, "Before noon");
    ada.stands_as(&net);
}

#[test]
fn typing_and_a_deletion_are_taken_back_in_the_order_they_were_done() {
    let (net, mut ada) = on(&["one", "two"]);
    ada.writes_in(5);
    ada.types(5, "one more");
    ada.deletes(6, 0);
    assert_eq!(net.words(), ["one more"]);
    ada.writes_in(5);
    ada.undoes();
    assert_eq!(net.words(), ["one more", "two"]);
    ada.undoes();
    assert_eq!(net.words(), ["one", "two"]);
    ada.undoes();
    assert_eq!(net.words(), ["one", "two"]);
    ada.makes_again();
    assert_eq!(net.words(), ["one more", "two"]);
    ada.makes_again();
    assert_eq!(net.words(), ["one more"]);
    ada.stands_as(&net);
}

#[test]
fn words_cut_by_enter_stand_once_when_it_is_taken_back_from_the_block_above() {
    let (net, mut ada) = on(&["call the van"]);
    ada.writes_in(5);
    ada.presses_at(5, 5, "enter");
    assert_eq!(net.words(), ["call ", "the van"]);
    ada.writes_in(5);
    ada.undoes();
    assert_eq!(net.words(), ["call the van"]);
    ada.stands_as(&net);
    ada.makes_again();
    assert_eq!(net.words(), ["call ", "the van"]);
    ada.stands_as(&net);
}

#[test]
fn two_blocks_joined_by_backspace_part_again_as_the_blocks_they_were() {
    let (net, mut ada) = on(&["one ", "two"]);
    let stood = page_of(&net);
    ada.writes_in(6);
    ada.presses_at(6, 0, "backspace");
    assert_eq!(net.words(), ["one two"]);
    assert_eq!(ada.writes_between(), ("one ".into(), "two".into()));
    ada.undoes();
    assert_eq!(page_of(&net), stood);
    assert_eq!(ada.types_in(), Some(field_id(6).as_str()));
    ada.stands_as(&net);
}

#[test]
fn what_somebody_else_wrote_in_joined_words_stays_when_they_part() {
    let (net, mut ada) = on(&["one ", "two"]);
    ada.writes_in(6);
    ada.presses_at(6, 0, "backspace");
    net.writes(5, 7, " Bo");
    ada.hears();
    ada.undoes();
    assert_eq!(net.words(), ["one ", "two Bo"]);
    ada.stands_as(&net);
}

#[test]
fn what_somebody_else_took_out_meanwhile_stays_out_and_an_older_step_goes_back() {
    let does: [fn(&mut Desk); 4] = [
        |ada| ada.deletes(8, 0),
        |ada| ada.types(7, "in "),
        |ada| ada.presses_at(7, 3, "enter"),
        |ada| ada.presses_at(8, 0, "backspace"),
    ];
    for (at, act) in does.into_iter().enumerate() {
        let net = Net::holding(vec![
            put(5, None, None, Kind::Paragraph, "one"),
            put(6, None, Some(5), Kind::Toggle { open: true }, "more"),
            put(7, Some(6), None, Kind::Paragraph, "in it"),
            put(8, Some(6), Some(7), Kind::Paragraph, "last"),
        ]);
        let mut ada = Desk::of(&net, ADA);
        ada.writes_in(5);
        ada.types(5, "one two");
        ada.writes_in(7 + BlockId::from(at == 3));
        act(&mut ada);
        assert_ne!(net.words(), ["one two", "more", "in it", "last"], "{at}");
        net.edits(BO, vec![BlockEdit::Remove { block: 6 }]);
        ada.hears();
        ada.writes_in(5);
        ada.undoes();
        assert_eq!(net.words(), ["one"], "{at}");
        ada.stands_as(&net);
    }
}

#[test]
fn words_cut_from_a_line_somebody_else_took_out_stay_as_they_were_typed() {
    let (net, mut ada) = on(&["call the van"]);
    ada.writes_in(5);
    ada.presses_at(5, 5, "enter");
    net.edits(BO, vec![BlockEdit::Remove { block: 5 }]);
    ada.hears();
    ada.undoes();
    assert_eq!(net.words(), ["the van"]);
    ada.stands_as(&net);
}

#[test]
fn a_row_or_a_column_stays_out_of_a_table_somebody_laid_anew_meanwhile() {
    let remove = |block| BlockEdit::Remove { block };
    let cases = [
        (
            "a column went",
            DELETE_ROW,
            vec![remove(111), remove(131), laid_as(plain(1))],
        ),
        (
            "a column came",
            DELETE_ROW,
            vec![
                a_cell(113, 110, Some(111), "Who"),
                a_cell(133, 130, Some(131), "Bo"),
                laid_as(plain(3)),
            ],
        ),
        (
            "a row came",
            DELETE_COLUMN,
            vec![
                put(140, Some(100), Some(130), Kind::Row, ""),
                a_cell(142, 140, None, "boxes"),
            ],
        ),
        ("it was sized", DELETE_COLUMN, vec![laid_as(sized(1))]),
    ];
    for (why, ask, edits) in cases {
        let (net, mut ada) = a_week();
        ada.asks(121, ask);
        assert!(ada.cx.find(UNDO_DELETE).is_some(), "{why}");
        net.edits(BO, edits);
        ada.hears();
        ada.writes_in(112);
        assert!(ada.cx.find(ask).is_some(), "{why}");
        assert!(ada.cx.find(UNDO_DELETE).is_none(), "{why}");
        ada.passes_over_the_table(&net, why);
    }
}

#[test]
fn a_column_or_a_line_somebody_wrote_in_stays_as_they_left_it() {
    let (net, mut ada) = a_week();
    ada.asks(111, ADD_COLUMN);
    let added = net.tree().children(Some(120))[1];
    net.writes(added, 0, "Bo");
    ada.passes_over_the_table(&net, "a cell of the added column");

    let (net, mut ada) = a_line_over_a_table([["", ""]]);
    ada.asks(111, DELETE_ROW);
    assert_eq!(net.words(), ["one two", ""]);
    net.writes(100, 0, "Bo");
    ada.passes_over_the_table(&net, "the line an empty table left");
}

#[test]
fn a_row_comes_back_beside_a_row_somebody_added_and_the_widths_they_gave() {
    let (net, mut ada) = a_week();
    ada.asks(121, DELETE_ROW);
    let edits = vec![
        put(140, Some(100), Some(130), Kind::Row, ""),
        a_cell(141, 140, None, "Sunday"),
        a_cell(142, 140, Some(141), "boxes"),
        laid_as(sized(2)),
    ];
    net.edits(BO, edits);
    ada.hears();
    ada.asks(112, UNDO_DELETE);
    let page = net.tree();
    assert_eq!(page.children(Some(100)), [110, 120, 130, 140]);
    assert_eq!(page.children(Some(120)), [121, 122]);
    assert_eq!(page.nodes()[&121].text, "Tuesday");
    assert_eq!(page.nodes()[&100].kind, sized(2));
    ada.stands_as(&net);
}

#[test]
fn a_mark_is_taken_off_before_the_words_typed_ahead_of_it() {
    let (net, mut ada) = on(&["the"]);
    ada.writes_in(5);
    ada.types(5, "the van");
    ada.chooses(5, 4..7);
    ada.presses(5, "ctrl-b");
    let styles = |net: &Net| page_of(net)[0].4.clone();
    assert_eq!(styles(&net), [Style::Strong]);
    ada.undoes();
    assert_eq!(styles(&net), []);
    assert_eq!(net.words(), ["the van"]);
    ada.undoes();
    assert_eq!(net.words(), ["the"]);
    ada.stands_as(&net);
}

#[test]
fn a_line_that_became_a_list_goes_back_to_the_letters_typed() {
    let (net, mut ada) = on(&[""]);
    ada.writes_in(5);
    ada.types(5, "-");
    ada.types(5, "- ");
    assert_eq!(page_of(&net)[0].2, Kind::Bullet { indent: 0 });
    ada.undoes();
    assert_eq!(page_of(&net)[0].2, Kind::Paragraph);
    assert_eq!(net.words(), ["- "]);
    ada.types(5, "- a");
    assert_eq!(page_of(&net)[0].2, Kind::Paragraph);
    ada.stands_as(&net);
}

#[test]
fn the_letters_a_list_was_made_of_go_too_and_come_again_as_they_went() {
    let (net, mut ada) = on(&[""]);
    let stands = |net: &Net| (page_of(net)[0].2.clone(), page_of(net)[0].3.clone());
    ada.writes_in(5);
    ada.types(5, "-");
    ada.types(5, "- ");
    ada.undoes();
    ada.undoes();
    assert_eq!(stands(&net), (Kind::Paragraph, String::new()));
    ada.makes_again();
    assert_eq!(stands(&net), (Kind::Paragraph, "- ".to_owned()));
    ada.makes_again();
    assert_eq!(stands(&net), (Kind::Bullet { indent: 0 }, String::new()));
    ada.stands_as(&net);
}

#[test]
fn words_rubbed_out_again_go_back_and_come_again_one_by_one() {
    let (net, mut ada) = on(&["one"]);
    ada.writes_in(5);
    ada.types(5, "one two");
    ada.types(5, "one");
    for words in ["one two", "one"] {
        ada.undoes();
        assert_eq!(net.words(), [words]);
    }
    for words in ["one two", "one", "one"] {
        ada.makes_again();
        assert_eq!(net.words(), [words]);
    }
    ada.undoes();
    assert_eq!(net.words(), ["one two"]);
    ada.stands_as(&net);
}

#[test]
fn letters_rubbed_off_a_word_come_back_once_however_its_field_parts_the_word() {
    let (net, mut ada) = on(&["", "two"]);
    ada.writes_in(5);
    ada.types(5, "가나");
    ada.puts_the_caret(5, "가나".len());
    ada.types(5, "가나다");
    ada.types(5, "가나");
    ada.undoes();
    assert_eq!(net.words(), ["가나다", "two"]);
    ada.undoes();
    assert_eq!(net.words(), ["", "two"]);
    ada.makes_again();
    ada.makes_again();
    assert_eq!(net.words(), ["가나", "two"]);
    ada.deletes(6, 0);
    for words in ["가나", "가나다", ""] {
        ada.undoes();
        assert_eq!(net.words(), [words, "two"]);
    }
    ada.stands_as(&net);
}

#[test]
fn a_word_its_field_parted_is_taken_back_in_the_same_parts_by_the_page() {
    let (net, mut ada) = on(&["", "two"]);
    ada.writes_in(5);
    ada.types(5, "hel");
    ada.puts_the_caret(5, 3);
    ada.types(5, "hello ");
    ada.types(5, "hello world");
    ada.undoes();
    assert_eq!(net.words(), ["hel", "two"]);
    ada.makes_again();
    assert_eq!(net.words(), ["hello world", "two"]);
    ada.deletes(6, 0);
    for words in ["hello world", "hello ", "hel", ""] {
        ada.undoes();
        assert_eq!(net.words(), [words, "two"]);
    }
    ada.stands_as(&net);
}

#[test]
fn words_typed_again_above_a_split_come_and_go_without_the_block_it_made() {
    let (net, mut ada) = on(&["call the van"]);
    ada.writes_in(5);
    ada.presses_at(5, 5, "enter");
    ada.writes_in(5);
    ada.types(5, "call the van");
    ada.undoes();
    assert_eq!(net.words(), ["call ", "the van"]);
    ada.makes_again();
    assert_eq!(net.words(), ["call the van", "the van"]);
    ada.undoes();
    ada.undoes();
    assert_eq!(net.words(), ["call the van"]);
    ada.stands_as(&net);
}

#[test]
fn words_set_below_a_divider_stay_when_a_later_letter_is_taken_back() {
    let net = Net::of(&["one", "two"]);
    let mut desks = Desk::both(&net);
    desks[0].holds();
    desks[0].types(5, "one more");
    let divider = BlockEdit::SetKind {
        block: 5,
        kind: Kind::Divider,
    };
    net.edits(BO, vec![divider]);
    settle(&net, &mut desks);
    let [ada, _] = &mut desks;
    ada.writes_in(6);
    ada.types(6, "two!");
    ada.undoes();
    assert_eq!(net.words(), ["", "one more", "two"]);
    ada.stands_as(&net);
}

#[test]
fn the_page_answers_every_key_it_takes_from_a_field_and_no_other() {
    let (net, mut ada) = on(&["one", "two"]);
    let paper = ada.cx.interactivity(PAPER);
    assert_eq!(paper.consumes_keys, crate::undo::keys());
    ada.deletes(6, 0);
    ada.cx.simulate_focus(PAPER);
    for keys in ["cmd-z", "ctrl-z"] {
        ada.cx.simulate_key_down(PAPER, keys);
        ada.cx.run_until_parked();
        assert_eq!(net.words(), ["one", "two"], "{keys}");
        ada.cx.simulate_key_down(PAPER, "cmd-y");
        ada.cx.run_until_parked();
        assert_eq!(net.words(), ["one", "two"], "{keys}");
        ada.cx.simulate_key_down(PAPER, "ctrl-y");
        ada.cx.run_until_parked();
        assert_eq!(net.words(), ["one"], "{keys}");
    }
}

#[test]
fn several_lines_pasted_go_at_one_press() {
    let (net, mut ada) = on(&["one ", "two"]);
    let stood = page_of(&net);
    ada.writes_in(5);
    ada.pastes(5, 4, "a\n\nb\n\nc");
    assert_eq!(net.words(), ["one a", "b", "c", "two"]);
    ada.undoes();
    assert_eq!(page_of(&net), stood);
    ada.makes_again();
    assert_eq!(net.words(), ["one a", "b", "c", "two"]);
    ada.stands_as(&net);
}

#[test]
fn a_line_break_pasted_in_a_cell_does_not_come_back_with_an_undo() {
    let (net, mut ada) = a_table_between_two_lines();
    let stood = page_of(&net);
    let cell = 121;
    ada.writes_in(cell);
    ada.types(cell, "tea\ncake");
    assert_eq!(net.tree().nodes()[&cell].text, "tea cake");
    ada.undoes();
    assert_eq!(page_of(&net), stood);
    ada.stands_as(&net);
}

#[test]
fn a_field_takes_back_its_own_words_and_leaves_what_somebody_wrote_in_it() {
    let (net, mut ada) = on(&["one two"]);
    ada.writes_in(5);
    ada.types(5, "one two three");
    net.writes(5, 0, "Bo ");
    ada.hears();
    ada.undoes();
    assert_eq!(net.words(), ["Bo one two"]);
    ada.makes_again();
    assert_eq!(net.words(), ["Bo one two three"]);
    ada.stands_as(&net);
}

#[test]
fn typing_after_an_undo_leaves_nothing_to_make_again() {
    let (net, mut ada) = on(&["one", "two"]);
    ada.deletes(6, 0);
    ada.undoes();
    ada.writes_in(5);
    ada.types(5, "one!");
    ada.makes_again();
    assert_eq!(net.words(), ["one!", "two"]);
    ada.stands_as(&net);
}

#[test]
fn two_writers_take_back_their_own_and_both_screens_show_the_page() {
    let net = Net::of(&["one", "two", "three"]);
    let mut desks = Desk::both(&net);
    let [ada, bo] = &mut desks;
    ada.deletes(6, 0);
    bo.hears();
    bo.writes_in(7);
    bo.types(7, "three!");
    ada.hears();
    ada.undoes();
    bo.hears();
    bo.undoes();
    settle(&net, &mut desks);
    assert_eq!(net.words(), ["one", "two", "three"]);
}

#[test]
fn an_undo_in_an_address_or_a_comment_leaves_the_page_as_it_is() {
    let (net, mut ada) = on(&["one", "two"]);
    ada.deletes(6, 0);
    ada.writes_in(5);
    ada.chooses(5, 0..3);
    ada.presses(5, "ctrl-k");
    ada.cx.simulate_focus(FIELD);
    ada.undoes();
    assert_eq!(net.words(), ["one"]);
    ada.cx
        .update(&ada.pages, |view, _, cx| view.open_comments(5, cx));
    ada.cx.run_until_parked();
    let comments = ada.cx.interactivity("pages-bubble-5");
    assert_eq!(comments.consumes_keys, crate::undo::keys());
}

fn under_a_finger(words: &[&str]) -> (Net, Desk) {
    let (net, mut ada) = on(words);
    ada.cx.simulate_touch(true);
    ada.cx.simulate_resize(390., 844.);
    ada.cx.run_until_parked();
    (net, ada)
}

#[test]
fn under_a_finger_the_bar_takes_back_a_list_and_the_keyboard_stays_in_the_line() {
    let (net, mut ada) = under_a_finger(&["one", "two"]);
    let kinds = |net: &Net| Vec::from_iter(page_of(net).into_iter().map(|line| line.2));
    ada.writes_in(5);
    for (pressed, first) in [
        ("pages-bar-list", Kind::Bullet { indent: 0 }),
        (UNDO, Kind::Paragraph),
    ] {
        ada.cx.simulate_press(pressed);
        ada.cx.run_until_parked();
        assert_eq!(kinds(&net), [first, Kind::Paragraph]);
        let types_in = ada.cx.focused().and_then(Node::key);
        assert_eq!(types_in, Some(&*field_id(5)), "after {pressed}");
    }
    ada.stands_as(&net);
}

#[test]
fn under_a_finger_the_bar_takes_back_a_list_and_raises_no_keyboard_that_was_put_away() {
    let (net, mut ada) = under_a_finger(&["one", "two"]);
    ada.writes_in(5);
    ada.cx.simulate_press("pages-bar-list");
    ada.cx.run_until_parked();
    ada.cx.simulate_mouse_down(PAPER, Default::default());
    ada.cx.simulate_mouse_up(PAPER, Default::default());
    ada.cx.run_until_parked();
    ada.cx.simulate_press(UNDO);
    ada.cx.run_until_parked();
    assert_eq!(page_of(&net)[0].2, Kind::Paragraph);
    let types_in = ada.cx.focused().and_then(Node::key);
    assert_ne!(types_in, Some(&*field_id(5)));
}

#[test]
fn under_a_finger_the_bar_takes_back_a_word_and_a_deleted_block() {
    let (net, mut ada) = under_a_finger(&["one", "two"]);
    ada.writes_in(5);
    let rests = |ada: &Desk| ada.cx.interactivity(UNDO).aria.disabled;
    assert_eq!(rests(&ada), Some(true));
    ada.types(5, "one more");
    ada.presses_at(6, 0, "backspace");
    assert_eq!(net.words(), ["one moretwo"]);
    for left in [vec!["one more", "two"], vec!["one", "two"]] {
        assert_ne!(rests(&ada), Some(true));
        ada.cx.simulate_press(UNDO);
        ada.cx.run_until_parked();
        assert_eq!(net.words(), left);
        ada.stands_as(&net);
    }
    assert_eq!(rests(&ada), Some(true));
}
