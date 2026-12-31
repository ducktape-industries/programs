//! Cells written in the list, one after another, and what the network and other people make of it.
use super::*;

#[test]
fn a_cell_takes_words_at_once_and_enter_goes_on_to_the_row_under_it() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "cell-1-1");
    assert_eq!(
        cx.field_text("cell-1-1").as_deref(),
        Some("Northside Dental")
    );
    types(&mut cx, "cell-1-1", "Northside Smiles");
    enters(&mut cx, "cell-1-1");
    says(&cx, "Northside Smiles");
    assert_eq!(sent(&cx), [write(1, 1, "Northside Smiles")]);
    assert_eq!(has_the_keyboard(&cx).as_deref(), Some("cell-2-1"));
    settled(&mut cx);
    says(&cx, "Northside Smiles");
    assert_eq!(net.says(&["Name"])[0], "Northside Smiles");
}

#[test]
fn what_is_typed_is_read_as_its_column_takes_it() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    says(&cx, "$18,240.00");
    press(&mut cx, "cell-3-3");
    types(&mut cx, "cell-3-3", "1,234.5");
    key(&mut cx, "cell-3-3", "tab");
    says(&cx, "$1,234.50");
    assert_eq!(has_the_keyboard(&cx).as_deref(), Some("cell-3-4"));
    types(&mut cx, "cell-3-4", "about ten");
    enters(&mut cx, "cell-3-4");
    settled(&mut cx);
    says(&cx, "about ten");
    assert_eq!(net.says(&["Spent", "Orders"])[2], "1234.5 | about ten");
}

#[test]
fn today_is_the_day_where_the_reader_is() {
    let net = Net::started();
    let mut cx = handled(&net);
    cx.open::<Tables>();
    cx.simulate_offset(-660);
    seat(&mut cx, Some(ADA), "1");
    press(&mut cx, "cell-3-5");
    types(&mut cx, "cell-3-5", "today");
    enters(&mut cx, "cell-3-5");
    settled(&mut cx);
    assert_eq!(net.says(&["Last order"])[2], "2026-12-29");
}

#[test]
fn a_cell_left_as_it_was_sends_nothing_and_escape_lets_go_of_what_was_typed() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "cell-1-1");
    key(&mut cx, "cell-1-1", "down");
    types(&mut cx, "cell-2-1", "Nothing of it");
    key(&mut cx, "cell-2-1", "escape");
    assert_eq!(cx.field_text("cell-2-1").as_deref(), Some("Kaitaia Cafe"));
    key(&mut cx, "cell-2-1", "escape");
    assert_eq!(sent(&cx), []);
}

/// The editor has the whole value selected and both arrows go to the grid without a round trip.
#[track_caller]
fn ready_to_replace(cx: &TestAppContext, id: &str) {
    use view::wire::keyboard::{Key, Named};
    let view::wire::Node::Field {
        value,
        cursor,
        claims,
        ..
    } = cx.node(id)
    else {
        panic!("no editor at {id}");
    };
    assert!(!value.is_empty());
    assert_eq!(cursor.range(), 0..value.len());
    for key in [Named::ArrowLeft, Named::ArrowRight] {
        assert!(claims.iter().any(|claim| claim.key == Key::Named(key)));
    }
}

#[test]
fn a_date_is_picked_out_on_a_press_too() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "cell-1-5");
    ready_to_replace(&cx, "cell-1-5");
}

#[test]
fn a_cell_the_arrows_come_to_after_escape_takes_what_is_typed_there() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "cell-1-2");
    key(&mut cx, "cell-1-2", "escape");
    ready_to_replace(&cx, "cell-1-2");
    key(&mut cx, "cell-1-2", "escape");
    ready_to_replace(&cx, "cell-1-2");
    key(&mut cx, "cell-1-2", "right");
    ready_to_replace(&cx, "cell-1-3");
    assert_eq!(has_the_keyboard(&cx).as_deref(), Some("cell-1-3"));
    types(&mut cx, "cell-1-3", "1250.5");
    enters(&mut cx, "cell-1-3");
    settled(&mut cx);
    assert_eq!(net.says(&["Spent"])[0], "1250.5");
    assert_eq!(has_the_keyboard(&cx).as_deref(), Some("cell-2-3"));
    key(&mut cx, "cell-2-3", "escape");
    types(&mut cx, "cell-2-3", "7");
    key(&mut cx, "cell-2-3", "escape");
    assert_eq!(sent(&cx).len(), 1, "what Escape let go of is not written");
}

#[test]
fn what_somebody_else_writes_where_a_person_stands_is_there_to_be_typed_over() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "cell-2-1");
    key(&mut cx, "cell-2-1", "escape");
    let holds = |cx: &TestAppContext| match cx.node("cell-2-1") {
        view::wire::Node::Field { value, cursor, .. } => (value.clone(), cursor.range()),
        other => panic!("{other:?}"),
    };
    net.does(BO, write(2, 1, "Kaitaia Kitchen"));
    settled(&mut cx);
    assert_eq!(holds(&cx), ("Kaitaia Kitchen".to_owned(), 0..15));
    types(&mut cx, "cell-2-1", "Mine");
    net.does(BO, write(2, 1, "Theirs"));
    settled(&mut cx);
    assert_eq!(holds(&cx).0, "Mine");
}

#[test]
fn the_arrows_go_on_over_the_head_of_a_group_after_escape() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-group");
    picks(&mut cx, "Stage");
    press(&mut cx, "cell-1-1");
    key(&mut cx, "cell-1-1", "escape");
    key(&mut cx, "cell-1-1", "up");
    assert_eq!(has_the_keyboard(&cx).as_deref(), Some(crate::at::GRID));
    cx.simulate_key_down(crate::at::GRID, "enter");
    cx.run_until_parked();
    says_no(&cx, "Northside Dental");
    cx.simulate_key_down(crate::at::GRID, "enter");
    cx.run_until_parked();
    cx.simulate_key_down(crate::at::GRID, "down");
    cx.run_until_parked();
    assert_eq!(has_the_keyboard(&cx).as_deref(), Some("cell-1-1"));
}

#[test]
fn a_change_is_undone_and_done_again_from_where_it_is_told() {
    let net = Net::started();
    let mut cx = opened(&net, "1/row/3");
    press(&mut cx, "table-row-menu");
    picks(&mut cx, say!(delete_row));
    settled(&mut cx);
    says(&cx, say!(row_is_deleted));
    press(&mut cx, "tables-said-back");
    settled(&mut cx);
    says(&cx, say!(change_undone));
    assert_eq!(net.table(1).rows, 4);
    press(&mut cx, "tables-said-back");
    settled(&mut cx);
    says(&cx, say!(change_redone));
    assert_eq!(net.table(1).rows, 3);
}

#[test]
fn a_formula_says_which_column_it_waits_for() {
    let net = Net::started();
    let each = Kind::Calculates {
        formula: "{Spent} / {Orders}".into(),
        shown: None,
    };
    let column = NewColumn {
        name: "Each order".into(),
        kind: Some(each),
        ..NewColumn::default()
    };
    net.does(
        BO,
        Op::AddColumn {
            table: 1,
            column,
            before: None,
            from: None,
        },
    );
    net.does(BO, write(3, 4, "2"));
    let cx = opened(&net, "1");
    says_no(&cx, &say!(lacks, column = "Orders".to_owned()));
    net.does(BO, write(2, 4, ""));
    let cx = opened(&net, "1");
    says(&cx, &say!(lacks, column = "Orders".to_owned()));
    says_no(&cx, "#DIV/0!");
    net.does(BO, write(2, 4, "0"));
    let cx = opened(&net, "1");
    says(&cx, "#DIV/0!");
}

#[test]
fn a_cell_of_a_row_that_somebody_deleted_goes_back_and_says_why() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    net.does(
        BO,
        Op::Delete {
            table: 1,
            rows: vec![3],
            from: None,
        },
    );
    press(&mut cx, "cell-3-1");
    types(&mut cx, "cell-3-1", "Bay Bicycles");
    enters(&mut cx, "cell-3-1");
    assert!(cx.find("tables-said").is_some(), "{:?}", cx.texts());
    says_no(&cx, "Bay Bicycles");
    settled(&mut cx);
    says_no(&cx, "Bay Bikes");
}

#[test]
fn what_somebody_else_writes_shows_and_leaves_what_is_being_typed() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "cell-1-1");
    types(&mut cx, "cell-1-1", "Northside S");
    net.does(BO, write(2, 1, "Kaitaia Kitchen"));
    net.does(BO, write(1, 1, "Northside Limited"));
    settled(&mut cx);
    says(&cx, "Kaitaia Kitchen");
    assert_eq!(cx.field_text("cell-1-1").as_deref(), Some("Northside S"));
    enters(&mut cx, "cell-1-1");
    settled(&mut cx);
    assert_eq!(net.says(&["Name"])[0], "Northside S");
}

#[test]
fn a_row_is_begun_on_the_last_line_and_goes_on_from_there() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    let first = format!("cell-{}-1", u64::MAX);
    press(&mut cx, &first);
    types(&mut cx, &first, "Tui Books");
    key(&mut cx, &first, "tab");
    let stage = format!("cell-{}-2", u64::MAX);
    assert_eq!(has_the_keyboard(&cx).as_deref(), Some(&stage[..]));
    let began = Op::Add {
        table: 1,
        columns: vec!["#1".into()],
        rows: vec![vec!["Tui Books".into()]],
        today: Some("2026-12-30".into()),
        from: None,
    };
    assert_eq!(sent(&cx), [began]);
    key(&mut cx, &stage, "tab");
    let spent = format!("cell-{}-3", u64::MAX);
    types(&mut cx, &spent, "40");
    enters(&mut cx, &spent);
    settled(&mut cx);
    assert_eq!(sent(&cx)[1], write(5, 3, "40"));
    assert_eq!(net.says(&["Name", "Spent"])[4], "Tui Books | 40");
    let times = cx
        .texts()
        .iter()
        .filter(|text| *text == "Tui Books")
        .count();
    assert_eq!(times, 1, "{:?}", cx.texts());
}

fn list_opens(cx: &mut TestAppContext) {
    cx.simulate_bounds("table-list-anchor", (300., 200.), (144., 32.));
    cx.run_until_parked();
}

#[test]
fn a_choice_is_picked_from_its_column_or_added_to_it() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "cell-3-2");
    list_opens(&mut cx);
    press(&mut cx, "cell-3-2-list-Regular");
    assert_eq!(sent(&cx), [write(3, 2, "Regular")]);
    key(&mut cx, "cell-3-2", "down");
    key(&mut cx, "cell-4-2", "enter");
    list_opens(&mut cx);
    types(
        &mut cx,
        &view::design::picker_search("cell-4-2-list"),
        "VIP",
    );
    press(&mut cx, &say!(add_choice, choice = "VIP".to_owned()));
    settled(&mut cx);
    let edit = ColumnEdit::AddChoice("VIP".into());
    let added = Op::EditColumn {
        table: 1,
        column: "#2".into(),
        edit,
        from: None,
    };
    assert_eq!(sent(&cx)[1..], [added, write(4, 2, "VIP")]);
    assert_eq!(net.says(&["Stage"]), ["Quiet", "Regular", "Regular", "VIP"]);
}

#[test]
fn words_typed_into_a_cell_of_a_choice_look_for_it_at_once() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "cell-1-1");
    key(&mut cx, "cell-1-1", "tab");
    types(&mut cx, "cell-1-2", "le");
    list_opens(&mut cx);
    let search = view::design::picker_search("cell-1-2-list");
    assert_eq!(has_the_keyboard(&cx).as_deref(), Some(search.as_ref()));
    assert!(cx.find("cell-1-2-list-Lead").is_some());
    assert!(cx.find("cell-1-2-list-Quiet").is_none());
    assert_eq!(sent(&cx), []);
    enters(&mut cx, &search);
    assert_eq!(sent(&cx), [write(1, 2, "Lead")]);
    key(&mut cx, "cell-1-2", "down");
    types(&mut cx, "cell-2-2", "reg");
    key(&mut cx, "cell-2-2", "tab");
    assert_eq!(sent(&cx).len(), 1, "it was that one already");
    types(&mut cx, "cell-2-3", "7");
    enters(&mut cx, "cell-2-3");
    settled(&mut cx);
    assert_eq!(net.says(&["Stage"])[..2], ["Lead", "Regular"]);
}

#[test]
fn tab_in_an_open_list_goes_on_and_takes_only_what_was_looked_for_or_walked_to() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "cell-1-2");
    list_opens(&mut cx);
    let search = view::design::picker_search("cell-1-2-list");
    key(&mut cx, &search, "tab");
    assert_eq!(sent(&cx), [], "it is quiet still");
    assert_eq!(has_the_keyboard(&cx).as_deref(), Some("cell-1-3"));
    key(&mut cx, "cell-1-3", "shift-tab");
    key(&mut cx, "cell-1-2", "enter");
    list_opens(&mut cx);
    key(&mut cx, &search, "up");
    key(&mut cx, &search, "shift-tab");
    let before_quiet = [write(1, 2, "Regular")];
    assert_eq!(
        sent(&cx),
        before_quiet,
        "the list opens at what the cell holds"
    );
    assert_eq!(has_the_keyboard(&cx).as_deref(), Some("cell-1-1"));
    key(&mut cx, "cell-1-1", "tab");
    key(&mut cx, "cell-1-2", "enter");
    list_opens(&mut cx);
    types(&mut cx, &search, "le");
    key(&mut cx, &search, "tab");
    settled(&mut cx);
    assert_eq!(net.says(&["Stage"])[0], "Lead");
    assert_eq!(has_the_keyboard(&cx).as_deref(), Some("cell-1-3"));
}

#[test]
fn a_choice_that_was_looked_for_and_given_up_stays_as_it_was_and_one_emptied_is_empty() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "cell-1-1");
    key(&mut cx, "cell-1-1", "tab");
    types(&mut cx, "cell-1-2", "le");
    key(&mut cx, "cell-1-2", "escape");
    key(&mut cx, "cell-1-2", "down");
    assert_eq!(sent(&cx), []);
    types(&mut cx, "cell-2-2", "");
    key(&mut cx, "cell-2-2", "down");
    settled(&mut cx);
    assert_eq!(net.says(&["Stage"])[..2], ["Quiet", ""]);
}

#[test]
fn a_person_is_looked_up_by_name_and_kept_by_number() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    says(&cx, "Bo Rangi");
    press(&mut cx, "cell-3-6");
    list_opens(&mut cx);
    types(&mut cx, &view::design::picker_search("cell-3-6-list"), "bo");
    press(&mut cx, "cell-3-6-list-Bo Rangi");
    assert_eq!(sent(&cx), [write(3, 6, "<@30>")]);
}

/// Nobody knows yet who is looked for, until what this gives back is run.
fn identity_is_slow(cx: &TestAppContext) -> impl Fn(&mut TestAppContext) + use<> {
    cx.host().never::<Asked<identity_role::Contract>>();
    |cx| {
        let host = cx.host();
        host.handle::<Asked<identity_role::Contract>>(|asked| Ok(who(&asked)));
        host.answer_held::<Asked<identity_role::Contract>>();
        cx.run_until_parked();
    }
}

#[test]
fn a_person_entered_before_anybody_was_found_is_whom_the_words_find() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    let answers = identity_is_slow(&cx);
    press(&mut cx, "cell-3-6");
    list_opens(&mut cx);
    let search = view::design::picker_search("cell-3-6-list");
    types(&mut cx, &search, "bo");
    enters(&mut cx, &search);
    assert_eq!(sent(&cx), [], "nobody is known yet");
    answers(&mut cx);
    assert_eq!(sent(&cx), [write(3, 6, "<@30>")]);
}

#[test]
fn a_name_typed_into_the_cell_and_left_by_tab_goes_on_once_its_person_is_known() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "cell-3-5");
    key(&mut cx, "cell-3-5", "tab");
    let answers = identity_is_slow(&cx);
    types(&mut cx, "cell-3-6", "ada");
    key(&mut cx, "cell-3-6", "tab");
    assert_eq!(sent(&cx), []);
    answers(&mut cx);
    assert_eq!(sent(&cx), [write(3, 6, "<@21>")]);
    assert_eq!(has_the_keyboard(&cx).as_deref(), Some("cell-3-7"));
}

#[test]
fn words_that_find_nobody_put_nobody_into_the_cell() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "cell-3-6");
    list_opens(&mut cx);
    let answers = identity_is_slow(&cx);
    let search = view::design::picker_search("cell-3-6-list");
    types(&mut cx, &search, "zoe");
    enters(&mut cx, &search);
    answers(&mut cx);
    enters(&mut cx, &search);
    assert_eq!(sent(&cx), []);
}

#[test]
fn a_press_or_space_ticks_yes_and_again_no() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "cell-3-7");
    key(&mut cx, "cell-3-7", "space");
    settled(&mut cx);
    assert_eq!(net.says(&["Paid"])[2], "yes");
    press(&mut cx, "cell-3-7-press");
    settled(&mut cx);
    assert_eq!(net.says(&["Paid"])[2], "no");
}

#[test]
fn a_row_begun_in_one_table_is_never_taken_for_one_begun_in_another() {
    let net = Net::started();
    let named = |name: &str| NewColumn {
        name: name.into(),
        ..NewColumn::default()
    };
    let stock = Op::Create {
        name: "Stock".into(),
        columns: vec![named("What"), named("Where")],
        from: None,
    };
    net.does(ADA, stock);
    let rows = (1..=6).map(|at| vec![format!("Nut {at}")]);
    let nuts = Op::Add {
        table: 2,
        columns: vec!["What".into()],
        rows: rows.collect(),
        today: None,
        from: None,
    };
    net.does(ADA, nuts);
    let mut cx = opened(&net, "1");
    cx.host().never::<Submit<Contract>>();
    let first = format!("cell-{}-1", u64::MAX);
    press(&mut cx, &first);
    types(&mut cx, &first, "Tui Books");
    enters(&mut cx, &first);
    cx.host().stream::<HostRoute>().send("2".into());
    cx.run_until_parked();
    let second = format!("cell-{}-1", u64::MAX - 1);
    press(&mut cx, &second);
    types(&mut cx, &second, "Nails");
    key(&mut cx, &second, "tab");
    let of = net.clone();
    cx.host()
        .handle::<Submit<Contract>>(move |op| Ok(applied(of.send(ADA, op).expect("the op lands"))));
    cx.host().answer_held::<Submit<Contract>>();
    settled(&mut cx);
    let place = format!("cell-{}-2", u64::MAX - 1);
    types(&mut cx, &place, "Shelf 2");
    enters(&mut cx, &place);
    settled(&mut cx);
    assert_eq!(net.says(&["Name"])[4], "Tui Books");
    let nuts = net.says_of(2, &["What", "Where"]);
    assert_eq!(nuts[4..], ["Nut 5 | ", "Nut 6 | ", "Nails | Shelf 2"]);
}

#[test]
fn a_new_table_is_typed_in_at_once() {
    let net = Net::empty();
    let mut cx = opened(&net, "");
    press(&mut cx, "tables-new");
    settled(&mut cx);
    let first = format!("cell-{}-1", u64::MAX);
    assert_eq!(has_the_keyboard(&cx).as_deref(), Some(&first[..]));
    types(&mut cx, &first, "Tui Books");
    enters(&mut cx, &first);
    settled(&mut cx);
    assert_eq!(net.says(&["#1"]), ["Tui Books"]);
}
