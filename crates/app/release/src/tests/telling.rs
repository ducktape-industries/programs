//! How far each follower was told what a channel carries: one page under way and never a second, what
//! one hears that answers again, and the followers an earlier build leaves behind.
use protocol::Envelope;
use release_protocol::Op as Says;

use super::*;
use crate::state::{BUNDLED_TO, CARRIES, CAUGHT_UP_TO, IDLE_FOLLOWERS, SENT_TO, TOLD_TO, Told};
use crate::upgrade::{MOVES, WHAT_EACH_CARRIES};

const PAGE: u64 = crate::rules::PAGE;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Heard {
    Release(u64),
    Word(String),
}

struct Packet {
    to: u64,
    heard: Heard,
    told: Vec<u8>,
}

fn word(note: &str) -> Heard {
    Heard::Word(note.to_owned())
}

fn packets(emitted: &[Emitted]) -> Vec<Packet> {
    let packet = |(_, payload): (u64, Vec<u8>)| {
        let Crosses::Send(crosspond_trait::Packet { to, op, told, .. }) = mock::told(&payload)?
        else {
            return None;
        };
        let envelope: Envelope = decoded(&op).unwrap();
        let heard = match decoded(&envelope.op).unwrap() {
            Says::Released(released) | Says::ReleasedWithChecksum { released, .. } => {
                Heard::Release(released.n)
            }
            Says::Bundled(bundled) => Heard::Word(bundled.note),
            other => panic!("{other:?}"),
        };
        let told = told.expect("each packet asks for its answer");
        Some(Packet { to, heard, told })
    };
    let sent = sent_to(emitted, CROSSPOND).into_iter();
    sent.filter_map(packet).collect()
}

fn told_now(host: &MockHost) -> Vec<Packet> {
    packets(&host.take_emitted())
}

fn heard(packets: &[Packet]) -> Vec<(u64, Heard)> {
    let heard = packets.iter();
    heard
        .map(|packet| (packet.to, packet.heard.clone()))
        .collect()
}

fn is_answered(host: &MockHost, packet: &Packet) {
    let taken = Ok(abi::encode(&Answer::Arrival(Taken::Announced)));
    comes_back(host, packet.to, packet.told.clone(), taken);
}

fn all_told_while_these_answer(host: &MockHost, answering: &[u64]) -> Vec<(u64, Heard)> {
    let mut all = Vec::new();
    loop {
        let told = told_now(host);
        if told.is_empty() {
            return all;
        }
        for packet in told.iter().filter(|told| answering.contains(&told.to)) {
            is_answered(host, packet);
        }
        all.extend(heard(&told));
    }
}

fn built(build: u8) -> BlobId {
    BlobId::Sha256([100 + build; 32])
}

fn releases(host: &MockHost, app: &str, build: u8) {
    let blob = built(build);
    let kind = programs::CODE_KIND.to_owned();
    let body = vec![0; LEN as usize];
    host.borrow_mut()
        .blobs
        .insert(blob, abi::Blob { kind, body });
    let op = Op::Publish {
        channel: STABLE.into(),
        what: What::Program {
            name: app.into(),
            code: Code { blob, len: LEN },
            params: Params::Kept,
        },
        note: "It opens faster.".into(),
        source: None,
        tag: None,
    };
    run(host, signed(HOLDER), op).unwrap();
}

fn they_go_together(note: &str) -> Op {
    Op::Bundle {
        channel: STABLE.into(),
        note: note.into(),
    }
}

fn says(host: &MockHost, note: &str) {
    run(host, signed(HOLDER), they_go_together(note)).unwrap();
}

fn over_the_link(link: u64) -> (String, u64) {
    (STABLE.to_owned(), link)
}

#[test]
fn a_follower_that_never_answers_holds_one_packet_and_the_others_are_told_everything() {
    let host = host();
    for link in [LINK, RELINKED] {
        followed(&host, &over(link)).unwrap();
    }
    let mut told = Vec::new();
    for build in 1..=20 {
        releases(&host, CHAT, build);
        says(&host, &format!("Build {build}."));
        told.extend(all_told_while_these_answer(&host, &[RELINKED]));
    }
    let to = |link: u64| -> Vec<Heard> {
        let told = told.iter().filter(|(to, _)| *to == link);
        told.map(|(_, heard)| heard.clone()).collect()
    };
    assert_eq!(to(LINK), [Heard::Release(1)]);
    let everything = (1..=20).flat_map(|n| [Heard::Release(n), word(&format!("Build {n}."))]);
    assert_eq!(to(RELINKED), everything.collect::<Vec<_>>());
}

#[test]
fn one_that_answers_again_hears_what_stands_by_then_and_nothing_that_was_replaced() {
    let host = host();
    followed(&host, &peer(THEIRS)).unwrap();
    releases(&host, CHAT, 1);
    let unanswered = told_now(&host);
    releases(&host, CHAT, 2);
    releases(&host, BOARD, 3);
    says(&host, "Faster.");
    releases(&host, CHAT, 4);
    says(&host, "Faster by far.");
    assert!(told_now(&host).is_empty());
    is_answered(&host, &unanswered[0]);
    let emitted = host.take_emitted();
    let told = packets(&emitted);
    let stands = [Heard::Release(3), Heard::Release(4), word("Faster by far.")];
    assert_eq!(heard(&told), stands.map(|heard| (LINK, heard)));
    let (mut offered, mut withdrawn) = (Vec::new(), Vec::new());
    for (_, payload) in sent_to(&emitted, CROSSPOND) {
        match mock::told(&payload).unwrap() {
            Crosses::Offer { blobs, .. } => offered.extend(blobs),
            Crosses::Withdraw(Withdrawn::Offered { blobs, .. }) => withdrawn.extend(blobs),
            _ => {}
        }
    }
    assert_eq!(offered, [3, 4].map(|build| (built(build), LEN)));
    assert_eq!(withdrawn, [built(2), built(1)]);
    for packet in &told {
        is_answered(&host, packet);
    }
    assert!(told_now(&host).is_empty());
}

#[test]
fn a_word_said_again_is_told_once_the_last_one_is_answered_as_crosspond_alone_says() {
    let host = host();
    followed(&host, &peer(THEIRS)).unwrap();
    releases(&host, CHAT, 1);
    let release = told_now(&host);
    is_answered(&host, &release[0]);
    says(&host, "Faster.");
    let first = told_now(&host);
    assert_eq!(heard(&first), [(LINK, word("Faster."))]);
    says(&host, "Faster by far.");
    let by_a_stranger = Op::BundleTaken {
        channel: STABLE.into(),
        link: LINK,
        n: 1,
        word: 1,
        delivery: Delivery {
            to: LINK,
            seq: 1,
            result: Ok(Vec::new()),
        },
    };
    let refused = run(&host, signed(STRANGER), by_a_stranger).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(told_now(&host).is_empty());
    is_answered(&host, &first[0]);
    let again = told_now(&host);
    assert_eq!(heard(&again), [(LINK, word("Faster by far."))]);
    is_answered(&host, &again[0]);
    assert!(told_now(&host).is_empty());
}

#[test]
fn a_page_ends_with_its_last_answer_and_the_next_one_goes_on_after_it() {
    let host = host();
    let last = PAGE as u8 + 6;
    for build in 1..=last {
        releases(&host, &format!("ducktape-industries/app-{build}"), build);
    }
    says(&host, "All of them.");
    followed(&host, &peer(THEIRS)).unwrap();
    let first = told_now(&host);
    let to_it = |ns: std::ops::RangeInclusive<u64>| {
        ns.map(|n| (LINK, Heard::Release(n))).collect::<Vec<_>>()
    };
    assert_eq!(heard(&first), to_it(1..=PAGE));
    let (last_of_it, before) = first.split_last().unwrap();
    for packet in before {
        is_answered(&host, packet);
    }
    let sent_by_anyone = Op::CatchUp {
        channel: STABLE.into(),
        link: LINK,
    };
    run(&host, signed(STRANGER), sent_by_anyone).unwrap();
    assert!(told_now(&host).is_empty());
    is_answered(&host, last_of_it);
    let mut the_rest = to_it(PAGE + 1..=u64::from(last));
    the_rest.push((LINK, word("All of them.")));
    assert_eq!(heard(&told_now(&host)), the_rest);
}

#[test]
fn a_run_tells_a_page_of_followers_and_books_the_next_until_none_is_left() {
    let host = host();
    for link in 100..=100 + PAGE {
        followed(&host, &over(link)).unwrap();
    }
    let send = |n| Op::Send {
        channel: STABLE.into(),
        n,
    };
    let told_and_booked = |env: Env, op: Op| {
        run_alone(&host, env, op).unwrap();
        let emitted = host.take_emitted();
        let booked = sent_to(&emitted, PROGRAM).into_iter();
        let booked: Vec<Op> = booked.map(|(_, op)| decoded(&op).unwrap()).collect();
        (packets(&emitted), booked)
    };
    let (first, booked) = told_and_booked(signed(HOLDER), publishes(STABLE, PUBLISHED));
    assert_eq!(first.len() as u64, PAGE);
    assert_eq!(booked, [send(1)]);
    let (left, booked) = told_and_booked(own_run(), send(1));
    assert_eq!(heard(&left), [(100 + PAGE, Heard::Release(1))]);
    assert_eq!(booked, []);
    let of_no_release = u64::MAX;
    let (nobody, booked) = told_and_booked(signed(STRANGER), send(of_no_release));
    assert_eq!((nobody.len(), booked), (0, Vec::new()));

    let (nobody, booked) = told_and_booked(signed(HOLDER), they_go_together("Faster."));
    assert_eq!((nobody.len(), booked), (0, Vec::new()));
    for packet in first.iter().chain(&left) {
        is_answered(&host, packet);
    }
    let each = 100..=100 + PAGE;
    let each: Vec<_> = each.map(|link| (link, word("Faster."))).collect();
    assert_eq!(heard(&told_now(&host)), each);
}

#[test]
fn following_again_or_anew_puts_no_second_page_under_way_and_one_that_left_is_told_no_more() {
    let host = host();
    releases(&host, CHAT, 1);
    followed(&host, &peer(THEIRS)).unwrap();
    let under_way = told_now(&host);
    assert_eq!(heard(&under_way), [(LINK, Heard::Release(1))]);
    followed(&host, &peer(THEIRS)).unwrap();
    unfollowed(&host, &peer(THEIRS)).unwrap();
    followed(&host, &peer(THEIRS)).unwrap();
    assert!(told_now(&host).is_empty());
    is_answered(&host, &under_way[0]);
    let from_the_first = told_now(&host);
    assert_eq!(heard(&from_the_first), [(LINK, Heard::Release(1))]);

    releases(&host, CHAT, 2);
    unfollowed(&host, &peer(THEIRS)).unwrap();
    is_answered(&host, &from_the_first[0]);
    assert!(told_now(&host).is_empty());
    let rows = host.exec(base());
    assert_eq!(TOLD_TO.all(&rows).unwrap(), []);
    assert_eq!(IDLE_FOLLOWERS.all(&rows).unwrap(), []);
}

#[test]
fn a_link_that_closed_with_a_page_under_way_ends_its_subscription_as_crosspond_says_so() {
    let host = host();
    followed(&host, &peer(THEIRS)).unwrap();
    releases(&host, CHAT, 1);
    let mut under_way = told_now(&host);
    CLOSED_LINKS.with_borrow_mut(|closed| closed.push(LINK));
    releases(&host, CHAT, 2);
    assert_eq!(subscribers(&host), [LINK]);
    let Packet { to, told, .. } = under_way.remove(0);
    let closed = abi::Refusal::new(code::WRONG_STATE, "the link closed");
    comes_back(&host, to, told, Err(closed));
    assert!(told_now(&host).is_empty());
    assert!(subscribers(&host).is_empty());
    assert_eq!(TOLD_TO.all(&host.exec(base())).unwrap(), []);
}

fn as_an_earlier_build_left_it(host: &MockHost) {
    let rows = host.exec(base());
    for carried in CARRIES.all(&rows).unwrap() {
        CARRIES.remove(&rows, &carried);
    }
    for (follower, _) in TOLD_TO.all(&rows).unwrap() {
        crate::telling::keep_told(&rows, &follower, None).unwrap();
    }
    let kept = |walk: &&moves::Move| walk.name != WHAT_EACH_CARRIES;
    for walk in MOVES.iter().skip_while(kept) {
        moves::begin_again(&rows, MOVES, walk.name);
    }
    host.take_emitted();
}

fn walks_to_the_end(host: &MockHost) {
    while !moves::are_done(&host.exec(base()), MOVES).unwrap() {
        crate::upgrade::carry_on(&host.exec(base())).unwrap();
    }
    for (_, booked) in sent_to(&host.take_emitted(), PROGRAM) {
        run(host, own_run(), decoded(&booked).unwrap()).unwrap();
    }
}

#[test]
fn a_follower_an_earlier_build_told_hears_nothing_twice_and_misses_nothing() {
    let all = [Heard::Release(1), Heard::Release(2), word("Faster.")];
    let after = |link: u64, told: usize| -> Vec<(u64, Heard)> {
        let missed = all[told..].iter();
        missed.map(|heard| (link, heard.clone())).collect()
    };
    let cases = [
        (None, None, None, vec![]),
        (
            None,
            Some(Some(LINK)),
            None,
            [after(OLDER_LINK, 2), after(RELINKED, 2)].concat(),
        ),
        (
            Some(Some(OLDER_LINK)),
            Some(None),
            None,
            [after(LINK, 2), after(OLDER_LINK, 2), after(RELINKED, 1)].concat(),
        ),
        (None, None, Some(LINK), after(LINK, 0)),
    ];
    for (second_told_to, word_told_to, still_caught_up, expected) in cases {
        let host = host();
        for link in [LINK, OLDER_LINK, RELINKED] {
            followed(&host, &over(link)).unwrap();
        }
        releases(&host, CHAT, 1);
        releases(&host, BOARD, 2);
        says(&host, "Faster.");
        as_an_earlier_build_left_it(&host);
        let rows = host.exec(base());
        if let Some(told_to) = second_told_to {
            SENT_TO.put(&rows, &(STABLE.to_owned(), 2), &told_to);
        }
        if let Some(told_to) = word_told_to {
            BUNDLED_TO.put(&rows, &STABLE.to_owned(), &told_to);
        }
        if let Some(link) = still_caught_up {
            let board = Some(format!("program:{BOARD}"));
            CAUGHT_UP_TO.put(&rows, &over_the_link(link), &board);
        }
        walks_to_the_end(&host);
        assert_eq!(heard(&told_now(&host)), expected);
        assert_eq!(SENT_TO.all(&rows).unwrap(), []);
        assert_eq!(BUNDLED_TO.all(&rows).unwrap(), []);
        assert_eq!(CAUGHT_UP_TO.all(&rows).unwrap(), []);
        moves::walked(|| host.exec(base()), MOVES);
    }
}

#[test]
fn nothing_is_published_until_each_follower_is_placed_and_one_that_begins_meanwhile_hears_it_all() {
    let host = host();
    releases(&host, CHAT, 1);
    says(&host, "Faster.");
    as_an_earlier_build_left_it(&host);
    for op in [publishes(STABLE, PUBLISHED), they_go_together("Newer.")] {
        let too_early = run(&host, signed(HOLDER), op).unwrap_err();
        assert_eq!(too_early.code, code::WRONG_STATE);
    }
    followed(&host, &peer(THEIRS)).unwrap();
    assert_eq!(subscribers(&host), [LINK]);
    assert!(told_now(&host).is_empty());
    walks_to_the_end(&host);
    let everything = [Heard::Release(1), word("Faster.")];
    let told = told_now(&host);
    assert_eq!(heard(&told), everything.map(|heard| (LINK, heard)));
    for packet in &told {
        is_answered(&host, packet);
    }
    publish(&host, HOLDER, PUBLISHED).unwrap();
    assert_eq!(heard(&told_now(&host)), [(LINK, Heard::Release(2))]);
}

#[test]
fn a_network_that_went_back_to_an_earlier_build_goes_on_from_how_far_each_follower_was_told() {
    let host = host();
    for link in [LINK, RELINKED] {
        followed(&host, &over(link)).unwrap();
    }
    releases(&host, CHAT, 1);
    releases(&host, BOARD, 2);
    host.take_emitted();
    let rows = host.exec(base());
    let under_way = Told {
        up_to: (1, 0),
        awaits: Some((1, 0)),
    };
    let told = TOLD_TO.get(&rows, &over_the_link(LINK)).unwrap();
    assert_eq!(told, Some(under_way));
    crate::state::SUBSCRIBERS.remove(&rows, &over_the_link(RELINKED));
    for walk in MOVES {
        moves::begin_again(&rows, MOVES, walk.name);
    }
    walks_to_the_end(&host);
    assert_eq!(heard(&told_now(&host)), [(LINK, Heard::Release(2))]);
    followed(&host, &over(RELINKED)).unwrap();
    let everything = [1, 2].map(|n| (RELINKED, Heard::Release(n)));
    assert_eq!(heard(&told_now(&host)), everything);
}
