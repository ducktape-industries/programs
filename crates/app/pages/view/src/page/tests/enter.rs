//! Where the caret stands, what the blocks are and how a list is numbered once a key changed them:
//! each is pressed on a screen, and read back off it and off the page the program holds.
use pages::{BlockId, Kind};
use view::wire::Node;

use super::two_writers::{ADA, Desk, Net, put};
use crate::hand::field_id;

fn on(blocks: &[(Kind, &str)]) -> (Net, Desk) {
    let first = 5;
    let after = |id: BlockId| (id > first).then(|| id - 1);
    let blocks = (first..).zip(blocks);
    let blocks = blocks.map(|(id, (kind, text))| put(id, None, after(id), kind.clone(), text));
    let net = Net::holding(blocks.collect());
    let desk = Desk::of(&net, ADA);
    (net, desk)
}

pub(super) fn held(net: &Net) -> Vec<(Kind, String)> {
    let tree = net.tree();
    let blocks = tree.children(None).iter().map(|id| &tree.nodes()[id]);
    blocks
        .map(|block| (block.kind.clone(), block.text.clone()))
        .collect()
}

impl Desk {
    pub(super) fn writes_between(&self) -> (String, String) {
        let Some(Node::Field { value, cursor, .. }) = self.cx.focused() else {
            panic!("the keyboard is in a block's words");
        };
        assert_eq!(cursor.start, cursor.end);
        let (before, behind) = value.split_at(cursor.start as usize);
        (before.to_owned(), behind.to_owned())
    }
}

fn between(before: &str, behind: &str) -> (String, String) {
    (before.to_owned(), behind.to_owned())
}

pub(super) fn paragraph(text: &str) -> (Kind, String) {
    (Kind::Paragraph, text.to_owned())
}

#[test]
fn enter_in_the_middle_of_words_goes_on_before_the_ones_it_took_below() {
    let (net, mut ada) = on(&[(Kind::Paragraph, "call the van")]);
    ada.chooses(5, 5..5);
    ada.presses(5, "enter");
    assert_eq!(held(&net), [paragraph("call "), paragraph("the van")]);
    assert_eq!(ada.writes_between(), between("", "the van"));
}

#[test]
fn enter_takes_out_the_words_chosen() {
    let (net, mut ada) = on(&[(Kind::Paragraph, "call the van at ten")]);
    ada.chooses(5, 5..13);
    ada.presses(5, "enter");
    assert_eq!(held(&net), [paragraph("call "), paragraph("at ten")]);
    assert_eq!(ada.writes_between(), between("", "at ten"));
}

#[test]
fn enter_at_the_start_of_a_heading_opens_a_line_above_and_leaves_the_heading() {
    for chosen in [0..0, 0..8] {
        let left = &"Tuesday plan"[chosen.end..];
        let (net, mut ada) = on(&[(Kind::Heading(2), "Tuesday plan")]);
        ada.chooses(5, chosen);
        ada.presses(5, "enter");
        let heading = (Kind::Heading(2), left.to_owned());
        assert_eq!(held(&net), [paragraph(""), heading]);
        assert_eq!(ada.cx.focused().and_then(Node::key), Some(&*field_id(5)));
        assert_eq!(ada.writes_between(), between("", left));
    }
}

fn dots(net: &Net) -> Vec<u8> {
    let level = |(kind, _): (Kind, String)| match kind {
        Kind::Bullet { indent } => indent,
        other => panic!("{other:?} stands in the list"),
    };
    held(net).into_iter().map(level).collect()
}

#[test]
fn tab_moves_a_line_of_a_list_with_its_dot_and_the_deeper_lines_under_it() {
    let line = |indent, text| (Kind::Bullet { indent }, text);
    let (net, mut ada) = on(&[
        line(0, "pack the ropes"),
        line(0, "check the tape"),
        line(1, "two rolls"),
        line(0, "call the van"),
    ]);
    ada.chooses(6, 5..5);
    for (key, stand) in [
        ("tab", [0, 1, 2, 0]),
        ("tab", [0, 1, 2, 0]),
        ("shift-tab", [0, 0, 1, 0]),
        ("shift-tab", [0, 0, 1, 0]),
    ] {
        ada.presses(6, key);
        assert_eq!(dots(&net), stand, "{key}");
        assert_eq!(ada.writes_between(), between("check", " the tape"));
    }
    ada.chooses(5, 0..0);
    ada.presses(5, "tab");
    assert_eq!(dots(&net), [0, 0, 1, 0], "nothing stands above it");
}

#[test]
fn backspace_under_code_goes_on_behind_the_code_wherever_it_was_written_in_last() {
    let code = Kind::Code { lang: "sh".into() };
    let (net, mut ada) = on(&[(code.clone(), "make van"), (Kind::Paragraph, "then go")]);
    ada.chooses(5, 4..4);
    ada.chooses(6, 0..0);
    ada.presses(6, "backspace");
    assert_eq!(ada.writes_between(), between("make van", ""));
    assert_eq!(
        held(&net),
        [(code, "make van".to_owned()), paragraph("then go")]
    );
}

#[test]
fn a_chosen_block_deleted_leaves_the_caret_behind_the_words_above() {
    let words = [
        (Kind::Paragraph, "call the van"),
        (Kind::Paragraph, "at ten"),
    ];
    let (net, mut ada) = on(&words);
    ada.chooses(5, 4..4);
    ada.takes_out(6);
    assert_eq!(held(&net), [paragraph("call the van")]);
    assert_eq!(ada.writes_between(), between("call the van", ""));
}

fn item(number: u32, text: &str) -> (Kind, &str) {
    (Kind::Numbered { indent: 0, number }, text)
}

fn is_numbered(net: &Net, stands: &[(Option<u32>, &str)]) {
    let number = |kind: &Kind| match kind {
        Kind::Numbered { number, .. } => Some(*number),
        _ => None,
    };
    let held = held(net);
    let held: Vec<_> = (held.iter())
        .map(|(kind, text)| (number(kind), text.as_str()))
        .collect();
    assert_eq!(held, stands);
}

#[test]
fn a_list_goes_on_counting_past_what_the_keys_do_in_it() {
    let shopping = [item(1, "tea"), item(2, "milk"), item(3, "rice")];
    let opened = [
        (Some(1), "tea"),
        (Some(2), ""),
        (Some(3), "milk"),
        (Some(4), "rice"),
    ];

    let (net, mut ada) = on(&shopping);
    ada.chooses(5, 3..3);
    ada.presses(5, "enter");
    is_numbered(&net, &opened);

    let (net, mut ada) = on(&shopping);
    ada.chooses(6, 0..0);
    ada.presses(6, "enter");
    is_numbered(&net, &opened);
    assert_eq!(ada.writes_between(), between("", "milk"));

    let (net, mut ada) = on(&shopping);
    ada.takes_out(5);
    is_numbered(&net, &[(Some(1), "milk"), (Some(2), "rice")]);

    let (net, mut ada) = on(&shopping);
    ada.presses(7, "escape");
    ada.cx.simulate_focus("pages-paper");
    ada.cx.simulate_key_down("pages-paper", "ctrl-shift-up");
    ada.cx.run_until_parked();
    ada.hears();
    is_numbered(
        &net,
        &[(Some(1), "tea"), (Some(2), "rice"), (Some(3), "milk")],
    );
}

#[test]
fn a_list_parted_by_a_line_of_words_goes_on_where_it_was_edit_after_edit() {
    let (net, mut ada) = on(&[item(1, "tea"), item(2, "milk"), item(3, "rice")]);
    ada.chooses(6, 4..4);
    ada.presses(6, "enter");
    ada.hears();
    let words = ada.order()[3];
    ada.presses(words, "enter");
    ada.hears();
    let parted = [
        (Some(1), "tea"),
        (Some(2), "milk"),
        (None, ""),
        (Some(3), "rice"),
    ];
    is_numbered(&net, &parted);

    ada.takes_out(6);
    ada.hears();
    is_numbered(&net, &[(Some(1), "tea"), (None, ""), (Some(2), "rice")]);

    ada.chooses(5, 3..3);
    ada.presses(5, "enter");
    ada.hears();
    is_numbered(
        &net,
        &[
            (Some(1), "tea"),
            (Some(2), ""),
            (None, ""),
            (Some(3), "rice"),
        ],
    );

    ada.takes_out(words);
    ada.hears();
    is_numbered(&net, &[(Some(1), "tea"), (Some(2), ""), (Some(3), "rice")]);
}

fn deeper(number: u32, text: &str) -> (Kind, &str) {
    (Kind::Numbered { indent: 1, number }, text)
}

#[test]
fn an_item_that_comes_out_of_a_deeper_list_is_counted_in_the_one_it_comes_to() {
    let (net, mut ada) = on(&[
        item(1, "tea"),
        item(2, "milk"),
        deeper(1, "oat"),
        item(3, "rice"),
    ]);
    ada.chooses(7, 0..0);
    ada.presses(7, "backspace");
    is_numbered(
        &net,
        &[
            (Some(1), "tea"),
            (Some(2), "milk"),
            (Some(3), "oat"),
            (Some(4), "rice"),
        ],
    );

    let (net, mut ada) = on(&[item(1, "tea"), item(2, "milk"), deeper(1, "")]);
    ada.presses(7, "enter");
    is_numbered(&net, &[(Some(1), "tea"), (Some(2), "milk"), (Some(3), "")]);

    let (net, mut ada) = on(&[
        item(1, "milk"),
        deeper(1, "oat"),
        deeper(2, "soy"),
        deeper(3, "rice"),
        item(2, "tea"),
    ]);
    ada.chooses(7, 0..0);
    ada.presses(7, "backspace");
    is_numbered(
        &net,
        &[
            (Some(1), "milk"),
            (Some(1), "oat"),
            (Some(2), "soy"),
            (Some(1), "rice"),
            (Some(3), "tea"),
        ],
    );
}

#[test]
fn a_list_that_comes_to_stand_under_another_is_counted_on_unless_it_begins_at_a_number_of_its_own()
{
    let words = (Kind::Paragraph, "and then");
    let (net, mut ada) = on(&[
        item(1, "tea"),
        item(2, "milk"),
        words.clone(),
        item(1, "van"),
        item(2, "keys"),
    ]);
    ada.takes_out(7);
    is_numbered(
        &net,
        &[
            (Some(1), "tea"),
            (Some(2), "milk"),
            (Some(3), "van"),
            (Some(4), "keys"),
        ],
    );

    let (net, mut ada) = on(&[item(1, "tea"), words, item(7, "van"), item(8, "keys")]);
    ada.takes_out(6);
    is_numbered(
        &net,
        &[(Some(1), "tea"), (Some(7), "van"), (Some(8), "keys")],
    );
}

#[test]
fn an_item_moved_to_the_top_of_a_list_is_its_first() {
    let (net, mut ada) = on(&[
        item(1, "tea"),
        item(2, "milk"),
        (Kind::Paragraph, "and then"),
        item(1, "van"),
        item(2, "keys"),
    ]);
    ada.presses(6, "escape");
    ada.cx.simulate_focus("pages-paper");
    ada.cx.simulate_key_down("pages-paper", "ctrl-shift-down");
    ada.cx.run_until_parked();
    ada.hears();
    is_numbered(
        &net,
        &[
            (Some(1), "tea"),
            (None, "and then"),
            (Some(1), "milk"),
            (Some(2), "van"),
            (Some(3), "keys"),
        ],
    );
}

#[test]
fn a_list_begun_under_another_and_what_stands_deeper_in_it_count_on() {
    let green = (Kind::Bullet { indent: 1 }, "green");
    let (net, mut ada) = on(&[item(1, "tea"), green, (Kind::Paragraph, "")]);
    ada.types(7, "1.");
    ada.types(7, "1. ");
    ada.hears();
    is_numbered(&net, &[(Some(1), "tea"), (None, "green"), (Some(2), "")]);
}

#[test]
fn a_list_that_names_each_item_by_its_number_keeps_every_number() {
    let (net, mut ada) = on(&[item(13, "van"), item(12, "keys"), item(11, "boxes")]);
    ada.chooses(5, 3..3);
    ada.presses(5, "enter");
    ada.hears();
    is_numbered(
        &net,
        &[
            (Some(13), "van"),
            (Some(14), ""),
            (Some(12), "keys"),
            (Some(11), "boxes"),
        ],
    );
    ada.takes_out(5);
    ada.hears();
    is_numbered(
        &net,
        &[(Some(14), ""), (Some(12), "keys"), (Some(11), "boxes")],
    );
}
