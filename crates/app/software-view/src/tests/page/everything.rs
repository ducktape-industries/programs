//! One vote for everything new: what is ticked goes together, and what stays out of it says why.
use super::*;

const START: &str = "apps-update-checked";
const TICK_CROSSPOND: &str = "apps-tick-ducktape-industries/crosspond";

#[test]
fn everything_new_goes_to_one_vote_with_what_the_reader_says_of_it() {
    for touch in [false, true] {
        let (mut cx, chain) = on_chain(Network {
            touch,
            ..Network::default()
        });
        press(&mut cx, "apps-update-all");
        assert!(started(&cx).is_empty());
        reads(&cx, &["Everything new", "Who decides", "Eddy"]);
        types(&mut cx, "apps-says", " Accounts reaches every network. ");
        press(&mut cx, START);
        let says = "Accounts reaches every network.".to_owned();
        assert_eq!(started(&cx), [(vote(both()), says)]);
        reads(
            &cx,
            &[
                say!(nothing_new_is_left_to),
                "Waiting for approval",
                "0 of 1 approved",
            ],
        );
        has_none(&cx, &[START, "apps-says", "apps-tick-identity"]);

        agreed(&mut cx, &chain);
        comes(&mut cx, &chain, LANDS);
        assert!(!cx.has_text("Waiting for approval"), "{:?}", cx.texts());
        reads(&cx, &["Nothing new"]);
    }
}

#[test]
fn what_is_unticked_stays_out_unless_something_ticked_needs_it() {
    let mut cx = network(Network {
        runs: vec![("identity", 5), (CROSSPOND, 6), (CHAT, 8)],
        ..Network::default()
    });
    press(&mut cx, "apps-update-all");
    press(&mut cx, TICK_CROSSPOND);
    reads(
        &cx,
        &[&format!("{CROSSPOND_SAYS} · something ticked needs it")],
    );
    press(&mut cx, "apps-tick-identity");
    reads(&cx, &[CROSSPOND_SAYS, ACCOUNTS_SAYS]);
    press(&mut cx, START);
    let changes: Vec<_> = asked(&cx).iter().map(changed).collect();
    assert_eq!(changes, [named(&[CHAT])]);
}

#[test]
fn an_app_s_own_pane_starts_its_own_vote_whatever_was_checked_before() {
    let mut cx = network(Network {
        runs: vec![("programs", 4), ("identity", 5), (CROSSPOND, 6), (CHAT, 8)],
        ..Network::default()
    });
    press(&mut cx, "apps-update-all");
    press(&mut cx, "app-ducktape-industries/crosspond");
    has_none(&cx, &[START]);
    for of_the_rest in ["Updates together", "Updates first", "goes after Programs"] {
        assert!(!says(&cx, of_the_rest), "{of_the_rest}: {:?}", cx.texts());
    }
    press(&mut cx, "apps-update");
    assert_eq!(asked(&cx), [vote(vec![to(CROSSPOND, NEW_CROSSPOND, 6)])]);
}

#[test]
fn a_vote_is_named_by_the_app_it_was_pressed_for_wherever_the_reader_went() {
    let mut cx = network(Network {
        holds_at_once: false,
        ..Network::default()
    });
    press(&mut cx, "app-ducktape-industries/crosspond");
    press(&mut cx, "apps-update");
    press(&mut cx, "app-identity");
    cx.host().stream::<OpPut>().send(Putting::Held(Vec::new()));
    cx.run_until_parked();
    assert_eq!(asked(&cx), [vote(vec![to(CROSSPOND, NEW_CROSSPOND, 6)])]);
    let started = "Asked for approval: update Crosspond";
    assert!(hears(&cx, started), "{:?}", cx.heard());
}

#[test]
fn an_app_that_does_not_fit_stays_behind_and_the_rest_go() {
    let mut cx = network(Network {
        crosspond_offered: LIVE,
        runs: vec![("valset", 4), ("identity", 5), (CROSSPOND, 6)],
        offers: new_valset(),
        ..Network::default()
    });
    press(&mut cx, "apps-update-all");
    reads(
        &cx,
        &["Crosspond has to be updated first. No update of it has come yet."],
    );
    press(&mut cx, "app-identity");
    reads(
        &cx,
        &[
            "Does not fit",
            "Crosspond has to be updated first. No update of it has come yet.",
        ],
    );
    press(&mut cx, "apps-update-all");
    press(&mut cx, START);
    assert_eq!(asked(&cx), [vote(vec![to("valset", NEW_VALSET, 4)])]);
}

#[test]
fn a_program_never_goes_over_a_screen_of_its_name_nor_a_screen_over_a_program() {
    let program_over_a_screen = Network {
        screens: vec![BOARD],
        offers: vec![offered(BOARD, "Board", NEW_VALSET)],
        ..Network::default()
    };
    let screen_over_a_program = Network {
        runs: [Network::default().runs, vec![(SHELF, 8)]].concat(),
        offers: vec![shelf()],
        ..Network::default()
    };
    for of_another_kind in [program_over_a_screen, screen_over_a_program] {
        let mut cx = network(of_another_kind);
        press(&mut cx, "apps-update-all");
        reads(&cx, &[say!(it_may_not_open_what)]);
        press(&mut cx, START);
        assert_eq!(asked(&cx), [vote(both())]);
    }
}

#[test]
fn an_app_that_needs_newer_rules_says_where_they_begin_and_the_rest_go() {
    let mut cx = network(Network {
        accounts_offered: NEEDS_NEWER,
        ..Network::default()
    });
    press(&mut cx, "apps-update-all");
    reads(
        &cx,
        &[
            "It needs newer rules than this network runs. Begin them under Core, after any new version that waits there.",
        ],
    );
    press(&mut cx, START);
    let crosspond = to(CROSSPOND, NEW_CROSSPOND, 6);
    assert_eq!(asked(&cx), [vote(vec![crosspond])]);
}

#[test]
fn an_app_that_goes_after_the_new_programs_is_left_for_the_next_vote() {
    let (mut cx, chain) = on_chain(Network {
        runs: vec![("programs", 4), ("identity", 5), (CROSSPOND, 6), (CHAT, 8)],
        ..Network::default()
    });
    press(&mut cx, "apps-update-all");
    reads(&cx, &["It goes once Programs has changed."]);
    press(&mut cx, START);
    let first = named(&["programs", "identity", CROSSPOND]);
    assert_eq!(asked(&cx).iter().map(changed).collect::<Vec<_>>(), [first]);
    agreed(&mut cx, &chain);
    comes(&mut cx, &chain, LANDS);

    press(&mut cx, "apps-check-all");
    press(&mut cx, START);
    assert_eq!(asked(&cx).last().map(changed), Some(named(&[CHAT])));
}

#[test]
fn what_waits_for_the_new_programs_brings_them_in_only_where_they_are_ticked() {
    let mut cx = network(Network {
        runs: vec![("programs", 4), ("identity", 5), (CROSSPOND, 6), (CHAT, 8)],
        ..Network::default()
    });
    press(&mut cx, "apps-update-all");
    for id in ["programs", "identity", CROSSPOND] {
        press(&mut cx, &format!("apps-tick-{id}"));
    }
    reads(&cx, &["It goes once Programs has changed."]);
    has_none(&cx, &[START]);
}

#[test]
fn one_new_version_alone_has_no_vote_on_all() {
    let cx = network(Network {
        crosspond_offered: LIVE,
        ..Network::default()
    });
    reads(&cx, &["1 new version"]);
    has_none(&cx, &["apps-update-all"]);
}

#[test]
fn what_runs_that_changed_since_it_was_shown_is_judged_again_before_anyone_is_asked() {
    let (mut cx, chain) = on_chain(Network::default());
    press(&mut cx, "apps-update-all");
    chain.borrow_mut().becomes(programs::Entry {
        code: blob(NEEDS_RANK),
        ..entry("files", 7)
    });
    press(&mut cx, START);
    assert!(started(&cx).is_empty());
    reads(&cx, &[CHANGED]);
    cx.host().landed();
    cx.run_until_parked();
    press(&mut cx, "apps-check-all");
    assert!(cx.find(START).is_some(), "{:?}", cx.texts());
}

#[test]
fn new_code_that_was_replaced_since_the_check_is_judged_before_anyone_is_asked_for_it() {
    let moves_on = |cx: &mut TestAppContext| {
        catalog(cx, [NEW_PROGRAMS, NEEDS_RANK, NEW_CROSSPOND], Vec::new());
        looks_away_and_back(cx);
    };
    let mut cx = network(Network::default());
    press(&mut cx, "apps-update-all");
    looks_away_and_back(&mut cx);
    assert!(cx.find(START).is_some(), "{:?}", cx.texts());
    moves_on(&mut cx);
    has_none(&cx, &[START]);
    assert!(cx.find("apps-check-all").is_some(), "{:?}", cx.texts());

    let mut cx = network(Network {
        holds_at_once: false,
        ..Network::default()
    });
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update");
    moves_on(&mut cx);
    let puts = cx.host().stream::<OpPut>();
    for _code_of in ["identity", CROSSPOND] {
        puts.send(Putting::Held(Vec::new()));
        cx.run_until_parked();
    }
    assert!(started(&cx).is_empty());
    reads(&cx, &[CHANGED]);
}

#[test]
fn a_vote_whose_press_was_spent_starts_by_the_next() {
    let (mut cx, chain) = on_chain(Network::default());
    press(&mut cx, "apps-update-all");
    cx.host().spends_the_press();
    press(&mut cx, START);
    reads(&cx, &[say!(everything_is_ready_press_once)]);
    assert!(chain.borrow().asked.is_empty());
    press(&mut cx, START);
    assert_eq!(chain.borrow().asked.len(), 1);
}

#[test]
fn updates_that_come_with_the_node_say_nobody_knows_them_to_be_newer() {
    let cx = network(Network::default());
    reads(
        &cx,
        &[
            "These updates come with the ducktape this node runs. Nobody can say they are newer than what this network runs: if that ducktape is an old one, so are they.",
        ],
    );
}

const OLDER: u8 = 44;

#[test]
fn a_vote_for_an_older_version_is_told_of_where_the_newer_one_starts() {
    let older = vote(vec![to("identity", OLDER, 5), to(CROSSPOND, OLDER, 6)]);
    let mut cx = network(Network {
        needed: 2,
        motions: vec![cast(&older, &[0])],
        ..Network::default()
    });
    let sees = format!("vote-see-{}", id(&older));
    press(&mut cx, "apps-update-all");
    assert!(cx.find(START).is_some(), "{:?}", cx.texts());
    let both = "Another version of Accounts and Crosspond is waiting for approval already: 1 of 2 approved.";
    reads(&cx, &[both]);
    assert!(cx.find(&sees).is_some(), "{:?}", cx.texts());
    press(&mut cx, "app-ducktape-industries/crosspond");
    let one = "Another version of Crosspond is waiting for approval already: 1 of 2 approved.";
    reads(&cx, &[one, "New version", "Ask to update"]);
}

#[test]
fn a_vote_that_is_older_for_only_some_of_what_it_brings_stands_there_once() {
    let motion = vote(vec![
        to(CROSSPOND, NEW_CROSSPOND, 6),
        to("valset", OLDER, 4),
    ]);
    let rank = offered(RANK, "Rank", NEW_CHAT);
    let mut cx = network(Network {
        needed: 2,
        motions: vec![cast(&motion, &[0])],
        runs: vec![("valset", 4), (CROSSPOND, 6), (CHAT, 8), (RANK, 9)],
        offers: [new_valset(), vec![rank]].concat(),
        ..Network::default()
    });
    press(&mut cx, "apps-update-all");
    let brings = "It brings another version of Validators than the one offered now.";
    reads(&cx, &["Waiting for approval", "1 of 2 approved", brings]);
    assert!(
        !says(&cx, "is waiting for approval already"),
        "{:?}",
        cx.texts()
    );
    press(&mut cx, "app-valset");
    let open = "Another version of Validators is waiting for approval already: 1 of 2 approved.";
    reads(&cx, &[open]);
}

#[test]
fn every_vote_that_is_open_already_stands_beside_what_is_left() {
    let crosspond = vote(vec![to(CROSSPOND, NEW_CROSSPOND, 6)]);
    let valset = vote(vec![to("valset", NEW_VALSET, 4)]);
    let rank = offered(RANK, "Rank", NEW_CHAT);
    let mut cx = network(Network {
        needed: 2,
        motions: vec![cast(&crosspond, &[0]), cast(&valset, &[0])],
        runs: vec![("valset", 4), (CROSSPOND, 6), (CHAT, 8), (RANK, 9)],
        offers: [new_valset(), vec![rank]].concat(),
        ..Network::default()
    });
    press(&mut cx, "apps-update-all");
    let agreed = cx
        .texts()
        .iter()
        .filter(|text| *text == "1 of 2 approved")
        .count();
    assert_eq!(agreed, 2, "{:?}", cx.texts());
}
