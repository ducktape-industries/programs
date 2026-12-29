//! Marks and links put on chosen words, and what a person copies or opens from a page: each is
//! asked for by the key or the press a person has, and read back off the page the program holds.
use pages::{BlockEdit, BlockId, Kind, Style};
use view::methods::{ClipboardWrite, LinkPlace};
use view::testing::TestAppContext;
use view::wire::{Mark, Node};
use view::{StyleRefinement, Styled, Toggled};

use super::two_writers::{ADA, Desk, Net, put};
use super::*;
use crate::hand::field_id;
use crate::linking::FIELD;

const LINE: BlockId = 5;

fn marks(net: &Net) -> Vec<(u32, u32, Style)> {
    let tree = net.tree();
    let marks = tree.nodes()[&LINE].marks.iter();
    marks
        .map(|mark| (mark.start, mark.end, mark.style.clone()))
        .collect()
}

fn at_a_line(words: &str) -> (Net, Desk) {
    let net = Net::of(&[words]);
    let desk = Desk::of(&net, ADA);
    (net, desk)
}

impl Desk {
    pub(super) fn clicks(&mut self, control: &str) {
        self.cx.simulate_click(control);
        self.cx.run_until_parked();
    }

    fn addresses(&mut self, to: &str) {
        self.cx.simulate_input(FIELD, to);
        self.cx.run_until_parked();
    }

    fn lit(&self, block: BlockId) -> Vec<(u32, u32)> {
        let Node::Field { marks, .. } = self.cx.node(&field_id(block)) else {
            panic!("a block's words are a field");
        };
        let lit = (marks.iter()).filter(|mark| matches!(mark.mark, Mark::Found { current: true }));
        lit.map(|mark| (mark.range.start, mark.range.end)).collect()
    }

    pub(super) fn goes_to(&mut self, field: &str) {
        self.cx.simulate_focus(field);
        self.cx.run_until_parked();
    }

    fn has_the_bar(&self) -> bool {
        self.cx.find("pages-format").is_some()
    }

    fn chosen_in(&mut self, block: BlockId) -> std::ops::Range<usize> {
        self.reads(|doc| doc.row(block).expect("a block of the page").selection())
    }

    fn keys_on_the_address(&mut self, key: &str) {
        self.cx.simulate_field_key(FIELD, key);
        self.cx.run_until_parked();
    }
}

#[test]
fn a_mark_on_chosen_words_is_saved_with_nothing_typed_after_it() {
    let (net, mut ada) = at_a_line("the van at ten");
    ada.chooses(LINE, 4..7);
    ada.clicks("pages-format-bold");
    assert_eq!(marks(&net), [(4, 7, Style::Strong)]);
    ada.clicks("pages-format-bold");
    assert_eq!(marks(&net), []);
    ada.presses(LINE, "ctrl-i");
    assert_eq!(marks(&net), [(4, 7, Style::Emphasis)]);
}

#[test]
fn words_chosen_in_a_block_bring_the_bar_and_a_titles_do_not() {
    let (_net, mut ada) = at_a_line("the van at ten");
    ada.chooses(LINE, 4..7);
    assert!(ada.cx.find("pages-format").is_some());
    ada.chooses(pages::TITLE, 0..1);
    assert!(ada.cx.find("pages-format").is_none());
}

#[test]
fn the_bar_goes_as_the_keys_leave_the_words_chosen_and_is_back_with_them() {
    let (_net, mut ada) = at_a_line("the van at ten");
    ada.cx.simulate_resize(1800., 1000.);
    let words = field_id(LINE);
    ada.goes_to(&words);
    ada.chooses(LINE, 4..7);
    ada.cx.simulate_press("pages-format-bold");
    ada.cx.run_until_parked();
    assert!(ada.has_the_bar(), "a press on the bar keeps it");
    for elsewhere in ["pages-history", "pages-discussion"] {
        ada.cx.simulate_press(elsewhere);
        ada.cx.run_until_parked();
        assert!(!ada.has_the_bar(), "{elsewhere}");
        assert_eq!(ada.chosen_in(LINE), 4..7);
        ada.goes_to(&words);
        assert!(ada.has_the_bar(), "back from {elsewhere}");
    }
    ada.cx.simulate_press("pages-row-5-comment");
    ada.cx.run_until_parked();
    assert!(!ada.has_the_bar(), "the block's comments took the keys");
}

#[test]
fn a_mark_is_lit_on_either_bar_while_all_the_words_chosen_have_it() {
    for (bold, touch, wide) in [
        ("pages-format-bold", false, 1800.),
        ("pages-bar-bold", true, 390.),
    ] {
        let (_net, mut ada) = at_a_line("the van at ten");
        ada.cx.simulate_touch(touch);
        ada.cx.simulate_resize(wide, 844.);
        ada.goes_to(&field_id(LINE));
        ada.chooses(LINE, 4..7);
        let is_on = |ada: &Desk| ada.cx.interactivity(bold).aria.toggled == Some(Toggled::True);
        assert!(!is_on(&ada), "{bold}");
        ada.presses(LINE, "ctrl-b");
        assert!(is_on(&ada), "{bold}");
        ada.chooses(LINE, 4..10);
        assert!(!is_on(&ada), "{bold}: only some of them have it");
        ada.chooses(LINE, 5..6);
        assert!(is_on(&ada), "{bold}");
        ada.cx.simulate_press(bold);
        ada.cx.run_until_parked();
        assert!(!is_on(&ada), "{bold}");
    }
}

/// What is chosen in words a person left is not seen as they come back, and what they type first
/// would take it away.
#[test]
fn words_come_to_by_an_arrow_or_as_find_closes_have_nothing_chosen_to_type_over() {
    let words = "the van at ten";
    let net = Net::of(&[words, "the road at noon"]);
    let mut ada = Desk::of(&net, ADA);
    let under = ada.order()[2];
    let end = words.len()..words.len();
    ada.chooses(LINE, 0..words.len());
    ada.presses_at(under, 0, "up");
    assert_eq!(ada.types_in(), Some(field_id(LINE).as_str()));
    assert_eq!(ada.chosen_in(LINE), end);

    ada.chooses(LINE, 0..words.len());
    ada.goes_to(&field_id(LINE));
    ada.cx.simulate_key_down(&field_id(LINE), "ctrl-f");
    ada.cx.run_until_parked();
    ada.cx.simulate_input(crate::find::FIELD, "van");
    ada.cx.run_until_parked();
    ada.cx.simulate_field_key(crate::find::FIELD, "escape");
    ada.cx.run_until_parked();
    assert_eq!(ada.types_in(), Some(field_id(LINE).as_str()));
    assert_eq!(ada.chosen_in(LINE), end);
}

#[test]
fn a_block_chosen_is_chosen_no_more_once_find_closes_in_its_words() {
    let (_net, mut ada) = at_a_line("the van at ten");
    ada.cx.simulate_focus(&field_id(LINE));
    ada.presses(LINE, "escape");
    ada.cx.simulate_key_down("pages-paper", "ctrl-f");
    ada.cx.run_until_parked();
    ada.cx.simulate_input(crate::find::FIELD, "van");
    ada.cx.run_until_parked();
    ada.cx.simulate_field_key(crate::find::FIELD, "escape");
    ada.cx.run_until_parked();
    assert_eq!(ada.types_in(), Some(field_id(LINE).as_str()));
    assert!(ada.chosen().is_empty());
}

#[test]
fn link_asks_where_the_words_lead_and_the_chip_over_one_changes_it_and_takes_it_off() {
    let link = |leads: &str| [(4, 7, Style::Link(leads.to_owned()))];
    let (net, mut ada) = at_a_line("the van at ten");
    ada.chooses(LINE, 4..7);
    ada.clicks("pages-format-link");
    assert_eq!(ada.cx.focused().and_then(Node::key), Some(FIELD));
    assert_eq!(ada.lit(LINE), [(4, 7)], "the words it is for stay lit");
    assert!(ada.cx.find("pages-format").is_none());
    ada.keys_on_the_address("enter");
    assert!(ada.cx.find(FIELD).is_some(), "no address, nothing to set");
    assert_eq!(marks(&net), []);
    ada.addresses("vans.example/ten");
    ada.keys_on_the_address("enter");
    assert_eq!(marks(&net), link("https://vans.example/ten"));
    assert!(ada.cx.find(FIELD).is_none());
    assert_eq!(ada.lit(LINE), []);

    ada.chooses(LINE, 5..5);
    ada.cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    ada.clicks("pages-link-copy");
    assert_eq!(
        ada.cx.host().requests::<ClipboardWrite>(),
        ["https://vans.example/ten"]
    );
    ada.clicks("pages-link-change");
    assert_eq!(
        ada.cx.field_text(FIELD).as_deref(),
        Some("https://vans.example/ten")
    );
    ada.addresses("https://vans.example/eleven");
    ada.clicks("pages-link-set");
    assert_eq!(marks(&net), link("https://vans.example/eleven"));
    ada.clicks("pages-link-unlink");
    assert_eq!(marks(&net), []);
    assert!(ada.cx.find("pages-link").is_none());
}

#[test]
fn escape_leaves_the_words_as_they_were_and_an_address_links_itself() {
    let (net, mut ada) = at_a_line("see https://a.b/c");
    ada.chooses(LINE, 0..3);
    ada.presses(LINE, "ctrl-k");
    ada.addresses("vans.example");
    ada.keys_on_the_address("escape");
    assert!(ada.cx.find(FIELD).is_none());
    assert_eq!(marks(&net), []);
    ada.chooses(LINE, 4..17);
    ada.presses(LINE, "ctrl-k");
    assert!(ada.cx.find(FIELD).is_none());
    assert_eq!(
        marks(&net),
        [(4, 17, Style::Link("https://a.b/c".to_owned()))]
    );
}

#[test]
fn a_duck_address_typed_or_chosen_is_linked_as_ducklink_spells_it() {
    let room = |name: &str| format!("duck://example-0a1b2c3d/@ducktape-industries/chat/{name}/76");
    let (typed, spelled) = (room("pond@3"), Style::Link(room("pond%403")));
    let (net, mut ada) = at_a_line("the van at ten");
    ada.chooses(LINE, 4..7);
    ada.presses(LINE, "ctrl-k");
    ada.addresses(&typed);
    ada.keys_on_the_address("enter");
    assert_eq!(marks(&net), [(4, 7, spelled.clone())]);
    let (net, mut ada) = at_a_line(&typed);
    ada.chooses(LINE, 0..typed.len());
    ada.presses(LINE, "ctrl-k");
    assert_eq!(marks(&net), [(0, typed.len() as u32, spelled)]);
}

fn holding(kind: Kind, text: &str) -> Desk {
    let block: BlockEdit = put(LINE, None, None, kind, text);
    Desk::of(&Net::holding(vec![block]), ADA)
}

#[test]
fn a_code_block_is_copied_by_one_press_that_answers() {
    let lang = "sh".to_owned();
    let mut ada = holding(Kind::Code { lang }, "make van\nmake ten");
    ada.cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    ada.clicks("pages-code-5-copy");
    assert_eq!(
        ada.cx.host().requests::<ClipboardWrite>(),
        ["make van\nmake ten"]
    );
    assert_eq!(ada.cx.answers(), [(1, words::COPIED.said())]);
}

fn floats(cx: &TestAppContext, node: &Node, key: &str) -> Option<bool> {
    let floating = StyleRefinement::default().absolute().position;
    let placed = node.style().map(|style| cx.styles()[style].position);
    let own = placed == Some(floating);
    if node.key() == Some(key) {
        return Some(own);
    }
    let mut children = node.children().iter();
    children
        .find_map(|child| floats(cx, child, key))
        .map(|within| own | within)
}

#[test]
fn copy_stands_beside_the_code_and_takes_no_press_meant_for_its_words() {
    let lang = "sh".to_owned();
    let ada = holding(Kind::Code { lang }, "make van");
    let row = ada.cx.node("pages-row-5");
    let copy = "pages-code-5-copy";
    assert_eq!(floats(&ada.cx, row, copy), Some(false));
}

#[test]
fn a_picture_not_shown_says_so_and_opens_where_it_is() {
    let url = "https://vans.example/van.png".to_owned();
    let mut ada = holding(Kind::Image { url: url.clone() }, "the van");
    assert!(ada.cx.has_text(&words::NOT_SHOWN), "{:?}", ada.cx.texts());
    ada.clicks("pages-image-5-words");
    assert_eq!(ada.cx.host().visited(LinkPlace::Here), [url]);
}
