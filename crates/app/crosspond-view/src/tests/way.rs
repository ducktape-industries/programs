//! What is on its way over one link: its figures, its queue, and a packet of it on a page of its own.
use super::*;

const PACKET: &str = "crosspond-packet-page";

fn owing(newest_owed: u64) -> World {
    let stuck = Connection {
        stuck: Some("no member node serves crosspond".into()),
        ..harbor(&[MESSAGES], &[MESSAGES])
    };
    World {
        newest_owed,
        ..world(vec![stuck])
    }
}

/// From its network's page, as a person comes to it.
fn on_its_way(world: World) -> (TestAppContext, Net) {
    let (mut cx, net) = opened(world);
    press(&mut cx, "crosspond-way");
    (cx, net)
}

#[test]
fn a_stuck_link_shows_its_queue_and_a_packet_of_it_over_that() {
    let (mut cx, _) = opened(owing(7));
    reads(&cx, &["6 things wait"]);
    press(&mut cx, "crosspond-way");
    let shown = [
        "On its way to harbor",
        "no member node serves crosspond",
        "12,026",
        "769,666",
        "6 owed · oldest seq 2, sent 1 h 0 min ago",
    ];
    for words in shown {
        assert!(has(&cx, words), "{words}: {:?}", cx.texts());
    }
    assert!(!has(&cx, "Packet 7"));

    press(&mut cx, "crosspond-packet-7");
    for words in ["Packet 7", "pending", "74 bytes for chat"] {
        assert!(has(&cx, words), "{words}: {:?}", cx.texts());
    }
    press(&mut cx, &format!("{PACKET}-back"));
    assert!(!has(&cx, "Packet 7"));
    assert!(cx.find("crosspond-packet-7").is_some());
    press(&mut cx, "crosspond-way-page-back");
    assert!(is_on(&cx, &app(MESSAGES)));
}

#[test]
fn a_queue_past_crossponds_page_says_more_are_owed_than_it_shows() {
    let (cx, _) = on_its_way(owing(100));
    assert!(has(&cx, "over 64 owed · oldest seq 2"), "{:?}", cx.texts());
}

#[test]
fn a_packet_that_leaves_the_queue_while_it_is_open_is_said_and_closed() {
    let (mut cx, net) = on_its_way(owing(7));
    press(&mut cx, "crosspond-packet-7");
    lands(&mut cx, &net, |world| world.newest_owed = 6);
    hears(&cx, "Packet 7 left the queue.");
    has_none(&cx, &["crosspond-packet", "crosspond-packet-7"]);
    assert!(cx.find("crosspond-packet-6").is_some());
}

#[test]
fn a_head_that_moves_no_shown_age_draws_nothing() {
    let (mut cx, _) = on_its_way(owing(7));
    let mut head = |past: u64| {
        let before = cx.renders();
        cx.host().stream::<ChainHeads>().send(Head {
            height: TIP + past,
            time: (TIP + past) * 1000,
            ..Head::default()
        });
        cx.run_until_parked();
        (cx.renders() - before, has(&cx, "sent 1 h 1 min ago"))
    };
    for past in 1..=3 {
        assert_eq!(head(past), (0, false));
    }
    assert_eq!(head(60), (1, true));
}

#[test]
fn a_queue_that_is_refused_leaves_the_rest_shown_and_is_read_again_with_a_press() {
    let (mut cx, net) = opened(world(vec![harbor(&[MESSAGES], &[MESSAGES])]));
    net.borrow_mut().refuses_the_queue = true;
    goes_to(&mut cx, &format!("link/{OVER}"));
    for words in [
        "The queue did not read: no queue here",
        "12,026",
        "No receipt kept.",
    ] {
        assert!(has(&cx, words), "{words}: {:?}", cx.texts());
    }
    {
        let mut world = net.borrow_mut();
        world.refuses_the_queue = false;
        world.newest_owed = 7;
    }
    press(&mut cx, "crosspond-queue-retry");
    assert!(has(&cx, "6 owed"), "{:?}", cx.texts());
}

#[test]
fn on_a_phone_the_rest_of_the_queue_opens_under_the_keys() {
    let (mut cx, _) = on_a_phone(owing(7));
    goes_to(&mut cx, &format!("link/{OVER}"));
    has_none(&cx, &["crosspond-packet-6"]);
    cx.simulate_focus("crosspond-queue-more");
    press(&mut cx, "crosspond-queue-more");
    let held = cx.focused().and_then(view::wire::Node::identity);
    assert_eq!(held, cx.node("crosspond-packet-6").identity());
}

#[test]
fn the_networks_whole_id_is_copied() {
    let (mut cx, _) = on_its_way(owing(7));
    press(&mut cx, "crosspond-network");
    assert_eq!(cx.host().requests::<ClipboardWrite>(), ["5b".repeat(32)]);
}
