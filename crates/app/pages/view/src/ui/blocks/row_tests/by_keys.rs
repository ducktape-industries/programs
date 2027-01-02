use super::*;
use crate::hand::field_id;
use crate::words;

const PAPER: &str = "pages-paper";
const HISTORY: &str = "pages-history";
const HISTORY_CLOSE: &str = "pages-history-close";

fn called(cx: &TestAppContext, block: u64) -> String {
    named(cx, &format!("pages-row-{block}"))
}

fn named(cx: &TestAppContext, row: &str) -> String {
    let row = cx.interactivity(row);
    let name = row.aria.label.as_ref().expect("a block's row is named");
    name.to_string()
}

fn typed_in(cx: &TestAppContext, field: &str) -> String {
    let Node::Field { options, .. } = cx.node(field) else {
        panic!("{field} is a field");
    };
    options.label.clone()
}

fn holds_the_keys(cx: &TestAppContext, id: &str) -> bool {
    cx.focused().and_then(Node::key) == Some(id)
}

fn led(cx: &TestAppContext, block: u64) -> bool {
    let row = cx.interactivity(&format!("pages-row-{block}"));
    row.aria.active_descendant
}

fn removal_day() -> Vec<(u64, pages::Kind, &'static str)> {
    let picture = pages::Kind::Image {
        url: "/shared/van.png".into(),
    };
    vec![
        (5, pages::Kind::Heading(2), "What goes last"),
        (6, pages::Kind::Todo { indent: 0 }, "Call the van"),
        (7, pages::Kind::Divider, ""),
        (8, picture, "The van by the door"),
        (9, pages::Kind::Paragraph, "Keys go to Kevin"),
    ]
}

#[test]
fn each_block_says_what_it_is_and_a_heading_is_one() {
    let (cx, _) = with_blocks(removal_day());
    let heading = cx.interactivity("pages-row-5");
    assert_eq!(heading.role, Some(Role::Heading));
    assert_eq!(heading.aria.level, Some(2));
    assert_eq!(called(&cx, 5), "What goes last");
    assert_eq!(typed_in(&cx, &field_id(5)), "Heading 2");
    assert_eq!(called(&cx, 6), "To-do");
    assert_eq!(typed_in(&cx, &field_id(6)), "To-do");
    let check = cx.interactivity("pages-check-6");
    assert_eq!(check.aria.label.as_deref(), Some("Call the van"));
    assert_eq!(called(&cx, 7), "Divider");
    assert_eq!(called(&cx, 8), "Image");
}

#[test]
fn escape_then_the_arrows_choose_any_block_and_enter_writes_in_it_again() {
    let (mut cx, pages) = with_blocks(removal_day());
    cx.simulate_focus(&field_id(6));
    cx.simulate_field_key(&field_id(6), "escape");
    cx.run_until_parked();
    assert!(holds_the_keys(&cx, PAPER));
    assert!(led(&cx, 6));
    assert_eq!(called(&cx, 6), "To-do, Call the van");
    for (block, words) in [(7, "Divider"), (8, "Image, The van by the door")] {
        cx.simulate_key_down(PAPER, "down");
        cx.run_until_parked();
        assert!(led(&cx, block), "{block}");
        assert_eq!(called(&cx, block), words);
        cx.simulate_key_down(PAPER, "enter");
        cx.run_until_parked();
        assert!(holds_the_keys(&cx, PAPER), "{words} takes no words");
    }
    cx.simulate_key_down(PAPER, "down");
    cx.simulate_key_down(PAPER, "enter");
    cx.run_until_parked();
    assert!(holds_the_keys(&cx, &field_id(9)));
    cx.update(&pages, |view, _, _| {
        assert!(view.open_page.selected.is_empty())
    });
}

#[test]
fn each_of_several_chosen_blocks_says_how_many_are_chosen() {
    let (mut cx, _) = with_blocks(removal_day());
    cx.simulate_focus(&field_id(6));
    cx.simulate_field_key(&field_id(6), "escape");
    cx.simulate_key_down(PAPER, "shift-down");
    cx.run_until_parked();
    assert!(led(&cx, 7));
    assert_eq!(called(&cx, 6), "To-do, Call the van. 2 blocks chosen");
    assert_eq!(called(&cx, 7), "Divider. 2 blocks chosen");
    cx.simulate_key_down(PAPER, "shift-down");
    cx.run_until_parked();
    assert!(led(&cx, 8));
    assert_eq!(called(&cx, 6), "To-do, Call the van. 3 blocks chosen");
    let picture = "Image, The van by the door. 3 blocks chosen";
    assert_eq!(called(&cx, 8), picture);
    cx.simulate_key_down(PAPER, "shift-up");
    cx.run_until_parked();
    assert!(led(&cx, 7));
    assert_eq!(called(&cx, 6), "To-do, Call the van. 2 blocks chosen");
    assert_eq!(called(&cx, 8), "Image");
}

#[test]
fn a_picture_alone_is_chosen_and_taken_off_the_page() {
    let (mut cx, pages) = with_blocks(removal_day());
    cx.simulate_focus(&field_id(9));
    cx.simulate_field_key(&field_id(9), "escape");
    cx.simulate_key_down(PAPER, "up");
    cx.simulate_key_down(PAPER, "delete");
    cx.run_until_parked();
    cx.update(&pages, |view, _, _| {
        let doc = view.doc.as_ref().expect("the page is open");
        assert!(doc.row(8).is_none());
        assert!(doc.row(9).is_some());
    });
}

#[test]
fn a_block_moved_by_keys_says_what_it_now_stands_under() {
    let (mut cx, _) = with_blocks(removal_day());
    cx.simulate_focus(&field_id(6));
    cx.simulate_field_key(&field_id(6), "escape");
    cx.run_until_parked();
    let told = |cx: &TestAppContext| {
        let place = cx.node("pages-moved-told").children().first()?;
        place.interactivity()?.aria.label.clone()
    };
    assert_eq!(told(&cx), None);
    cx.simulate_key_down(PAPER, "ctrl-shift-down");
    cx.run_until_parked();
    assert_eq!(told(&cx).as_deref(), Some("Moved under Divider"));
    assert!(led(&cx, 6));
    cx.simulate_key_down(PAPER, "ctrl-shift-up");
    cx.run_until_parked();
    let back = "Moved under Heading 2, What goes last";
    assert_eq!(told(&cx).as_deref(), Some(back));
}

#[test]
fn a_tables_cells_say_their_row_and_column_and_the_arrows_go_through_it() {
    let (mut cx, pages) = with_blocks(vec![(5, pages::Kind::Paragraph, "")]);
    let tree = table_of(&[&["When", "What"], &["Tuesday", "the van comes"]]);
    cx.update(&pages, |view, _, cx| {
        view.doc = Some(Doc::of(page(), Sync::of(1, 0, tree), 100));
        cx.notify();
    });
    cx.run_until_parked();
    let cell = |line, column| cell_of(2, line, column);
    assert_eq!(typed_in(&cx, &cell(0, 1)), "Head of column 2");
    assert_eq!(typed_in(&cx, &cell(1, 1)), "What, row 2");
    let head = "pages-row-6-7";
    assert_eq!(named(&cx, head), "Table, row 1 of 2");
    cx.simulate_focus(&field_id(5));
    for (from, key, to) in [
        (field_id(5), "down", cell(0, 0)),
        (cell(0, 0), "down", cell(1, 0)),
        (cell(1, 0), "up", cell(0, 0)),
        (cell(0, 0), "up", field_id(5)),
    ] {
        cx.simulate_field_key(&from, key);
        cx.run_until_parked();
        assert!(holds_the_keys(&cx, &to), "{key} from {from} goes to {to}");
    }
    cx.simulate_focus(&cell(1, 1));
    cx.simulate_field_key(&cell(1, 1), "escape");
    cx.run_until_parked();
    assert!(cx.interactivity(head).aria.active_descendant);
    assert_eq!(named(&cx, head), "Table");
}

#[test]
fn a_cell_past_the_pages_edge_comes_into_sight_as_the_keys_come_to_it() {
    use view::wire::Pans;
    let (mut cx, pages) = with_blocks(vec![(5, pages::Kind::Paragraph, "")]);
    cx.simulate_resize(567., 500.);
    let line = vec!["Tuesday"; 60];
    let tree = table_of(&[&line, &line]);
    cx.update(&pages, |view, _, cx| {
        view.doc = Some(Doc::of(page(), Sync::of(1, 0, tree), 100));
        cx.notify();
    });
    cx.run_until_parked();
    let first = format!("pages-table-6-{}", line_of(60, 0));
    let slides = |cx: &TestAppContext| cx.interactivity(&first).pans;
    assert_eq!(slides(&cx), Some(Pans::Left), "at its start");
    cx.simulate_input(&cell_of(60, 1, 59), "Wednesday");
    cx.run_until_parked();
    assert_eq!(slides(&cx), Some(Pans::Right), "at its last column");
    cx.simulate_focus(&field_id(5));
    cx.simulate_field_key(&field_id(5), "down");
    cx.run_until_parked();
    assert!(holds_the_keys(&cx, &cell_of(60, 0, 0)));
    assert_eq!(slides(&cx), Some(Pans::Left), "back at its start");
    let last = cell_of(60, 0, 59);
    cx.simulate_hover(&format!("{last}-box"), true);
    cx.simulate_focus(&last);
    cx.run_until_parked();
    assert_eq!(slides(&cx), Some(Pans::Left), "a press leaves it as it is");
    cx.simulate_hover(&format!("{last}-box"), false);
    cx.simulate_focus(&field_id(5));
    cx.simulate_focus(&last);
    cx.run_until_parked();
    assert_eq!(slides(&cx), Some(Pans::Right), "Tab into it does not");
}

#[test]
fn at_large_letters_the_history_scrolls_whole_and_its_words_are_not_cut() {
    let (mut cx, _) = with_blocks(removal_day());
    cx.simulate_enter(HISTORY);
    cx.run_until_parked();
    let scrolls = |cx: &TestAppContext| holds(cx, "pages-history-list", "pages-freeze");
    assert!(!scrolls(&cx), "the note stays above the list");
    cx.simulate_resize(300., 500.);
    cx.run_until_parked();
    assert!(scrolls(&cx), "nothing is out of reach");
}

#[test]
fn what_a_block_turns_into_is_picked_by_the_keys_that_opened_it() {
    let (mut cx, pages) = with_blocks(vec![(5, pages::Kind::Paragraph, "Call the van")]);
    cx.update(&pages, |view, window, cx| {
        view.focus_row(5, window);
        view.turn_into_menu(window, cx);
    });
    cx.run_until_parked();
    assert!(holds_the_keys(&cx, &field_id(5)));
    cx.simulate_field_key(&field_id(5), "down");
    cx.simulate_field_key(&field_id(5), "enter");
    cx.run_until_parked();
    assert_eq!(typed_in(&cx, &field_id(5)), "Heading 1");
}

#[test]
fn the_keys_go_into_the_history_they_open_and_back_as_they_close_it() {
    let (mut cx, _) = with_blocks(removal_day());
    cx.simulate_focus(HISTORY);
    cx.simulate_enter(HISTORY);
    cx.run_until_parked();
    assert!(holds_the_keys(&cx, HISTORY_CLOSE));
    cx.simulate_enter(HISTORY_CLOSE);
    cx.run_until_parked();
    assert!(holds_the_keys(&cx, HISTORY));
    cx.simulate_clicks(HISTORY, 1);
    cx.run_until_parked();
    assert!(holds_the_keys(&cx, HISTORY), "a click leaves the keys");
}

#[test]
fn a_comment_mark_says_how_many_and_whether_they_are_open() {
    let mut cx = discussed(2000., |view| {
        *view.open_page.talk.parts = Loadable::Ready(vec![heard(5, 3)]);
    });
    let mark = |cx: &TestAppContext| {
        let aria = &cx.interactivity("pages-row-5-comments").aria;
        (aria.label.clone(), aria.expanded)
    };
    let (said, open) = mark(&cx);
    let said = said.expect("a name");
    assert!(said.starts_with(&format!("{} on ", words::comments(3))));
    assert!(said.contains("the block a menu opens from"), "{said}");
    assert_eq!(open, Some(false));
    cx.simulate_click("pages-row-5-comments");
    cx.run_until_parked();
    assert_eq!(mark(&cx).1, Some(true));
}
