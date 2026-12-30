//! What a mailbox is owed, told from its group, its key and the keyrings a device of a reader opens.
use conversations_contract::Leaf;
use email_contract::Stamp;

use super::*;

const MINA: u64 = 15;
const JUN: u64 = 18;
const MAILBOX: MailboxId = 1;

const IN_GROUP: Standing = Standing {
    joined: true,
    reads_all: true,
    owed: false,
    may_commit: true,
    lost: None,
    within: true,
};

fn secret(of: u8) -> [u8; mail::sealing::KEY] {
    [of; mail::sealing::KEY]
}

fn group(epoch: u64, brought_in_by_commits_at: &[u64]) -> Group {
    let leaf = |added: &u64| {
        assert!(*added < epoch, "a commit moves its group on");
        Some(Leaf {
            device: vec![*added as u8],
            account: MINA,
            mls_signature_key: [*added as u8; 32],
            added: *added,
            rejoining: false,
        })
    };
    Group {
        group_id: conversations_contract::group_id(b"net", &place(MAILBOX)),
        epoch,
        leaves: brought_in_by_commits_at.iter().map(leaf).collect(),
        behind: false,
        seated: Vec::new(),
    }
}

fn mailbox(taking: Taking, key: Option<MailboxKey>) -> Mailbox {
    Mailbox {
        id: MAILBOX,
        address: "support@example.org".to_owned(),
        readers: vec![MINA, JUN],
        key,
        taking,
        within: Default::default(),
        opened: Stamp { height: 1, time: 1 },
    }
}

/// Key `n`, made of the secret of that byte and named with the message `post` at `epoch`.
fn key(n: u32, of: u8, post: u64, epoch: u64) -> MailboxKey {
    MailboxKey {
        n,
        public: mail::sealing::public_of(secret(of)),
        post,
        generation: 0,
        epoch,
        by: MINA,
    }
}

fn ring(post: u64, by: u64, epoch: u64, secrets: &[(u32, u8)]) -> Carried {
    let secrets = secrets.iter().map(|(n, of)| (*n, secret(*of)));
    Carried {
        post,
        by,
        generation: 0,
        epoch,
        secrets: secrets.collect(),
    }
}

fn secrets(carried: &[Carried]) -> impl Iterator<Item = &Secrets> {
    carried.iter().map(|ring| &ring.secrets)
}

#[test]
fn a_mailbox_nobody_keeps_yet_is_sealed_then_given_a_key_and_the_key_named_once_its_message_stands()
{
    let new = mailbox(Taking::NotYet, None);
    assert_eq!(next(MINA, &new, None, IN_GROUP, &[]), Some(Act::Seal));

    let sealed = group(1, &[0]);
    let make = Act::Make { n: 1, at: (0, 1) };
    assert_eq!(next(MINA, &new, Some(&sealed), IN_GROUP, &[]), Some(make));

    let posted = [ring(4, MINA, 1, &[(1, 7)])];
    let name = Act::Name {
        post: 4,
        public: mail::sealing::public_of(secret(7)),
    };
    assert_eq!(
        next(MINA, &new, Some(&sealed), IN_GROUP, &posted),
        Some(name)
    );
}

#[test]
fn a_device_outside_its_account_or_its_group_does_nothing_and_one_in_a_lost_group_starts_it_again()
{
    let (new, sealed) = (mailbox(Taking::NotYet, None), group(1, &[0]));
    let outside = Standing {
        within: false,
        ..IN_GROUP
    };
    assert_eq!(next(MINA, &new, None, outside, &[]), None);
    assert_eq!(next(MINA, &new, Some(&sealed), outside, &[]), None);
    let waits = Standing {
        joined: false,
        ..IN_GROUP
    };
    assert_eq!(next(MINA, &new, Some(&sealed), waits, &[]), None);
    let again = Act::StartAgain { at: (0, 1) };
    for (lost, starts_by_itself) in [(Lost::NoSeat, true), (Lost::OwnSeat, false)] {
        let standing = Standing {
            joined: false,
            lost: Some(lost),
            ..IN_GROUP
        };
        let owed = next(MINA, &new, Some(&sealed), standing, &[]);
        let stands = Stands {
            standing,
            owed,
            ..Stands::default()
        };
        assert_eq!(stands.due(true), Some(&again), "{lost:?}");
        let alone = Some(&again).filter(|_| starts_by_itself);
        assert_eq!(stands.due(false), alone, "{lost:?}");
        assert_eq!(stands.is_taken(), !starts_by_itself, "{lost:?}");
    }
}

#[test]
fn the_group_is_committed_before_a_key_is_made_for_whoever_is_left_in_it() {
    let owed = mailbox(Taking::NewKeyOwed, Some(key(1, 7, 4, 1)));
    let held = [ring(4, MINA, 1, &[(1, 7)])];
    let behind = Standing {
        owed: true,
        ..IN_GROUP
    };
    let commit = Act::Commit { at: (0, 1) };
    assert_eq!(
        next(MINA, &owed, Some(&group(1, &[0])), behind, &held),
        Some(commit)
    );
    let make = Act::Make { n: 2, at: (0, 2) };
    assert_eq!(
        next(MINA, &owed, Some(&group(2, &[0])), IN_GROUP, &held),
        Some(make)
    );
}

#[test]
fn a_key_posted_and_never_named_before_somebody_left_is_no_key_of_the_mailbox() {
    let owed = mailbox(Taking::NewKeyOwed, Some(key(1, 7, 4, 1)));
    let left_behind = ring(5, MINA, 2, &[(1, 7), (2, 8)]);
    let held = [ring(4, MINA, 1, &[(1, 7)]), left_behind.clone()];
    let make = Act::Make { n: 2, at: (0, 3) };
    assert_eq!(
        next(MINA, &owed, Some(&group(3, &[0])), IN_GROUP, &held),
        Some(make)
    );
    let made_beside: Secrets = [(1, secret(7))].into();
    assert_eq!(had(&owed, secrets(&held)), made_beside);

    let made = ring(6, MINA, 3, &[(1, 7), (2, 9)]);
    let held = [&held[..], &[made]].concat();
    let name = Act::Name {
        post: 6,
        public: mail::sealing::public_of(secret(9)),
    };
    assert_eq!(
        next(MINA, &owed, Some(&group(3, &[0])), IN_GROUP, &held),
        Some(name)
    );
    let named = mailbox(Taking::Mail, Some(key(2, 9, 6, 3)));
    let of_its_keys: Secrets = [(1, secret(7)), (2, secret(9))].into();
    assert_eq!(had(&named, secrets(&held)), of_its_keys);
    let settled = next(MINA, &named, Some(&group(3, &[0])), IN_GROUP, &held);
    assert_eq!(settled, None, "nothing of the other is handed on");
}

#[test]
fn a_mailbox_with_no_key_yet_has_had_no_secret() {
    let new = mailbox(Taking::NotYet, None);
    let left_behind = [ring(4, MINA, 1, &[(1, 7)])];
    let make = Act::Make { n: 1, at: (0, 2) };
    assert_eq!(
        next(MINA, &new, Some(&group(2, &[0])), IN_GROUP, &left_behind),
        Some(make)
    );
    assert_eq!(had(&new, secrets(&left_behind)), Secrets::new());
}

#[test]
fn a_standing_key_everybody_holds_owes_nothing() {
    let keyed = mailbox(Taking::Mail, Some(key(1, 7, 4, 2)));
    let held = [ring(4, MINA, 2, &[(1, 7)])];
    assert_eq!(
        next(JUN, &keyed, Some(&group(2, &[0, 1])), IN_GROUP, &held),
        None
    );
}

#[test]
fn a_key_is_handed_on_to_a_device_that_came_by_the_very_next_commit_by_one_that_opens_it() {
    let keyed = mailbox(Taking::Mail, Some(key(1, 7, 4, 1)));
    let joined = group(2, &[0, 1]);
    let held = [ring(4, MINA, 1, &[(1, 7)])];
    let hand_on = Act::HandOn { at: (0, 2) };
    assert_eq!(
        next(JUN, &keyed, Some(&joined), IN_GROUP, &held),
        Some(hand_on)
    );
    assert_eq!(next(JUN, &keyed, Some(&joined), IN_GROUP, &[]), None);

    let posted = [held[0].clone(), ring(5, JUN, 2, &[(1, 7)])];
    let name = Act::Name {
        post: 5,
        public: mail::sealing::public_of(secret(7)),
    };
    assert_eq!(
        next(JUN, &keyed, Some(&joined), IN_GROUP, &posted),
        Some(name)
    );
    let hand_on = Act::HandOn { at: (0, 2) };
    assert_eq!(
        next(MINA, &keyed, Some(&joined), IN_GROUP, &posted),
        Some(hand_on)
    );
    let named = mailbox(Taking::Mail, Some(key(1, 7, 5, 2)));
    assert_eq!(next(MINA, &named, Some(&joined), IN_GROUP, &posted), None);
}

#[test]
fn a_message_that_holds_another_secret_is_not_the_key_it_was_named_for() {
    let keyed = mailbox(Taking::Mail, Some(key(1, 7, 4, 1)));
    let wrong = [ring(4, MINA, 1, &[(1, 8)])];
    assert_eq!(
        next(JUN, &keyed, Some(&group(2, &[0, 1])), IN_GROUP, &wrong),
        None
    );
    assert!(!opens(&wrong[0].secrets, &key(1, 7, 4, 1)));
    assert!(opens(&wrong[0].secrets, &key(1, 8, 4, 1)));
}

#[test]
fn whoever_knows_an_older_key_the_standing_message_lacks_hands_every_key_on() {
    let keyed = mailbox(Taking::Mail, Some(key(2, 9, 6, 3)));
    let group = group(3, &[0, 1]);
    let made_without = ring(6, JUN, 3, &[(2, 9)]);
    let older = ring(4, MINA, 1, &[(1, 7)]);
    let knows_one = [made_without.clone()];
    assert_eq!(next(JUN, &keyed, Some(&group), IN_GROUP, &knows_one), None);
    let knows_both = [older, made_without];
    let hand_on = Act::HandOn { at: (0, 3) };
    assert_eq!(
        next(MINA, &keyed, Some(&group), IN_GROUP, &knows_both),
        Some(hand_on)
    );
}
