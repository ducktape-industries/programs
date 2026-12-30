//! Which networks this one takes new versions from, and whether they install by themselves.
use egress_contract as egress;
use programs::Op as ProgramsOp;
use valset::{Motion, Part};
use view::testing::TestAppContext;

use super::host::*;

const ROW: &str = "updates-from";
const SWITCH: &str = "automatic-3-stable";
const UNFOLLOW: &str = "unfollow-3-stable";

fn by_release(op: &release::Op) -> Part {
    part(release::ROLE, abi::encode(op))
}

fn lets_release_update() -> Part {
    let op = ProgramsOp::LetUpdate {
        account: RELEASE,
        may: true,
    };
    part(abi::role::PROGRAMS, abi::encode(&op))
}

/// The one vote that has release ask for the right and gives it, telling `ring` of what comes.
fn turns_it_on(ring: u64) -> Motion {
    Motion::Together(vec![
        by_release(&settings(true, ring)),
        lets_release_update(),
    ])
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

/// How a network is first followed: with nothing of it installed by itself.
fn follows(link: u64) -> release::Op {
    release::Op::Follow {
        link,
        channel: release::STABLE.into(),
        auto: false,
        ring: Some(READER),
    }
}

fn shows(releases: Releases, net: Net) -> TestAppContext {
    shows_on_chain(releases, net).0
}

fn shows_on_chain(releases: Releases, net: Net) -> (TestAppContext, Held) {
    let (mut cx, held) = settings_on_chain(Net {
        releases: Some(releases),
        ..net
    });
    press(&mut cx, ROW);
    (cx, held)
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
fn turning_it_on_is_one_vote_that_also_lets_release_install_and_turning_it_off_another() {
    let (mut cx, held) = shows_on_chain(Releases::follows_sealpond(), Net::alone());
    press(&mut cx, SWITCH);
    let on = turns_it_on(READER);
    assert_eq!(sent(&cx), [ask(on.clone())]);
    let named = "Install updates from sealpond automatically, with 1 other change";
    reads(&cx, &[say!(in_vote), named, "0 of 1 approved"]);
    assert!(is_disabled(&cx, SWITCH), "{:?}", cx.texts());
    approve(&mut cx, &held, &on, &[0]);
    assert_eq!(
        held.borrow().releases.as_ref().unwrap().may_update,
        Some(true)
    );
    press(&mut cx, SWITCH);
    let off = by_release(&settings(false, READER)).motion();
    assert_eq!(sent(&cx), [ask(on), ask(off.clone())]);
    approve(&mut cx, &held, &off, &[0]);
    assert!(!cx.has_text(say!(in_vote)), "{:?}", cx.texts());
}

#[test]
fn a_network_is_unfollowed_and_another_linked_one_is_followed_by_a_vote_each() {
    let (mut cx, held) = shows_on_chain(
        Releases {
            linked: Some(vec![SEALPOND, SEALGARDEN]),
            ..Releases::follows_sealpond()
        },
        Net::alone(),
    );
    press(&mut cx, UNFOLLOW);
    let ends = by_release(&unfollows()).motion();
    assert_eq!(sent(&cx), [ask(ends.clone())]);
    approve(&mut cx, &held, &ends, &[0]);
    reads(&cx, &["No network yet"]);
    press(&mut cx, "follow-4");
    let follows = by_release(&follows(SEALGARDEN)).motion();
    assert_eq!(sent(&cx)[1..], [ask(follows.clone())]);
    reads(&cx, &["Follow sealgarden"]);
    approve(&mut cx, &held, &follows, &[0]);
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

#[test]
fn a_vote_others_opened_to_turn_it_on_is_the_same_one_whoever_it_has_release_tell() {
    let theirs = turns_it_on(15);
    let mut cx = shows(
        Releases::follows_sealpond(),
        Net {
            waiting: vec![waits(&theirs, vec![node_key(1)])],
            ..Net::default()
        },
    );
    reads(&cx, &[say!(in_vote), "1 of 4 approved"]);
    assert!(is_disabled(&cx, SWITCH), "{:?}", cx.texts());
    press(&mut cx, UNFOLLOW);
    assert_eq!(sent(&cx), [ask(by_release(&unfollows()).motion())]);
}

#[test]
fn a_reader_without_an_account_reads_how_each_network_stands() {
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
                account: None,
                ..Net::default()
            },
        );
        reads(
            &cx,
            &[says, "Only someone with an account here can ask for this."],
        );
        has_none(&cx, &[SWITCH, UNFOLLOW, "follow-3"]);
    }
}

#[test]
fn whoever_holds_releases_name_starts_a_vote_to_turn_it_on_and_turns_it_off_alone() {
    let (mut cx, held) = shows_on_chain(
        Releases {
            is_held: true,
            ..Releases::follows_sealpond()
        },
        Net::alone(),
    );
    press(&mut cx, SWITCH);
    let on = turns_it_on(READER);
    assert_eq!(sent(&cx), [ask(on.clone())]);
    approve(&mut cx, &held, &on, &[0]);
    press(&mut cx, SWITCH);
    assert_eq!(sent(&cx).len(), 1);
    assert_eq!(told_release(&cx), [settings(false, READER)]);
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
            &["By itself once programs and release are updated in Software"],
        );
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
    let on = by_release(&settings(true, READER)).motion();
    assert_eq!(sent(&cx), [ask(on)]);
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
        let on = match has_asked {
            true => lets_release_update().motion(),
            false => turns_it_on(READER),
        };
        assert_eq!(sent(&cx), [ask(on)]);
    }
}

#[test]
fn a_vote_to_unfollow_that_waits_says_so() {
    let motion = by_release(&unfollows()).motion();
    let cx = shows(
        Releases::follows_sealpond(),
        Net {
            waiting: vec![waits(&motion, vec![node_key(0)])],
            ..Net::default()
        },
    );
    reads(
        &cx,
        &[say!(in_vote), "Unfollow sealpond", "1 of 4 approved"],
    );
    assert!(is_disabled(&cx, UNFOLLOW), "{:?}", cx.texts());
    assert!(!is_disabled(&cx, SWITCH), "{:?}", cx.texts());
}

#[test]
fn a_vote_that_edits_how_it_installs_says_so_as_one_that_sets_both_does() {
    let edit = release::Op::SettingsEdit {
        link: SEALPOND,
        channel: release::STABLE.into(),
        auto: Some(false),
        ring: None,
    };
    let motion = by_release(&edit).motion();
    let cx = shows(
        Releases::follows_sealpond(),
        Net {
            waiting: vec![waits(&motion, vec![node_key(0)])],
            ..Net::default()
        },
    );
    reads(
        &cx,
        &["Install updates from sealpond by hand", "1 of 4 approved"],
    );
}

#[test]
fn a_holder_who_manages_no_validator_ends_each_alone() {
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
    let turns_off = release::Op::Settings {
        link: SEALGARDEN,
        channel: release::STABLE.into(),
        auto: false,
        ring: Some(READER),
    };
    press(&mut cx, "automatic-4-stable");
    press(&mut cx, UNFOLLOW);
    assert_eq!(told_release(&cx), [turns_off, unfollows()]);
    assert!(sent(&cx).is_empty());
}

fn wants_harbor() -> Releases {
    Releases {
        follows: Vec::new(),
        linked: Some(Vec::new()),
        wanted: vec![wanted(HARBOR, true)],
        may_update: Some(true),
        has_asked: true,
        ..Releases::default()
    }
}

#[test]
fn a_network_not_linked_for_want_of_egress_says_where_to_run_it_until_a_computer_does() {
    let unserved = Web {
        served: false,
        ..Web::on()
    };
    let net = Net {
        web: Some(unserved),
        ..Net::alone()
    };
    let (mut cx, held) = shows_on_chain(wants_harbor(), net);
    let needs = "Not linked yet: no computer here runs Egress for this network, which reaches the other one over the internet. Run it on yours from its page in Software, then try again.";
    reads(&cx, &["harbor", needs, "Open Egress in Software"]);
    held.borrow_mut().web = Some(Web::on());
    cx.host().stand::<egress::Contract>().moved();
    cx.run_until_parked();
    reads(
        &cx,
        &[&format!("Not linked yet. The last try failed: {WHY}")],
    );
    has_none(&cx, &["network-to-egress"]);
}

#[test]
fn a_network_followed_before_it_is_linked_says_why_it_is_not_and_is_sought_again_or_dropped() {
    let (mut cx, held) = shows_on_chain(wants_harbor(), Net::alone());
    let why = format!("Not linked yet. The last try failed: {WHY}");
    reads(&cx, &["harbor", &why, "Automatic"]);
    let row = format!("{}-stable", abi::hex(&HARBOR));
    press(&mut cx, &format!("try-again-{row}"));
    let sought = cx
        .host()
        .requests::<view::methods::Submit<crosspond::Crosspond>>();
    assert_eq!(sought, [crosspond::Op::Seek { network: HARBOR }]);
    press(&mut cx, &format!("unfollow-{row}"));
    let ends = release::Op::UnfollowNetwork {
        network: HARBOR,
        channel: release::STABLE.into(),
    };
    let ends = by_release(&ends).motion();
    assert_eq!(sent(&cx), [ask(ends.clone())]);
    approve(&mut cx, &held, &ends, &[0]);
    assert!(!cx.has_text("harbor"), "{:?}", cx.texts());
}
