//! Columns of a kind somebody made: how one is picked, and what its cells show, take and open.
use tables_contract::{Filter, Offered, Pick, Test, examples};
use view::methods::LinkVisit;
use view::testing::drawn_px;
use view::testing::laid::laid;

use super::*;

/// Orders in table 1 are kind 1, one to five drawn as dots, made by Bo for Ada.
fn with_a_roast() -> Net {
    let net = Net::started();
    net.does(BO, roast());
    let kind = ColumnEdit::Kind {
        kind: Kind::Made(1),
        choices: None,
    };
    net.does(ADA, orders(kind));
    net.does(ADA, write(1, 4, "2"));
    net.does(ADA, write(2, 4, "5"));
    net
}

fn roast() -> Op {
    let mut op = examples::make_kind();
    if let Op::MakeKind { whom, .. } = &mut op {
        *whom = Some(ADA);
    }
    op
}

fn orders(edit: ColumnEdit) -> Op {
    Op::EditColumn {
        table: 1,
        column: "Orders".into(),
        edit,
        from: None,
    }
}

/// Table 1 with `column` turned into a kind of `kept` whose list calls these values so.
fn with_a_list(kept: Kind, offers: &[(&str, &str)], column: &str) -> Net {
    let net = Net::started();
    let offers = offers.iter().map(|(value, says)| Offered {
        value: (*value).into(),
        says: Some((*says).into()),
    });
    let made = Op::MakeKind {
        name: "Listed".into(),
        icon: None,
        kind: kept,
        takes: None,
        shows: None,
        opens: None,
        offers: Some(offers.collect()),
        whom: None,
        from: None,
    };
    net.does(BO, made);
    let kind = ColumnEdit::Kind {
        kind: Kind::Made(1),
        choices: None,
    };
    let turned = Op::EditColumn {
        table: 1,
        column: column.into(),
        edit: kind,
        from: None,
    };
    net.does(ADA, turned);
    net
}

/// A view of table 1 that lets through the rows where `column` is what is `written`.
fn only(column: &str, written: &str) -> Op {
    let filter = Filter {
        column: column.into(),
        test: Test::Is,
        values: Some(vec![written.into()]),
    };
    Op::SaveView {
        table: 1,
        view: None,
        name: "Only".into(),
        pick: Some(Pick {
            filters: Some(vec![filter]),
            ..Pick::default()
        }),
        group: None,
        columns: None,
        drawn: None,
        from: None,
    }
}

fn dots(filled: usize) -> String {
    format!(
        "{}{}",
        "\u{25cf}".repeat(filled),
        "\u{25cb}".repeat(5 - filled)
    )
}

#[test]
fn a_kind_somebody_made_is_picked_with_the_others_and_says_who_made_it_for_whom() {
    let net = Net::started();
    net.does(BO, roast());
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-add-column");
    says(&cx, say!(made_here));
    says(&cx, "Bo Rangi, for Ada");
    types(&mut cx, crate::form::FIELD, "Roast");
    press(&mut cx, "tables-kind-Money");
    assert!(cx.find("tables-currency").is_some());
    press(&mut cx, "tables-kind-made-1");
    assert!(
        cx.find("tables-currency").is_none(),
        "what it takes is settled"
    );
    press(&mut cx, "tables-form-send");
    let Some(Op::AddColumn { column, .. }) = sent(&cx).pop() else {
        panic!("no column: {:?}", sent(&cx));
    };
    assert_eq!((column.kind, column.total), (Some(Kind::Made(1)), None));
}

#[test]
fn a_new_money_column_offers_the_money_of_the_readers_country_or_else_of_their_language() {
    let net = Net::started();
    for (reads, money) in [
        ("ko", "KRW"),
        ("ko-KR", "KRW"),
        ("ja", "JPY"),
        ("ca", "USD"),
        ("fr-CA", "CAD"),
        ("ko-NZ", "NZD"),
        ("en-KR", "KRW"),
        ("en-US", "USD"),
        ("en", "USD"),
    ] {
        let mut cx = handled(&net);
        cx.simulate_locale(&[reads]);
        seated(&mut cx, Some(ADA), "1");
        press(&mut cx, "table-add-column");
        press(&mut cx, "tables-kind-Money");
        let offered = cx.field_text("tables-currency");
        assert_eq!(offered.as_deref(), Some(money), "read in {reads}");
    }
}

#[test]
fn a_kind_somebody_made_is_in_view_as_the_form_opens() {
    let net = Net::started();
    net.does(BO, roast());
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-add-column");
    let said = cx.style("tables-kind-Money");
    let row = drawn_px(said.size.height.or(said.min_size.height)).unwrap();
    let laid = laid(cx.root(), cx.styles(), 400.);
    let place = |key: &str| laid.place(key).unwrap_or_else(|| panic!("no {key}"));
    let money = place("tables-kind-Money").height();
    assert_eq!(money, row, "no kind is squeezed");
    let (list, made) = (place("tables-kinds"), place("tables-kind-made-1"));
    assert!(made.bottom <= list.bottom, "{made:?} under {list:?}");
}

#[test]
fn where_nobody_made_one_the_form_says_how_one_comes_to_be() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-add-column");
    says(&cx, say!(no_kinds_made));
}

#[test]
fn a_column_left_as_it_was_sends_nothing_also_where_its_kind_is_offered_no_more() {
    let net = with_a_roast();
    net.does(
        BO,
        Op::OfferKind {
            kind: 1,
            offered: false,
        },
    );
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-column-4");
    picks(&mut cx, say!(name_and_kind));
    assert!(cx.find("tables-kind-made-1").is_some(), "{:?}", cx.texts());
    press(&mut cx, "tables-form-send");
    assert_eq!(sent(&cx), []);
    press(&mut cx, "table-column-4");
    picks(&mut cx, say!(name_and_kind));
    press(&mut cx, "tables-kind-Number");
    press(&mut cx, "tables-form-send");
    let kind = Kind::Number { places: None };
    let choices = None;
    assert_eq!(
        sent(&cx),
        [Op::EditColumn {
            table: 1,
            column: "#4".into(),
            edit: ColumnEdit::Kind { kind, choices },
            from: None,
        }]
    );
}

#[test]
fn a_cell_shows_its_rule_and_takes_what_the_list_calls_a_value() {
    let net = with_a_roast();
    let mut cx = opened(&net, "1");
    says(&cx, &dots(2));
    says(&cx, &dots(5));
    press(&mut cx, "cell-1-4");
    cx.simulate_bounds("table-list-anchor", (300., 200.), (144., 32.));
    cx.run_until_parked();
    says(&cx, "Medium dark");
    press(&mut cx, "cell-1-4-list-Medium dark");
    settled(&mut cx);
    assert_eq!(net.says(&["Orders"])[0], "4");
    press(&mut cx, "cell-3-1");
    says(&cx, &dots(4));
}

#[test]
fn a_filter_ticks_the_names_of_a_list_and_says_them() {
    let net = with_a_roast();
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-add-filter");
    picks(&mut cx, "Orders");
    says(&cx, "Medium dark");
    press(&mut cx, "tables-value-5");
    press(&mut cx, "tables-form-send");
    says(&cx, "Orders is Dark");
    assert_eq!(names(&cx), ["Kaitaia Cafe"]);
}

#[test]
fn a_filter_written_with_a_lists_names_opens_with_them_ticked() {
    let net = with_a_roast();
    net.does(ADA, only("#4", "dark"));
    let mut cx = opened(&net, "1/view/1");
    press(&mut cx, "table-filter-0");
    press(&mut cx, "tables-value-5");
    press(&mut cx, "tables-value-2");
    press(&mut cx, "tables-form-send");
    says(&cx, "Orders is Medium light");
    assert_eq!(names(&cx), ["Northside Dental"]);
}

#[test]
fn a_yes_or_no_kind_with_a_list_is_ticked_and_said_by_its_names() {
    let net = with_a_list(Kind::YesNo, &[("true", "Approved")], "Paid");
    net.does(ADA, only("#7", "approved"));
    let mut cx = opened(&net, "1/view/1");
    says(&cx, "Paid is Approved");
    assert_eq!(names(&cx), ["Northside Dental"]);
    press(&mut cx, "table-filter-0");
    reads_out(&cx, "tables-value-yes", "Approved");
    press(&mut cx, "tables-value-yes");
    press(&mut cx, "tables-value-no");
    press(&mut cx, "tables-form-send");
    says(&cx, "Paid is No");
    assert_eq!(names(&cx), ["Kaitaia Cafe"]);
}

#[test]
fn has_takes_the_words_as_typed_and_sends_no_name_that_was_ticked_before() {
    let offers = [("S", "Small"), ("XS", "Extra small")];
    let net = with_a_list(Kind::Text, &offers, "Orders");
    net.does(ADA, write(1, 4, "S"));
    net.does(ADA, write(2, 4, "XS"));
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-add-filter");
    picks(&mut cx, "Orders");
    press(&mut cx, "tables-value-S");
    press(&mut cx, "tables-test-Has");
    assert!(cx.find("tables-value-S").is_none(), "{:?}", cx.texts());
    types(&mut cx, crate::form::FIELD, "XS");
    press(&mut cx, "tables-form-send");
    says(&cx, "Orders has XS");
    assert_eq!(names(&cx), ["Kaitaia Cafe"]);
}

#[test]
fn a_day_that_a_kinds_list_names_is_said_by_the_name() {
    let day = Kind::Date { order: None };
    let net = with_a_list(day, &[("2026-12-21", "Launch")], "Last order");
    net.does(ADA, only("#5", "2026-12-21"));
    let cx = opened(&net, "1/view/1");
    says(&cx, "Last order is Launch");
    assert_eq!(names(&cx), ["Kaitaia Cafe"]);
}

#[test]
fn rows_put_together_by_it_stand_under_what_it_shows_and_a_board_has_each_of_its_list() {
    let net = with_a_roast();
    let save = |name, drawn| super::ways::save(name, Some("Orders"), drawn);
    net.does(ADA, save("By roast", tables_contract::Drawn::Rows));
    net.does(ADA, save("Roasts", tables_contract::Drawn::Board));
    let cx = opened(&net, "1/view/1");
    let head = cx.find("table-group-5").expect("the rows of five");
    assert!(format!("{head:?}").contains("Dark"));
    says(&cx, &dots(5));
    let cx = opened(&net, "1/view/2");
    for filled in 1..=5 {
        says(&cx, &dots(filled));
    }
}

#[test]
fn a_press_beside_a_value_opens_what_its_rule_makes_of_it() {
    let net = Net::started();
    net.does(
        BO,
        Op::MakeKind {
            name: "Order".into(),
            icon: None,
            kind: Kind::Text,
            takes: Some("LEFT({value}, 3) = \"NZ-\"".into()),
            shows: None,
            opens: Some("\"example.org/orders/\" & {value}".into()),
            offers: None,
            whom: None,
            from: None,
        },
    );
    let order = Op::AddColumn {
        table: 1,
        column: column("Order", Kind::Made(1)),
        before: None,
        from: None,
    };
    net.does(ADA, order);
    net.does(ADA, write(1, 8, "NZ-1042"));
    net.does(ADA, write(2, 8, "ask Bo"));
    let mut cx = opened(&net, "1");
    press(&mut cx, "cell-2-8");
    assert!(cx.find("table-cell-link").is_none());
    press(&mut cx, "cell-1-8");
    press(&mut cx, "table-cell-link");
    let visits = cx.host().requests::<LinkVisit>();
    assert_eq!(visits[0].link, "https://example.org/orders/NZ-1042");
}
