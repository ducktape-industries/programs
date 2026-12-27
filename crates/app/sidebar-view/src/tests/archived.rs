//! An archived room in the tree: its row stands, marked, as long as something under it is still alive,
//! and goes once nothing is.
use super::names::Started;
use super::*;

const PAGE: &str = "@ducktape-industries/pages/7";
const ROOMS: [&str; 6] = ["general", "halo", "run", "jobs", "done", "closed"];
const ALL_BUT_GENERAL: [&str; 5] = ["halo", "run", "jobs", "done", "closed"];

fn put_under(tree: &Tree, room: &str, address: &str) {
    let above = Parent::Entry(format!("chat/{room}"));
    tree.put(above.clone(), filed(address, above));
}

fn rooms_at_the_top(rooms: &[&str]) -> Rc<Tree> {
    let tree = Rc::new(Tree::default());
    for room in rooms {
        tree.put(Parent::Top, filed(&format!("chat/{room}"), Parent::Top));
    }
    tree
}

fn a_page_two_rooms_deep_and_a_room_that_holds_only_a_room() -> Rc<Tree> {
    let tree = rooms_at_the_top(&["general", "halo", "jobs", "closed"]);
    put_under(&tree, "halo", "chat/run");
    put_under(&tree, "run", PAGE);
    put_under(&tree, "jobs", "chat/done");
    tree
}

fn chat_tells_what_it_is_asked(started: &mut Started, archived: &[&str]) {
    let mut told: Vec<String> = Vec::new();
    loop {
        let asked = titles_asked(&started.cx).pop();
        let rooms = asked.map(|(_, rooms)| rooms).unwrap_or_default();
        if told == rooms {
            return;
        }
        let titled: Vec<(&str, &str)> = rooms.iter().map(|room| (&**room, &**room)).collect();
        let is_asked = |room: &&str| rooms.iter().any(|asked| asked == room);
        let ended: Vec<&str> = archived.iter().copied().filter(is_asked).collect();
        started.tells(&titled, &ended);
        told = rooms;
    }
}

fn started_over(tree: &Rc<Tree>, touch: bool, archived: &[&str]) -> Started {
    let cx = TestAppContext::new();
    workspace_host(&cx, tree);
    let mut started = Started::on(cx, touch);
    started.hears_chats_notifier();
    chat_tells_what_it_is_asked(&mut started, archived);
    started
}

fn is_drawn(cx: &TestAppContext, room: &str) -> bool {
    cx.find(&format!("filed-chat/{room}")).is_some()
}

fn rooms_drawn(cx: &TestAppContext) -> Vec<&'static str> {
    (ROOMS.into_iter())
        .filter(|room| is_drawn(cx, room))
        .collect()
}

fn page_is_drawn(cx: &TestAppContext) -> bool {
    cx.find(&format!("filed-{PAGE}")).is_some()
}

fn is_marked(cx: &TestAppContext, room: &str) -> bool {
    cx.find(&format!("filed-chat/{room}-archived")).is_some()
}

fn unfold(cx: &mut TestAppContext, room: &str) {
    cx.simulate_click(&format!("filed-chat/{room}-folds"));
    cx.run_until_parked();
}

#[test]
fn an_archived_room_stands_while_a_page_is_under_it_and_goes_with_the_last_one() {
    for touch in [false, true] {
        let tree = a_page_two_rooms_deep_and_a_room_that_holds_only_a_room();
        let mut started = started_over(&tree, touch, &ALL_BUT_GENERAL);
        let cx = &mut started.cx;
        assert_eq!(
            rooms_drawn(cx),
            ["general", "halo"],
            "a room with nothing alive under it is gone"
        );
        assert!(is_marked(cx, "halo") & !is_marked(cx, "general"));
        unfold(cx, "halo");
        assert_eq!(rooms_drawn(cx), ["general", "halo", "run"]);
        assert!(!page_is_drawn(cx));
        unfold(cx, "run");
        assert!(page_is_drawn(cx), "it is found where it was filed");

        tree.refile(PAGE, Parent::Top);
        cx.host().stand::<Hierarchy>().moved();
        cx.run_until_parked();
        assert_eq!(rooms_drawn(cx), ["general"], "nothing is left under them");
        assert!(page_is_drawn(cx));
    }
}

#[test]
fn a_room_keeps_its_row_from_being_archived_until_what_it_holds_is_read() {
    for touch in [false, true] {
        let tree = rooms_at_the_top(&["halo"]);
        put_under(&tree, "halo", PAGE);
        let mut started = started_over(&tree, touch, &[]);
        assert!(is_drawn(&started.cx, "halo") & !is_marked(&started.cx, "halo"));
        started.cx.host().never::<Asked<Hierarchy>>();
        chat_tells_what_it_is_asked(&mut started, &["halo"]);
        assert!(is_drawn(&started.cx, "halo"), "what it holds is not read");
        assert!(is_marked(&started.cx, "halo"));
        chat_tells_what_it_is_asked(&mut started, &[]);
        assert!(is_drawn(&started.cx, "halo") & !is_marked(&started.cx, "halo"));
    }
}

#[test]
fn a_sidebar_that_starts_again_draws_the_archived_rooms_it_drew_last() {
    for touch in [false, true] {
        let tree = a_page_two_rooms_deep_and_a_room_that_holds_only_a_room();
        let first = started_over(&tree, touch, &ALL_BUT_GENERAL);
        let again = Started::on(on_the_same_device(&first.cx, &tree), touch);
        assert_eq!(rooms_drawn(&again.cx), ["general", "halo"]);
        assert!(is_marked(&again.cx, "halo"), "no notifier is heard yet");
    }
}

#[test]
fn an_archived_room_says_so_wears_no_dot_and_is_not_put_on_desk() {
    use view::methods::WatchSlotUnread;
    let tree = rooms_at_the_top(&["general", "halo"]);
    put_under(&tree, "halo", PAGE);
    let mut started = started_over(&tree, false, &[]);
    let centre = started.cx.host().stream::<WatchSlotUnread>();
    centre.send(unread(&[("chat", "halo", 3)]));
    started.cx.run_until_parked();
    let wears_a_dot = |cx: &TestAppContext| cx.find("unread-filed-chat/halo").is_some();
    assert!(wears_a_dot(&started.cx));

    chat_tells_what_it_is_asked(&mut started, &["halo"]);
    let cx = &mut started.cx;
    assert!(!wears_a_dot(cx));
    let described = cx.interactivity("filed-chat/halo").aria.description.clone();
    let described = described.unwrap_or_default();
    assert!(described.ends_with(", archived"), "{described}");

    for room in ["halo", "general"] {
        cx.simulate_clicks(&format!("filed-chat/{room}"), 2);
        cx.run_until_parked();
    }
    let is_on_desk = |cx: &TestAppContext, room| super::groups::is_drawn(cx, room);
    assert!(is_on_desk(cx, "general") & !is_on_desk(cx, "halo"));
    right_press(cx, "filed-chat/halo");
    assert!(cx.find("sidebar-menu/desk").is_none());
    cx.simulate_click("sidebar-menu/star");
    cx.run_until_parked();
    assert!(is_on_desk(cx, "halo"), "a star holds it there");
}

#[test]
fn an_archived_room_filed_nowhere_stands_in_resources_while_a_page_is_under_it() {
    use view::methods::{SlotFolderList, WatchSlotFolderListed, WatchSlotListed};
    let tree = Rc::new(Tree::default());
    put_under(&tree, "halo", PAGE);
    let ungrouped = ["general", "halo", "closed"].map(|room| format!("chat/{room}"));
    tree.ungrouped.borrow_mut().extend(ungrouped);
    let mut started = started_over(&tree, false, &[]);
    let cx = &mut started.cx;
    cx.host().stream::<WatchSlotRail>().send(chat_on_the_rail());
    cx.host().stream::<WatchSlotListed>().send(chat_listed());
    cx.host()
        .stream::<WatchSlotFolderListed>()
        .send(chat_listed());
    cx.run_until_parked();
    for pressed in ["mode-resources", "program-chat"] {
        cx.simulate_click(pressed);
        cx.run_until_parked();
    }
    let levels = cx.host().stream::<SlotFolderList>();
    levels.send(chat_rooms(&["general"]));
    cx.run_until_parked();
    cx.simulate_click("ungrouped-chat");
    cx.run_until_parked();
    chat_tells_what_it_is_asked(&mut started, &["halo", "closed"]);
    let cx = &mut started.cx;
    assert_eq!(rooms_drawn(cx), ["general", "halo"]);
    unfold(cx, "halo");
    assert!(page_is_drawn(cx));
}
