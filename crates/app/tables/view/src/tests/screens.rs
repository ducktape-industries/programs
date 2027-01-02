//! A screen somebody made for a table, in the place of its rows: what it says as the rows stand, and what
//! of a list is not around it.
use borsh::BorshDeserialize as _;
use program::{Blob, BlobId, interface_code, schema};
use tables_contract::examples::MONDAY;
use view::methods::{BlobSection, Call, NamedQuery, Sectioned};

use super::*;

/// View 1 is a list of quiet customers, and view 2 the screen of the example over this table.
fn on_monday() -> Net {
    let net = Net::started();
    let code = Blob {
        kind: "program".into(),
        body: interface_code::<Program>(),
    };
    let everyones = BlobId::Sha256([0; 32]);
    net.0.borrow_mut().blobs.insert(everyones, code);
    net.does(
        ADA,
        ways::save("Everyone", None, tables_contract::Drawn::Rows),
    );
    let here = MONDAY.replace("\"table\": 7", "\"table\": 1");
    net.does(
        ADA,
        Op::SaveScreen {
            table: 1,
            view: None,
            name: "Monday".into(),
            screen: here.replace("\"Rep\"", "\"Owner\""),
            from: None,
        },
    );
    net
}

/// A node that also answers what a screen asks: by the program's name, in the bytes of its schema.
fn screens_ask(cx: &TestAppContext, net: &Net) {
    let host = cx.host();
    host.handle::<Asked<programs_role::Contract>>(|asked| {
        let programs_role::Query::Program(program) = asked else {
            panic!("a screen asks only what runs: {asked:?}")
        };
        let entry = programs_role::Entry {
            program,
            code: BlobId::Sha256([2; 32]),
            params: Vec::new(),
        };
        Ok(programs_role::Reply::Program {
            height: 1,
            entry: Some(entry),
        })
    });
    host.handle::<BlobSection>(|_| {
        let schema = borsh::to_vec(&schema::interface::<Program>());
        let section = Some(schema.expect("a schema's bytes"));
        Ok(Some(Sectioned { section }))
    });
    let of = net.clone();
    host.handle::<NamedQuery>(move |call: Call| {
        let asked = Query::try_from_slice(&call.body).expect("a query of tables");
        Ok(borsh::to_vec(&of.ask(asked)?).expect("an answer's bytes"))
    });
}

/// A screen that is drawn listens for the day it is.
fn hears_the_day(cx: &mut TestAppContext) {
    let head = Head {
        time: NOW,
        ..Head::default()
    };
    cx.host().stream::<ChainHeads>().send(head);
    cx.run_until_parked();
}

fn shown(net: &Net, touch: bool) -> TestAppContext {
    let mut cx = handled(net);
    screens_ask(&cx, net);
    cx.open::<Tables>();
    cx.simulate_touch(touch);
    seat(&mut cx, Some(ADA), "1/view/2");
    hears_the_day(&mut cx);
    cx
}

#[test]
fn a_screen_says_the_rows_as_they_stand_and_moves_with_them() {
    for touch in [false, true] {
        let net = on_monday();
        let mut cx = shown(&net, touch);
        for said in [
            "Gone quiet",
            "Ordered this week",
            "Spent, by rep",
            "Ring first",
        ] {
            says(&cx, said);
        }
        for said in ["Northside Dental", "28 Aug 2026", "$18,240.00", "Bo Rangi"] {
            says(&cx, said);
        }
        net.does(BO, write(4, 3, "20000"));
        net.does(BO, write(4, 1, "Harbour Gym & Pool"));
        settled(&mut cx);
        says(&cx, "Harbour Gym & Pool");
        says(&cx, "$20,000.00");
    }
}

#[test]
fn nothing_of_a_list_is_around_a_screen_and_a_turn_to_another_view_has_it_again() {
    let net = on_monday();
    let mut cx = shown(&net, false);
    for of_a_list in ["table-add-filter", "table-search-open", "table-add-row"] {
        assert!(cx.find(of_a_list).is_none(), "{of_a_list}");
    }
    cx.simulate_turn("table-view-1");
    settled(&mut cx);
    assert!(cx.find("table-add-filter").is_some());
    assert!(cx.find("table-screen-shown").is_none());
    cx.simulate_turn("table-view-2");
    settled(&mut cx);
    says(&cx, "Gone quiet");
}

#[test]
fn a_screen_that_is_saved_over_is_drawn_anew_where_it_is_open() {
    let net = on_monday();
    let mut cx = shown(&net, false);
    let was = net.ask(Query::Screen { table: 1, view: 2 });
    let Ok(Reply::Screen(Some(was))) = was else {
        panic!("no screen: {was:?}")
    };
    let over = Op::SaveScreen {
        table: 1,
        view: Some(2),
        name: "Monday".into(),
        screen: was.replace("Gone quiet", "Not a word since"),
        from: None,
    };
    net.does(BO, over);
    settled(&mut cx);
    says(&cx, "Not a word since");
    says_no(&cx, "Gone quiet");
}

#[test]
fn a_screen_that_does_not_read_says_so_under_its_own_tab_and_is_tried_again() {
    let net = on_monday();
    let was = net.ask(Query::Screen { table: 1, view: 2 });
    let Ok(Reply::Screen(Some(was))) = was else {
        panic!("no screen: {was:?}")
    };
    let friday = Op::SaveScreen {
        table: 1,
        view: None,
        name: "Friday".into(),
        screen: was.replace("Gone quiet", "Came back"),
        from: None,
    };
    net.does(BO, friday);
    let mut cx = shown(&net, false);
    let reads = std::rc::Rc::new(std::cell::Cell::new(false));
    let (of, lets) = (net.clone(), reads.clone());
    cx.host()
        .handle::<Asked<Contract>>(move |asked| match asked {
            Query::Screen { view: 3, .. } if !lets.get() => Err(Error::new("invalid", "not today")),
            asked => of.ask(asked),
        });
    says(&cx, "Gone quiet");
    cx.simulate_turn("table-view-3");
    settled(&mut cx);
    says_no(&cx, "Gone quiet");
    says(&cx, "not today");
    reads.set(true);
    press(&mut cx, "table-screen-retry");
    settled(&mut cx);
    says(&cx, "Came back");
}

#[test]
fn the_card_of_a_screen_draws_it_and_asks_for_no_rows() {
    let net = on_monday();
    let cx = handled(&net);
    screens_ask(&cx, &net);
    let mut cx = beside::framed(cx, "1/view/2");
    hears_the_day(&mut cx);
    says(&cx, "Gone quiet");
    says(&cx, "$18,240.00");
    let asked = cx.host().requests::<Asked<Contract>>();
    let of_the_card =
        |query: &&Query| matches!(query, Query::Rows { pick: None, .. } | Query::Whole { .. });
    assert_eq!(asked.iter().find(of_the_card), None);
}
