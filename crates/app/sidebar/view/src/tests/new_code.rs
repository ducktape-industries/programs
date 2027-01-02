//! New code that takes over from a sidebar goes on from the picture that stood: it draws the same rows,
//! marks and icons before anything is told to it, for a pointer and for a finger.
use messaging_trait::{Address, Places, Query, Resource};
use view::methods::{
    HostSession, ReadPlace, ReadPlaces, Session, WatchReadPlaces, WatchSlotUnread,
};

use super::phone::tap;
use super::*;
use crate::involved::reads::READ;

const ROOMS: [&str; 3] = ["notes", "general", "watercooler"];
const FACE: &str = "icons/messages-square.svg";
const NOTHING: &str = "Nothing on Desk yet";

fn three_rooms_on_desk(touch: bool) -> TestAppContext {
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "App"));
    tree.put(Parent::Folder(1), filed("chat/notes"));
    let mut cx = TestAppContext::new();
    workspace_host(&cx, &tree);
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    let rail = cx.host().stream::<WatchSlotRail>();
    let centre = cx.host().stream::<WatchSlotUnread>();
    let openings = seated(&mut cx);
    rail.send(wearing(&[("chat", FACE)]));
    for room in ROOMS {
        openings.send(opened(0, "chat", room, &format!("#{room}")));
    }
    centre.send(unread(&[("chat", "general", 9)]));
    cx.run_until_parked();
    cx
}

fn icons(cx: &TestAppContext) -> usize {
    format!("{:?}", cx.root()).matches(FACE).count()
}

/// Twenty-five rooms the reader takes part in, asked about in the order of their names: `notes` stands on
/// the first page, `watercooler` on the second.
fn rooms_read() -> impl Iterator<Item = String> {
    let others = (0..23).map(|at| format!("room-{at}"));
    (std::iter::once("notes".to_owned()).chain(others)).chain(["watercooler".to_owned()])
}

fn read_in(rooms: impl Iterator<Item = String>) -> ReadPlaces {
    let read = rooms.map(|room| ReadPlace {
        conversation: messaging_trait::link::path(&place(&room), None).join("/"),
        read_to: 1,
        since: 1,
        ..ReadPlace::default()
    });
    ReadPlaces {
        places: read.collect(),
    }
}

fn place(room: &str) -> Address {
    Address::of(Resource::new("chat", "room", room))
}

/// Something is unread in the rooms `unread` names, and a page that holds `waits` places has yet to be
/// answered.
fn conversations_find(cx: &TestAppContext, unread: &'static [&str], waits: Option<usize>) {
    (cx.host()).handle_or_hold::<Asked<messaging_trait::Asked>>(move |query| {
        let read = match query {
            Query::Heads {
                of: Places::Unread(read),
                ..
            } if Some(read.len()) != waits => read,
            _ => return None,
        };
        let is_unread = |at: &Address| unread.contains(&at.resource.id.as_str());
        let places = read.into_iter().map(|(at, _)| at);
        Some(Ok(are_at(places.filter(is_unread))))
    });
    called(cx, |id| Some(id.to_owned()));
}

fn has_a_dot(cx: &TestAppContext, room: &str) -> bool {
    cx.find(&format!("unread-{}", open_key("chat", room)))
        .is_some()
}

#[test]
fn new_code_draws_the_sidebar_that_stood_before_it_is_told_anything() {
    for touch in [false, true] {
        let mut cx = three_rooms_on_desk(touch);
        let (texts, faces) = (cx.texts(), icons(&cx));
        for said in ["#notes", "#general", "#watercooler"] {
            assert!(cx.has_text(said), "{said}, touch {touch}: {texts:?}");
        }
        assert_eq!(cx.has_text("App"), !touch, "a phone names the app instead");
        assert!(faces >= ROOMS.len(), "touch {touch}: {faces}");
        assert_eq!(ROOMS.map(|room| has_a_dot(&cx, room)), [false, true, false]);

        taken_over(&mut cx);
        assert_eq!(cx.texts(), texts, "touch {touch}");
        assert_eq!(icons(&cx), faces, "touch {touch}");
        assert_eq!(ROOMS.map(|room| has_a_dot(&cx, room)), [false, true, false]);
    }
}

#[test]
fn a_room_the_reader_takes_part_in_keeps_its_dot_until_its_own_page_is_read_by_new_code() {
    let mut cx = TestAppContext::new();
    workspace_host(&cx, &Rc::new(Tree::default()));
    desk_dots::without_origins(&cx);
    conversations_find(&cx, &["notes", "watercooler"], None);
    let rail = cx.host().stream::<WatchSlotRail>();
    let places = cx.host().stream::<WatchReadPlaces>();
    let openings = seated(&mut cx);
    rail.send(wearing(&[("chat", FACE)]));
    for room in ROOMS.map(str::to_owned).into_iter().chain(rooms_read()) {
        openings.send(opened(0, "chat", &room, &format!("#{room}")));
    }
    cx.run_until_parked();
    places.send(read_in(rooms_read()));
    cx.run_until_parked();
    let dots = |cx: &TestAppContext| ROOMS.map(|room| has_a_dot(cx, room));
    assert_eq!(dots(&cx), [true, false, true]);

    taken_over(&mut cx);
    assert_eq!(dots(&cx), [true, false, true], "before it is told anything");

    conversations_find(&cx, &[], Some(5));
    cx.run_until_parked();
    places.send(read_in(rooms_read()));
    cx.run_until_parked();
    assert_eq!(dots(&cx), [false, false, true], "the first page was read");
}

#[test]
fn new_code_reads_the_name_of_each_place_the_reader_takes_part_in_once() {
    const PLACES: usize = 800;
    let rooms = || (0..PLACES).map(|at| format!("room-{at}"));
    let mut cx = TestAppContext::new();
    workspace_host(&cx, &Rc::new(Tree::default()));
    desk_dots::without_origins(&cx);
    (cx.host()).handle_or_hold::<Asked<messaging_trait::Asked>>(|query| match query {
        Query::Heads {
            of: Places::Unread(read),
            ..
        } => Some(Ok(are_at(read.into_iter().map(|(at, _)| at)))),
        _ => None,
    });
    called(&cx, |id| Some(id.to_owned()));
    let rail = cx.host().stream::<WatchSlotRail>();
    let places = cx.host().stream::<WatchReadPlaces>();
    let openings = seated(&mut cx);
    rail.send(wearing(&[("chat", FACE)]));
    openings.send(opened(0, "chat", "room-799", "#room-799"));
    cx.run_until_parked();
    places.send(read_in(rooms()));
    cx.run_until_parked();
    assert!(has_a_dot(&cx, "room-799"));

    taken_over(&mut cx);
    conversations_find(&cx, &["room-799"], None);
    cx.run_until_parked();
    READ.set(0);
    places.send(read_in(rooms()));
    cx.run_until_parked();
    assert!(has_a_dot(&cx, "room-799"));
    assert_eq!(READ.get(), PLACES);
}

#[test]
fn a_desk_emptied_on_a_phone_is_still_said_to_be_empty_by_new_code() {
    let mut cx = three_rooms_on_desk(true);
    for room in ROOMS {
        tap(&mut cx, &format!("remove-{}", open_key("chat", room)));
    }
    assert!(cx.has_text(NOTHING), "{:?}", cx.texts());
    taken_over(&mut cx);
    assert!(cx.has_text(NOTHING), "{:?}", cx.texts());
}

#[test]
fn a_desk_that_rested_with_no_row_is_not_drawn_as_one_being_read_by_new_code() {
    for (touch, account) in [(false, None), (true, None), (false, Some(READER))] {
        let mut cx = TestAppContext::new();
        workspace_host(&cx, &Rc::new(Tree::default()));
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
        }
        let session = cx.host().stream::<HostSession>();
        cx.open::<Sidebar>();
        cx.run_until_parked();
        session.send(Session {
            chain_id: "testnet#0a1b2c3d".into(),
            account,
            connected: true,
            ..Session::default()
        });
        cx.run_until_parked();
        assert!(cx.find("desk-reading").is_none(), "{account:?}");
        let texts = cx.texts();
        taken_over(&mut cx);
        assert!(cx.find("desk-reading").is_none(), "{account:?}");
        assert_eq!(cx.texts(), texts, "touch {touch}, {account:?}");
    }
}
