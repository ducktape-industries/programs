//! What every computer runs: the newest version people are asked to approve by one press, the computers
//! that restart into it one after another, the rules it brings, and the version another network sent.
use abi::open::Open;
use valset::protocol::{Away, Failed, Input, Platform, Source, Turns, Upgrade};
use valset::{Begin, CoreUpdate, Later, Motion, Op, Runs, Valset};
use view::methods::catalog::CoreOffer;
use view::methods::{BlobBody, OpPut};
use view::prelude::Error;
use view::testing::TestAppContext;

use super::host::*;

const ROW: &str = "software";
const ASK: &str = "network-ask";
const ANSWER: &str = "network-to-approvals";
const FETCH: &str = "network-software-fetch";
const RESTARTS: &str = "each computer restarts into the new version by itself. The network may pause for a moment meanwhile.";
const NEWEST: &str = "Every computer of this network runs the newest version.";

pub(super) fn core_motion(source: Option<Vec<u8>>) -> Motion {
    Motion::CoreUpdate(Open::of(&CoreUpdate {
        previous: DECISIONS,
        platforms: platforms(NEW_CORE),
        source: Later(source.map(Open::carried)),
    }))
}

fn asks(motion: Motion, note: &str) -> Op {
    let note = note.into();
    Op::Ask { motion, note }
}

pub(super) fn offered_core() -> Motion {
    core_motion(Some(abi::encode(&source())))
}

fn asks_for_the_core(note: &str) -> Op {
    asks(offered_core(), note)
}

fn alone(core: Software) -> Net {
    let mut core = core;
    core.nodes.truncate(1);
    Net {
        residents: 0,
        core,
        ..Net::alone()
    }
}

fn shows(net: Net) -> TestAppContext {
    let mut cx = open(net);
    press(&mut cx, ROW);
    cx
}

fn says(cx: &TestAppContext, part: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(part))
}

#[test]
fn one_press_asks_whoever_decides_to_approve_the_newest_version() {
    let mut cx = shows(alone(Software::default()));
    let when = format!("Once you approve, {RESTARTS}");
    reads(&cx, &["Update", "0 of 1 computer", &when]);
    press(&mut cx, ASK);
    let brought = [code(NEW_CORE), code(NEW_CORE + 1)];
    assert_eq!(put(&cx), brought);
    assert_eq!(sent(&cx), [asks_for_the_core("")]);
    reads(&cx, &["Needs approval", "This waits for your approval."]);
    has_none(&cx, &[ASK]);
    press(&mut cx, ANSWER);
    assert!(visited(&cx).ends_with("ducktape-industries/approvals"));
}

#[test]
fn a_reader_who_decides_nothing_sees_who_is_asked() {
    let mut net = Net {
        voices: 0,
        ..alone(Software::default())
    };
    let mut cx = shows(net.clone());
    reads(&cx, &[&format!("Once Eddy approves, {RESTARTS}")]);
    press(&mut cx, ASK);
    assert_eq!(sent(&cx), [asks_for_the_core("")]);

    net.asks(&core_motion(None), String::new());
    let cx = shows(net);
    reads(&cx, &["Needs approval", "Asked", "Eddy"]);
    has_none(&cx, &[ASK, ANSWER]);
}

#[test]
fn a_version_everyone_asked_turned_down_can_be_asked_for_again() {
    let mut net = Net {
        voices: 0,
        ..alone(Software::default())
    };
    net.asks(&core_motion(None), String::new());
    let asked = net.asked.first_mut().unwrap();
    asked.declined = std::mem::take(&mut asked.waits_on);
    let mut cx = shows(net);
    reads(&cx, &["Update", "Declined", "Eddy"]);
    press(&mut cx, ASK);
    assert_eq!(sent(&cx), [asks(core_motion(None), "")]);
}

#[test]
fn a_vote_someone_opened_is_asked_of_everyone_who_has_not_voted() {
    let motion = offered_core();
    let mut cx = shows(Net {
        waiting: vec![waits(&motion, vec![node_key(1)])],
        core: Software::default(),
        ..Net::default()
    });
    let when = format!("Once 4 of the 5 validators approve, {RESTARTS}");
    reads(&cx, &["1 vote in, 3 more needed", &when]);
    press(&mut cx, ASK);
    assert_eq!(sent(&cx), [asks(motion, "")]);
    reads(
        &cx,
        &["Asked", "You, Mina, Orthory and Sam", "Open Approvals"],
    );
}

#[test]
fn a_vote_of_ones_own_can_be_taken_back() {
    let motion = offered_core();
    let mut cx = shows(Net {
        waiting: vec![waits(&motion, vec![node_key(0), node_key(1)])],
        core: Software::default(),
        ..Net::default()
    });
    reads(&cx, &["2 votes in, 2 more needed", "Your vote is in."]);
    press(&mut cx, "network-software-take-back");
    assert_eq!(sent(&cx), [Op::Unvote(motion)]);
    reads(&cx, &["1 vote in, 3 more needed"]);
}

#[test]
fn a_vote_that_names_another_source_says_so_before_it_is_joined() {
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
    let check = "ducktape core check";
    let ask = "Ask Kevin, who voted for it, before you approve.";
    for (named, why, names_a_check) in [
        (named(&source()), None, false),
        (None, Some("gives no source"), false),
        (named(&elsewhere), Some("another source"), true),
        (named(&otherwise), Some("built another way"), true),
    ] {
        let motion = core_motion(named);
        let mut cx = shows(Net {
            waiting: vec![waits(&motion, vec![node_key(1)])],
            core: Software::default(),
            ..Net::default()
        });
        assert_eq!(says(&cx, ask), why.is_some(), "{:?}", cx.texts());
        assert!(why.is_none_or(|why| says(&cx, why)), "{:?}", cx.texts());
        assert_eq!(says(&cx, check), names_a_check, "{:?}", cx.texts());
        if names_a_check {
            assert_eq!(copied(&mut cx, "network-core-check"), check);
        }
        press(&mut cx, ASK);
        assert_eq!(sent(&cx), [asks(motion, "")]);
    }
}

fn next_rules() -> Begin {
    Begin {
        previous: activation(RUNNING, 0),
        version: RUNNING + 1,
    }
}

const CANNOT_GO_BACK: &str = "Once the new rules begin, the network cannot go back. A computer still on an older version stops following it until it is updated.";
const VALSET_FIRST: &str = "The Validators app this network runs cannot ask for approval yet. Update Validators in Apps, then come back.";

pub(super) fn rules_beside_a_core(mut net: Net) -> Net {
    net.waiting = vec![waits(&Motion::Begin(next_rules()), vec![node_key(1)])];
    net
}

#[test]
fn a_vote_on_the_software_beside_the_newest_is_asked_for_too_and_no_press_casts_it() {
    let other_files = |byte| CoreUpdate {
        previous: DECISIONS,
        platforms: platforms(byte),
        source: Later(None),
    };
    let upgrade = Upgrade {
        previous: activation(RUNNING, 0),
        next: activation(RUNNING + 1, 193),
    };
    for (motion, begins_rules) in [
        (Motion::Begin(next_rules()), true),
        (Motion::Upgrade(upgrade), true),
        (Motion::CoreUpdate(Open::of(&other_files(51))), false),
        (Motion::Core(core(61)), false),
    ] {
        let named = |act: &str| format!("network-{act}-{}", id(&motion));
        let (ask, agree) = (named("ask"), named("agree"));
        let net = |can_ask| Net {
            waiting: vec![waits(&motion, vec![node_key(1)])],
            core: Software::default(),
            can_ask,
            ..Net::default()
        };
        let cx = shows(net(false));
        reads(&cx, &["Also waiting for votes", VALSET_FIRST]);
        has_none(&cx, &[&ask, &agree]);

        let mut cx = shows(net(true));
        reads(&cx, &["Also waiting for votes"]);
        assert_eq!(cx.has_text(CANNOT_GO_BACK), begins_rules);
        has_none(&cx, &[&agree]);
        press(&mut cx, &ask);
        assert_eq!(sent(&cx), [asks(motion, "")]);
        reads(&cx, &["This waits for your approval.", "Open Approvals"]);
        has_none(&cx, &[&ask, &agree]);
    }
}

#[test]
fn a_vote_of_ones_own_beside_the_newest_can_be_taken_back() {
    let motion = Motion::Begin(next_rules());
    let mut cx = shows(Net {
        waiting: vec![waits(&motion, vec![node_key(0), node_key(1)])],
        core: Software::default(),
        ..Net::default()
    });
    press(&mut cx, &format!("network-take-back-{}", id(&motion)));
    assert_eq!(sent(&cx), [Op::Unvote(motion)]);
}

#[test]
fn a_valset_that_cannot_ask_for_the_vote_is_updated_in_apps_first() {
    let from_before_the_vote = alone(Software {
        heard: false,
        ..Software::default()
    });
    let from_before_it_could_ask = Net {
        can_ask: false,
        ..alone(Software::default())
    };
    for net in [from_before_the_vote, from_before_it_could_ask] {
        let mut cx = shows(net);
        reads(&cx, &["Update", "A newer version is here.", VALSET_FIRST]);
        has_none(&cx, &[ASK]);
        press(&mut cx, "network-to-apps");
        assert!(visited(&cx).ends_with("ducktape-industries/updates"));
    }
}

#[test]
fn a_version_that_could_not_be_brought_whole_is_not_asked_for() {
    let mut cx = shows(alone(Software::default()));
    cx.host().ends::<OpPut>(|put| {
        let is_the_node = |body: &BlobBody| matches!(body, BlobBody::Offered { blob, .. } if *blob == code(NEW_CORE));
        match put.blobs.iter().all(|blob| is_the_node(&blob.body)) {
            true => holds(put),
            false => Err(Error::new("node_failed", "the release server is away")),
        }
    });
    press(&mut cx, ASK);
    assert!(says(&cx, "the release server is away"), "{:?}", cx.texts());
    assert!(sent(&cx).is_empty());
    assert!(cx.find(ASK).is_some(), "{:?}", cx.texts());
}

#[test]
fn a_version_every_computer_runs_or_is_moving_to_offers_no_press() {
    let installed_by_hand = Software {
        voted: None,
        nodes: vec![runs(None, 2); 2],
        ..Software::default()
    };
    let on_the_way = Software {
        voted: Some(core(NEW_CORE)),
        nodes: vec![runs(Some(NEW_CORE), 2), runs(Some(OLD_CORE), 1)],
        ..Software::default()
    };
    let nothing_newer = Software {
        offers: Some(CoreOffer {
            platforms: Vec::new(),
            ..Software::default().offers.unwrap()
        }),
        nodes: vec![runs(Some(OLD_CORE), 1); 2],
        ..Software::default()
    };
    for (core, says) in [
        (installed_by_hand, [NEWEST, "2 of 2 computers"]),
        (on_the_way, ["Updating", "1 of 2 computers"]),
        (nothing_newer, [NEWEST, "2 of 2 computers"]),
    ] {
        let cx = shows(Net {
            validators: 2,
            residents: 0,
            needed: 2,
            core,
            ..Net::default()
        });
        reads(&cx, &says);
        has_none(&cx, &[ASK]);
    }
}

fn moving_to(turns: Turns, nodes: Vec<Option<Runs>>, validators: usize) -> Net {
    Net {
        validators,
        residents: nodes.len() - validators,
        needed: 1,
        protocol: RUNNING,
        core: Software {
            voted: Some(core(NEW_CORE)),
            nodes,
            turns: Some(turns),
            ..Software::default()
        },
        ..Net::default()
    }
}

fn turns() -> Turns {
    Turns {
        decision: DECISIONS,
        version: RUNNING,
        signed: false,
        failed: None,
        away: Vec::new(),
        source: Some(Open::carried(abi::encode(&source()))),
    }
}

fn away(at: usize) -> Away {
    Away {
        key: node_key(at),
        decision: DECISIONS,
    }
}

#[test]
fn the_first_validator_is_named_and_another_goes_first_only_where_two_may_be_away() {
    let old = runs(Some(OLD_CORE), 1);
    let tries = Turns {
        away: vec![away(0)],
        ..turns()
    };
    for (validators, instead, votes) in [
        (3, "the network waits until Eddy starts it again", false),
        (
            4,
            "the validators can vote node-1 out on the Nodes page",
            false,
        ),
        (7, "the validators can let another computer go first", true),
    ] {
        let nodes = vec![old.clone(); validators];
        let mut cx = shows(moving_to(tries.clone(), nodes, validators));
        reads(
            &cx,
            &[
                "Updating",
                "One computer tries it first",
                "node-1 (Eddy) tries the new version first. The others follow once it runs.",
            ],
        );
        assert!(says(&cx, instead), "{:?}", cx.texts());
        assert_eq!(
            cx.has_text("Ask to let another go first"),
            votes,
            "{:?}",
            cx.texts()
        );
        if votes {
            press(&mut cx, ASK);
            let note = "This lets another computer try the new version first. node-1 (Eddy) went first and is not back.";
            assert_eq!(sent(&cx), [asks_for_the_core(note)]);
        }
    }
}

#[test]
fn a_version_the_first_went_back_from_says_why_and_is_asked_for_again() {
    let failed = Turns {
        failed: Some(Failed {
            key: node_key(0),
            why: "it ended before it signed".into(),
        }),
        ..turns()
    };
    let mut cx = shows(moving_to(failed, vec![runs(Some(OLD_CORE), 1); 4], 4));
    reads(
        &cx,
        &[
            "Update failed",
            "The first one went back",
            "The network goes on as before, on the version it had.",
            "node-1 (Eddy) tried the new version and went back: it ended before it signed.",
            "A newer version shows up here once there is one. Until then the validators can approve trying this one again.",
            "No votes yet, 1 needed",
            "Ask to try this version again",
        ],
    );
    press(&mut cx, ASK);
    let note = "This tries a version once more. node-1 (Eddy) tried it and went back: it ended before it signed";
    assert_eq!(sent(&cx), [asks_for_the_core(note)]);
}

#[test]
fn the_computers_still_to_restart_are_named_once_the_first_has_signed() {
    let signed = Turns {
        signed: true,
        away: vec![away(1)],
        ..turns()
    };
    let (old, new) = (runs(Some(OLD_CORE), 1), runs(Some(NEW_CORE), 2));
    let validators = [old.clone(), old.clone(), new.clone(), new.clone()];
    let residents = [new, old.clone(), old];
    let nodes = validators.into_iter().chain(residents).collect();
    let cx = shows(moving_to(signed, nodes, 4));
    reads(
        &cx,
        &[
            "3 of 7 computers",
            "Restarting now",
            "node-2 (Kevin)",
            "Still to restart",
            "node-1 (Eddy) and 2 more computers",
            "The others follow",
        ],
    );
    has_none(&cx, &[ASK]);
}

fn executes_the_next() -> Option<Runs> {
    runs(Some(NEW_CORE), 2).map(|runs| Runs {
        protocol: RUNNING + 1,
        ..runs
    })
}

#[test]
fn new_rules_are_asked_for_by_a_press_of_their_own_where_enough_validators_execute_them() {
    let old = runs(Some(OLD_CORE), 1);
    let signed = Turns {
        signed: true,
        ..turns()
    };
    let nodes = |behind| {
        let ahead = std::iter::repeat_n(executes_the_next(), 4 - behind);
        ahead.chain(vec![old.clone(); behind]).collect::<Vec<_>>()
    };
    has_none(&shows(moving_to(signed.clone(), nodes(2), 4)), &[ASK]);
    for behind in [0, 1] {
        let mut cx = shows(moving_to(signed.clone(), nodes(behind), 4));
        assert_eq!(
            cx.has_text("New rules waiting"),
            behind == 0,
            "{:?}",
            cx.texts()
        );
        reads(&cx, &["Ask to begin the new rules", CANNOT_GO_BACK]);
        press(&mut cx, ASK);
        assert_eq!(sent(&cx), [asks(Motion::Begin(next_rules()), "")]);
        has_none(&cx, &[ASK]);
    }
}

#[test]
fn an_open_page_follows_each_computer_as_it_starts_the_new_version() {
    let (mut cx, held) = on_chain(Net {
        validators: 2,
        residents: 0,
        needed: 2,
        core: Software {
            voted: Some(core(NEW_CORE)),
            nodes: vec![runs(Some(NEW_CORE), 2), runs(Some(OLD_CORE), 1)],
            ..Software::default()
        },
        ..Net::default()
    });
    press(&mut cx, ROW);
    reads(&cx, &["Updating", "1 of 2 computers"]);
    held.borrow_mut().core.nodes[1] = runs(Some(NEW_CORE), 2);
    cx.host().stand::<Valset>().moved();
    cx.run_until_parked();
    reads(&cx, &[NEWEST, "2 of 2 computers"]);
}

pub(super) fn hears_no_node(node: Vec<u8>) -> Net {
    let offers = Software::default().offers.unwrap();
    Net {
        protocol: 2,
        ..alone(Software {
            offers: Some(CoreOffer { node, ..offers }),
            voted: None,
            nodes: vec![None],
            ..Software::default()
        })
    }
}

pub(super) fn first_jump() -> Upgrade {
    Upgrade {
        previous: activation(2, 0),
        next: activation(RUNNING, 193),
    }
}

#[test]
fn a_network_that_hears_no_node_takes_its_first_jump_only_from_a_node_already_on_it() {
    let cx = shows(hears_no_node(vec![7; 32]));
    reads(&cx, &["Not from here"]);
    has_none(&cx, &[ASK]);

    let cx = shows(hears_no_node(node_key(0)));
    let command = format!(
        "ducktape vote protocol upgrade --previous-version 2 --previous-from 0 --next-version {RUNNING} --next-from 193"
    );
    reads(&cx, &["New rules waiting", &command]);
    has_none(&cx, &[ASK]);
}

#[test]
fn who_holds_several_validators_takes_the_first_jump_with_each_ones_own_vote() {
    let command = |from: u64| {
        format!(
            "ducktape vote protocol upgrade --previous-version 2 --previous-from 0 --next-version {RUNNING} --next-from {from}"
        )
    };
    let mut later = first_jump();
    later.next.from = 257;
    let is_open = waits(&Motion::UpgradeVouched(later), vec![node_key(4)]);
    for (waiting, needed, shown, votes) in [
        (Vec::new(), 1, command(193), "No votes yet, 1 needed"),
        (vec![is_open], 3, command(257), "1 vote in, 2 more needed"),
    ] {
        let cx = shows(Net {
            validators: 4,
            voices: 2,
            waiting,
            needed,
            ..hears_no_node(node_key(0))
        });
        reads(&cx, &[&shown, votes]);
        has_none(&cx, &[ASK]);
    }
}

#[test]
fn a_vote_for_a_node_nobody_looked_at_has_its_command_in_place_of_agree() {
    let motion = Motion::UpgradeVouched(first_jump());
    let agree = format!("network-agree-{}", id(&motion));
    let take_back = format!("network-take-back-{}", id(&motion));
    let command = format!(
        "ducktape vote protocol upgrade --previous-version 2 --previous-from 0 --next-version {RUNNING} --next-from 193"
    );
    for (voices, voter, may_take_back) in [
        (1, node_key(4), false),
        (2, node_key(4), false),
        (2, node_key(1), true),
    ] {
        let mut cx = shows(Net {
            validators: 4,
            voices,
            waiting: vec![waits(&motion, vec![voter])],
            needed: 3,
            ..hears_no_node(vec![7; 32])
        });
        reads(&cx, &["Also waiting for votes", &command]);
        let line = format!("network-upgrade-{RUNNING}-193");
        assert_eq!(copied(&mut cx, &line), command);
        has_none(&cx, &[ASK, &agree]);
        assert_eq!(cx.find(&take_back).is_some(), may_take_back);
    }
}

#[test]
fn a_node_or_a_network_that_cannot_say_leaves_the_rest_of_the_page() {
    let too_old = alone(Software {
        offers: None,
        ..Software::default()
    });
    let cx = shows(too_old);
    reads(&cx, &["Not checked", "By invite"]);
    assert!(says(&cx, "Update that first"), "{:?}", cx.texts());
    has_none(&cx, &[ASK, "network-newest-retry"]);
}

#[test]
fn a_newest_version_that_could_not_be_read_is_read_again_by_a_press() {
    let mut cx = shows(alone(Software {
        unread: Some("The node could not be reached."),
        ..Software::default()
    }));
    reads(&cx, &["Not checked"]);
    assert!(says(&cx, "node could not be reached"), "{:?}", cx.texts());
    has_none(&cx, &[ASK]);
    core_offers(&cx, Software::default().offers);
    press(&mut cx, "network-newest-retry");
    has_none(&cx, &["network-newest-retry"]);
    assert!(cx.find(ASK).is_some(), "{:?}", cx.texts());
}

fn sent_core(state: release::State, protocol: u64, core: u8) -> release::Arrival {
    let code = |byte| release::Code {
        blob: blob(byte),
        len: 3,
    };
    let platform = |platform: Platform| release::Platform {
        name: platform.name,
        node: code(core),
        halo: code(core + 1),
    };
    release::Arrival {
        n: 1,
        link: SEALPOND,
        released: release::Released {
            channel: release::STABLE.into(),
            n: 42,
            what: release::What::Core {
                protocol,
                platforms: platforms(core).into_iter().map(platform).collect(),
            },
            note: "Validators restart one by one.".into(),
            source: None,
            tag: None,
        },
        height: 9,
        fetches: Vec::new(),
        state,
        revision: 1,
    }
}

fn arrived(state: release::State, offers: CoreOffer) -> Net {
    Net {
        releases: Some(Releases {
            arrivals: vec![sent_core(state, GROWTH, NEW_CORE)],
            ..Releases::follows_sealpond()
        }),
        ..alone(Software {
            offers: Some(offers),
            ..Software::default()
        })
    }
}

#[test]
fn a_version_another_network_sent_is_asked_for_with_its_note_and_release_is_told_nothing() {
    let same_files = Software::default().offers.unwrap();
    let others = CoreOffer {
        platforms: named(OLD_CORE),
        ..same_files.clone()
    };
    for (offers, source) in [(same_files, Some(abi::encode(&source()))), (others, None)] {
        let mut cx = shows(arrived(release::State::ReadyToSet, offers));
        reads(
            &cx,
            &["Validators restart one by one.", "sealpond · release 42"],
        );
        press(&mut cx, ASK);
        let note = "Validators restart one by one.";
        assert_eq!(sent(&cx), [asks(core_motion(source), note)]);
        assert!(told_release(&cx).is_empty());
        assert!(put(&cx).is_empty());
        reads(&cx, &["Needs approval"]);
    }
}

#[test]
fn a_version_a_release_asked_for_is_not_held_against_it_for_naming_no_source() {
    let same_files = Software::default().offers.unwrap();
    let mut net = arrived(release::State::ReadyToSet, same_files);
    net.asks(&core_motion(None), "Validators restart one by one.".into());
    let cx = shows(net);
    reads(&cx, &["Needs approval", "This waits for your approval."]);
    assert!(!says(&cx, "gives no source"), "{:?}", cx.texts());
}

#[test]
fn a_version_not_here_yet_is_brought_first_and_not_asked_for() {
    let offers = Software::default().offers.unwrap();
    let mut cx = shows(arrived(release::State::Announced, offers));
    reads(
        &cx,
        &["Its files are brought here first. The validators are asked to approve it after that."],
    );
    press(&mut cx, FETCH);
    assert_eq!(told_release(&cx), [release::Op::Go { arrival: 1 }]);
    assert!(sent(&cx).is_empty());
    reads(&cx, &["Its files are being brought here.", "Fetching"]);
    has_none(&cx, &[FETCH]);
}

#[test]
fn a_network_sent_no_version_it_can_take_is_offered_the_one_its_node_offers() {
    let sent_an_older_protocol = Releases {
        arrivals: vec![sent_core(release::State::ReadyToSet, GROWTH - 1, OLD_CORE)],
        ..Releases::follows_sealpond()
    };
    for releases in [
        Releases::default(),
        Releases::follows_sealpond(),
        sent_an_older_protocol,
    ] {
        let mut cx = shows(Net {
            releases: Some(releases),
            ..alone(Software::default())
        });
        press(&mut cx, ASK);
        assert_eq!(sent(&cx), [asks_for_the_core("")]);
        reads(&cx, &["Needs approval"]);
    }
}

#[test]
fn a_sent_version_just_voted_is_not_offered_back_for_the_one_its_node_still_runs() {
    let the_nodes_own = CoreOffer {
        platforms: named(OLD_CORE),
        ..Software::default().offers.unwrap()
    };
    let landed = arrived(release::State::Landed, the_nodes_own);
    let cx = shows(Net {
        core: Software {
            voted: Some(core(NEW_CORE)),
            nodes: vec![runs(Some(OLD_CORE), 1)],
            ..landed.core
        },
        ..landed
    });
    reads(&cx, &["Updating"]);
    has_none(&cx, &[ASK, FETCH]);
}

#[test]
fn a_network_that_follows_nobody_is_offered_the_newest_version_before_the_rules_its_node_knows() {
    let ahead = runs(None, 1).map(|runs| Runs {
        protocol: GROWTH + 1,
        ..runs
    });
    let mut cx = shows(Net {
        releases: Some(Releases::default()),
        ..alone(Software {
            voted: None,
            nodes: vec![ahead],
            ..Software::default()
        })
    });
    reads(&cx, &["Update"]);
    assert!(
        !cx.has_text("Ask to begin the new rules"),
        "{:?}",
        cx.texts()
    );
    press(&mut cx, ASK);
    assert_eq!(sent(&cx), [asks_for_the_core("")]);
}
