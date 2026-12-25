//! Votes that belong to no one setting, votes a link opens, and the changes that already passed and
//! wait for their block.
use abi::open::Open;
use programs::{Change, Pending, Programs};
use valset::{Motion, Op, Setting as Voted, Valset, Waiting};
use view::methods::{ChainHeads, Head, LinkPlace, ProgramDescribe};
use view::testing::TestAppContext;

use super::host::*;

const LANDS_AT: u64 = HEIGHT + 300;

fn promotes() -> Motion {
    Motion::Promote { key: node_key(7) }
}

fn two_seconds() -> Motion {
    Motion::Setting(Voted::BlockTime { millis: 2000 })
}

fn removes_files() -> Pending {
    Pending {
        height: LANDS_AT,
        change: Change::Remove("files".into()),
        by: None,
    }
}

fn takes_back_files() -> Motion {
    let cancel = programs::Op::Cancel {
        height: LANDS_AT,
        program: "files".into(),
    };
    Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: abi::encode(&cancel),
    }
}

#[test]
fn a_vote_for_no_setting_stands_by_itself_and_is_agreed_with() {
    let motion = promotes();
    let mut cx = open(Net {
        waiting: vec![waits(&motion, vec![node_key(1)])],
        ..Net::default()
    });
    reads(
        &cx,
        &["Waiting for votes", "A vote by itself", "1 of 4 votes"],
    );
    press(&mut cx, &format!("vote-{}", id(&motion)));
    press(&mut cx, &format!("network-agree-{}", id(&motion)));
    assert_eq!(sent(&cx), [joined(motion)]);
    reads(&cx, &["2 of 4 votes"]);
}

#[test]
fn a_vote_others_passed_meanwhile_is_found_done_and_opens_nothing_anew() {
    let motion = Motion::Door { open: true };
    let (mut cx, held) = on_chain(Net {
        waiting: vec![waits(&motion, vec![node_key(1)])],
        ..Net::default()
    });
    press(&mut cx, "new-computers");
    let passed = Net {
        door: Some(true),
        ..Net::default()
    };
    *held.borrow_mut() = passed;
    press(&mut cx, &format!("network-agree-{}", id(&motion)));
    assert_eq!(sent(&cx), [joined(motion)]);
    assert!(held.borrow().waiting.is_empty());
    reads(&cx, &["Open to anyone"]);
    assert!(!cx.has_text("Waiting for votes"), "{:?}", cx.texts());
}

#[test]
fn a_valset_older_than_a_vote_that_names_a_block_is_sent_none_or_it_could_never_be_updated() {
    let motion = promotes();
    let mut cx = open(Net {
        waiting: vec![waits(&motion, vec![node_key(1)])],
        ..Net::default()
    });
    cx.host().handle::<ProgramDescribe>(|_| Ok(None));
    cx.host().stand::<Valset>().moved();
    cx.run_until_parked();
    press(&mut cx, &format!("vote-{}", id(&motion)));
    press(&mut cx, &format!("network-agree-{}", id(&motion)));
    assert_eq!(sent(&cx), [Op::Vote(motion)]);
}

#[test]
fn a_vote_for_a_programs_change_is_told_in_that_programs_words() {
    let motion = takes_back_files();
    let cx = open(Net {
        waiting: vec![waits(&motion, vec![node_key(1)])],
        ..Net::default()
    });
    reads(&cx, &["Files stays as it is"]);
}

#[test]
fn a_vote_of_a_later_kind_is_shown_and_not_voted_on() {
    let later = Open::<Motion>::carried(vec![200, 1, 2]);
    let mut cx = open(Net {
        waiting: vec![Open::of(&Waiting {
            motion: later.clone(),
            voters: vec![node_key(1)],
        })],
        ..Net::default()
    });
    reads(&cx, &["A vote this page cannot read"]);
    press(
        &mut cx,
        &format!("vote-{}", crate::votes::id(later.bytes())),
    );
    let too_old = "This page is from before this vote, so it cannot say what it does. Update Validators in Apps before you vote on it.";
    reads(&cx, &[too_old]);
    let agree = format!("network-agree-{}", crate::votes::id(later.bytes()));
    has_none(&cx, &[&agree]);
}

#[test]
fn a_notice_opens_the_setting_its_vote_changes() {
    let motion = two_seconds();
    let cx = open(Net {
        waiting: vec![waits(&motion, vec![node_key(1)])],
        route: Some(format!("vote/{}", id(&motion))),
        ..Net::default()
    });
    let agree = format!("network-agree-{}", id(&motion));
    assert!(cx.find(&agree).is_some(), "{:?}", cx.texts());
}

#[test]
fn a_notice_of_a_vote_that_is_over_says_so() {
    for touch in [false, true] {
        let cx = open(Net {
            touch,
            route: Some(format!("vote/{}", id(&two_seconds()))),
            ..Net::default()
        });
        reads(&cx, &["This vote is over"]);
    }
}

#[test]
fn the_route_of_an_older_app_to_its_own_computer_offers_nodes() {
    has_none(&open(Net::default()), &["network-to-nodes"]);
    let mut cx = open(Net {
        route: Some("here".into()),
        ..Net::default()
    });
    let opened = |cx: &TestAppContext| cx.host().visited(LinkPlace::Here);
    assert!(
        opened(&cx).is_empty(),
        "the app opens a link by a press only"
    );
    press(&mut cx, "network-to-nodes");
    assert_eq!(opened(&cx), ["duck://wasabi-725bcad1/halo/here"]);
    has_none(&cx, &["network-to-nodes"]);
}

#[test]
fn a_change_that_waits_for_its_block_is_shown_and_taken_back() {
    let (mut cx, held) = on_chain(Net {
        scheduled: vec![removes_files()],
        ..Net::alone()
    });
    reads(
        &cx,
        &["Coming changes", "Made by The validators", "3:45 PM"],
    );
    press(&mut cx, &format!("coming-{LANDS_AT}-files"));
    reads(&cx, &["Until it lands, the validators can take it back."]);
    press(&mut cx, "network-agree-coming-files");
    assert_eq!(sent(&cx), [Op::Vote(takes_back_files())]);
    assert!(held.borrow().scheduled.is_empty());
    cx.host().stand::<Programs>().moved();
    cx.run_until_parked();
    assert!(!cx.has_text("Coming changes"), "{:?}", cx.texts());
}

#[test]
fn a_change_that_waits_for_its_block_goes_from_an_open_page_as_that_block_comes() {
    let (mut cx, held) = on_chain(Net {
        scheduled: vec![removes_files()],
        ..Net::alone()
    });
    held.borrow_mut().scheduled.clear();
    let head_comes = |cx: &mut TestAppContext, height: u64| {
        cx.host().stream::<ChainHeads>().send(Head {
            height,
            ..Head::default()
        });
        cx.run_until_parked();
    };
    head_comes(&mut cx, LANDS_AT - 1);
    reads(&cx, &["Coming changes"]);
    head_comes(&mut cx, LANDS_AT);
    assert!(!cx.has_text("Coming changes"), "{:?}", cx.texts());
}

#[test]
fn a_change_whose_block_has_come_waits_until_the_network_is_ready_and_is_still_taken_back() {
    let mut cx = open(Net {
        scheduled: vec![Pending {
            height: HEIGHT,
            ..removes_files()
        }],
        ..Net::alone()
    });
    reads(&cx, &["Coming changes", "Getting ready"]);
    press(&mut cx, &format!("coming-{HEIGHT}-files"));
    reads(&cx, &["Once the network is ready for it"]);
    press(&mut cx, "network-agree-coming-files");
    let cancel = programs::Op::Cancel {
        height: HEIGHT,
        program: "files".into(),
    };
    let motion = Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: abi::encode(&cancel),
    };
    assert_eq!(sent(&cx), [Op::Vote(motion)]);
}

#[test]
fn taking_a_change_back_is_proposed_where_others_vote_too() {
    let mut cx = open(Net {
        scheduled: vec![removes_files()],
        ..Net::default()
    });
    press(&mut cx, &format!("coming-{LANDS_AT}-files"));
    reads(&cx, &["Propose taking it back"]);
    press(&mut cx, "network-agree-coming-files");
    assert_eq!(sent(&cx), [Op::Vote(takes_back_files())]);
    cx.host().stand::<Valset>().moved();
    cx.run_until_parked();
    reads(&cx, &["1 of 4 votes"]);
}
