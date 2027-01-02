use super::standing::{hears, writes_in};
use super::*;
use crate::block::Shape;
use crate::hand::field_id;
use crate::words;
use view::MouseDownEvent;

const TABLE: u64 = 6;

fn opened(tree: Tree) -> (TestAppContext, Entity<Pages>) {
    let mut cx = on_a_network();
    let host = cx.host();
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

const WEEK: [&[&str]; 3] = [&["When", "What"], &["Tuesday", "keys"], &["Friday", "van"]];
const ASKS: [&str; 4] = [
    "pages-table-add-row",
    "pages-table-add-column",
    "pages-table-delete-row",
    "pages-table-delete-column",
];
const UNDO: &str = "pages-table-undo-delete";

fn asks(cx: &mut TestAppContext, ask: &str) {
    cx.simulate_click(ask);
    cx.run_until_parked();
}

fn said(rows: &[&[&str]]) -> Vec<Vec<String>> {
    let words = |row: &&[&str]| row.iter().map(|cell| cell.to_string()).collect();
    rows.iter().map(words).collect()
}

#[test]
fn the_words_under_a_table_add_and_delete_beside_the_carets_cell() {
    for (ask, stands, lands) in [
        (
            ASKS[0],
            said(&[WEEK[0], WEEK[1], &["", ""], WEEK[2]]),
            (2, 0, "When"),
        ),
        (
            ASKS[1],
            said(&[
                &["When", "", "What"],
                &["Tuesday", "", "keys"],
                &["Friday", "", "van"],
            ]),
            (1, 1, ""),
        ),
        (ASKS[2], said(&[WEEK[0], WEEK[2]]), (1, 0, "When")),
        (
            ASKS[3],
            said(&[&["What"], &["keys"], &["van"]]),
            (1, 0, "What"),
        ),
    ] {
        let (mut cx, pages) = opened(table_of(&WEEK));
        cx.simulate_focus(&cell_of(2, 1, 0));
        cx.run_until_parked();
        asks(&mut cx, ask);
        assert_eq!(holds(&mut cx, &pages), stands, "{ask}");
        let (line, column, head) = lands;
        assert_eq!(written_in(&cx), words::cell(line, column, head), "{ask}");
    }
}

#[test]
fn undo_stands_under_a_table_while_the_last_thing_done_was_a_deletion_there() {
    for ask in &ASKS[2..] {
        let (mut cx, pages) = opened(table_of(&WEEK));
        cx.simulate_focus(&cell_of(2, 1, 1));
        cx.run_until_parked();
        assert!(cx.find(UNDO).is_none(), "nothing was deleted");
        asks(&mut cx, ask);
        asks(&mut cx, UNDO);
        assert_eq!(holds(&mut cx, &pages), said(&WEEK), "{ask}");
        assert!(cx.find(UNDO).is_none(), "{ask} is undone");
        asks(&mut cx, ASKS[2]);
        asks(&mut cx, ASKS[3]);
        asks(&mut cx, UNDO);
        asks(&mut cx, UNDO);
        assert_eq!(holds(&mut cx, &pages), said(&WEEK), "both, the last first");
        asks(&mut cx, ask);
        asks(&mut cx, ASKS[0]);
        assert!(cx.find(UNDO).is_none(), "a row was asked for since");
    }
}

#[test]
fn what_was_deleted_comes_back_beside_what_someone_else_did_to_the_table_meanwhile() {
    const HEAD_ROW: u64 = 7;
    const WHAT: u64 = 9;
    for ask in &ASKS[2..] {
        let (mut cx, pages) = opened(table_of(&WEEK));
        cx.simulate_focus(&cell_of(2, 1, 0));
        cx.run_until_parked();
        asks(&mut cx, ask);
        cx.update(&pages, |view, _, cx| {
            hears(view, 2, writes_in(WHAT));
            hears(view, 3, pages::Change::Removed { block: HEAD_ROW });
            cx.notify();
        });
        cx.run_until_parked();
        asks(&mut cx, UNDO);
        assert_eq!(holds(&mut cx, &pages), said(&WEEK[1..]), "{ask}");
        assert!(cx.find(UNDO).is_none(), "{ask} is undone");
    }
}

#[test]
fn the_only_row_or_column_is_emptied_first_and_an_empty_table_goes() {
    let row: [&[&str]; 1] = [&["When", "What"]];
    let column: [&[&str]; 2] = [&["When"], &["Tuesday"]];
    for (lines, ask) in [(&row[..], ASKS[2]), (&column[..], ASKS[3])] {
        let columns = lines[0].len();
        let (mut cx, pages) = opened(table_of(lines));
        cx.simulate_focus(&cell_of(columns, 0, 0));
        cx.run_until_parked();
        asks(&mut cx, ask);
        let blank = vec![vec![String::new(); columns]; lines.len()];
        assert_eq!(holds(&mut cx, &pages), blank);
        asks(&mut cx, UNDO);
        assert_eq!(holds(&mut cx, &pages), said(lines));
        asks(&mut cx, ask);
        asks(&mut cx, ask);
        let stands = kinds(&mut cx, &pages);
        assert!(!stands.iter().any(Kind::is_table), "{stands:?}");
    }
}

#[test]
fn a_tables_words_show_while_the_caret_is_in_it_and_keep_their_room_while_it_is_not() {
    let (mut cx, _) = opened(table_of(&WEEK));
    let foot = "pages-table-6-foot";
    let room = drawn_height(&cx, foot);
    assert!(ASKS.iter().all(|ask| cx.find(ask).is_none()));
    cx.simulate_focus(&cell_of(2, 1, 0));
    cx.run_until_parked();
    assert!(ASKS.iter().all(|ask| cx.find(ask).is_some()));
    assert_eq!(drawn_height(&cx, foot), room);
    cx.simulate_mouse_down("pages-row-5", MouseDownEvent::default());
    cx.run_until_parked();
    assert!(ASKS.iter().all(|ask| cx.find(ask).is_none()));
}

#[test]
fn a_table_with_words_takes_no_other_kind_and_the_phones_bar_offers_its_rows_and_columns() {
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
    for kind in ["pages-bar-list", "pages-bar-todo", "pages-table-6-foot"] {
        assert!(cx.find(kind).is_none(), "{kind}");
    }
    let bar = cx.node("pages-keyboard-bar").children();
    let bar: Vec<_> = bar.iter().filter_map(Node::key).collect();
    let [
        "pages-bar-add",
        "pages-bar-undo",
        asks @ ..,
        "pages-bar-comment",
    ] = bar.as_slice()
    else {
        panic!("a bar of controls: {bar:?}");
    };
    assert_eq!(asks, ASKS);
}

#[test]
fn a_line_made_a_list_or_a_to_do_on_the_phones_bar_is_written_on_in() {
    for (tool, kind) in [
        ("pages-bar-list", Kind::Bullet { indent: 0 }),
        ("pages-bar-todo", Kind::Todo { indent: 0 }),
    ] {
        let (mut cx, pages) = opened(one_empty_block(5));
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
        let line = field_id(5);
        cx.simulate_focus(&line);
        cx.run_until_parked();
        cx.simulate_press(tool);
        cx.run_until_parked();
        assert_eq!(kinds(&mut cx, &pages), [Kind::Title, kind], "{tool}");
        let types_in = cx.focused().and_then(Node::key);
        assert_eq!(types_in, Some(line.as_str()), "{tool}");
    }
}

fn drawn_width(cx: &TestAppContext, id: &str) -> f32 {
    let drawn = view::testing::drawn_px(cx.style(id).size.width);
    drawn.unwrap_or_else(|| panic!("{id} draws a width of its own"))
}

fn drawn_height(cx: &TestAppContext, id: &str) -> f32 {
    let drawn = view::testing::drawn_px(cx.style(id).size.height);
    drawn.unwrap_or_else(|| panic!("{id} draws a height of its own"))
}

#[test]
fn a_table_leaves_room_for_the_comments_beside_it_so_its_last_column_is_whole() {
    let (margin, gutter, borders) = (24., 12., 2.);
    let around = margin + gutter + borders;
    for (comments, mark, overhang) in [
        (0, "pages-row-6-comment", 8.),
        (2, "pages-row-6-comments", 0.),
    ] {
        let (mut cx, pages) = paged(600., false, |view| {
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, table()), 100));
            let heard = (comments > 0).then(|| heard(TABLE, comments));
            *view.open_page.talk.parts = Loadable::Ready(heard.into_iter().collect());
        });
        let columns: f32 = columns_laid_out(&mut cx, &pages, (0, comments as usize))
            .iter()
            .sum();
        let bar = f32::from(design::bar_room(false));
        let width = columns + drawn_width(&cx, mark) - overhang + around + bar;
        assert!((width - 600.).abs() < 0.05, "{comments} comments: {width}");
    }
}

#[test]
fn on_a_phone_a_commented_table_keeps_its_width_and_its_count_stands_over_it() {
    let drawn = |comments: u64| {
        let (cx, _) = paged(390., true, |view| {
            view.doc = Some(Doc::of(page(), Sync::of(1, 0, table()), 100));
            let heard = (comments > 0).then(|| heard(TABLE, comments));
            *view.open_page.talk.parts = Loadable::Ready(heard.into_iter().collect());
        });
        cx
    };
    let (bare, said) = (drawn(0), drawn(2));
    let margin = |cx: &TestAppContext| cx.style("pages-row-6-7").margin.right;
    assert_eq!(margin(&said), margin(&bare));
    assert!(said.find("pages-row-6-7-lane").is_none());
    let count = "pages-row-6-comments";
    let whole = said.node("pages-row-6-7-whole");
    assert!(drawn_deferred(whole, false, count).is_some());
    let band = said.node("pages-row-6-7-band");
    assert!(drawn_deferred(band, false, count).is_none());
    assert!(bare.find(count).is_none());
}

#[test]
fn a_commented_table_keeps_its_lines_in_step_as_a_touch_pane_narrows() {
    let (mut cx, _) = paged(1000., true, |view| {
        view.doc = Some(Doc::of(page(), Sync::of(1, 0, table()), 100));
        *view.open_page.talk.parts = Loadable::Ready([heard(TABLE, 2)].into_iter().collect());
    });
    assert!(cx.find("pages-row-6-7-lane").is_some());
    cx.simulate_resize(390., 1000.);
    cx.run_until_parked();
    assert!(cx.find("pages-row-6-7-lane").is_none());
    let margin = |line: &str| cx.style(line).margin.right;
    assert_eq!(margin("pages-row-6-7"), margin("pages-row-6-10"));
}

/// A line may have fewer cells than the others, as one written short in markdown has.
#[test]
fn a_column_is_as_wide_where_a_line_has_no_cell_as_where_one_holds_words() {
    let (cx, _) = opened(table_of(&[&["When", "What", "Who"], &["Tuesday"]]));
    let least = design::least_column(design::POINTER.body).0;
    assert!(least > crate::ui::blocks::cell_insets());
    for line in ["pages-table-6-7", "pages-table-6-11"] {
        let children = cx.node(line).children();
        let grid = children.first().expect("the line's grid").children();
        assert!(grid.len() >= 3, "{line}");
        for column in grid.iter().take(3) {
            let style = &cx.styles()[column.style().expect("a width")];
            assert_eq!(style.flex_basis, Some(view::Rems(least).into()), "{line}");
            assert_eq!((style.flex_grow, style.flex_shrink), (Some(1.), Some(0.)));
        }
    }
}

#[test]
fn a_table_in_a_toggle_draws_each_of_its_lines_in_the_room_the_toggle_leaves() {
    let toggle = (pages::Kind::Toggle { open: true }, Some(5));
    let lines: [&[&str]; 3] = [&["When", "What"], &["Tuesday", "keys"], &["Friday", "van"]];
    let (mut cx, pages) = opened(table_after(toggle, &lines));
    let laid = cx.update(&pages, |view, _, _| view.doc.as_ref().map(Doc::laid));
    assert_eq!(laid.expect("the page").tables, [(TABLE, 1)]);
    let mut wide = |depth| -> f32 { columns_laid_out(&mut cx, &pages, (depth, 0)).iter().sum() };
    let (inside, whole) = (wide(1), wide(0));
    assert!((whole - inside - 24.).abs() < 0.05, "{inside} in {whole}");
    cx.simulate_focus(&cell_of(2, 2, 0));
    presses(&mut cx, "enter");
    assert_eq!(written_in(&cx), words::cell(3, 0, "When"));
    assert_eq!(holds(&mut cx, &pages).len(), 4);
}

#[test]
fn another_in_a_table_in_a_toggle_stands_beside_the_line_they_write_in() {
    let toggle = (pages::Kind::Toggle { open: true }, Some(5));
    let lines: [&[&str]; 3] = [&["When", "What"], &["Tuesday", "keys"], &["Friday", "van"]];
    let (mut cx, pages) = opened(table_after(toggle, &lines));
    for (cell, stands) in [(11, 1), (14, 2)] {
        cx.update(&pages, |view, _, cx| {
            view.hears_editing(17, cell, cx);
            cx.notify();
        });
        cx.run_until_parked();
        for line in 0..3 {
            let here = cx.find(&format!("pages-row-{TABLE}-{line}-here"));
            assert_eq!(here.is_some(), line == stands, "{cell}: line {line}");
        }
    }
}

fn eight_columns(view: &mut Pages) {
    let line = ["Monday"; 8];
    view.doc = Some(Doc::of(
        page(),
        Sync::of(1, 0, table_of(&[&line, &line])),
        100,
    ));
}

fn slides(cx: &TestAppContext) -> (bool, Option<view::wire::Pans>) {
    let line = cx.interactivity("pages-table-6-7");
    (line.on_scroll_wheel.is_some(), line.pans)
}

#[test]
fn a_table_of_many_columns_on_a_phone_leaves_each_room_to_read_and_slides_to_the_rest() {
    let (cx, _) = paged(390., true, eight_columns);
    let six_letters_and_insets = 7. * 15.;
    for line in 0..2 {
        for column in 0..8 {
            let style = cx.style(&format!("{}-box", cell_of(8, line, column)));
            let width = view::testing::drawn_px(style.flex_basis).unwrap_or_default();
            assert!(
                (width - six_letters_and_insets).abs() < 0.05,
                "line {line}, column {column}: {width}"
            );
        }
    }
    assert_eq!(slides(&cx), (true, Some(view::wire::Pans::Left)));
    assert!(cx.find("pages-table-6-bar").is_none(), "a finger slides it");
}

#[test]
fn a_pointer_slides_a_table_wider_than_its_pane_by_the_bar_under_it() {
    use view::wire::Pans;
    let bar = "pages-table-6-bar";
    let (mut cx, _) = paged(390., false, eight_columns);
    assert_eq!(slides(&cx), (true, Some(Pans::Left)));
    for (dragged, stands) in [
        (40., None),
        (4000., Some(Pans::Right)),
        (-4000., Some(Pans::Left)),
    ] {
        cx.simulate_drag(bar, dragged, 0.);
        cx.run_until_parked();
        assert_eq!(slides(&cx), (true, stands), "dragged by {dragged}");
    }
    cx.simulate_focus(bar);
    for (key, stands) in [
        ("right", None),
        ("end", Some(Pans::Right)),
        ("left", None),
        ("home", Some(Pans::Left)),
    ] {
        cx.simulate_key_down(bar, key);
        cx.run_until_parked();
        assert_eq!(slides(&cx), (true, stands), "{key}");
    }
    let (cx, _) = paged(390., false, |view| {
        view.doc = Some(Doc::of(page(), Sync::of(1, 0, table()), 100));
    });
    assert!(cx.find(bar).is_none(), "two columns fit");
}

#[test]
fn a_table_that_would_fit_but_for_the_pages_scroll_bar_is_slid() {
    let (mut cx, pages) = paged(700., false, |view| {
        let line = ["Monday"; 5];
        let table = table_of(&[&line, &line]);
        view.doc = Some(Doc::of(page(), Sync::of(1, 0, table), 100));
    });
    let least = cx.update(&pages, |view, _, cx| {
        let k = crate::ui::kit(view, design::POINTER, cx);
        let row = view.doc.as_ref().and_then(|doc| doc.row(TABLE));
        let least = crate::ui::blocks::least_lane_of(view, TABLE, (0, 0), &k);
        let table = crate::ui::blocks::table_of(view, row.expect("the table"), (0, least), &k);
        let around = view::design::space::XL.0 + table.least_lane.0;
        table.columns.narrowest() + table.beside + around
    });
    let least = least * f32::from(cx.rem_size());
    let bar = f32::from(design::bar_room(false));
    for (pane, is_slid) in [(least + bar + 1., false), (least + 1., true)] {
        cx.simulate_resize(pane, 1000.);
        cx.run_until_parked();
        assert_eq!(slides(&cx).0, is_slid, "{pane} wide");
    }
}
