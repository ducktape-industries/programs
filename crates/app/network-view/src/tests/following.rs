//! Which networks this one takes new versions from, and whether they install by themselves.
use programs::Op as ProgramsOp;
use valset::{Motion, Op};
use view::testing::TestAppContext;

use super::host::*;

const ROW: &str = "updates-from";
const SWITCH: &str = "automatic-3-stable";
const UNFOLLOW: &str = "unfollow-3-stable";

fn voted(role: &str, op: Vec<u8>) -> Op {
    Op::Vote(Motion::Role {
        role: role.into(),
        op,
    })
}

fn release_vote(op: &release::Op) -> Op {
    voted(release::ROLE, abi::encode(op))
}

fn lets_release_update() -> Op {
    let op = ProgramsOp::LetUpdate {
        account: RELEASE,
        may: true,
    };
    voted(abi::role::PROGRAMS, abi::encode(&op))
}

fn joins(vote: Op) -> Op {
    match vote {
        Op::Vote(motion) => joined(motion),
        other => panic!("{other:?}"),
    }
}

fn settings(auto: bool, ring: u64) -> release::Op {
    release::Op::Settings {
        link: SEALPOND,
        channel: release::STABLE.into(),
        auto,
        ring: Some(ring),
    }
}

fn unfollows() -> release::Op {
    release::Op::Unfollow {
        link: SEALPOND,
        channel: release::STABLE.into(),
    }
}

fn shows(releases: Releases, net: Net) -> TestAppContext {
    let mut cx = open(Net {
        releases: Some(releases),
        ..net
    });
    press(&mut cx, ROW);
    cx
}

fn automatic() -> Releases {
    Releases {
        follows: vec![follow(SEALPOND, true)],
        may_update: Some(true),
        has_asked: true,
        ..Releases::follows_sealpond()
    }
}

fn is_disabled(cx: &TestAppContext, id: &str) -> bool {
    let interactivity = cx.interactivity(id);
    interactivity.aria.disabled == Some(true) && interactivity.on_click.is_none()
}

#[test]
fn turning_it_on_lets_release_install_and_turning_it_off_is_one_vote() {
    let mut cx = shows(Releases::follows_sealpond(), Net::alone());
    press(&mut cx, SWITCH);
    let mut votes = vec![release_vote(&settings(true, 21)), lets_release_update()];
    assert_eq!(sent(&cx), votes);
    press(&mut cx, SWITCH);
    votes.push(release_vote(&settings(false, 21)));
    assert_eq!(sent(&cx), votes);
}

#[test]
fn a_network_is_unfollowed_and_another_linked_one_is_followed_by_a_press() {
    let mut cx = shows(
        Releases {
            linked: Some(vec![SEALPOND, SEALGARDEN]),
            ..Releases::follows_sealpond()
        },
        Net::alone(),
    );
    press(&mut cx, UNFOLLOW);
    assert_eq!(sent(&cx), [release_vote(&unfollows())]);
    reads(&cx, &["No network yet"]);
    press(&mut cx, "follow-4");
    assert_eq!(sent(&cx).len(), 2);
    reads(&cx, &["sealgarden"]);
    assert!(cx.find("unfollow-4-stable").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_network_whose_updates_no_longer_come_says_why() {
    let refused = release::Following::Refused {
        why: "it follows nobody".into(),
    };
    for (state, says) in [
        (
            release::Following::LinkClosed,
            "No longer linked, so nothing comes from here",
        ),
        (
            refused,
            "It does not send its updates here: it follows nobody",
        ),
    ] {
        let follows = vec![release::Follow {
            state,
            ..follow(SEALPOND, false)
        }];
        let cx = shows(
            Releases {
                follows,
                ..Releases::follows_sealpond()
            },
            Net::alone(),
        );
        reads(&cx, &[says]);
        assert!(cx.find(UNFOLLOW).is_some(), "{:?}", cx.texts());
    }
}

fn turned_on_by(voter: usize) -> Net {
    let votes = [release_vote(&settings(true, 15)), lets_release_update()];
    let waiting = votes.map(|vote| match vote {
        Op::Vote(motion) => waits(&motion, vec![node_key(voter)]),
        other => panic!("{other:?}"),
    });
    Net {
        waiting: waiting.into(),
        ..Net::default()
    }
}

#[test]
fn votes_others_cast_to_turn_it_on_are_joined_whoever_they_tell() {
    let mut cx = shows(Releases::follows_sealpond(), turned_on_by(1));
    reads(
        &cx,
        &[
            "Waiting for more votes (1 of 4)",
            "What this network takes from another",
        ],
    );
    press(&mut cx, SWITCH);
    let votes = [release_vote(&settings(true, 15)), lets_release_update()];
    assert_eq!(sent(&cx), votes.map(joins));
}

#[test]
fn who_voted_to_turn_it_on_waits_for_the_others_and_can_still_unfollow() {
    let mut cx = shows(Releases::follows_sealpond(), turned_on_by(0));
    assert!(is_disabled(&cx, SWITCH), "{:?}", cx.texts());
    press(&mut cx, UNFOLLOW);
    assert_eq!(sent(&cx), [release_vote(&unfollows())]);
}

#[test]
fn a_reader_who_may_not_change_it_reads_how_each_network_stands() {
    let not_followed = Releases {
        follows: Vec::new(),
        ..Releases::follows_sealpond()
    };
    for (releases, says) in [
        (Releases::follows_sealpond(), "By hand"),
        (automatic(), "Automatic"),
        (not_followed, "Not followed"),
    ] {
        let cx = shows(
            releases,
            Net {
                voices: 0,
                ..Net::default()
            },
        );
        reads(&cx, &[says, "Who decides"]);
        has_none(&cx, &[SWITCH, UNFOLLOW, "follow-3"]);
    }
}

#[test]
fn whoever_holds_releases_name_asks_the_vote_to_turn_it_on_and_turns_it_off_alone() {
    let mut cx = shows(
        Releases {
            is_held: true,
            ..Releases::follows_sealpond()
        },
        Net::alone(),
    );
    press(&mut cx, SWITCH);
    let on = [release_vote(&settings(true, 21)), lets_release_update()];
    assert_eq!(sent(&cx), on);
    press(&mut cx, SWITCH);
    assert_eq!(sent(&cx), on);
    assert_eq!(told_release(&cx), [settings(false, 21)]);
}

#[test]
fn an_older_programs_or_release_turns_it_on_once_it_is_updated() {
    let older_programs = Releases {
        may_update: None,
        ..Releases::follows_sealpond()
    };
    let older_release = Releases {
        linked: None,
        ..Releases::follows_sealpond()
    };
    for releases in [older_programs, older_release] {
        let cx = shows(releases, Net::alone());
        assert!(is_disabled(&cx, SWITCH), "{:?}", cx.texts());
        assert!(!is_disabled(&cx, UNFOLLOW), "{:?}", cx.texts());
        reads(
            &cx,
            &["By itself once Programs and Release are updated in Apps"],
        );
    }
}

#[test]
fn a_network_is_followed_by_one_press_and_installs_nothing_by_itself() {
    let mut cx = shows(
        Releases {
            follows: Vec::new(),
            ..Releases::follows_sealpond()
        },
        Net::alone(),
    );
    press(&mut cx, "follow-3");
    let follow = release::Op::Follow {
        link: SEALPOND,
        channel: release::STABLE.into(),
        auto: false,
        ring: Some(21),
    };
    assert_eq!(sent(&cx), [release_vote(&follow)]);
    for id in [SWITCH, UNFOLLOW] {
        assert!(!is_disabled(&cx, id), "{id}: {:?}", cx.texts());
    }
}

#[test]
fn a_second_network_turned_on_needs_no_other_right() {
    let mut cx = shows(
        Releases {
            follows: vec![follow(SEALPOND, false), follow(SEALGARDEN, true)],
            linked: Some(vec![SEALPOND, SEALGARDEN]),
            ..automatic()
        },
        Net::alone(),
    );
    press(&mut cx, SWITCH);
    assert_eq!(sent(&cx), [release_vote(&settings(true, 21))]);
}

#[test]
fn a_channel_that_is_automatic_without_the_right_is_by_hand_until_it_is_turned_on() {
    for has_asked in [true, false] {
        let mut cx = shows(
            Releases {
                may_update: Some(false),
                has_asked,
                ..automatic()
            },
            Net::alone(),
        );
        press(&mut cx, SWITCH);
        let asks = (!has_asked).then(|| release_vote(&settings(true, 21)));
        let on: Vec<Op> = asks.into_iter().chain([lets_release_update()]).collect();
        assert_eq!(sent(&cx), on);
    }
}

#[test]
fn another_validator_only_lets_it_once_whoever_holds_releases_name_turned_it_on() {
    let Op::Vote(lets) = lets_release_update() else {
        unreachable!()
    };
    let mut cx = shows(
        Releases {
            may_update: Some(false),
            ..automatic()
        },
        Net {
            waiting: vec![waits(&lets, vec![node_key(1)])],
            ..Net::default()
        },
    );
    reads(&cx, &["Waiting for more votes (1 of 4)"]);
    press(&mut cx, SWITCH);
    assert_eq!(sent(&cx), [joins(lets_release_update())]);
}

#[test]
fn a_vote_to_unfollow_that_waits_says_so() {
    let Op::Vote(motion) = release_vote(&unfollows()) else {
        unreachable!()
    };
    let cx = shows(
        Releases::follows_sealpond(),
        Net {
            waiting: vec![waits(&motion, vec![node_key(0)])],
            ..Net::default()
        },
    );
    reads(&cx, &["Waiting for more votes to unfollow (1 of 4)"]);
    assert!(is_disabled(&cx, UNFOLLOW), "{:?}", cx.texts());
    assert!(!is_disabled(&cx, SWITCH), "{:?}", cx.texts());
}

#[test]
fn a_holder_without_a_vote_turns_no_network_on_and_may_end_each() {
    let mut cx = shows(
        Releases {
            follows: vec![follow(SEALPOND, false), follow(SEALGARDEN, true)],
            linked: Some(vec![SEALPOND, SEALGARDEN]),
            is_held: true,
            ..automatic()
        },
        Net {
            voices: 0,
            ..Net::default()
        },
    );
    has_none(&cx, &[SWITCH]);
    reads(&cx, &["By hand"]);
    let turns_off = release::Op::Settings {
        link: SEALGARDEN,
        channel: release::STABLE.into(),
        auto: false,
        ring: Some(21),
    };
    press(&mut cx, "automatic-4-stable");
    press(&mut cx, UNFOLLOW);
    assert_eq!(told_release(&cx), [turns_off, unfollows()]);
    assert!(sent(&cx).is_empty());
}
