//! New code that takes over from a sidebar goes on from the picture that stood: it draws the same rows,
//! marks and icons before anything is told to it, for a pointer and for a finger.
use view::methods::{HostSession, Session, WatchSlotUnread};

use super::phone::tap;
use super::*;

const ROOMS: [&str; 3] = ["notes", "general", "everyone"];
const FACE: &str = "icons/messages-square.svg";
const NOTHING: &str = "Nothing on Desk yet";

fn three_rooms_on_desk(touch: bool) -> TestAppContext {
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "App"));
    tree.put(Parent::Folder(1), filed("chat/notes", Parent::Folder(1)));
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

fn has_a_dot(cx: &TestAppContext, room: &str) -> bool {
    cx.find(&format!("unread-{}", open_key("chat", room)))
        .is_some()
}

#[test]
fn new_code_draws_the_sidebar_that_stood_before_it_is_told_anything() {
    for touch in [false, true] {
        let mut cx = three_rooms_on_desk(touch);
        let (texts, faces) = (cx.texts(), icons(&cx));
        for said in ["#notes", "#general", "#everyone"] {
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
