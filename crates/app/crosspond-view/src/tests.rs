//! Crosspond on a fake host: a stuck link, its queue and a packet opened beside it on a desktop,
//! and on a phone a packet page that closes when the packet leaves the queue.
use super::*;
use view::methods::{Head, Query};
use view::testing::TestAppContext;

const TIP: u64 = 4200;
const SEALPOND: crosspond::LinkId = 3;

fn owed(seq: u64) -> crosspond::Packet {
    crosspond::Packet {
        source: 1,
        destination: SEALPOND,
        seq,
        from: 17,
        name: "chief".into(),
        via: Some("chat".into()),
        port: "chat".into(),
        op: vec![0; 74],
        sent: TIP * 1000 - 3_600_000,
        deadline: None,
    }
}

fn serve_crosspond(cx: &TestAppContext, newest_owed: std::rc::Rc<std::cell::Cell<u64>>) {
    cx.host()
        .handle::<Query<crosspond::Crosspond>>(move |query| {
            Ok(match query {
                crosspond::Query::Holder => crosspond::Reply::Holder(crosspond::Holder::Vote),
                crosspond::Query::Ported { .. } => crosspond::Reply::Ported {
                    ports: vec![("chat".to_owned(), vec![SEALPOND])],
                    next: None,
                },
                crosspond::Query::Link { .. } => crosspond::Reply::Link(Some(crosspond::Link {
                    network: [0x30; 32],
                    peer: Some(1),
                    name: "sealpond".into(),
                    epoch_length: 64,
                    trusted: 12026,
                    header: Some(12026),
                    next_in: 2,
                    next_out: 8,
                    refused: Some("no member node serves crosspond".into()),
                    closed: false,
                    validators: Vec::new(),
                })),
                crosspond::Query::Outbound { .. } => {
                    let page = crosspond::MAX_PAGE as usize;
                    let every_owed: Vec<_> = (2..=newest_owed.get()).map(owed).collect();
                    let next = every_owed.get(page).map(|past| past.seq - 1);
                    crosspond::Reply::Outbound {
                        packets: every_owed.into_iter().take(page).collect(),
                        next,
                    }
                }
                crosspond::Query::Receipted { .. } => crosspond::Reply::Receipted {
                    receipts: Vec::new(),
                    next: None,
                },
                crosspond::Query::Status { .. } => {
                    crosspond::Reply::Status(Some(crosspond::Status::Pending))
                }
                other => panic!("unexpected crosspond query: {other:?}"),
            })
        });
}

fn has(cx: &TestAppContext, text: &str) -> bool {
    cx.texts().iter().any(|shown| shown.contains(text))
}

fn opened(
    width: f32,
    height: f32,
    newest_owed: std::rc::Rc<std::cell::Cell<u64>>,
) -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(width, height);
    serve_crosspond(&cx, newest_owed);
    cx.open::<Links>();
    cx.host().stream::<ChainHeads>().send(Head {
        height: TIP,
        time: TIP * 1000,
        ..Head::default()
    });
    cx.run_until_parked();
    cx
}

#[test]
fn it_shows_a_stuck_link_its_queue_and_a_packet_opened_beside_it() {
    let mut cx = opened(1440., 900., std::rc::Rc::new(std::cell::Cell::new(7)));
    assert!(has(&cx, "sealpond"));
    assert!(has(
        &cx,
        "Letters do not get through: no member node serves crosspond"
    ));
    assert!(has(&cx, "12,026"));
    assert!(has(
        &cx,
        "6 owed · oldest seq 2, sent 1 h 0 min before the tip"
    ));
    assert!(!has(&cx, "Packet 7"));

    cx.simulate_click("crosspond-packet-7");
    assert!(has(&cx, "Packet 7"));
    assert!(has(&cx, "pending"));
    assert!(has(&cx, "74 bytes for chat"));

    cx.simulate_click("crosspond-packet-close");
    assert!(!has(&cx, "Packet 7"));
}

#[test]
fn a_queue_past_crossponds_page_says_more_are_owed_than_it_shows() {
    let cx = opened(1440., 900., std::rc::Rc::new(std::cell::Cell::new(100)));
    assert!(has(&cx, "over 64 owed · oldest seq 2"));
    assert!(has(&cx, "over 64 owed"));
}

#[test]
fn on_a_phone_a_packet_that_leaves_the_queue_leaves_back_to_the_links() {
    let newest_owed = std::rc::Rc::new(std::cell::Cell::new(7));
    let mut cx = opened(390., 844., newest_owed.clone());
    let changes = cx.host().stream::<Changes<crosspond::Crosspond>>();
    cx.simulate_touch(true);
    assert_eq!(cx.back_handler(), None);
    assert!(cx.find("crosspond-links-title").is_some());
    assert!(
        cx.find("crosspond-packet-7").is_none(),
        "a phone lists the first owed"
    );
    cx.simulate_click("crosspond-queue-more");
    cx.simulate_click("crosspond-packet-7");
    assert!(has(&cx, "Packet 7"));
    assert!(cx.back_handler().is_some());
    cx.simulate_click("crosspond-over-back");
    assert!(!has(&cx, "Packet 7"));
    cx.simulate_click("crosspond-packet-7");
    assert!(cx.find("crosspond-over-title").is_some());

    newest_owed.set(6);
    changes.send(None);
    cx.run_until_parked();
    assert!(!has(&cx, "Packet 7"));
    assert!(has(&cx, "Links"));
    assert_eq!(cx.back_handler(), None);
}

#[test]
fn a_head_that_moves_no_shown_age_draws_nothing() {
    let mut cx = opened(1440., 900., std::rc::Rc::new(std::cell::Cell::new(7)));
    let mut head = |past: u64| {
        let before = cx.renders();
        cx.host().stream::<ChainHeads>().send(Head {
            height: TIP + past,
            time: (TIP + past) * 1000,
            ..Head::default()
        });
        cx.run_until_parked();
        (cx.renders() - before, has(&cx, "sent 1 h 1 min before"))
    };
    for past in 1..=3 {
        assert_eq!(head(past), (0, false));
    }
    assert_eq!(head(60), (1, true));
}
