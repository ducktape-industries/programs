//! What an account says it is up to stands beside its name over its posts, and one that changes on
//! screen rolls up out of the way of the next.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use super::*;

type Says = Rc<RefCell<BTreeMap<u64, &'static str>>>;

const SAID: &str = "chat-message-m2-status";

fn opened_saying(says: &Says) -> (TestAppContext, Entity<Conversation>) {
    let talk = Talk::new();
    *talk.rows.borrow_mut() = vec![row(1, 7, "hello"), row(2, 8, "hi"), row(3, 8, "and again")];
    let says = says.clone();
    let (cx, view, _) = open_on(talk, |cx| {
        let accounts = vec![person(7, "eddy"), person(8, "ada")];
        cx.host().handle::<Ask<Identity>>(move |query| match query {
            identity::Query::Statuses { .. } => {
                let status = |(account, text): (&u64, &&str)| {
                    let status = identity::Status {
                        text: (*text).to_owned(),
                        set_by: Vec::new(),
                    };
                    let account = *account;
                    abi::open::Open::of(&identity::Stated { account, status })
                };
                Ok(identity::Reply::Statuses(identity::PageResponse {
                    height: 1,
                    items: says.borrow().iter().map(status).collect(),
                    next: None,
                }))
            }
            query => in_the_roster(&accounts, query),
        });
    });
    (cx, view)
}

fn turns_to(cx: &mut TestAppContext, says: &Says, text: Option<&'static str>) {
    match text {
        Some(text) => says.borrow_mut().insert(8, text),
        None => says.borrow_mut().remove(&8),
    };
    cx.host().stand::<Identity>().moved();
    cx.run_until_parked();
}

fn words_in(node: &view::wire::Node) -> Vec<&str> {
    let own = node.text().filter(|_| node.children().is_empty());
    let within = node.children().iter().flat_map(words_in);
    own.into_iter().chain(within).collect()
}

fn plays(cx: &TestAppContext, id: &str) -> bool {
    cx.interactivity(id).motion.is_some()
}

#[test]
fn a_status_stands_beside_its_accounts_name_and_nowhere_else() {
    let says = Says::default();
    says.borrow_mut().insert(8, "🍚 Lunch");
    for touch in [false, true] {
        let (mut cx, _view) = opened_saying(&says);
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let header = cx.find("chat-message-m2-header").expect("ada's heading");
        let last = header.children().last().expect("what stands in it");
        assert_eq!(words_in(last), ["🍚 Lunch"], "after her name and the time");
        assert!(
            !plays(&cx, SAID),
            "it stood there before the list was drawn"
        );
        assert!(
            cx.find("chat-message-m1-status").is_none(),
            "eddy says none"
        );
        assert!(cx.find("chat-message-m3-status").is_none(), "no name there");
    }
}

#[test]
fn a_status_that_changes_on_screen_rolls_the_old_one_away() {
    let says = Says::default();
    for touch in [false, true] {
        says.borrow_mut().clear();
        let (mut cx, _view) = opened_saying(&says);
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert!(cx.find(SAID).is_none());
        turns_to(&mut cx, &says, Some("🍚 Lunch"));
        assert!(plays(&cx, SAID), "the first one comes in");
        assert!(cx.find("chat-message-m2-status-was").is_none());

        turns_to(&mut cx, &says, Some("🎧 Focusing"));
        let was = cx.find("chat-message-m2-status-was").expect("what stood");
        assert_eq!(words_in(was), ["🍚 Lunch"]);
        assert_eq!(
            words_in(cx.find(SAID).expect("the new one")),
            ["🎧 Focusing"]
        );
        assert!(plays(&cx, SAID));

        turns_to(&mut cx, &says, None);
        assert!(cx.find(SAID).is_none(), "said no more");
        assert!(cx.find("chat-message-m2-status-was").is_none());
    }
}
