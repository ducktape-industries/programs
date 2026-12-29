//! An update that adds an app its new code split off, and one that lands after another's newer code.
use updating::SplitOff;

use super::*;

const CARRIER: &str = "ducktape-industries/carrier";
const NEW_CARRIER: u8 = 50;
const START: &str = "apps-update-checked";

fn splits() -> Network {
    Network {
        crosspond_offered: SPLITS_CARRIER,
        offers: vec![offered(CARRIER, "Carrier", NEW_CARRIER)],
        ..Network::default()
    }
}

fn adds_carrier() -> Step {
    Step {
        change: Change::Set(programs::Entry {
            program: CARRIER.into(),
            code: blob(NEW_CARRIER),
            params: Vec::new(),
        }),
        expected: None,
        after: Vec::new(),
    }
}

#[test]
fn an_app_split_off_is_added_by_the_same_vote_and_held_as_the_one_it_came_out_of() {
    let mut cx = network(splits());
    press(&mut cx, "app-ducktape-industries/crosspond");
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &[
            "Updates together",
            "Carrier summary, added new",
            "Start a vote for 2 apps",
        ],
    );
    assert!(started(&cx).is_empty());

    press(&mut cx, START);
    let split_off = SplitOff {
        from: CROSSPOND.into(),
        holder: Some(Holder::Account(READER)),
    };
    let goes = Update {
        split_off: [(CARRIER.to_owned(), split_off)].into(),
        ..update(vec![
            after(&[CARRIER], to(CROSSPOND, SPLITS_CARRIER, 6)),
            adds_carrier(),
        ])
    };
    let says = "New here: ducktape-industries/carrier. The new ducktape-industries/crosspond needs this for what it did itself until now.";
    let asks = (goes.motion().unwrap(), says.to_owned());
    assert_eq!(started(&cx), [asks]);
}

#[test]
fn an_app_split_off_needs_no_newer_programs_first() {
    let mut cx = network(Network {
        runs: vec![("programs", 4), ("identity", 5), (CROSSPOND, 6)],
        ..splits()
    });
    press(&mut cx, "apps-update-all");
    press(&mut cx, START);
    let changes: Vec<_> = asked(&cx).iter().map(changed).collect();
    let all = named(&["programs", "identity", CROSSPOND, CARRIER]);
    assert_eq!(changes, [all]);
}

#[test]
fn code_that_split_off_an_app_nobody_offers_here_waits_for_it() {
    let mut cx = network(Network {
        offers: Vec::new(),
        ..splits()
    });
    press(&mut cx, "app-ducktape-industries/crosspond");
    press(&mut cx, "apps-update");
    let waits = "ducktape-industries/carrier does now what the version that runs here still does itself, so it has to run here first. Nothing offers it here yet.";
    reads(&cx, &[waits]);
    has_none(&cx, &[START]);
    assert!(started(&cx).is_empty());
}

#[test]
fn an_app_split_off_and_taken_off_here_since_is_not_added_again() {
    let mut cx = network(Network {
        ran: vec![(CROSSPOND, SPLITS_CARRIER, LIVE)],
        crosspond_offered: SPLITS_CARRIER_STILL,
        ..splits()
    });
    press(&mut cx, "app-ducktape-industries/crosspond");
    press(&mut cx, "apps-update");
    let alone = Step {
        expected: Some(blob(SPLITS_CARRIER)),
        ..to(CROSSPOND, SPLITS_CARRIER_STILL, 6)
    };
    assert_eq!(asked(&cx), [vote(vec![alone])]);
}

#[test]
fn new_code_goes_after_the_newer_code_it_lands_after_and_alone_only_where_there_is_none() {
    let lands_after = |crosspond_offered: u8| Network {
        accounts_offered: AFTER_CROSSPOND,
        crosspond_offered,
        ..Network::default()
    };
    let mut cx = network(lands_after(NEW_CROSSPOND));
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update");
    reads(&cx, &["Updates together", "Start a vote for 2 apps"]);
    press(&mut cx, START);
    let accounts = to("identity", AFTER_CROSSPOND, 5);
    let first = to(CROSSPOND, NEW_CROSSPOND, 6);
    let both = vote(vec![after(&[CROSSPOND], accounts.clone()), first]);
    assert_eq!(asked(&cx), [both]);

    let mut cx = network(lands_after(NEEDS_NEWER));
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &["The newer Crosspond that comes too goes in first. It does not fit here either."],
    );
    has_none(&cx, &[START]);
    assert!(started(&cx).is_empty());

    let mut cx = network(lands_after(LIVE));
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update");
    assert_eq!(asked(&cx), [vote(vec![accounts])]);
}
