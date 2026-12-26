//! What one ⌘Z brings back, pressed where the keyboard is: the newest thing this writer did,
//! whatever it was, with what somebody else wrote meanwhile left as it stands.
use pages::{BlockEdit, BlockId, Kind, Style};
use view::methods::ClipboardRead;

use super::two_writers::{ADA, BO, Desk, Net, put, settle};
use crate::hand::field_id;
use crate::linking::FIELD;
use crate::sync::Tree;

const PAPER: &str = "pages-paper";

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

fn a_table(table: BlockId, after: BlockId, lines: [[&str; 2]; 2]) -> Vec<BlockEdit> {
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

fn on(words: &[&str]) -> (Net, Desk) {
    let net = Net::of(words);
    let desk = Desk::of(&net, ADA);
    (net, desk)
}

impl Desk {
    fn undoes(&mut self) {
        self.cx.simulate_undo();
        self.cx.run_until_parked();
    }

    fn makes_again(&mut self) {
        self.cx.simulate_redo();
        self.cx.run_until_parked();
    }

    fn writes_in(&mut self, block: BlockId) {
        self.cx.simulate_focus(&field_id(block));
        self.cx.run_until_parked();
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

    fn pastes(&mut self, block: BlockId, at: usize, text: &'static str) {
        let copied = move |_| {
            Ok(view::methods::Clipboard {
                text: text.to_owned(),
            })
        };
        self.cx.host().handle::<ClipboardRead>(copied);
        self.presses_at(block, at, "ctrl-v");
    }

    fn chosen(&self) -> Vec<BlockId> {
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
fn a_mark_is_taken_off_before_the_words_typed_ahead_of_it() {
    let (net, mut ada) = on(&["the"]);
    ada.writes_in(5);
    ada.types(5, "the van");
    ada.chooses(5, 4..7);
    ada.presses(5, "cmd-b");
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
    ada.presses(5, "cmd-k");
    ada.cx.simulate_focus(FIELD);
    ada.undoes();
    assert_eq!(net.words(), ["one"]);
    ada.cx
        .update(&ada.pages, |view, _, cx| view.open_comments(5, cx));
    ada.cx.run_until_parked();
    let comments = ada.cx.interactivity("pages-bubble-5");
    assert_eq!(comments.consumes_keys, crate::undo::keys());
}
