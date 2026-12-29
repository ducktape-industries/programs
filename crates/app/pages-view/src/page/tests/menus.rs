//! The menus open on a line its person writes in: which of what they write is a search of the menu, and
//! which is the line's own, stays in it and closes the menu.
use pages::Kind;
use view::methods::ClipboardFiles;
use view::wire::{ChangedBy, Edit, Event, Node, TextChange, TextRange};

use super::enter::{held, paragraph};
use super::two_writers::{ADA, Desk, Net, copied};
use crate::hand::field_id;

impl Desk {
    fn has_a_menu(&self) -> bool {
        self.cx.find("pages-menu").is_some()
    }

    fn adds_a_line(&mut self) -> String {
        self.goes_to(&field_id(5));
        self.presses_the_plus()
    }

    fn presses_the_plus(&mut self) -> String {
        self.cx.simulate_press("pages-bar-add");
        self.cx.run_until_parked();
        assert!(self.has_a_menu());
        self.types_in()
            .expect("the new line has the keys")
            .to_owned()
    }

    fn types_on(&mut self, line: &str, words: &str) {
        self.cx.simulate_input(line, words);
        self.cx.run_until_parked();
    }

    fn enters_on(&mut self, line: &str) {
        self.cx.simulate_field_key(line, "enter");
        self.cx.run_until_parked();
    }
}

fn on_a_phone(lines: &[&str]) -> (Net, Desk) {
    let net = Net::of(lines);
    let mut ada = Desk::of(&net, ADA);
    ada.cx.simulate_touch(true);
    ada.cx.simulate_resize(390., 844.);
    ada.cx.run_until_parked();
    (net, ada)
}

#[test]
fn what_is_written_after_the_plus_closes_its_menu_and_stays_though_a_kind_is_called_that() {
    for (letter, words) in [
        ("T", "To"),
        ("L", "List"),
        ("토", "토글"),
        ("B", "Bring the ropes"),
    ] {
        let (net, mut ada) = on_a_phone(&["one"]);
        let line = ada.adds_a_line();
        ada.types_on(&line, letter);
        assert!(!ada.has_a_menu(), "{words}");
        ada.types_on(&line, words);
        assert!(!ada.has_a_menu(), "{words}");
        ada.enters_on(&line);
        let lines = [paragraph("one"), paragraph(words), paragraph("")];
        assert_eq!(held(&net), lines);
    }
}

#[test]
fn a_syllable_still_being_composed_after_the_plus_closes_its_menu() {
    let (_net, mut ada) = on_a_phone(&["one"]);
    let line = ada.adds_a_line();
    let Node::Field {
        generation,
        revision,
        on_change: Some(handler),
        ..
    } = ada.cx.node(&line)
    else {
        panic!("a line is written in a field");
    };
    let begun = "ㅎ";
    let change = TextChange {
        generation: *generation,
        revision: *revision + 1,
        edit: Some(Edit {
            range: TextRange::caret(0),
            len: begun.len() as u32,
        }),
        text: begun.into(),
        cursor: TextRange::caret(begun.len()),
        preedit: Some(TextRange::from(0..begun.len())),
        tokens: Vec::new(),
        marks: None,
        by: Some(ChangedBy::Hand),
    };
    let composed = Event::Text {
        handler: *handler,
        change,
    };
    ada.cx.tick(vec![composed]);
    ada.cx.run_until_parked();
    assert!(!ada.has_a_menu());
}

#[test]
fn a_kind_pressed_after_the_plus_is_the_new_lines_and_a_slash_typed_there_searches_them() {
    let (net, mut ada) = on_a_phone(&["one"]);
    let line = ada.adds_a_line();
    ada.clicks("pages-menu-1");
    ada.types_on(&line, "Tuesday");
    let heading = (Kind::Heading(1), "Tuesday".to_owned());
    assert_eq!(held(&net), [paragraph("one"), heading]);

    let (net, mut ada) = on_a_phone(&["one"]);
    let line = ada.adds_a_line();
    ada.types_on(&line, "/");
    assert!(ada.has_a_menu());
    ada.types_on(&line, "/toggle");
    ada.enters_on(&line);
    let toggle = (Kind::Toggle { open: false }, String::new());
    assert_eq!(held(&net), [paragraph("one"), toggle]);
}

#[test]
fn words_written_over_those_chosen_to_turn_into_another_kind_stay() {
    let net = Net::of(&["call the van"]);
    let mut ada = Desk::of(&net, ADA);
    ada.cx.simulate_resize(1800., 1000.);
    ada.goes_to(&field_id(5));
    ada.chooses(5, 5..12);
    ada.cx.simulate_press("pages-format-turn");
    ada.cx.run_until_parked();
    assert!(ada.has_a_menu());
    ada.types(5, "call To");
    assert!(!ada.has_a_menu());
    ada.presses(5, "enter");
    assert_eq!(held(&net), [paragraph("call To"), paragraph("")]);
}

#[test]
fn what_someone_writes_in_my_line_leaves_turn_into_open_and_what_i_paste_there_closes_it() {
    let net = Net::of(&["call the van"]);
    let mut ada = Desk::of(&net, ADA);
    ada.cx.simulate_resize(1800., 1000.);
    ada.goes_to(&field_id(5));
    ada.chooses(5, 5..12);
    ada.cx.simulate_press("pages-format-turn");
    ada.cx.run_until_parked();
    net.writes(5, 0, "Do ");
    ada.hears();
    assert_eq!(ada.words(), ["Do call the van"]);
    assert!(ada.has_a_menu());
    (ada.cx.host()).handle::<ClipboardFiles>(|_| Ok(copied("ice")));
    ada.presses(5, "ctrl-v");
    assert!(!ada.has_a_menu());
    assert_eq!(held(&net), [paragraph("Do call ice")]);
}

#[test]
fn a_search_that_finds_nothing_keeps_its_menu_and_words_that_are_no_search_close_it() {
    let net = Net::of(&["one"]);
    let mut ada = Desk::of(&net, ADA);
    for typed in ["", "/", "/zz"] {
        ada.types(5, typed);
    }
    assert!(ada.has_a_menu());
    assert!(ada.cx.find("pages-menu-0").is_none());
    ada.types(5, "/");
    assert!(ada.cx.find("pages-menu-0").is_some());
    ada.types(5, "Hello");
    assert!(!ada.has_a_menu(), "its sign was written over");
    for (before, signed, goes_on) in [("3 ", "3 /", "3 / 4"), ("at ", "at @", "at @ 5")] {
        ada.types(5, before);
        ada.types(5, signed);
        assert!(ada.has_a_menu(), "{signed}");
        ada.types(5, goes_on);
        assert!(!ada.has_a_menu(), "{goes_on}");
    }
}

#[test]
fn what_someone_writes_in_another_line_leaves_my_menu_open() {
    let net = Net::of(&["one", "two"]);
    let mut ada = Desk::of(&net, ADA);
    for typed in ["", "/"] {
        ada.types(5, typed);
    }
    net.writes(6, 0, "A ");
    ada.hears();
    assert_eq!(ada.words(), ["/", "A two"]);
    assert!(ada.has_a_menu());
}

#[test]
fn the_plus_adds_its_line_under_mine_though_someone_wrote_in_another_since() {
    let (net, mut ada) = on_a_phone(&["one", "two"]);
    ada.goes_to(&field_id(5));
    net.writes(6, 0, "A ");
    ada.hears();
    let line = ada.presses_the_plus();
    ada.types_on(&line, "Bring the ropes");
    let lines = ["one", "Bring the ropes", "A two"].map(paragraph);
    assert_eq!(held(&net), lines);
}
