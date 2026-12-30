//! What a look asks, and what becomes of a feed as looks fail, are given up, or are cut off.
use std::io::Write as _;

use flate2::Compression;
use flate2::write::GzEncoder;
use scheduler_contract::RunRefused;

use super::*;

fn packed(page: &str) -> Vec<u8> {
    let mut packed = GzEncoder::new(Vec::new(), Compression::fast());
    packed.write_all(page.as_bytes()).unwrap();
    packed.finish().unwrap()
}

fn header(asked: &Asked, name: &str) -> Option<String> {
    let mut headers = asked.headers.iter();
    let held = headers.find(|(held, _)| held == name);
    held.map(|(_, value)| value.clone())
}

fn booking_refused(world: &World) -> Op {
    let row = state::FEEDS.all(&world.rows()).unwrap().remove(0).1;
    Op::NotDue {
        feed: row.id,
        booked: row.booked,
        refused: RunRefused {
            entry: 7,
            refusal: abi::Refusal::new("out_of_fuel", "the run spent all it had"),
        },
    }
}

fn by_the_scheduler(world: &World, op: &Op) {
    let scheduler = Origin::Program(scheduler::PROGRAM.into());
    world.chain.submit(scheduler, PROGRAM, op).unwrap();
}

#[test]
fn a_page_is_asked_for_packed_and_by_the_tag_it_had() {
    let world = world();
    world.submit(MINA, &follow(KIT)).unwrap();
    let asked = world.asked().remove(0);
    assert_eq!(asked.target, AT);
    assert_eq!(header(&asked, "user-agent").unwrap(), "ducktape feeds");
    assert_eq!(header(&asked, "accept-encoding").unwrap(), "gzip");
    assert_eq!(header(&asked, "if-none-match"), None);
    let headers = [("Content-Encoding", "gzip"), ("ETag", "W/\"one\"")];
    world.web(answer(200, &headers, packed(&atom([1]))));
    assert_eq!(world.kit().newest, Some(1));

    world.minutes_later(10);
    let asked = world.asked().remove(0);
    assert_eq!(header(&asked, "if-none-match").unwrap(), "W/\"one\"");
    world.web(answer(304, &[], ""));
    assert_eq!(world.kit().read, Some(world.now()));
    world.minutes_later(10);
    let headers = [("last-modified", "Tue, 29 Dec 2026 19:07:00 GMT")];
    world.web(answer(200, &headers, atom([1])));
    world.minutes_later(10);
    let since = header(&world.asked()[0], "if-modified-since");
    assert_eq!(since.unwrap(), "Tue, 29 Dec 2026 19:07:00 GMT");
}

#[test]
fn a_look_goes_where_the_server_sends_it_and_no_further_than_five_times() {
    let world = world();
    world.submit(MINA, &follow(KIT)).unwrap();
    for (to, at) in [
        ("../news.atom", "https://example.org/shop-kit/../news.atom"),
        ("/all.atom", "https://example.org/all.atom"),
        ("//example.net/a?b=//c", "https://example.net/a?b=//c"),
        ("?page=2", "https://example.net/a?page=2"),
        ("http://example.com/x", "http://example.com/x"),
    ] {
        world.web(answer(301, &[("Location", to)], ""));
        assert_eq!(world.asked()[0].target, at);
    }
    world.web(answer(302, &[("location", "/y")], ""));
    assert_eq!(world.asked(), []);
    let why = world.kit().trouble.unwrap().why;
    assert!(matches!(why, Why::Unfetched { .. }), "{why:?}");
}

#[test]
fn a_feed_that_was_read_before_is_asked_again_whatever_kept_it_from_being_read() {
    let world = World::following([1]);
    let read = world.now();
    for (oldest, why) in [
        (answer(500, &[], ""), Why::Status { status: 500 }),
        (
            Oldest::Refused("no computer asks".into()),
            Why::Unfetched {
                said: "no computer asks".into(),
            },
        ),
        (
            answer(200, &[], "<html><p>Moved</html>"),
            Why::NoFeed {
                said: "a web page, and it names no feed of its own in its head".into(),
            },
        ),
    ] {
        world.minutes_later(10);
        world.web(oldest);
        let trouble = world.kit().trouble.unwrap();
        assert_eq!((trouble.why, trouble.since), (why, read + 10 * MINUTE));
    }
    let kit = world.kit();
    assert_eq!((kit.read, kit.behind), (Some(read), 3));
    assert_eq!(world.behind(), [KIT]);
    world.minutes_later(10);
    world.web(page([2, 1]));
    let kit = world.kit();
    assert_eq!((kit.trouble, kit.behind, kit.came), (None, 0, 1));
    assert_eq!(world.behind(), [""; 0]);
}

#[test]
fn a_look_without_an_answer_is_taken_back_as_the_next_is_due() {
    let world = World::following([1]);
    world.minutes_later(10);
    let first = world.asked();
    assert_eq!((first.len(), world.behind().len()), (1, 0));
    world.minutes_later(10);
    let second = world.asked();
    assert_eq!((second.len(), world.taken_back()), (1, 1));
    assert_ne!(first[0].name, second[0].name);
    assert_eq!(world.kit().trouble.unwrap().why, Why::Unanswered);
    assert_eq!(world.behind(), [KIT]);
    world.web(page([1]));
    assert_eq!(world.kit().trouble, None);
}

#[test]
fn a_server_that_asks_to_wait_is_asked_then_and_a_day_later_at_the_most() {
    let world = World::following([1]);
    for (after, wait) in [("5400", 90), ("99999999", 24 * 60), ("60", 10)] {
        world.minutes_later(10);
        world.web(answer(429, &[("retry-after", after)], ""));
        let next = world.kit().next.unwrap();
        assert_eq!(next - world.now(), wait * MINUTE, "{after}");
        world.at_the_time(next - 1);
        assert_eq!(world.asked(), []);
        world.at_the_time(next);
        world.web(page([1]));
    }
}

#[test]
fn a_page_that_is_too_long_is_not_asked_for_again() {
    let world = World::following([1]);
    let long = " ".repeat(PAGE_AT_MOST + 1);
    world.minutes_later(10);
    world.web(answer(200, &[("content-encoding", "gzip")], packed(&long)));
    let kit = world.kit();
    assert_eq!((kit.trouble.unwrap().why, kit.next), (Why::TooLong, None));
    by_the_scheduler(&world, &booking_refused(&world));
    world.minutes_later(60);
    assert_eq!(world.asked(), []);
    assert_eq!(world.kit().next, None);
    assert_eq!(world.behind(), [KIT], "it does not fall silent by that");
}

#[test]
fn new_code_of_this_program_begins_a_look_it_cut_off_again() {
    let world = world();
    world.calls(follow(KIT));
    world.settles();
    world.chain.cancel_parked(PROGRAM);
    world.settles();
    assert_eq!((world.asked().len(), world.taken_back()), (1, 1));
    world.web(page([1]));
    assert_eq!(world.kit().newest, Some(1));
    assert_eq!(world.ends().len(), 1);
}

#[test]
fn a_booking_that_was_refused_is_made_anew_by_the_word_of_the_scheduler_alone() {
    let world = World::following([1]);
    let not_due = booking_refused(&world);
    world.submit(OWNER, &not_due).unwrap_err();
    world.at_the_time(START + 9 * MINUTE);
    by_the_scheduler(&world, &not_due);
    let kit = world.kit();
    assert_eq!(kit.next, Some(START + 19 * MINUTE));
    let said = "the run spent all it had".to_owned();
    assert_eq!(kit.trouble.unwrap().why, Why::BrokeOff { said });
    by_the_scheduler(&world, &not_due);
    assert_eq!(
        world.kit().next,
        Some(START + 19 * MINUTE),
        "it is told once"
    );
}

#[test]
fn whoever_sends_due_or_look_changes_nothing() {
    let world = World::following([1]);
    let row = state::FEEDS.all(&world.rows()).unwrap().remove(0).1;
    let (feed, booked) = (row.id, row.booked);
    for due in [Op::Due { feed, booked }, Op::Due { feed: 9, booked }] {
        world.submit(OTHER, &due).unwrap();
    }
    assert_eq!(state::FEEDS.get(&world.rows(), &feed).unwrap(), Some(row));
    let look = Op::Look { feed, look: 1 };
    let refused = world.submit(OTHER, &look).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}
