//! Where the caret stands and what the blocks are once Enter, Backspace or Delete changed them: each
//! key is pressed on a screen, and read back off it and off the page the program holds.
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

fn held(net: &Net) -> Vec<(Kind, String)> {
    let tree = net.tree();
    let blocks = tree.children(None).iter().map(|id| &tree.nodes()[id]);
    blocks
        .map(|block| (block.kind.clone(), block.text.clone()))
        .collect()
}

impl Desk {
    fn writes_between(&self) -> (String, String) {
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

fn paragraph(text: &str) -> (Kind, String) {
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
