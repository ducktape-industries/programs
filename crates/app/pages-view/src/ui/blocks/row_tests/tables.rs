use super::*;
use crate::hand::field_id;
use crate::words;

const TABLE: u64 = 6;

fn opened(tree: Tree) -> (TestAppContext, Entity<Pages>) {
    let mut cx = TestAppContext::new();
    let host = cx.host();
    host.never::<view::methods::Query<pages::Pages>>();
    host.never::<view::methods::Query<identity::Identity>>();
    host.never::<view::methods::Query<chat::Chat>>();
    host.never::<view::methods::Submit<pages::Pages>>();
    host.handle::<view::methods::HostRandom>(|len| Ok(vec![14; len as usize]));
    let pages = cx.open::<Pages>();
    cx.simulate_resize(1800., 1000.);
    cx.update(&pages, |view, _, cx| {
        view.me = Some(15);
        let mut doc = Doc::of(page(), Sync::of(1, 0, tree), 100);
        doc.by = view.me;
        view.doc = Some(doc);
        cx.notify();
    });
    cx.run_until_parked();
    (cx, pages)
}

fn one_empty_block(id: u64) -> Tree {
    let title = pages::PageBlock {
        id: pages::TITLE,
        parent: None,
        pos: vec![1],
        kind: pages::Kind::Title,
        text: "Moving day".into(),
        marks: Vec::new(),
        checked: false,
        rev: 1,
        by: 15,
    };
    let empty = pages::PageBlock {
        id,
        pos: vec![2],
        kind: pages::Kind::Paragraph,
        text: String::new(),
        ..title.clone()
    };
    Tree::of(vec![title, empty])
}

fn holds(cx: &mut TestAppContext, pages: &Entity<Pages>) -> Vec<Vec<String>> {
    cx.update(pages, |view, _, _| {
        let table = view.doc.as_ref().and_then(|doc| doc.row(TABLE));
        let rows = &table.expect("the table").block.rows;
        (rows.iter())
            .map(|row| row.iter().map(|cell| cell.text.clone()).collect())
            .collect()
    })
}

fn kinds(cx: &mut TestAppContext, pages: &Entity<Pages>) -> Vec<Kind> {
    cx.update(pages, |view, _, _| {
        let doc = view.doc.as_ref().expect("the page");
        doc.rows.iter().map(|row| row.block.kind.clone()).collect()
    })
}

fn written_in(cx: &TestAppContext) -> String {
    let field = cx.focused().expect("the caret stands in a field");
    let Node::Field { options, .. } = field else {
        panic!("the caret stands in a field");
    };
    options.label.clone()
}

fn presses(cx: &mut TestAppContext, key: &str) {
    let field = cx.focused().and_then(Node::key).map(str::to_owned);
    cx.simulate_field_key(&field.expect("the caret stands in a field"), key);
    cx.run_until_parked();
}

fn picks(cx: &mut TestAppContext, block: u64, words: &str, kind: &str) {
    let field = field_id(block);
    for typed in [
        words.to_owned(),
        format!("{words}/"),
        format!("{words}/{kind}"),
    ] {
        cx.simulate_input(&field, &typed);
        cx.run_until_parked();
    }
    cx.simulate_focus(&field);
    presses(cx, "enter");
}

#[test]
fn enter_goes_down_a_table_and_past_its_last_row_makes_a_new_one_that_backspace_takes_back() {
    let (mut cx, pages) = opened(table());
    let whole = holds(&mut cx, &pages);
    cx.simulate_focus(&cell_of(2, 0, 1));
    presses(&mut cx, "enter");
    assert_eq!(written_in(&cx), words::cell(1, 1, "What"));
    assert_eq!(holds(&mut cx, &pages), whole, "there was a row to go to");
    presses(&mut cx, "enter");
    assert_eq!(written_in(&cx), words::cell(2, 1, "What"));
    let mut grown = whole.clone();
    grown.push(vec![String::new(); 2]);
    assert_eq!(holds(&mut cx, &pages), grown);
    presses(&mut cx, "backspace");
    assert_eq!(written_in(&cx), words::cell(1, 1, "What"));
    assert_eq!(holds(&mut cx, &pages), whole);
    presses(&mut cx, "backspace");
    assert_eq!(holds(&mut cx, &pages), whole, "a row with words stays");
}

#[test]
fn a_new_row_and_its_cells_are_written_under_the_table_and_nothing_else_is() {
    let (mut cx, _) = opened(table());
    cx.simulate_focus(&cell_of(2, 1, 0));
    presses(&mut cx, "enter");
    let sent = cx.host().requests::<view::methods::Submit<pages::Pages>>();
    let edits: Vec<_> = (sent.into_iter())
        .flat_map(|op| match op {
            pages::Op::Edit { edits, .. } => edits,
            _ => Vec::new(),
        })
        .collect();
    let told: Vec<_> = (edits.iter())
        .map(|edit| match edit {
            pages::BlockEdit::Insert { parent, kind, .. } => (*parent, kind.clone()),
            other => panic!("a new row changes nothing that stood: {other:?}"),
        })
        .collect();
    let [(under, row), (one, first), (other, second)] = told.as_slice() else {
        panic!("a row and its two cells: {told:?}");
    };
    assert_eq!((*under, row), (Some(TABLE), &Kind::Row));
    assert_eq!((first, second), (&Kind::Cell, &Kind::Cell));
    assert!(one.is_some() & (one == other), "both under the new row");
}

#[test]
fn a_table_picked_in_an_empty_block_takes_its_place_and_the_caret_its_first_cell() {
    let (mut cx, pages) = opened(one_empty_block(TABLE));
    picks(&mut cx, TABLE, "", "table");
    let blank = vec![vec![String::new(); 2]; 2];
    assert_eq!(holds(&mut cx, &pages), blank);
    let stands = kinds(&mut cx, &pages);
    assert_eq!(stands.len(), 2, "the title and the table: {stands:?}");
    assert_eq!(written_in(&cx), words::cell(0, 0, ""));
    presses(&mut cx, "backspace");
    let stands = kinds(&mut cx, &pages);
    assert_eq!(stands, [Kind::Title, Kind::Paragraph]);
    let caret = cx.focused().and_then(Node::key);
    assert_eq!(caret, Some(field_id(TABLE).as_str()));
}

#[test]
fn a_block_picked_after_words_stands_under_them_and_the_caret_goes_on_past_it() {
    let (mut cx, pages) = opened(one_empty_block(5));
    picks(&mut cx, 5, "What goes last ", "table");
    let stands = kinds(&mut cx, &pages);
    assert!(matches!(
        stands.as_slice(),
        [Kind::Title, Kind::Paragraph, Kind::Table { .. }]
    ));
    assert_eq!(written_in(&cx), words::cell(0, 0, ""));
    let (mut cx, pages) = opened(one_empty_block(5));
    picks(&mut cx, 5, "", "divider");
    let stands = kinds(&mut cx, &pages);
    assert_eq!(stands, [Kind::Title, Kind::Divider, Kind::Paragraph]);
    assert_eq!(written_in(&cx), words::kind(&Kind::Paragraph));
}

#[test]
fn a_table_with_words_takes_no_other_kind_and_the_phones_bar_offers_none() {
    let (mut cx, pages) = opened(table());
    let whole = holds(&mut cx, &pages);
    cx.update(&pages, |view, _, cx| {
        view.turn(TABLE, Kind::Bullet { indent: 0 }, cx)
    });
    cx.run_until_parked();
    assert_eq!(holds(&mut cx, &pages), whole);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    cx.simulate_focus(&cell_of(2, 0, 0));
    presses(&mut cx, "enter");
    for kind in ["pages-bar-list", "pages-bar-todo"] {
        assert_eq!(cx.interactivity(kind).aria.disabled, Some(true), "{kind}");
    }
}
