//! What every computer runs: the newest version one press puts to the vote, the computers that restart
//! into it one after another, the rules it brings, and the version another network sent.
use abi::carrier::WentBack;
use node_wire::CoreOffer;
use validators_role::protocol::{Away, Failed, Input, Platform, Source, Turns, Upgrade};
use validators_role::{Begin, CoreUpdate, Later, Runs};

use super::computers::{
    DECISIONS, NEW_CORE, OLD_CORE, core, halo as says_it_runs, named as files, new_core, node_key,
    platforms, runs, source,
};
use super::parts::is_read_again;
use super::releases::{on_release, told};
use super::*;

const ASK: &str = "apps-core-ask";
const FETCH: &str = "apps-core-fetch";
const CANNOT_GO_BACK: &str = "Once the new rules begin, the workspace cannot go back. A computer still on an older version stops following it until it is updated.";
const SENT_NOTE: &str = "Validators restart one by one.";

fn core_update(source: Option<Vec<u8>>) -> CoreUpdate {
    CoreUpdate {
        previous: DECISIONS,
        platforms: platforms(NEW_CORE),
        source: Later(source.map(Open::carried)),
    }
}

fn core_motion(source: Option<Vec<u8>>) -> Motion {
    Motion::CoreUpdate(Open::of(&core_update(source)))
}

fn its_source() -> Option<Vec<u8>> {
    Some(abi::encode(&source()))
}

fn offers_the_newest() -> Computers {
    Computers {
        offers: Some(new_core()),
        ..Computers::default()
    }
}

fn on(computers: Computers) -> Network {
    Network {
        computers,
        ..Network::default()
    }
}

/// The line a press on `id` copies.
fn copied(cx: &mut TestAppContext, id: &str) -> String {
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    press(cx, id);
    let mut copied = cx.host().requests::<ClipboardWrite>();
    copied.pop().expect("a line copied")
}

#[test]
fn one_press_puts_the_newest_version_to_the_vote_and_the_page_follows_each_computer_into_it() {
    let (mut cx, chain) = on_chain(on(offers_the_newest()));
    reads(&cx, &["3 new versions", "New version", "8e9ba8b5…7885"]);
    press(&mut cx, ASK);
    assert_eq!(put(&cx), [code(NEW_CORE + 1), code(NEW_CORE)]);
    let motion = core_motion(its_source());
    assert_eq!(started(&cx), [(motion, String::new())]);
    reads(
        &cx,
        &[
            "Waiting for approval",
            "0 of 1 approved",
            "This waits for your approval.",
        ],
    );
    has_none(&cx, &[ASK]);

    agreed(&mut cx, &chain);
    reads(
        &cx,
        &["0 of 1 updated", say!(each_computer_restarts_into_new)],
    );
    has_none(&cx, &[ASK]);
    chain.borrow_mut().computers.nodes = vec![runs(Some(NEW_CORE), 2)];
    cx.host().stand::<Valset>().moved();
    cx.run_until_parked();
    reads(
        &cx,
        &["Up to date", say!(every_validator_runs_newest_version)],
    );
}

#[test]
fn a_new_version_whose_commit_the_node_cannot_tell_is_still_named() {
    let offer = CoreOffer {
        commit: None,
        ..new_core()
    };
    let cx = network(on(Computers {
        offers: Some(offer),
        ..Computers::default()
    }));
    reads(
        &cx,
        &["New version", "The version the connected computer offers"],
    );
}

#[test]
fn a_version_whose_files_did_not_all_come_is_not_asked_for() {
    let mut cx = network(Network {
        holds_at_once: false,
        ..on(offers_the_newest())
    });
    press(&mut cx, ASK);
    reads(
        &cx,
        &["Bringing the new version onto the workspace: 0 of 2 files."],
    );
    has_none(&cx, &["apps-problem"]);

    let mut cx = network(on(offers_the_newest()));
    let why = "the release server is away";
    cx.host().ends::<OpPut>(move |put| {
        let is_the_halo = |body: &BlobBody| matches!(body, BlobBody::Offered { blob, .. } if *blob == code(NEW_CORE + 1));
        match put.blobs.iter().all(|blob| is_the_halo(&blob.body)) {
            true => holds(put),
            false => Err(Error::new("node_failed", why)),
        }
    });
    press(&mut cx, ASK);
    assert!(says(&cx, why), "{:?}", cx.texts());
    assert!(started(&cx).is_empty());
    assert!(cx.find(ASK).is_some(), "{:?}", cx.texts());
}

#[test]
fn why_no_vote_started_is_said_on_the_halos_page_as_on_the_cores() {
    let mut cx = network(on(offers_the_newest()));
    let why = "the release server is away";
    cx.host()
        .ends::<OpPut>(move |_| Err(Error::new("node_failed", why)));
    press(&mut cx, ASK);
    assert!(says(&cx, why), "{:?}", cx.texts());
    press(&mut cx, "the-halo");
    assert!(cx.find(ASK).is_some(), "{:?}", cx.texts());
    assert!(says(&cx, why), "{:?}", cx.texts());
}

#[test]
fn the_core_goes_in_the_one_vote_for_all_unless_it_is_unticked() {
    let what = "Core and the software that runs apps on it";
    let mut cx = network(on(offers_the_newest()));
    press(&mut cx, "apps-update-all");
    reads(&cx, &["Core and Halo", what]);
    press(&mut cx, "apps-update-checked");
    let all = Update {
        core: Some(core_update(its_source())),
        ..update(both())
    };
    let all = all.motion().unwrap();
    assert_eq!(asked(&cx), [all]);
    press(&mut cx, "the-core");
    reads(&cx, &["Waiting for approval", "0 of 1 approved"]);
    has_none(&cx, &[ASK]);
    press(&mut cx, "app-identity");
    reads(&cx, &["Waiting for approval"]);

    let mut cx = network(on(offers_the_newest()));
    press(&mut cx, "apps-update-all");
    press(&mut cx, "apps-tick-core");
    press(&mut cx, "apps-update-checked");
    assert_eq!(asked(&cx), [vote(both())]);
}

#[test]
fn a_vote_for_an_older_core_is_told_of_beside_the_press_for_the_newer_one() {
    let older = CoreUpdate {
        platforms: platforms(NEW_CORE + 2),
        ..core_update(None)
    };
    let mut cx = network(Network {
        needed: 2,
        motions: vec![cast(&Motion::CoreUpdate(Open::of(&older)), &[0])],
        ..on(offers_the_newest())
    });
    let open = "Another version of Core and Halo is waiting for approval already: 1 of 2 approved.";
    reads(&cx, &[open]);
    assert!(cx.find(ASK).is_some(), "{:?}", cx.texts());
    press(&mut cx, "apps-update-all");
    reads(&cx, &["Everything new", open]);
}

#[test]
fn a_vote_that_names_another_source_says_whom_to_ask_before_it_is_approved() {
    let elsewhere = Source {
        repository: "duck://elsewhere/forge/core".into(),
        ..source()
    };
    let otherwise = Source {
        inputs: vec![Input {
            name: "DUCKTAPE_WEB_URL".into(),
            value: "https://elsewhere".into(),
        }],
        ..source()
    };
    let named = |source: &Source| Some(abi::encode(source));
    let check = "apps-core-check";
    for (named, why, names_a_check) in [
        (named(&source()), None, false),
        (None, Some("gives no source"), false),
        (named(&elsewhere), Some("another source"), true),
        (named(&otherwise), Some("built another way"), true),
    ] {
        let motion = core_motion(named);
        let mut cx = network(Network {
            needed: 3,
            motions: vec![cast(&motion, &[1])],
            ..on(Computers {
                validators: 4,
                nodes: vec![runs(Some(OLD_CORE), 1); 4],
                ..offers_the_newest()
            })
        });
        reads(&cx, &["Waiting for approval", "1 of 3 approved"]);
        has_none(&cx, &[ASK]);
        let ask = "Ask Kevin, who approved it already, before you do.";
        assert_eq!(says(&cx, ask), why.is_some(), "{:?}", cx.texts());
        assert!(why.is_none_or(|why| says(&cx, why)), "{:?}", cx.texts());
        assert_eq!(cx.find(check).is_some(), names_a_check);
        if names_a_check {
            assert_eq!(copied(&mut cx, check), "ducktape core check");
        }
    }
}

#[test]
fn a_version_every_computer_runs_offers_no_press_and_one_left_behind_is_counted() {
    let installed_by_hand = Computers {
        voted: None,
        nodes: vec![runs(None, 2); 2],
        validators: 2,
        ..offers_the_newest()
    };
    let one_resident_behind = Computers {
        nodes: vec![runs(Some(OLD_CORE), 1), runs(None, 3)],
        ..Computers::default()
    };
    for (computers, state) in [
        (installed_by_hand, "Up to date"),
        (Computers::default(), "Up to date"),
        (one_resident_behind, "1 of 2 updated"),
    ] {
        let cx = network(on(computers));
        reads(&cx, &[say!(every_validator_runs_newest_version), state]);
        has_none(&cx, &[ASK]);
    }
}

#[test]
fn where_nobody_votes_on_a_core_whoever_runs_a_computer_is_said_to_update_it() {
    for (second, state) in [(NEW_CORE, "Up to date"), (OLD_CORE, "1 of 2 updated")] {
        let mut cx = network(on(Computers {
            nodes: [NEW_CORE, second].map(|core| runs(Some(core), 1)).into(),
            decisions: None,
            ..offers_the_newest()
        }));
        reads(&cx, &[state]);
        press(&mut cx, "the-core");
        let says = say!(whoever_runs_computer_updates_core);
        reads(&cx, &[says, "node-1 (Eddy)", "node-2 (Kevin)"]);
        has_none(&cx, &[ASK]);
    }
}

#[test]
fn a_halo_of_its_own_is_listed_apart_and_one_inside_a_node_is_not() {
    let told = |byte: u8, core: u8, commit: u8| {
        says_it_runs(vec![byte; 32], runs(Some(core), commit).unwrap())
    };
    let mut cx = network(on(Computers {
        halos: vec![told(6, OLD_CORE + 1, 1), told(7, 51, 3)],
        ..Computers::default()
    }));
    press(&mut cx, "the-halo");
    reads(&cx, &["1 of 2 updated", "node-6 (Lee)", "node-7 (Ana)"]);

    let mut cx = network(Network::default());
    press(&mut cx, "the-halo");
    reads(
        &cx,
        &["Every computer here keeps a copy of the workspace, so each runs Halo as part of Core."],
    );
}

#[test]
fn a_halo_that_says_nothing_of_its_version_is_not_counted_as_behind_and_one_that_went_back_is() {
    let halo = |byte: u8, runs: Runs| says_it_runs(vec![byte; 32], runs);
    let updated = || halo(6, runs(Some(OLD_CORE + 1), 1).unwrap());
    let silent = || Runs {
        commit: None,
        ..runs(None, 1).unwrap()
    };
    let went_back = Runs {
        went_back: Later(Some(WentBack {
            core: blob(OLD_CORE + 1),
            decision: Some(1),
            why: "it did not start".into(),
        })),
        ..silent()
    };
    for (halos, state, runs) in [
        (vec![updated(), halo(7, silent())], "Up to date", "Not said"),
        (vec![halo(7, silent())], "Up to date", "Not said"),
        (
            vec![updated(), halo(7, went_back)],
            "1 of 2 updated",
            "Its own build",
        ),
    ] {
        let mut cx = network(on(Computers {
            halos,
            ..Computers::default()
        }));
        press(&mut cx, "the-halo");
        reads(&cx, &[state, "node-7 (Ana)", runs]);
        assert_eq!(
            says(&cx, " of 2 updated"),
            state != "Up to date",
            "{:?}",
            cx.texts()
        );
    }
}

fn moving_to(turns: Turns, nodes: Vec<Option<Runs>>, validators: usize) -> Network {
    on(Computers {
        voted: Some(core(NEW_CORE)),
        validators,
        nodes,
        turns: Some(turns),
        ..offers_the_newest()
    })
}

fn turns() -> Turns {
    Turns {
        decision: DECISIONS,
        version: RUNNING,
        signed: false,
        failed: None,
        away: Vec::new(),
        source: its_source().map(Open::carried),
    }
}

fn away(at: usize) -> Away {
    Away {
        key: node_key(at),
        decision: DECISIONS,
    }
}

#[test]
fn the_first_to_try_is_named_and_another_goes_first_only_where_two_may_be_away() {
    let tries = Turns {
        away: vec![away(0)],
        ..turns()
    };
    for (validators, instead, votes) in [
        (3, "the workspace waits until Eddy starts it again", false),
        (
            4,
            "you can ask on the Computers page to take node-1 out",
            false,
        ),
        (7, "you can ask to let another computer go first", true),
    ] {
        let nodes = vec![runs(Some(OLD_CORE), 1); validators];
        let mut cx = network(moving_to(tries.clone(), nodes, validators));
        let state = format!("0 of {validators} updated");
        reads(
            &cx,
            &[
                &state,
                "node-1 (Eddy) tries the new version first. The others follow once it runs.",
            ],
        );
        assert!(says(&cx, instead), "{:?}", cx.texts());
        assert_eq!(cx.has_text("Ask to let another go first"), votes);
        if votes {
            press(&mut cx, ASK);
            let note = "This lets another computer try the new version first. node-1 (Eddy) went first and is not back.";
            let motion = core_motion(its_source());
            assert_eq!(started(&cx), [(motion, note.to_owned())]);
        }
    }
}

#[test]
fn a_version_the_first_went_back_from_says_why_and_can_be_tried_again() {
    let failed = Turns {
        failed: Some(Failed {
            key: node_key(0),
            why: "it ended before it signed".into(),
        }),
        ..turns()
    };
    let nodes = vec![runs(Some(OLD_CORE), 1); 4];
    let mut cx = network(moving_to(failed, nodes, 4));
    reads(
        &cx,
        &[
            "Update failed",
            "The workspace goes on as before, on the version it had.",
            "node-1 (Eddy) tried the new version and went back: it ended before it signed.",
            "Ask to try it again",
        ],
    );
    press(&mut cx, ASK);
    let note = "This tries a version once more. node-1 (Eddy) tried it and went back: it ended before it signed";
    let motion = core_motion(its_source());
    assert_eq!(started(&cx), [(motion, note.to_owned())]);
}

#[test]
fn each_computer_says_where_it_is_once_the_first_has_signed() {
    let signed = Turns {
        signed: true,
        away: vec![away(1)],
        ..turns()
    };
    let (old, new) = (runs(Some(OLD_CORE), 1), runs(Some(NEW_CORE), 2));
    let validators = [old.clone(), old.clone(), new.clone(), new.clone()];
    let residents = [new, old.clone(), old];
    let nodes = validators.into_iter().chain(residents).collect();
    let cx = network(moving_to(signed, nodes, 4));
    reads(&cx, &["3 of 7 updated", "node-2 (Kevin)", "Keeps a copy"]);
    let stand = |state: &str| cx.texts().iter().filter(|text| *text == state).count();
    let standing = (stand("Restarting"), stand("Next"), stand("Updated"));
    assert_eq!(standing, (1, 3, 3), "{:?}", cx.texts());
    has_none(&cx, &[ASK]);
}

fn executes_the_next(core: Option<u8>, commit: u8) -> Option<Runs> {
    runs(core, commit).map(|runs| Runs {
        protocol: RUNNING + 1,
        ..runs
    })
}

fn activation(version: u64, from: u64) -> Activation {
    Activation { version, from }
}

#[test]
fn new_rules_are_a_vote_of_their_own_once_enough_validators_execute_them() {
    let signed = Turns {
        signed: true,
        ..turns()
    };
    let nodes = |behind: usize| {
        let ahead = vec![executes_the_next(Some(NEW_CORE), 2); 4 - behind];
        let old = vec![runs(Some(OLD_CORE), 1); behind];
        [ahead, old].concat()
    };
    let too_few = network(moving_to(signed.clone(), nodes(2), 4));
    has_none(&too_few, &[ASK]);
    for behind in [0, 1] {
        let mut cx = network(moving_to(signed.clone(), nodes(behind), 4));
        assert_eq!(cx.has_text("New rules waiting"), behind == 0);
        reads(&cx, &["Ask to begin the new rules", CANNOT_GO_BACK]);
        press(&mut cx, "apps-update-all");
        reads(
            &cx,
            &[
                "New workspace rules. They cannot be undone, so they are asked for by themselves, under Core.",
            ],
        );
        press(&mut cx, "the-core");
        press(&mut cx, ASK);
        let begins = Motion::Begin(Begin {
            previous: activation(RUNNING, RULES_BEGAN),
            version: RUNNING + 1,
        });
        assert_eq!(started(&cx), [(begins, String::new())]);
        reads(&cx, &["Waiting for approval"]);
        has_none(&cx, &[ASK]);
    }
}

fn hears_no_node(node: Vec<u8>) -> Network {
    Network {
        protocol: 2,
        ..on(Computers {
            offers: Some(CoreOffer { node, ..new_core() }),
            voted: None,
            nodes: vec![None],
            ..Computers::default()
        })
    }
}

fn jumps_by_command(from: u64) -> String {
    format!(
        "ducktape vote protocol upgrade --previous-version 2 --previous-from 0 --next-version {RUNNING} --next-from {from}"
    )
}

fn has_an_open_jump(from: u64) -> Network {
    let jump = Motion::UpgradeVouched(Upgrade {
        previous: activation(2, 0),
        next: activation(RUNNING, from),
    });
    Network {
        motions: vec![cast(&jump, &[4])],
        needed: 3,
        ..hears_no_node(node_key(0))
    }
}

#[test]
fn a_network_that_hears_no_node_takes_its_first_jump_by_a_command_on_each_validator() {
    let cx = network(hears_no_node(vec![7; 32]));
    reads(&cx, &["Not from here"]);
    has_none(&cx, &[ASK, "apps-core-upgrade"]);

    for (stands, from, votes) in [
        (hears_no_node(node_key(0)), 385, "0 of 1 approved"),
        (has_an_open_jump(257), 257, "1 of 3 approved"),
    ] {
        let mut cx = network(stands);
        reads(&cx, &["New rules waiting", votes, CANNOT_GO_BACK]);
        has_none(&cx, &[ASK]);
        assert_eq!(copied(&mut cx, "apps-core-upgrade"), jumps_by_command(from));
    }
}

#[test]
fn a_command_copied_long_after_the_page_opened_names_a_block_its_votes_can_still_reach() {
    let follows = |stands: Network, moments: [(u64, u64, &str); 3]| {
        let (mut cx, chain) = on_chain(stands);
        for (at, from, votes) in moments {
            comes(&mut cx, &chain, at);
            reads(&cx, &[votes]);
            let command = copied(&mut cx, "apps-core-upgrade");
            assert_eq!(command, jumps_by_command(from), "at block {at}");
        }
    };
    let nobody = "0 of 1 approved";
    follows(
        hears_no_node(node_key(0)),
        [
            (179, 385, nobody),
            (180, 577, nobody),
            (6_983, 7_233, nobody),
        ],
    );
    follows(
        has_an_open_jump(257),
        [
            (254, 257, "1 of 3 approved"),
            (255, 1_089, "0 of 3 approved"),
            (540, 1_665, "0 of 3 approved"),
        ],
    );
}

#[test]
fn a_node_too_old_to_say_what_is_newest_costs_only_that() {
    let cx = network(on(Computers {
        offers: None,
        ..Computers::default()
    }));
    reads(&cx, &["Not checked", "2 new versions"]);
    assert!(says(&cx, "Update that first"), "{:?}", cx.texts());
    has_none(&cx, &[ASK, "apps-newest-retry"]);
}

#[test]
fn a_newest_version_that_could_not_be_read_is_read_again_by_a_press() {
    let why = "The node could not be reached.";
    let mut cx = network(on(Computers {
        unread: Some(why),
        ..offers_the_newest()
    }));
    reads(&cx, &["Not checked"]);
    assert!(says(&cx, why), "{:?}", cx.texts());
    has_none(&cx, &[ASK]);
    cx.host().never::<Tells<tells::Core>>();
    press(&mut cx, "apps-newest-retry");
    assert!(is_read_again(&cx, "apps-newest"), "{:?}", cx.texts());
    assert!(says(&cx, "Runs now"), "{:?}", cx.texts());
    computers::offers(&cx, &offers_the_newest());
    cx.host().answer_held::<Tells<tells::Core>>();
    cx.run_until_parked();
    has_none(&cx, &["apps-newest-retry"]);
    assert!(cx.find(ASK).is_some(), "{:?}", cx.texts());
}

pub(super) fn sent_core(state: release::State, protocol: u64, core: u8) -> release::Arrival {
    let code = |byte| release::Code {
        blob: blob(byte),
        len: 3,
    };
    let platform = |platform: Platform| release::Platform {
        name: platform.name,
        node: code(core),
        halo: code(core + 1),
    };
    let brought = release::What::Core {
        protocol,
        platforms: platforms(core).into_iter().map(platform).collect(),
    };
    let mut arrival = releases::arrival(2, brought, state);
    arrival.released.note = SENT_NOTE.into();
    arrival
}

fn arrived(state: release::State, offers: CoreOffer) -> Network {
    Network {
        computers: Computers {
            offers: Some(offers),
            ..Computers::default()
        },
        ..on_release(Releases {
            arrivals: vec![sent_core(state, RUNNING, NEW_CORE)],
            ..Releases::default()
        })
    }
}

#[test]
fn a_version_another_network_sent_goes_to_the_vote_with_its_note_and_release_is_told_nothing() {
    let others = CoreOffer {
        platforms: files(OLD_CORE),
        ..new_core()
    };
    for (offers, source) in [(new_core(), its_source()), (others, None)] {
        let mut cx = network(arrived(release::State::ReadyToSet, offers));
        reads(&cx, &[SENT_NOTE, "sealpond · release 42"]);
        press(&mut cx, ASK);
        let asks = (core_motion(source), SENT_NOTE.to_owned());
        assert_eq!(started(&cx), [asks]);
        assert!(told(&cx).is_empty());
        assert!(put(&cx).is_empty());
        reads(&cx, &["Waiting for approval"]);
    }
}

#[test]
fn a_version_a_release_asked_for_is_not_held_against_it_for_naming_no_source() {
    let motion = core_motion(None);
    let cx = network(Network {
        asked: vec![request(&motion, SENT_NOTE.into(), vec![READER])],
        ..arrived(release::State::ReadyToSet, new_core())
    });
    reads(
        &cx,
        &["Waiting for approval", "This waits for your approval."],
    );
    assert!(!says(&cx, "gives no source"), "{:?}", cx.texts());
}

#[test]
fn a_version_not_here_yet_is_brought_first_and_not_asked_for() {
    let mut cx = network(arrived(release::State::Announced, new_core()));
    reads(
        &cx,
        &["Its files have to come here before anyone can approve it."],
    );
    has_none(&cx, &[ASK]);
    press(&mut cx, FETCH);
    assert_eq!(told(&cx), [release::Op::Go { arrival: 2 }]);
    assert!(started(&cx).is_empty());
    reads(&cx, &["Its files are being brought here.", "Fetching"]);
    has_none(&cx, &[FETCH]);
}

#[test]
fn a_network_sent_no_version_it_can_take_is_offered_the_one_its_node_offers() {
    let follows_none = || Releases {
        follows: Vec::new(),
        ..Releases::default()
    };
    let sent_an_older_protocol = Releases {
        arrivals: vec![sent_core(release::State::ReadyToSet, RUNNING - 1, OLD_CORE)],
        ..Releases::default()
    };
    let may_be_older = release::State::Review {
        why: "What runs here is release 43 of its channel stable, so this one may be older.".into(),
        over: blob(NEW_CORE),
    };
    let sent_one_that_may_be_older = Releases {
        arrivals: vec![sent_core(may_be_older, RUNNING, OLD_CORE)],
        ..Releases::default()
    };
    let ahead_of_its_rules = Computers {
        voted: None,
        nodes: vec![executes_the_next(None, 1)],
        ..offers_the_newest()
    };
    for (releases, computers) in [
        (follows_none(), offers_the_newest()),
        (Releases::default(), offers_the_newest()),
        (sent_an_older_protocol, offers_the_newest()),
        (sent_one_that_may_be_older, offers_the_newest()),
        (follows_none(), ahead_of_its_rules),
    ] {
        let mut cx = network(Network {
            computers,
            ..on_release(releases)
        });
        press(&mut cx, ASK);
        assert_eq!(asked(&cx), [core_motion(its_source())]);
    }
}

#[test]
fn a_sent_version_just_voted_is_not_offered_back_for_the_one_its_node_still_runs() {
    let cx = network(Network {
        computers: Computers {
            voted: Some(core(NEW_CORE)),
            offers: Some(CoreOffer {
                platforms: files(OLD_CORE),
                ..new_core()
            }),
            ..Computers::default()
        },
        ..arrived(release::State::Landed, new_core())
    });
    reads(&cx, &["0 of 1 updated"]);
    has_none(&cx, &[ASK, FETCH]);
}
