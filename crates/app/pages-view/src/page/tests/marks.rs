//! Marks and links put on chosen words, and what a person copies or opens from a page: each is
//! asked for by the key or the press a person has, and read back off the page the program holds.
use pages::{BlockEdit, BlockId, Kind, Style};
use view::methods::{ClipboardWrite, LinkPlace};
use view::testing::TestAppContext;
use view::wire::{Mark, Node};
use view::{StyleRefinement, Styled};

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
    fn clicks(&mut self, control: &str) {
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
    ada.presses(LINE, "cmd-i");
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
    ada.presses(LINE, "cmd-k");
    ada.addresses("vans.example");
    ada.keys_on_the_address("escape");
    assert!(ada.cx.find(FIELD).is_none());
    assert_eq!(marks(&net), []);
    ada.chooses(LINE, 4..17);
    ada.presses(LINE, "cmd-k");
    assert!(ada.cx.find(FIELD).is_none());
    assert_eq!(
        marks(&net),
        [(4, 17, Style::Link("https://a.b/c".to_owned()))]
    );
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
    assert_eq!(ada.cx.answers(), [(1, words::COPIED)]);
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
    assert!(ada.cx.has_text(words::NOT_SHOWN), "{:?}", ada.cx.texts());
    ada.clicks("pages-image-5-words");
    assert_eq!(ada.cx.host().visited(LinkPlace::Here), [url]);
}
