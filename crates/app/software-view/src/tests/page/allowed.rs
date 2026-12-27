//! What an app does on a node: the vote that updates it allows what its new code newly does there, and
//! what a running app still lacks is allowed by a vote of its own.
use super::*;

const BEFORE: &[Capability] = &[Capability::Http, Capability::Submit];
const AFTER: &[Capability] = &[Capability::Http, Capability::Submit, Capability::Lane];
const GAINS: &[Capability] = &[Capability::Lane];
const LATER: &[Capability] = &[Capability::Submit, Capability::Other(200)];
const UNNAMED: &str = "It asks for something this page is too old to name, so it is neither allowed nor run from here.";
const NEWLY: &str = "Newly allowed on a node";
const TAKES_CONNECTIONS: &str = "Take connections from other computers";

fn gains(program: &str) -> halo::Op {
    halo::Op::ChangeGrants {
        program: program.into(),
        add: row(GAINS),
        remove: Grants::default(),
    }
}

/// The vote for `steps` that allows `op` for the new code of Accounts too.
fn with_accounts(op: halo::Op, steps: Vec<Step>) -> Motion {
    let update = Update {
        powers: [("identity".to_owned(), vec![op])].into(),
        ..update(steps)
    };
    update.motion().unwrap()
}

fn new_accounts_takes_connections() -> Network {
    Network {
        takes_connections: vec![IDENTITY],
        rows: vec![("identity", row(BEFORE))],
        ..Network::default()
    }
}

#[test]
fn an_update_that_does_more_on_a_node_says_so_and_the_same_vote_allows_it() {
    let (mut cx, chain) = on_chain(new_accounts_takes_connections());
    press(&mut cx, "app-identity");
    has_none(&cx, &["apps-allow"]);
    press(&mut cx, "apps-update");
    reads(&cx, &[NEWLY, TAKES_CONNECTIONS]);
    press(&mut cx, "apps-update-checked");
    let motion = with_accounts(gains("identity"), both());
    let note = "Let identity run on nodes and there take connections from other computers.";
    assert_eq!(started(&cx), [(motion, note.to_owned())]);
    agreed(&mut cx, &chain);
    assert_eq!(chain.borrow().waiting.len(), 2, "{:?}", cx.texts());
    assert_eq!(chain.borrow().row("identity"), Some(row(AFTER)));
}

#[test]
fn what_an_update_newly_allows_is_shown_where_another_it_needs_lands_already() {
    let crosspond = to(CROSSPOND, NEW_CROSSPOND, 6).change;
    let mut cx = network(Network {
        waiting: vec![to_come(crosspond, None)],
        ..new_accounts_takes_connections()
    });
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update");
    reads(&cx, &[NEWLY, TAKES_CONNECTIONS]);
    press(&mut cx, "apps-update-checked");
    let goes = vec![after(&[CROSSPOND], to("identity", IDENTITY, 5))];
    assert_eq!(asked(&cx), [with_accounts(gains("identity"), goes)]);
}

#[test]
fn a_vote_allows_nothing_the_check_did_not_show() {
    let (mut cx, chain) = on_chain(Network {
        rows: vec![("identity", row(AFTER))],
        ..new_accounts_takes_connections()
    });
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update");
    assert!(!cx.has_text(NEWLY), "{:?}", cx.texts());
    chain.borrow_mut().rows = vec![("identity", row(BEFORE))];
    press(&mut cx, "apps-update-checked");
    assert_eq!(asked(&cx), [vote(both())]);
}

#[test]
fn a_halo_that_reads_no_change_is_asked_for_the_row_whole() {
    let mut cx = network(Network {
        otherwise: |cx| {
            cx.host().handle::<ProgramDescribe>(|(program, _)| {
                assert_eq!(program, halo::PROGRAM);
                Ok(None)
            });
        },
        ..new_accounts_takes_connections()
    });
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update");
    press(&mut cx, "apps-update-checked");
    let whole = halo::Op::Grants {
        program: "identity".into(),
        grants: Some(row(&[BEFORE, GAINS].concat())),
    };
    assert_eq!(asked(&cx), [with_accounts(whole, both())]);
}

#[test]
fn an_update_that_newly_does_what_this_page_cannot_name_goes_without_allowing_it() {
    let (mut cx, chain) = on_chain(Network {
        does: LATER.to_vec(),
        ..new_accounts_takes_connections()
    });
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update");
    reads(&cx, &[UNNAMED]);
    press(&mut cx, "apps-update-checked");
    assert_eq!(asked(&cx), [vote(both())]);
    agreed(&mut cx, &chain);
    assert_eq!(chain.borrow().row("identity"), Some(row(BEFORE)));
}

#[test]
fn a_running_app_still_waits_where_its_update_asks_for_nothing_more() {
    let (mut cx, chain) = on_chain(Network {
        takes_connections: vec![LIVE],
        rows: vec![
            ("identity", row(AFTER)),
            (CROSSPOND, row(BEFORE)),
            ("files", row(AFTER)),
        ],
        ..Network::default()
    });
    press(&mut cx, "app-ducktape-industries/crosspond");
    assert!(cx.find("apps-allow").is_some(), "{:?}", cx.texts());
    press(&mut cx, "apps-update");
    agreed(&mut cx, &chain);
    reads(
        &cx,
        &["Updates around 3:41 PM", "Not allowed on a node yet"],
    );
    assert!(cx.find("apps-allow").is_some(), "{:?}", cx.texts());
}

#[test]
fn the_apps_that_need_nothing_are_said_to_run_too_under_the_ones_that_wait() {
    let cx = network(Network {
        takes_connections: vec![LIVE],
        rows: vec![
            ("identity", row(AFTER)),
            (CROSSPOND, row(AFTER)),
            ("files", row(AFTER)),
        ],
        ..Network::default()
    });
    reads(&cx, &["New versions", "Also running"]);
}

pub(super) fn running_files_waits() -> Network {
    Network {
        takes_connections: vec![LIVE],
        rows: vec![
            ("identity", row(AFTER)),
            (CROSSPOND, row(AFTER)),
            ("files", row(BEFORE)),
        ],
        ..Network::default()
    }
}

#[test]
fn a_running_app_that_lacks_something_on_a_node_is_allowed_by_a_vote_one_press_starts() {
    for touch in [false, true] {
        let (mut cx, chain) = on_chain(Network {
            touch,
            ..running_files_waits()
        });
        reads(&cx, &["3 apps run, 1 of them not allowed yet · 2 to add"]);
        press(&mut cx, "app-files");
        reads(
            &cx,
            &[
                "Not allowed yet",
                "Not allowed on a node yet",
                TAKES_CONNECTIONS,
            ],
        );
        press(&mut cx, "apps-allow");
        let motion = hosting_view::motion(&gains("files"));
        let note = "Files runs already, and needs this to do its work.\nLet files run on nodes and there take connections from other computers.";
        assert_eq!(started(&cx), [(motion, note.to_owned())]);
        reads(&cx, &["In a vote", "0 of 1 agreed"]);
        has_none(&cx, &["apps-allow"]);

        agreed(&mut cx, &chain);
        assert_eq!(chain.borrow().row("files"), Some(row(AFTER)));
        reads(&cx, &["Up to date with what this node offers."]);
    }
}

#[test]
fn a_running_app_that_does_what_this_page_cannot_name_is_not_allowed_from_here() {
    let mut cx = network(Network {
        does: LATER.to_vec(),
        ..running_files_waits()
    });
    press(&mut cx, "app-files");
    reads(&cx, &["Not allowed on a node yet", UNNAMED]);
    has_none(&cx, &["apps-allow"]);
}

#[test]
fn what_a_press_was_refused_for_stands_in_the_pane_it_was_pressed_in() {
    let mut cx = network(running_files_waits());
    let why = "request stands already";
    let refusal = format!("one {why}");
    cx.host().refuse::<Submit<Valset>>("wrong_state", &refusal);
    press(&mut cx, "app-files");
    press(&mut cx, "apps-allow");
    assert!(says(&cx, why), "{:?}", cx.texts());
    let felt = cx.host().requests::<view::methods::HostHaptic>();
    assert_eq!(felt, [view::methods::Haptic::Failed]);
    assert!(cx.find("apps-allow").is_some(), "{:?}", cx.texts());
    press(&mut cx, "app-identity");
    assert!(!says(&cx, why), "{:?}", cx.texts());
    press(&mut cx, "app-files");
    assert!(says(&cx, why), "{:?}", cx.texts());
}

#[test]
fn what_stopped_a_check_stands_in_the_pane_it_was_pressed_in_whatever_was_picked_meanwhile() {
    let mut cx = network(Network {
        holds_at_once: false,
        ..Network::default()
    });
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update");
    press(&mut cx, "app-files");
    let puts = cx.host().stream::<OpPut>();
    let why = "the archive is gone";
    puts.end_refused("node_failed", why);
    cx.run_until_parked();
    assert!(!says(&cx, why), "{:?}", cx.texts());
    press(&mut cx, "app-identity");
    assert!(says(&cx, why), "{:?}", cx.texts());
}
