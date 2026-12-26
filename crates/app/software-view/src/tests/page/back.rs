//! Taking back a change that has not landed: the reader's own by their press, and what others made by
//! a vote of its own.
use super::*;

const VOTE_BACK: &str = "In a vote to take it back";

#[test]
fn what_the_validators_agreed_to_is_taken_back_by_a_vote_with_what_cannot_stay_without_it() {
    let (mut cx, chain) = on_chain(Network::default());
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update");
    press(&mut cx, "apps-update-checked");
    agreed(&mut cx, &chain);
    reads(&cx, &["Start a vote to take it back"]);
    press(&mut cx, "apps-take-back");
    let says = "This takes back a change to Accounts that is still to come.";
    let asks = (takes_back(&[CROSSPOND, "identity"]), says.to_owned());
    assert_eq!(started(&cx).last(), Some(&asks));
    reads(&cx, &[VOTE_BACK, "0 of 1 agreed"]);
    has_none(&cx, &["apps-take-back"]);

    agreed(&mut cx, &chain);
    assert!(chain.borrow().waiting.is_empty());
    reads(&cx, &["New version"]);
    let start = cx.find("apps-update-checked");
    assert!(start.is_some(), "{:?}", cx.texts());
}

#[test]
fn the_readers_own_changes_go_by_their_own_press_all_at_once() {
    let (mut cx, chain) = on_chain(Network {
        waiting: vec![
            to_come(to(CROSSPOND, NEW_CROSSPOND, 6).change, Some(READER)),
            to_come(to("identity", IDENTITY, 5).change, Some(READER)),
        ],
        ..Network::default()
    });
    press(&mut cx, "app-identity");
    reads(&cx, &["Made by", "tech", "Take back"]);
    press(&mut cx, "apps-take-back");
    let cancel = |program: &str| Op::Cancel {
        height: LANDS,
        program: program.into(),
    };
    assert_eq!(
        cx.host().requests::<Submit<Programs>>(),
        [cancel(CROSSPOND), cancel("identity")]
    );
    assert!(started(&cx).is_empty());
    assert!(chain.borrow().waiting.is_empty());
}

#[test]
fn a_vote_others_opened_to_take_it_back_shows_how_far_it_is_and_asks_for_no_other() {
    let motion = takes_back(&["identity"]);
    let mut cx = network(Network {
        needed: 3,
        waiting: vec![to_come(to("identity", IDENTITY, 5).change, None)],
        motions: vec![cast(&motion, &[1])],
        ..Network::default()
    });
    press(&mut cx, "app-identity");
    reads(
        &cx,
        &[
            "Updates around 3:41 PM",
            VOTE_BACK,
            "1 of 3 agreed",
            "It happens by itself once enough validators agree.",
        ],
    );
    has_none(&cx, &["apps-take-back"]);
}

#[test]
fn a_change_that_brings_no_code_offered_here_says_what_it_does_and_who_made_it() {
    let removed = |by| {
        let mut cx = network(Network {
            waiting: vec![to_come(Change::Remove("files".into()), Some(by))],
            ..Network::default()
        });
        press(&mut cx, "app-files");
        reads(&cx, &["Changing", "Removed around 3:41 PM", "Made by"]);
        cx
    };
    let mut cx = removed(7);
    reads(&cx, &["Ana", "Start a vote to take it back"]);
    press(&mut cx, "apps-take-back");
    assert_eq!(asked(&cx), [takes_back(&["files"])]);

    let mut cx = removed(READER);
    reads(&cx, &["Take back"]);
    press(&mut cx, "apps-take-back");
    let cancel = Op::Cancel {
        height: LANDS,
        program: "files".into(),
    };
    assert_eq!(cx.host().requests::<Submit<Programs>>(), [cancel]);

    let other_code = to("files", NEEDS_RANK, 7).change;
    let mut cx = network(Network {
        waiting: vec![to_come(other_code, None)],
        ..Network::default()
    });
    press(&mut cx, "app-files");
    reads(&cx, &["Changes to another version around 3:41 PM"]);
}
