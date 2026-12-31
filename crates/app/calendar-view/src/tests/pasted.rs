//! A calendar added by its address: brought by the app that can, looked into, and put on the days.
use calendar_contract::{Brought, List};
use view::methods::Interface;

use super::made::listed;
use super::*;

/// An app that follows calendars elsewhere, by an op of its own.
struct Follows;

impl Interface for Follows {
    const NAME: &'static str = FOLLOWS;
    type Op = u8;
    type Query = ();
    type Reply = ();
}

const FOLLOWS: &str = "ducktape-industries/tables";
const BRINGS: u8 = 7;
const LETS_GO: u8 = 9;
const ADDRESS: &str = "https://example.org/holidays.ics";

fn holidays() -> List {
    List {
        address: format!("@{FOLLOWS}/holidays"),
        name: "School holidays".into(),
        is_somebodys: false,
        shown: None,
        hidden: None,
        silent: abi::open::Later(None),
    }
}

fn here(silent: Option<&str>) -> Takes {
    Takes::Here(Brought {
        program: FOLLOWS.into(),
        list: silent.is_none().then(|| Open::from(holidays())),
        silent: silent.map(str::to_owned),
        lets_go: Some(vec![LETS_GO]),
    })
}

fn opened_at_the_box(net: Net) -> TestAppContext {
    let mut cx = handled(net);
    cx.host()
        .handle::<Submit<Follows>>(|_| Ok(applied(Vec::new())));
    cx.simulate_resize(1440., 900.);
    cx.open::<Calendar>();
    seat(&mut cx, "");
    press(&mut cx, "calendar-whose");
    press(&mut cx, "calendar-by-address");
    types(&mut cx, "calendar-address", ADDRESS);
    press(&mut cx, "calendar-address-look");
    cx
}

fn moves_on(cx: &mut TestAppContext) {
    cx.host().stand::<Contract>().moved();
    cx.run_until_parked();
}

#[test]
fn an_address_is_brought_looked_into_and_put_on_everybodys_days() {
    let net = Net::of(vec![listed("holidays", "Waitangi Day", "2027-02-06")]);
    let takes = net.takes.clone();
    takes.replace(vec![Takes::ByOp {
        program: FOLLOWS.into(),
        op: vec![BRINGS],
    }]);
    let mut cx = opened_at_the_box(net);
    press(&mut cx, "calendar-address-bring");
    assert_eq!(cx.host().requests::<Submit<Follows>>(), [BRINGS]);

    takes.replace(vec![here(Some("it is read for the first time now"))]);
    moves_on(&mut cx);
    says(&cx, "it is read for the first time now");
    assert!(cx.find("calendar-address-show").is_none());

    takes.replace(vec![here(None)]);
    moves_on(&mut cx);
    says(&cx, "School holidays");
    says(&cx, "Waitangi Day");
    press(&mut cx, "calendar-address-show");
    let list = format!("@{FOLLOWS}/holidays");
    assert_eq!(sent(&cx), [Op::Show { list }]);
    assert_eq!(cx.host().requests::<Submit<Follows>>(), [BRINGS]);
}

#[test]
fn turning_back_takes_back_what_was_begun_and_nothing_that_was_there() {
    let net = Net::of(Vec::new());
    net.takes.replace(vec![here(None)]);
    let mut cx = opened_at_the_box(net);
    press(&mut cx, "calendar-address-cancel");
    assert!(cx.host().requests::<Submit<Follows>>().is_empty());

    let net = Net::of(Vec::new());
    let takes = net.takes.clone();
    takes.replace(vec![Takes::ByOp {
        program: FOLLOWS.into(),
        op: vec![BRINGS],
    }]);
    let mut cx = opened_at_the_box(net);
    press(&mut cx, "calendar-address-bring");
    takes.replace(vec![here(None)]);
    moves_on(&mut cx);
    press(&mut cx, "calendar-address-cancel");
    let told = cx.host().requests::<Submit<Follows>>();
    assert_eq!(told, [BRINGS, LETS_GO]);
}

#[test]
fn turning_back_before_it_came_takes_it_back_as_soon_as_it_did() {
    let net = Net::of(Vec::new());
    let takes = net.takes.clone();
    takes.replace(vec![Takes::ByOp {
        program: FOLLOWS.into(),
        op: vec![BRINGS],
    }]);
    let mut cx = opened_at_the_box(net);
    cx.host().never::<Submit<Follows>>();
    press(&mut cx, "calendar-address-bring");
    press(&mut cx, "calendar-address-cancel");
    assert_eq!(cx.host().requests::<Submit<Follows>>(), [BRINGS]);
    takes.replace(vec![here(Some("it is read for the first time now"))]);
    cx.host()
        .handle::<Submit<Follows>>(|_| Ok(applied(Vec::new())));
    cx.host().answer_held::<Submit<Follows>>();
    cx.run_until_parked();
    let told = cx.host().requests::<Submit<Follows>>();
    assert_eq!(told, [BRINGS, LETS_GO]);
}

#[test]
fn a_list_that_is_here_in_part_says_so_over_the_days() {
    let why = "it has more than 1000 things within two weeks";
    let list = List {
        shown: Some(calendar_contract::Stamp { by: JUN, at: 0 }),
        ..holidays()
    };
    let net = Net {
        silent: vec![Silent {
            list: list.address.clone(),
            why: why.into(),
        }],
        lists: vec![list],
        ..Net::of(vec![listed("holidays", "Waitangi Day", "2027-02-06")])
    };
    let cx = opened(net, "");
    says(&cx, "Waitangi Day");
    says(&cx, &format!("Not all of School holidays is here: {why}"));
}

#[test]
fn an_address_nobody_reads_or_one_that_is_refused_says_so() {
    let mut cx = opened_at_the_box(Net::of(Vec::new()));
    says(&cx, "No app here reads that address");
    press(&mut cx, "calendar-address-cancel");

    let net = Net::of(Vec::new());
    net.takes.replace(vec![Takes::Not {
        program: FOLLOWS.into(),
        why: "whoever has it reads all of it".into(),
    }]);
    let cx = opened_at_the_box(net);
    says(&cx, "whoever has it reads all of it");
}
