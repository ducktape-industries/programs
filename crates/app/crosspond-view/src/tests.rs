//! Crosspond on a fake host: the links listed and one opened, with its queue and a packet beside it
//! on a desktop, and on a phone a packet page that closes when the packet leaves the queue.
use std::cell::Cell;
use std::rc::Rc;

use super::*;
use view::methods::{ClipboardWrite, Head, Query};
use view::testing::TestAppContext;

const TIP: u64 = 4200;
const SEALPOND: crosspond::LinkId = 3;
const STRANGER: crosspond::LinkId = 4;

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

fn listed(link: crosspond::LinkId, name: &str, roles: &[&str]) -> crosspond::Listed {
    crosspond::Listed {
        link,
        network: [link as u8; 32],
        name: name.into(),
        closed: false,
        refused: None,
        roles: roles.iter().map(|role| (*role).to_owned()).collect(),
    }
}

fn stuck() -> crosspond::Listed {
    crosspond::Listed {
        refused: Some("no member node serves crosspond".into()),
        ..listed(SEALPOND, "sealpond", &["chat"])
    }
}

fn row_of(listed: &crosspond::Listed) -> crosspond::Link {
    crosspond::Link {
        network: listed.network,
        peer: Some(1),
        name: listed.name.clone(),
        epoch_length: 64,
        trusted: 12_026,
        header: Some(769_663 + listed.link),
        next_in: 2,
        next_out: 8,
        refused: listed.refused.clone(),
        closed: listed.closed,
        validators: Vec::new(),
    }
}

fn serve(cx: &TestAppContext, links: Vec<crosspond::Listed>, newest_owed: Rc<Cell<u64>>) {
    cx.host()
        .handle::<Query<crosspond::Crosspond>>(move |query| {
            let page = crosspond::MAX_PAGE as usize;
            Ok(match query {
                crosspond::Query::Holder => crosspond::Reply::Holder(crosspond::Holder::Vote),
                crosspond::Query::Links { after, .. } => {
                    let after = after.unwrap_or_default();
                    let mut rest = links.iter().filter(|listed| listed.link > after).cloned();
                    let links: Vec<_> = rest.by_ref().take(page).collect();
                    let next = rest.next().and(links.last()).map(|listed| listed.link);
                    crosspond::Reply::Links { links, next }
                }
                crosspond::Query::Link { link } => crosspond::Reply::Link(
                    (links.iter())
                        .find(|listed| listed.link == link)
                        .map(row_of),
                ),
                crosspond::Query::Outbound { to, .. } => {
                    let newest = if to == SEALPOND { newest_owed.get() } else { 1 };
                    let every_owed: Vec<_> = (2..=newest).map(owed).collect();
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
    (width, height): (f32, f32),
    links: Vec<crosspond::Listed>,
    newest_owed: Rc<Cell<u64>>,
) -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(width, height);
    serve(&cx, links, newest_owed);
    cx.open::<Links>();
    cx.host().stream::<ChainHeads>().send(Head {
        height: TIP,
        time: TIP * 1000,
        ..Head::default()
    });
    cx.run_until_parked();
    cx
}

const DESKTOP: (f32, f32) = (1440., 900.);

fn owing(newest: u64) -> TestAppContext {
    opened(DESKTOP, vec![stuck()], Rc::new(Cell::new(newest)))
}

#[test]
fn it_shows_a_stuck_link_its_queue_and_a_packet_opened_beside_it() {
    let mut cx = owing(7);
    assert!(has(&cx, "sealpond"));
    assert!(has(
        &cx,
        "Letters do not get through: no member node serves crosspond"
    ));
    assert!(has(&cx, "12,026"));
    assert!(has(&cx, "6 owed · oldest seq 2, sent 1 h 0 min ago"));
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
    let cx = owing(100);
    assert!(has(&cx, "over 64 owed · oldest seq 2"));
    assert!(has(&cx, "over 64 owed"));
}

#[test]
fn on_a_phone_a_packet_that_leaves_the_queue_leaves_back_to_the_links() {
    let newest_owed = Rc::new(Cell::new(7));
    let mut cx = opened((390., 844.), vec![stuck()], newest_owed.clone());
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
    let mut cx = owing(7);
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
fn a_network_that_joined_through_the_door_is_listed_with_the_roles_it_takes() {
    let stranger = listed(STRANGER, "stranger", &["board", "chat"]);
    let mut cx = opened(DESKTOP, vec![stuck(), stranger], Rc::new(Cell::new(7)));
    assert!(has(&cx, "2"));
    assert!(has(&cx, "sealpond, stranger"));
    assert!(
        cx.texts().iter().any(|shown| shown == "0404…0404"),
        "a link with no refusal on record says nothing of its letters: {:?}",
        cx.texts()
    );
    assert!(cx.find("crosspond-port-board").is_some());

    cx.simulate_click("crosspond-link-1");
    assert!(has(&cx, "packets taken from stranger"));
    assert!(has(&cx, "nothing owed"));
}

#[test]
fn the_header_a_link_holds_is_told_as_a_block() {
    let cx = owing(7);
    assert!(has(&cx, "769,666"));
    assert!(has(&cx, "the newest one the link holds"));
}

#[test]
fn another_link_opens_with_no_packet_of_the_one_before() {
    let links = vec![stuck(), listed(STRANGER, "stranger", &["chat"])];
    let mut cx = opened(DESKTOP, links, Rc::new(Cell::new(7)));
    cx.simulate_click("crosspond-packet-7");
    assert!(has(&cx, "Packet 7"));
    cx.simulate_click("crosspond-link-1");
    assert!(!has(&cx, "Packet 7"));
    cx.simulate_click("crosspond-link-0");
    assert!(!has(&cx, "Packet 7"));
    assert!(cx.find("crosspond-packet-7").is_some());
}

#[test]
fn a_closed_link_is_listed_as_closed_and_an_open_one_opens_first() {
    let gone = crosspond::Listed {
        closed: true,
        ..listed(1, "gone", &[])
    };
    let cx = opened(DESKTOP, vec![gone, stuck()], Rc::new(Cell::new(7)));
    assert!(has(&cx, "gone"));
    assert!(has(&cx, "Closed"));
    assert!(has(&cx, "packets taken from sealpond"));
}

#[test]
fn a_phone_shows_who_manages_links_even_when_there_are_no_ports() {
    for links in [vec![], vec![listed(1, "harbor", &[])]] {
        let mut cx = opened((390., 844.), links, Rc::new(Cell::new(1)));
        cx.simulate_touch(true);
        assert!(cx.find("crosspond-ports-head").is_none());
        assert!(has(&cx, "Link management"));
        assert!(has(&cx, "Network approval required"));
        cx.simulate_locale(&["ko"]);
        assert!(has(&cx, "연결 관리 권한"));
        assert!(has(&cx, "네트워크 승인 필요"));
    }
}

#[test]
fn ports_group_the_links_listed_on_a_phone_including_closed_links() {
    let closed = crosspond::Listed {
        closed: true,
        ..listed(1, "harbor", &["chat"])
    };
    let links = vec![closed, stuck()];
    let mut cx = opened((390., 844.), links, Rc::new(Cell::new(1)));
    cx.simulate_touch(true);
    assert!(has(&cx, "Links by port"));
    assert!(has(&cx, "harbor, sealpond"));
    assert!(has(&cx, "Link management"));
    cx.simulate_locale(&["ko"]);
    assert!(has(&cx, "포트별 연결"));
    assert!(has(&cx, "harbor, sealpond"));
}

#[test]
fn links_past_crossponds_page_are_read_when_asked_for() {
    for size in [DESKTOP, (390., 844.)] {
        let mut links: Vec<_> = (1..=64)
            .map(|link| listed(link, &format!("network {link}"), &["chat"]))
            .collect();
        links.push(listed(65, "harbor", &["chat", "board"]));
        let mut cx = opened(size, links, Rc::new(Cell::new(7)));
        cx.simulate_touch(size != DESKTOP);
        assert!(has(&cx, "over 64"));
        assert!(has(&cx, "First 64 links only"));
        assert!(cx.find("crosspond-link-64").is_none());
        assert!(cx.find("crosspond-port-board").is_none());
        cx.simulate_locale(&["ko"]);
        assert!(has(&cx, "처음 64개 연결만 표시"));
        cx.simulate_click("crosspond-links-more");
        cx.run_until_parked();
        assert!(cx.find("crosspond-link-64").is_some());
        assert!(cx.find("crosspond-links-more").is_none());
        assert!(cx.find("crosspond-port-board").is_some());
        assert!(has(&cx, "network 64, harbor"));
        assert!(!has(&cx, "처음 64개 연결만 표시"));
        cx.simulate_locale(&["en"]);
        assert!(!has(&cx, "First 64 links only"));
        assert!(has(&cx, "65"));
    }
}

#[test]
fn a_queue_that_is_refused_leaves_the_link_and_its_receipts_shown() {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Query<crosspond::Crosspond>>(|query| match query {
            crosspond::Query::Outbound { .. } => Err(Error::new("unavailable", "no queue here")),
            crosspond::Query::Holder => Ok(crosspond::Reply::Holder(crosspond::Holder::Vote)),
            crosspond::Query::Links { .. } => Ok(crosspond::Reply::Links {
                links: vec![stuck()],
                next: None,
            }),
            crosspond::Query::Link { .. } => Ok(crosspond::Reply::Link(Some(row_of(&stuck())))),
            crosspond::Query::Receipted { .. } => Ok(crosspond::Reply::Receipted {
                receipts: Vec::new(),
                next: None,
            }),
            other => panic!("unexpected crosspond query: {other:?}"),
        });
    cx.open::<Links>();
    cx.run_until_parked();
    assert!(has(&cx, "The queue did not read: no queue here"));
    assert!(has(&cx, "12,026"));
    assert!(has(&cx, "No receipt kept."));
    serve(&cx, vec![stuck()], Rc::new(Cell::new(7)));
    cx.simulate_click("crosspond-queue-retry");
    cx.run_until_parked();
    assert!(has(&cx, "6 owed"), "{:?}", cx.texts());
}

#[test]
fn the_open_links_network_is_copied_whole() {
    let mut cx = owing(7);
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    cx.simulate_click("crosspond-network");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ClipboardWrite>(), ["03".repeat(32)]);
}

fn holds_the_keys(cx: &TestAppContext, key: &str) -> bool {
    let held = cx.focused().and_then(view::wire::Node::identity);
    held.is_some() && held == cx.node(key).identity()
}

#[test]
fn a_link_and_a_packet_say_what_their_rows_show_and_a_packet_takes_the_keys_and_gives_them_back() {
    let stranger = listed(STRANGER, "stranger", &["chat"]);
    let mut cx = opened(DESKTOP, vec![stuck(), stranger], Rc::new(Cell::new(7)));
    let link = &cx.interactivity("crosspond-link-0").aria;
    assert_eq!(link.toggled, Some(view::Toggled::True));
    let says = link.description.clone().unwrap_or_default();
    assert!(
        says.starts_with("Open, letters do not get through: no member node serves crosspond"),
        "{says}"
    );
    let link = &cx.interactivity("crosspond-link-1").aria;
    assert_eq!(link.toggled, Some(view::Toggled::False));
    assert_eq!(
        link.description.as_deref(),
        Some("Open, network 0 4 0 4, then ends 0 4 0 4")
    );

    let packet = &cx.interactivity("crosspond-packet-7").aria;
    let says = packet.description.clone().unwrap_or_default();
    assert!(says.starts_with("chief to chat, sent at "), "{says}");
    cx.simulate_focus("crosspond-packet-7");
    cx.simulate_click("crosspond-packet-7");
    assert!(holds_the_keys(&cx, "crosspond-packet-close"));
    cx.simulate_click("crosspond-packet-close");
    assert!(holds_the_keys(&cx, "crosspond-packet-7"));
}

#[test]
fn larger_letters_open_a_packet_on_its_page_and_back_gives_the_keys_to_its_row() {
    for width in [567., 353.] {
        let mut cx = opened((width, 420.), vec![stuck()], Rc::new(Cell::new(7)));
        cx.simulate_focus("crosspond-packet-7");
        cx.simulate_click("crosspond-packet-7");
        assert!(holds_the_keys(&cx, "crosspond-over-back"), "{width} wide");
        assert!(cx.find("crosspond-packet-7").is_none(), "{width} wide");
        cx.simulate_click("crosspond-over-back");
        assert!(holds_the_keys(&cx, "crosspond-packet-7"), "{width} wide");
    }
}

#[test]
fn a_packet_that_leaves_the_queue_while_it_is_open_is_said() {
    let newest_owed = Rc::new(Cell::new(7));
    let mut cx = opened(DESKTOP, vec![stuck()], newest_owed.clone());
    let changes = cx.host().stream::<Changes<crosspond::Crosspond>>();
    cx.simulate_click("crosspond-packet-7");
    newest_owed.set(6);
    changes.send(None);
    cx.run_until_parked();
    let said = cx.heard();
    assert!(
        said.iter().any(|words| words == "Packet 7 left the queue."),
        "{said:?}"
    );
}

#[test]
fn the_rest_of_the_queue_opens_under_the_keys() {
    let mut cx = opened((390., 844.), vec![stuck()], Rc::new(Cell::new(7)));
    cx.simulate_touch(true);
    cx.simulate_focus("crosspond-queue-more");
    cx.simulate_click("crosspond-queue-more");
    assert!(holds_the_keys(&cx, "crosspond-packet-6"));
}
