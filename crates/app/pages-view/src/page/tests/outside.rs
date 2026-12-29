//! A page that a link opens to somebody with no account: the line that tells everyone who has the
//! page open, and its links closed there by whoever may close them.
use std::cell::RefCell;

use abi::open::Open;
use identity::{Op, OutsideLink, ResourceAddress};

use super::left::{PLANS, at_plans};
use super::*;

type Asked = view::methods::Query<identity::Identity>;
type Sent = Submit<identity::Identity>;
type Links = Rc<RefCell<Vec<OutsideLink>>>;

const ME: u64 = 15;
const EDDY: u64 = 18;

fn plans() -> ResourceAddress {
    ResourceAddress {
        program: pages::PROGRAM.to_owned(),
        kind: "page".to_owned(),
        id: PLANS.to_string(),
    }
}

fn link(key: u8, by: Option<u64>) -> OutsideLink {
    OutsideLink {
        key: vec![key; 32],
        place: plans(),
        by,
        at: 0,
    }
}

/// Plans open for account 15 while `links` open it, each gone once it is closed.
fn plans_open_by(links: &[OutsideLink], operates: bool) -> (TestAppContext, Links) {
    let (mut cx, _, _) = at_plans();
    let host = cx.host();
    let standing = Rc::new(RefCell::new(links.to_vec()));
    let (told, closed) = (standing.clone(), standing.clone());
    host.handle::<Asked>(move |query| match query {
        identity::Query::OutsideLinks { place, .. } => {
            assert_eq!(place, Some(plans()));
            let items = told.borrow().iter().map(Open::of).collect();
            Ok(identity::Reply::OutsideLinks(PageRows {
                items,
                next: None,
            }))
        }
        identity::Query::Operates { account: ME } => Ok(identity::Reply::Operates(operates)),
        _ => Err(view::host::malformed("not asked in this test".to_owned())),
    });
    host.handle::<Sent>(move |op| {
        let Op::CloseOutside { key } = op else {
            panic!("no test here sends {op:?}");
        };
        closed.borrow_mut().retain(|link| link.key != key);
        Ok(Submitted::Applied {
            frame: FRAME,
            until: UNTIL,
            output: Vec::new(),
        })
    });
    host.answer_held::<Asked>();
    cx.run_until_parked();
    (cx, standing)
}

fn says_it_is_open(cx: &TestAppContext) -> bool {
    cx.has_text(&words::OPEN_OUTSIDE)
}

fn offers_to_close(cx: &TestAppContext) -> bool {
    cx.find("pages-outside-close").is_some()
}

#[test]
fn everyone_who_has_the_page_open_sees_that_a_link_opens_it_and_only_while_one_does() {
    for is_a_phone in [false, true] {
        let (mut cx, _) = plans_open_by(&[link(1, Some(EDDY))], false);
        cx.simulate_touch(is_a_phone);
        cx.run_until_parked();
        assert!(says_it_is_open(&cx), "{:?}", cx.texts());
        assert!(!offers_to_close(&cx), "the link is another's");
        let (mut cx, _) = plans_open_by(&[], true);
        cx.simulate_touch(is_a_phone);
        cx.run_until_parked();
        assert!(!says_it_is_open(&cx), "{:?}", cx.texts());
    }
}

#[test]
fn whoever_opened_the_link_or_operates_the_network_closes_it_there_once_asked() {
    for (by, operates) in [(Some(ME), false), (None, true)] {
        let (mut cx, _) = plans_open_by(&[link(1, by)], operates);
        let node = cx.host().stand::<identity::Identity>();
        cx.simulate_click("pages-outside-close");
        cx.run_until_parked();
        assert!(cx.has_text(&words::CLOSE_LINK_ASK), "{:?}", cx.texts());
        cx.simulate_click("pages-outside-cancel");
        cx.run_until_parked();
        assert!(says_it_is_open(&cx) & cx.host().requests::<Sent>().is_empty());
        cx.simulate_click("pages-outside-close");
        cx.run_until_parked();
        cx.simulate_slide_to("pages-outside-confirm");
        cx.run_until_parked();
        let key = vec![1; 32];
        assert_eq!(cx.host().requests::<Sent>(), [Op::CloseOutside { key }]);
        node.moved();
        cx.run_until_parked();
        assert!(!says_it_is_open(&cx), "{:?}", cx.texts());
    }
}

#[test]
fn a_reader_closes_her_own_link_and_the_page_stays_open_by_anothers() {
    let (mut cx, standing) = plans_open_by(&[link(1, Some(ME)), link(2, Some(EDDY))], false);
    let node = cx.host().stand::<identity::Identity>();
    cx.simulate_click("pages-outside-close");
    cx.run_until_parked();
    cx.simulate_slide_to("pages-outside-confirm");
    cx.run_until_parked();
    assert_eq!(*standing.borrow(), [link(2, Some(EDDY))]);
    node.moved();
    cx.run_until_parked();
    assert!(says_it_is_open(&cx) & !offers_to_close(&cx));
}

#[test]
fn a_link_that_did_not_close_says_why_and_can_be_closed_again() {
    let (mut cx, _) = plans_open_by(&[link(1, Some(ME))], false);
    cx.host()
        .refuse::<Sent>("unauthorized", "this account does not act");
    cx.simulate_click("pages-outside-close");
    cx.run_until_parked();
    cx.simulate_slide_to("pages-outside-confirm");
    cx.run_until_parked();
    let is_said = cx.texts().iter().any(|text| text.contains("does not act"));
    assert!(is_said, "{:?}", cx.texts());
    assert!(says_it_is_open(&cx) & offers_to_close(&cx));
}
