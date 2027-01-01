//! Starting the vote for one app: what goes with it and in which order, what holds it back, and what
//! its pane says until the change has landed.
use abi::version::Version;

use super::*;
use crate::tests::REQUEST;

const LATER: &str = "Chat goes after Programs: the Programs this workspace runs now may refuse a change made for the new one. Ask for Chat once Programs has changed.";
const WAITS_FOR: &str = "The computers that keep this workspace take the new code first. Enough of them have to be on for this, and it can take a few minutes.";

#[test]
fn an_app_goes_to_the_vote_by_one_press_and_changes_by_itself_once_the_validators_agree() {
    for touch in [false, true] {
        let (mut cx, chain) = on_chain(Network {
            touch,
            ..Network::default()
        });
        has_none(&cx, &["apps-detail"]);
        press(&mut cx, "app-ducktape-industries/crosspond");
        press(&mut cx, "apps-update");
        let asks = (vote(vec![to(CROSSPOND, NEW_CROSSPOND, 6)]), String::new());
        assert_eq!(started(&cx), [asks]);
        assert!(chain.borrow().waiting.is_empty());
        reads(
            &cx,
            &[
                "Waiting for approval",
                "0 of 1 approved",
                "This waits for your approval.",
            ],
        );
        has_none(&cx, &["apps-update", "apps-update-checked"]);

        agreed(&mut cx, &chain);
        reads(
            &cx,
            &[
                "Updates around 3:41 PM",
                "Until then it runs as it does now.",
                "Made by",
                "Whoever approves changes here",
            ],
        );
        comes(&mut cx, &chain, LANDS);
        reads(&cx, &["Up to date"]);
        has_none(&cx, &["apps-update", "apps-take-back"]);
    }
}

#[test]
fn what_has_to_go_with_an_app_is_shown_before_the_vote_starts() {
    let (mut cx, chain) = on_chain(Network::default());
    reads(
        &cx,
        &[
            "3 apps run · 2 to add",
            "2 new versions",
            "Ask to update all",
        ],
    );
    press(&mut cx, "app-identity");
    assert!(!cx.has_text(&code(IDENTITY)), "{:?}", cx.texts());
    press(&mut cx, "apps-code");
    reads(&cx, &[&code(LIVE), &code(IDENTITY)]);
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &["Updates together", CROSSPOND_SAYS, "Ask to update 2 apps"],
    );
    assert!(started(&cx).is_empty());

    press(&mut cx, "apps-update-checked");
    assert_eq!(asked(&cx), [vote(both())]);
    reads(&cx, &["Waiting for approval", "Together with"]);
    agreed(&mut cx, &chain);
    reads(
        &cx,
        &[
            "Updates around 3:41 PM",
            "These 2 apps change together then. Until then everything runs as it does now.",
            "It changes once Crosspond has. If Crosspond stays on its old version, so does this.",
        ],
    );
}

#[test]
fn a_time_an_app_changes_at_moves_with_blocks_that_come_late() {
    let (mut cx, chain) = on_chain(Network::default());
    press(&mut cx, "app-ducktape-industries/crosspond");
    press(&mut cx, "apps-update");
    agreed(&mut cx, &chain);
    reads(&cx, &["Updates around 3:41 PM"]);
    let five_minutes = 5 * 60_000;
    cx.host().stream::<ChainHeads>().send(Head {
        height: HEIGHT + 1,
        time: comes_at(HEIGHT + 1) + five_minutes,
        ..Head::default()
    });
    cx.run_until_parked();
    reads(&cx, &["Updates around 3:46 PM"]);
}

/// What programs was asked before the newest block is answered, and what it is asked from here on waits.
fn answers_what_was_asked_before(cx: &TestAppContext, chain: &Held) {
    programs_answer(cx, chain.clone());
    cx.host().answer_held::<Asked<Programs>>();
    cx.host().never::<Asked<Programs>>();
}

#[test]
fn a_change_that_landed_is_said_to_have_where_each_answer_takes_the_node_a_block() {
    let (mut cx, chain) = on_chain(Network::default());
    press(&mut cx, "app-ducktape-industries/crosspond");
    press(&mut cx, "apps-update");
    agreed(&mut cx, &chain);
    reads(&cx, &["Updates around 3:41 PM"]);
    cx.host().never::<Asked<Programs>>();
    comes(&mut cx, &chain, LANDS);
    for block in 1..=12 {
        answers_what_was_asked_before(&cx, &chain);
        hears_of(&mut cx, LANDS + block);
    }
    assert!(!says(&cx, "Updates around"), "{:?}", cx.texts());
}

#[test]
fn new_code_built_before_an_app_it_calls_answered_one_more_query_goes_with_it() {
    let mut cx = network(Network {
        crosspond_offered: ANSWERS_MORE,
        ..Network::default()
    });
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update");
    reads(&cx, &["Updates together", "Ask to update 2 apps"]);
}

fn programs_first() -> Network {
    Network {
        runs: vec![("programs", 4), ("identity", 5), (CROSSPOND, 6), (CHAT, 8)],
        ..Network::default()
    }
}

#[test]
fn an_app_the_programs_that_runs_may_refuse_is_voted_on_once_the_new_one_has_landed() {
    let (mut cx, chain) = on_chain(programs_first());
    press(&mut cx, "app-ducktape-industries/chat");
    press(&mut cx, "apps-update");
    reads(&cx, &["Updates first", "Ask to update 3 apps", LATER]);
    press(&mut cx, "apps-update-checked");
    let programs = after(&["identity"], to("programs", NEW_PROGRAMS, 4));
    let first = both().into_iter().chain([programs]);
    assert_eq!(asked(&cx), [vote(first.collect())]);
    agreed(&mut cx, &chain);
    has_none(&cx, &["apps-update", "apps-update-checked"]);

    comes(&mut cx, &chain, LANDS);
    press(&mut cx, "apps-update");
    let chat = Step {
        change: Change::Publish {
            entry: programs::Entry {
                program: CHAT.into(),
                code: blob(NEW_CHAT),
                params: vec![8],
            },
            roles: vec!["chat".into(), MESSAGING.into()],
        },
        expected: Some(blob(LIVE)),
        after: Vec::new(),
    };
    assert_eq!(asked(&cx).last(), Some(&vote(vec![chat])));
    let takes_on = "Chat takes on the crosspond/messaging role too. No app here fills it yet. Every linked workspace that reaches it now will reach it there too.";
    assert_eq!(notes(&cx).last().map(String::as_str), Some(takes_on));
}

#[test]
fn what_only_a_screen_of_the_new_programs_asks_comes_after_it_and_does_not_hold_it() {
    let (mut cx, chain) = on_chain(Network {
        programs_offered: SCREEN_ASKS_CHAT,
        ..programs_first()
    });
    press(&mut cx, "app-ducktape-industries/chat");
    press(&mut cx, "apps-update");
    reads(&cx, &["Updates first", "Ask to update 3 apps", LATER]);
    press(&mut cx, "apps-update-checked");
    let programs = after(&["identity"], to("programs", SCREEN_ASKS_CHAT, 4));
    let first = both().into_iter().chain([programs]);
    assert_eq!(asked(&cx), [vote(first.collect())]);
    agreed(&mut cx, &chain);
}

#[test]
fn a_screen_with_no_program_brings_the_app_it_asks_for_what_the_one_here_does_not_know() {
    let mut cx = network(Network {
        screens: vec![SHELF],
        offers: vec![shelf()],
        ..Network::default()
    });
    press(&mut cx, &format!("app-{SHELF}"));
    press(&mut cx, "apps-update");
    reads(&cx, &["Ask to update 2 apps"]);
}

#[test]
fn an_app_checked_while_the_new_programs_is_landing_waits_for_it_with_no_press() {
    let programs = to("programs", NEW_PROGRAMS, 4).change;
    let mut cx = network(Network {
        runs: vec![("programs", 4), (CHAT, 8)],
        waiting: vec![to_come(programs, None)],
        ..Network::default()
    });
    press(&mut cx, "app-ducktape-industries/chat");
    press(&mut cx, "apps-update");
    reads(&cx, &[LATER]);
    has_none(&cx, &["apps-update", "apps-update-checked"]);
    assert!(started(&cx).is_empty());
}

const ROOMS: u8 = 42;
const TOUR: u8 = 43;

fn rooms_and_tour(rooms_needs: &[&str]) -> Vec<Offered> {
    let needs = rooms_needs.iter().map(|need| (*need).to_owned());
    let rooms = Offered {
        roles: vec!["sessions".into()],
        needs: needs.collect(),
        ..offered("x/rooms", "Rooms", ROOMS)
    };
    let tour = Offered {
        needs: vec!["x/rooms".into()],
        ..offered("x/tour", "Tour", TOUR)
    };
    vec![rooms, tour]
}

#[test]
fn a_vote_never_brings_an_app_for_a_role_the_network_fills_with_its_own() {
    let mut cx = network(Network {
        runs: vec![("x/tour", 4)],
        offers: rooms_and_tour(&[]),
        ..Network::default()
    });
    press(&mut cx, "app-x/tour");
    press(&mut cx, "apps-update");
    reads(&cx, &["Ask to update 2 apps"]);

    let mut cx = network(Network {
        runs: vec![("x/tour", 4), ("their/rooms", 5)],
        offers: rooms_and_tour(&[]),
        fills: vec![("sessions", "their/rooms")],
        ..Network::default()
    });
    press(&mut cx, "app-x/tour");
    press(&mut cx, "apps-update");
    assert_eq!(asked(&cx), [vote(vec![to("x/tour", TOUR, 4)])]);
    press(&mut cx, "app-x/rooms");
    reads(
        &cx,
        &[
            "Rooms (their/rooms) goes on filling the sessions role.",
            "Ask to add Rooms",
        ],
    );
}

fn rooms_and_tour_need_each_other() -> Network {
    Network {
        runs: vec![("x/rooms", 5)],
        offers: rooms_and_tour(&["x/tour"]),
        ..Network::default()
    }
}

const AS_ONE: &str = "Rooms and Tour need each other, so both change at once. If either cannot start its new version, both stay as they are.";

#[test]
fn of_apps_that_need_each_other_programs_is_told_both_needs() {
    let mut cx = network(rooms_and_tour_need_each_other());
    press(&mut cx, "app-x/rooms");
    press(&mut cx, "apps-update");
    assert!(!cx.has_text(AS_ONE), "{:?}", cx.texts());
    press(&mut cx, "apps-update-checked");
    let motions = asked(&cx);
    let goes = motions.iter().flat_map(steps);
    let goes: Vec<(String, Vec<String>)> = goes
        .map(|step| (step.change.program().to_owned(), step.after))
        .collect();
    let need_each_other = [
        ("x/rooms".to_owned(), vec!["x/tour".to_owned()]),
        ("x/tour".to_owned(), vec!["x/rooms".to_owned()]),
    ];
    assert_eq!(goes, need_each_other);
}

#[test]
fn under_rules_that_know_it_apps_that_need_each_other_are_said_to_change_all_or_none() {
    let (mut cx, chain) = on_chain(Network {
        protocol: Version::AsOne as u64,
        ..rooms_and_tour_need_each_other()
    });
    press(&mut cx, "app-x/rooms");
    press(&mut cx, "apps-update");
    reads(&cx, &["Updates together", AS_ONE, "Ask to update 2 apps"]);
    press(&mut cx, "apps-update-checked");

    let motions = asked(&cx);
    let agreed = Op::Schedule {
        blocks: NOTICE,
        changes: motions.iter().flat_map(steps).collect(),
    };
    chain.borrow_mut().takes(agreed, None);
    cx.host().stand::<Programs>().moved();
    cx.run_until_parked();
    reads(&cx, &["Updating", AS_ONE]);
    assert!(
        !cx.texts().iter().any(|text| text.contains("changes once")),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn an_app_whose_update_was_refused_says_so_with_why_and_can_be_tried_again() {
    let with = "it changes as one with x/tour, which was refused: its data does not move";
    let mut cx = network(Network {
        refused: vec![
            ("x/rooms", ROOMS, with),
            ("x/rooms", ROOMS, "an older reason"),
            ("x/tour", TOUR, "its data does not move"),
            ("identity", LIVE, "code nobody offers any more"),
        ],
        ..rooms_and_tour_need_each_other()
    });
    press(&mut cx, "app-x/rooms");
    reads(
        &cx,
        &[
            "Not updated",
            "It was not updated, and runs as it did before.",
            "Why: it changes as one with Tour, which was refused: its data does not move",
        ],
    );
    assert!(cx.find("apps-update").is_some(), "{:?}", cx.texts());
    press(&mut cx, "app-x/tour");
    reads(&cx, &["It was not added.", "Why: its data does not move"]);
    press(&mut cx, "app-identity");
    assert!(
        !cx.texts().iter().any(|text| text.starts_with("Why: ")),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn new_code_that_does_not_fit_what_runs_says_why_and_offers_no_vote() {
    let mut cx = network(Network {
        crosspond_offered: LIVE,
        ..Network::default()
    });
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &[
            "Does not fit",
            say!(new_code_does_not_fit),
            "Crosspond has to be updated first. No update of it has come yet.",
            "Try again",
        ],
    );
    has_none(&cx, &["apps-update", "apps-update-checked"]);
    assert!(started(&cx).is_empty());
}

#[test]
fn new_code_that_needs_what_the_network_does_not_run_offers_no_vote() {
    let mut cx = network(Network {
        accounts_offered: NEEDS_RANK,
        ..Network::default()
    });
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &["ducktape-industries/rank has to run here first. Nothing offers it here yet."],
    );
    has_none(&cx, &["apps-update-checked"]);
}

#[test]
fn an_app_that_calls_what_only_a_newer_one_here_answers_is_not_added_before_it() {
    let mut cx = network(Network {
        runs: vec![("identity", 5), (CROSSPOND, 6), (CHAT, 8)],
        offers: vec![offered(BOARD, "Board", CALLS_CHAT)],
        ..Network::default()
    });
    press(&mut cx, &format!("app-{BOARD}"));
    press(&mut cx, "apps-add");
    reads(&cx, &["Chat has to be updated first."]);
    assert!(asked(&cx).is_empty());
}

#[test]
fn a_screen_with_no_program_is_not_added_before_the_app_it_asks_knows_what_it_asks() {
    let mut cx = network(Network {
        offers: vec![shelf()],
        ..Network::default()
    });
    press(&mut cx, &format!("app-{SHELF}"));
    press(&mut cx, "apps-add");
    reads(&cx, &["Crosspond has to be updated first."]);
    assert!(asked(&cx).is_empty());
}

#[test]
fn an_app_that_needs_newer_rules_leads_to_the_core_where_they_begin() {
    let mut cx = network(Network {
        accounts_offered: NEEDS_NEWER,
        ..Network::default()
    });
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &[
            "It needs newer rules than this workspace runs. Begin them under Core, after any new version that waits there.",
        ],
    );
    press(&mut cx, "apps-to-the-core");
    assert!(cx.find("apps-core").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_check_that_outlasts_its_press_ends_at_the_button_and_the_next_press_starts_the_vote() {
    for touch in [false, true] {
        let (mut cx, chain) = on_chain(Network {
            touch,
            ..Network::default()
        });
        press(&mut cx, "app-ducktape-industries/crosspond");
        cx.host().spends_the_press();
        press(&mut cx, "apps-update");
        reads(&cx, &[say!(everything_is_ready_press_once)]);
        assert!(chain.borrow().asked.is_empty());
        let felt = cx.host().requests::<view::methods::HostHaptic>();
        assert!(!felt.contains(&view::methods::Haptic::Failed), "{felt:?}");

        press(&mut cx, "apps-update-checked");
        assert_eq!(chain.borrow().asked.len(), 1);
        assert!(
            !cx.has_text(say!(everything_is_ready_press_once)),
            "{:?}",
            cx.texts()
        );
    }
}

#[test]
fn what_was_refused_is_said_where_another_op_only_waits_for_a_press() {
    let undone = |why: &str, needs_press| vote_view::Undone {
        why: why.to_owned(),
        needs_press,
        is_declined: false,
    };
    let refused = Went::from(vec![undone("not yours", false), undone("", true)]);
    assert!(matches!(refused, Went::Refused(why) if why == ["not yours"]));
    let waits = Went::from(vec![undone("", true)]);
    assert!(matches!(waits, Went::NeedsPress(None)));
    assert!(matches!(
        Went::from(Vec::<vote_view::Undone>::new()),
        Went::Through
    ));
}

#[test]
fn a_vote_the_reader_declines_on_the_apps_card_says_no_failure_and_keeps_its_check() {
    let (mut cx, chain) = on_chain(Network::default());
    press(&mut cx, "app-ducktape-industries/crosspond");
    let mut stood = cx.texts();
    cx.host()
        .refuse::<Submit<Valset>>(refusal::CONSENT_REFUSED, "the person did not confirm");
    press(&mut cx, "apps-update");
    assert!(chain.borrow().asked.is_empty());
    stood.retain(|text| text != say!(new_code_is_checked_against));
    assert_eq!(cx.texts(), stood);
    takes_submits(&cx, &chain);
    press(&mut cx, "apps-update-checked");
    assert_eq!(chain.borrow().asked.len(), 1);
}

#[test]
fn a_reader_with_no_account_sees_what_is_new_and_starts_no_vote() {
    let mut cx = network(Network {
        account: None,
        ..Network::default()
    });
    reads(&cx, &["2 new versions"]);
    press(&mut cx, "app-identity");
    reads(
        &cx,
        &[
            "New version",
            "Only someone with an account here can ask for this.",
        ],
    );
    has_none(&cx, &["apps-update"]);
}

#[test]
fn an_open_vote_says_whose_answers_nobody_is_asked_for_and_leads_to_nodes() {
    let motion = vote(both());
    let mut cx = network(Network {
        needed: 7,
        motions: vec![cast(&motion, &[1])],
        asked: vec![request(&motion, String::new(), vec![READER])],
        computers: Computers {
            validators: 9,
            ..Computers::default()
        },
        ..Network::default()
    });
    press(&mut cx, "app-identity");
    let left = [7, 8].map(|at| design::short_hex(&abi::hex(&computers::node_key(at))));
    let said = format!(
        "Nobody is asked to approve for {}: those computers are on no account. Whoever runs one can take that on in Computers.",
        left.join(", ")
    );
    reads(&cx, &[&said]);
    let nodes = opens(&mut cx, &format!("vote-unasked-{}", id(&motion)));
    assert_eq!(nodes, "duck://duckpond-725bcad1/halo");
}

#[test]
fn an_open_vote_shows_how_far_it_is_and_leads_whoever_it_waits_for_to_their_request() {
    let motion = vote(both());
    let open = |account| Network {
        account: Some(account),
        needed: 3,
        motions: vec![cast(&motion, &[1])],
        asked: vec![request(&motion, String::new(), vec![READER])],
        ..Network::default()
    };
    let approve = format!("vote-approve-{}", id(&motion));
    let see = format!("vote-see-{}", id(&motion));

    let mut cx = network(open(READER));
    press(&mut cx, "app-identity");
    reads(&cx, &["1 of 3 approved", "This waits for your approval."]);
    has_none(&cx, &["apps-update"]);
    let vote_page = format!("duck://duckpond-725bcad1/valset/vote/{}", id(&motion));
    assert_eq!(opens(&mut cx, &see), vote_page);
    let approvals = opens(&mut cx, &approve);
    assert!(
        approvals.ends_with(&format!("/approvals/{REQUEST}")),
        "{approvals}"
    );

    let mut cx = network(open(7));
    press(&mut cx, "app-identity");
    reads(
        &cx,
        &[
            "1 of 3 approved",
            "Waiting for tech to approve. It happens by itself once enough have approved.",
        ],
    );
    has_none(&cx, &[&approve]);
}

#[test]
fn a_change_whose_block_has_come_waits_is_not_offered_again_and_shows_once_it_lands() {
    let its_block_came = |step: Step| due(HEIGHT, step, None);
    let (mut cx, chain) = on_chain(Network {
        waiting: both().into_iter().map(its_block_came).collect(),
        ..Network::default()
    });
    press(&mut cx, "app-identity");
    reads(
        &cx,
        &["Updating", "Updates once the workspace is ready for it"],
    );
    has_none(
        &cx,
        &["apps-update-all", "apps-update", "apps-update-checked"],
    );
    assert!(cx.find("apps-take-back").is_some(), "{:?}", cx.texts());

    chain.borrow_mut().lands();
    cx.host().stand::<Programs>().moved();
    cx.run_until_parked();
    assert!(!cx.has_text("Updating"), "{:?}", cx.texts());
    has_none(&cx, &["apps-update"]);
}

#[test]
fn a_press_says_what_it_waits_for_while_its_code_is_on_its_way_and_no_longer() {
    let board = format!("app-{BOARD}");
    let each: [&[&str]; 3] = [
        &["apps-update-all"],
        &["app-identity", "apps-update"],
        &[&board, "apps-add"],
    ];
    for presses in each {
        let mut cx = network(Network {
            offers: vec![offered(BOARD, "Board", LIVE)],
            holds_at_once: false,
            ..Network::default()
        });
        for id in presses {
            has_none(&cx, &["apps-under-way"]);
            press(&mut cx, id);
        }
        reads(&cx, &[WAITS_FOR]);

        cx.host().never::<BlobSection>();
        let puts = cx.host().stream::<OpPut>();
        puts.send(Putting::Held(Vec::new()));
        cx.run_until_parked();
        assert!(asked(&cx).is_empty(), "it is still judged");
        has_none(&cx, &["apps-under-way", "apps-problem"]);
    }
}
