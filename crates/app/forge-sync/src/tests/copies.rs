//! A copy of another network's code: asked for by that network before or after a link to it is open, of its
//! head branch alone and cut from the history before it.
use crosspond_trait::{Known, LINKED_KIND};
use forge_sync_protocol::Op as Wire;
use subscriber_trait::{Announcement, Subscriber};

use super::sharing::told;
use super::*;
use crate::{Copied, Copying};

const WHY: &str = "its node refused the proof";

pub(super) fn copy_op() -> Op {
    Op::Copy {
        network: THEM,
        repo: REPO.into(),
        local: LOCAL.into(),
    }
}

pub(super) fn end_copy_op() -> Op {
    Op::EndCopy {
        network: THEM,
        repo: REPO.into(),
    }
}

pub(super) fn offered_but_unlinked() -> Option<Unlinked> {
    Some(Unlinked {
        name: "sealpond".into(),
        why: Some(WHY.into()),
    })
}

fn copied(host: &MockHost) -> Option<Copied> {
    let asked = Query::Copied {
        network: THEM,
        repo: REPO.into(),
    };
    match ForgeSync::query(&host.query(base()), asked).unwrap() {
        Reply::Copied(copied) => copied,
        other => panic!("{other:?}"),
    }
}

fn stands(host: &MockHost) -> Option<Copying> {
    copied(host).map(|copied| copied.stands)
}

pub(super) fn is_linked(host: &MockHost) {
    let known = Known {
        link: LINK,
        network: THEM,
    };
    let activity = Announcement {
        n: 1,
        addresses: vec![closes()],
        kind: LINKED_KIND.into(),
        by: None,
        height: 1,
        text: String::new(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(&known),
    };
    let env = base().from_program(SUBSCRIPTIONS, None);
    host.attempt(|| <ForgeSync as Subscriber>::heard(&host.exec(env), activity))
        .unwrap();
}

/// Reads what the other network's refs stand at, and answers what the sync then asks a pack by.
fn asks_a_pack(host: &MockHost, ask: u64, at: char) -> Wire {
    answer(host, ask, is(HashKind::Sha1));
    let refs = Answer::Refs {
        refs: vec![proven("refs/heads/dev", 'f'), proven(MAIN, at)],
        next: None,
    };
    answer(host, ask + 1, refs);
    sent(host);
    run(host, signed(STRANGER), compare_op()).unwrap();
    let asked = sent(host).crosspond;
    said(&asked[0].1)
}

fn newest(held: Option<String>, ask: u64) -> Wire {
    Wire::PackNewest {
        repo: REPO.into(),
        branch: MAIN.into(),
        held,
        ask,
    }
}

/// The run of a push that takes the one part of the pack asked.
fn lands(host: &MockHost, ask: u64, cut: &[String]) -> Run {
    told_parts_cut(host, ask, &[FIRST], cut).unwrap();
    requested(host, FIRST, ask);
    carried(host, ask, FIRST);
    sent(host);
    let run = a_run_cut(host);
    received(host, run.seq, &[MAIN], None);
    sent(host);
    run
}

pub(super) fn in_step(host: &MockHost, world: &TheWorld) {
    world.borrow_mut().held.clear();
    run(host, signed(HOLDER), copy_op()).unwrap();
    asks_a_pack(host, 1, 'e');
    lands(host, 3, &[oid('e')]);
    world.borrow_mut().held = vec![(MAIN, 'e')];
}

#[test]
fn a_copy_begins_with_what_the_head_branch_stands_at_and_a_sync_brings_what_came_since() {
    let (host, world) = host();
    world.borrow_mut().held.clear();
    run(&host, signed(HOLDER), copy_op()).unwrap();
    let begun = copied(&host).unwrap();
    assert_eq!((begun.local.as_str(), begun.page), (LOCAL, None));
    assert_eq!(begun.stands, Copying::Syncing);
    assert_eq!(asks_a_pack(&host, 1, 'e'), newest(None, 3));
    let first = lands(&host, 3, &[oid('e')]);
    assert_eq!(first.cut, [oid('e')]);
    assert_eq!(first.moves, [format!("{} {} {MAIN}", oid('0'), oid('e'))]);
    let in_step = copied(&host).unwrap();
    assert_eq!(in_step.stands, Copying::InStep);
    assert!(in_step.page.unwrap().ends_with(LOCAL));
    world.borrow_mut().held = vec![(MAIN, 'e')];
    run(&host, signed(STRANGER), sync_op()).unwrap();
    assert_eq!(asks_a_pack(&host, 4, '1'), newest(Some(oid('e')), 6));
    let second = lands(&host, 6, &[]);
    assert_eq!(second.cut, Vec::<String>::new());
    assert_eq!(second.moves, [format!("{} {} {MAIN}", oid('e'), oid('1'))]);
    assert_eq!(stands(&host), Some(Copying::InStep));
}

#[test]
fn a_copy_asked_before_a_link_is_open_begins_once_one_is_and_no_later_link_begins_it_again() {
    let (host, world) = host();
    world.borrow_mut().unlinked = offered_but_unlinked();
    let refused = run(&host, signed(STRANGER), copy_op()).unwrap_err();
    assert!(refused.message.contains("which holds the name"));
    run(&host, signed(HOLDER), copy_op()).unwrap();
    let asked = sent(&host);
    assert!(asked.crosspond.is_empty());
    let every_link = vec![crosspond_trait::LINK.to_owned()];
    let crosspond = abi::role::CROSSPOND.to_owned();
    assert_eq!(asked.subscribed_at_roles, [(crosspond, every_link)]);
    assert_eq!(stands(&host), Some(Copying::Connecting));
    world.borrow_mut().unlinked = None;
    is_linked(&host);
    assert_eq!(mirror(&host).state, Syncing::Asking { ask: 1 });
    assert_eq!(stands(&host), Some(Copying::Syncing));
    is_linked(&host);
    assert_eq!(mirror(&host).state, Syncing::Asking { ask: 1 });
}

#[test]
fn a_name_one_copy_waits_for_is_given_to_no_other_and_one_asked_again_keeps_its_own() {
    let (host, world) = host();
    world.borrow_mut().unlinked = offered_but_unlinked();
    run(&host, signed(HOLDER), copy_op()).unwrap();
    let another = |local: &str, repo: &str| Op::Copy {
        network: THEM,
        repo: repo.into(),
        local: local.into(),
    };
    let taken = run(&host, signed(HOLDER), another(LOCAL, OTHER_REPO)).unwrap_err();
    assert_eq!(taken.code, code::WRONG_STATE);
    run(&host, signed(HOLDER), another("elsewhere", REPO)).unwrap();
    assert_eq!(copied(&host).unwrap().local, LOCAL);
}

#[test]
fn a_copy_that_is_ended_leaves_its_repository_archived_and_one_that_waits_leaves_nothing() {
    for ends in [
        end_copy_op(),
        Op::End {
            local: LOCAL.into(),
        },
    ] {
        let (host, world) = host();
        in_step(&host, &world);
        run(&host, signed(STRANGER), ends.clone()).unwrap_err();
        run(&host, signed(HOLDER), ends).unwrap();
        let archived = sent(&host).forge;
        assert!(matches!(
            &archived[0].1,
            forge_contract::Op::Archive { repo, archived: true } if repo == LOCAL
        ));
        assert_eq!(copied(&host), None);
        run(&host, signed(HOLDER), end_copy_op()).unwrap();
    }
    let (host, world) = host();
    world.borrow_mut().unlinked = offered_but_unlinked();
    run(&host, signed(HOLDER), copy_op()).unwrap();
    run(&host, signed(HOLDER), end_copy_op()).unwrap();
    assert_eq!(copied(&host), None);
    world.borrow_mut().unlinked = None;
    sent(&host);
    is_linked(&host);
    assert!(sent(&host).crosspond.is_empty());
}

#[test]
fn a_copy_follows_its_network_over_a_newer_link_and_never_another_repository() {
    let (host, world) = host();
    in_step(&host, &world);
    let refused = run(&host, signed(HOLDER), repoint_op()).unwrap_err();
    assert!(refused.message.contains("is a copy of one branch"));
    world.borrow_mut().closed = true;
    assert_eq!(stands(&host), Some(Copying::LinkClosed));
    world.borrow_mut().unlinked = offered_but_unlinked();
    run(&host, signed(HOLDER), copy_op()).unwrap();
    assert_eq!(stands(&host), Some(Copying::Connecting));
    world.borrow_mut().unlinked = None;
    world.borrow_mut().closed = false;
    is_linked(&host);
    assert_eq!(asks_a_pack(&host, 4, '1'), newest(Some(oid('e')), 6));
}

/// Somebody ended the connection before there was a link, and one is opened later for something else.
#[test]
fn a_copy_that_waits_goes_as_the_role_shuts_to_its_network_and_stays_where_it_opened_again() {
    let (host, world) = host();
    world.borrow_mut().unlinked = offered_but_unlinked();
    run(&host, signed(HOLDER), copy_op()).unwrap();
    sent(&host);
    told(&host, Wire::ROLE, None);
    assert_eq!(stands(&host), Some(Copying::Connecting));
    let after = sent(&host);
    assert_eq!(after.subscribed, after.unsubscribed, "it hears on");
    world.borrow_mut().shut = true;
    told(&host, Wire::ROLE, None);
    assert_eq!(copied(&host), None);
    world.borrow_mut().unlinked = None;
    sent(&host);
    is_linked(&host);
    assert!(sent(&host).crosspond.is_empty());
}

#[test]
fn a_copy_that_has_begun_stands_still_while_the_role_is_shut_and_goes_on_once_it_is_open() {
    let (host, world) = host();
    in_step(&host, &world);
    world.borrow_mut().shut = true;
    told(&host, Wire::ROLE, None);
    assert_eq!(stands(&host), Some(Copying::Shut));
    world.borrow_mut().unlinked = offered_but_unlinked();
    run(&host, signed(HOLDER), copy_op()).unwrap();
    assert_eq!(stands(&host), Some(Copying::Connecting));
    told(&host, Wire::ROLE, None);
    assert_eq!(stands(&host), Some(Copying::Shut), "its name stays its own");
    world.borrow_mut().unlinked = None;
    world.borrow_mut().shut = false;
    sent(&host);
    run(&host, signed(HOLDER), copy_op()).unwrap();
    assert_eq!(asks_a_pack(&host, 4, '1'), newest(Some(oid('e')), 6));
}

#[test]
fn a_network_that_sends_no_repository_without_its_history_fails_the_copy_and_says_why() {
    let (host, world) = host();
    world.borrow_mut().held.clear();
    let before = Wire::VERSIONS.len() - 1;
    world.borrow_mut().spoken = Wire::VERSIONS[..before].to_vec();
    run(&host, signed(HOLDER), copy_op()).unwrap();
    answer(&host, 1, is(HashKind::Sha1));
    answer(&host, 2, main_moved());
    run(&host, signed(STRANGER), compare_op()).unwrap();
    failed_for(&host, "without its history yet");
    assert!(matches!(stands(&host), Some(Copying::Failed { .. })));
}
