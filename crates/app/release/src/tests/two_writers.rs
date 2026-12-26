//! Two write one channel or one arrival at the same moment, in both orders: what stands is what the
//! first left with the second's own change, and a press that finds its work done is done.
use super::*;

fn unfollow() -> Op {
    Op::Unfollow {
        link: LINK,
        channel: STABLE.into(),
    }
}

fn follow_by_hand(ring: AccountNumber) -> Op {
    Op::Follow {
        link: LINK,
        channel: STABLE.into(),
        auto: false,
        ring: Some(ring),
    }
}

fn arrived() -> MockHost {
    arrived_with(NEW, false)
}

fn arrived_with(code: BlobId, auto: bool) -> MockHost {
    let host = host();
    follow(&host, STABLE, auto);
    let kept = released(STABLE, chat(code, Params::Kept));
    arrive(&host, &peer(THEIRS), kept).unwrap();
    host
}

fn held_for_review() -> MockHost {
    let host = arrived_with(BREAKS, true);
    fetched_as(&host, BREAKS);
    assert!(matches!(stands(&host, 1), State::Review { .. }));
    host.take_emitted();
    host
}

#[test]
fn a_follow_that_comes_late_turns_nothing_off() {
    let host = host();
    follow(&host, STABLE, false);
    run(&host, by_the_vote(), settings(true, RING)).unwrap();
    run(&host, signed(HOLDER), follow_by_hand(HOLDER)).unwrap();
    assert_eq!(followed_here(&host), [(true, Some(HOLDER))]);
    run(&host, signed(HOLDER), settings(false, HOLDER)).unwrap();
    run(&host, signed(HOLDER), follow_by_hand(RING)).unwrap();
    assert_eq!(followed_here(&host), [(false, Some(RING))]);
}

#[test]
fn unfollowing_twice_ends_it_once() {
    let host = host();
    follow(&host, STABLE, false);
    run(&host, signed(HOLDER), unfollow()).unwrap();
    assert!(followed_here(&host).is_empty());
    host.take_emitted();
    run(&host, signed(HOLDER), unfollow()).unwrap();
    assert!(followed_here(&host).is_empty());
    assert!(host.take_emitted().is_empty());
    let stranger = run(&host, signed(STRANGER), unfollow()).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
}

#[test]
fn settings_of_a_channel_unfollowed_bring_it_back_never() {
    let host = host();
    follow(&host, STABLE, false);
    run(&host, signed(HOLDER), unfollow()).unwrap();
    let late = run(&host, signed(HOLDER), settings(false, HOLDER)).unwrap_err();
    assert_eq!(late.code, code::NOT_FOUND);
    assert!(followed_here(&host).is_empty());
}

#[test]
fn a_go_said_twice_goes_once() {
    let host = held_for_review();
    run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap();
    assert_eq!(set_sent(&host), Some(new_code(CHAT, BREAKS)));
    run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap();
    assert_eq!(set_sent(&host), None);
    assert_eq!(stands(&host, 1), State::Held);
}

fn called(ticket: u64) -> Env {
    Env {
        cause: ::program::Cause::Call { ticket },
        ..signed(RING)
    }
}

fn told_an_end_comes(host: &MockHost) -> Vec<u64> {
    let told = sent_to(&host.take_emitted(), "awaits").into_iter();
    let read = told.map(|(_, payload)| decoded::<awaits_contract::Op>(&payload).unwrap());
    let later = read.filter_map(|op| match op {
        awaits_contract::Op::Later { ticket, .. } => Some(ticket),
        _ => None,
    });
    later.collect()
}

#[test]
fn whoever_says_go_to_one_under_way_hears_its_end_too() {
    let host = held_for_review();
    let all = Op::GoLatest { after: None };
    for (ticket, op) in [
        (7, Op::Go { arrival: 1 }),
        (8, Op::Go { arrival: 1 }),
        (9, all),
    ] {
        run(&host, called(ticket), op).unwrap();
        assert_eq!(told_an_end_comes(&host), [ticket]);
    }
}

#[test]
fn a_go_said_as_the_bytes_land_is_read_by_the_judging_of_the_next_block() {
    UNDONE.set(Some(NEW));
    for go in [Op::Go { arrival: 1 }, Op::GoLatest { after: None }] {
        let host = arrived_with(NEW, true);
        let lands = last_blob(&host, 1, NEW);
        host.attempt(|| Release::execute(&host.exec(from_crosspond()), lands))
            .unwrap();
        assert_eq!(stands(&host, 1), State::Held);
        host.take_emitted();
        run(&host, called(7), go).unwrap();
        assert_eq!(told_an_end_comes(&host), [7]);
        run(&host, own_run(), Op::Judge { arrival: 1 }).unwrap();
        assert_eq!(set_sent(&host), Some(new_code(CHAT, NEW)));
    }
}

#[test]
fn a_go_for_one_that_landed_is_over_at_once() {
    let host = arrived();
    fetched(&host);
    let at = chat_is_scheduled(&host, NEW, HOLDER);
    chat_ends(&host, (at, NEW), None);
    assert_eq!(stands(&host, 1), State::Landed);
    host.take_emitted();
    run(&host, called(7), Op::Go { arrival: 1 }).unwrap();
    assert!(host.take_emitted().is_empty());
    assert_eq!(stands(&host, 1), State::Landed);
}

#[test]
fn an_arrival_withdrawn_twice_is_withdrawn_once_and_a_go_starts_it_again() {
    let host = arrived();
    run(&host, signed(RING), Op::Withdraw { arrival: 1 }).unwrap();
    host.take_emitted();
    run(&host, signed(RING), Op::Withdraw { arrival: 1 }).unwrap();
    assert_eq!(stands(&host, 1), State::Withdrawn);
    assert!(host.take_emitted().is_empty());
    for _ in 0..2 {
        run(&host, signed(RING), Op::Go { arrival: 1 }).unwrap();
        assert_eq!(stands(&host, 1), State::Requesting);
    }
}

#[test]
fn the_same_release_published_twice_is_one() {
    let host = host();
    for _ in 0..2 {
        publish(&host, HOLDER, PUBLISHED).unwrap();
        assert_eq!(abi::decode::<u64>(&host.take_output()).unwrap(), 1);
    }
    let other_note = Op::Publish {
        channel: STABLE.into(),
        what: chat(PUBLISHED, Params::Kept),
        note: "Chat keeps two drafts per thread.".into(),
        source: None,
        tag: None,
    };
    let refused = run(&host, signed(HOLDER), other_note).unwrap_err();
    assert_eq!(refused.code, code::ALREADY_EXISTS);
    let named = refused.message.contains("account 21 published it");
    assert!(named, "{}", refused.message);
}
