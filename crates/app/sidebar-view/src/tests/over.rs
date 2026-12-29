//! What is over in the tree, a room archived among them: Workspace draws neither it nor anything filed
//! under it until it goes on again, and then all of it as it was left.
use super::names::started;
use super::*;
use view::methods::Submit;

const PAGE: &str = "@ducktape-industries/pages/7";
const ROOMS: [&str; 6] = ["general", "halo", "run", "jobs", "done", "closed"];
const AT_THE_TOP: [&str; 4] = ["general", "halo", "jobs", "closed"];

fn put_under(tree: &Tree, over: &str, address: &str) {
    let above = Parent::Entry(over.to_owned());
    tree.put(above.clone(), filed(address, above));
}

fn at_the_top(tree: &Tree, address: &str) {
    tree.put(Parent::Top, filed(address, Parent::Top));
}

fn a_page_two_rooms_deep_and_a_room_that_holds_only_a_room() -> Rc<Tree> {
    let tree = Rc::new(Tree::default());
    for room in ["chat/general", "chat/halo", "chat/jobs", "chat/closed"] {
        at_the_top(&tree, room);
    }
    put_under(&tree, "chat/halo", "chat/run");
    put_under(&tree, "chat/run", PAGE);
    put_under(&tree, "chat/jobs", "chat/done");
    tree
}

/// The sidebar over a tree of Chat's rooms, each of which goes on.
fn over_rooms(tree: &Rc<Tree>, touch: bool) -> (TestAppContext, Network) {
    let cx = TestAppContext::new();
    workspace_host(&cx, tree);
    let chat = Network::of(&cx, &["chat"], &[]);
    let mut cx = started(cx, touch);
    chat.says("chat", ROOMS.map(|room| thing(room, room)).to_vec());
    cx.run_until_parked();
    (cx, chat)
}

fn are_over(cx: &mut TestAppContext, tree: &Tree, rooms: &[&str]) {
    let rooms: Vec<String> = rooms.iter().map(|room| format!("chat/{room}")).collect();
    tree.ends(&rooms.iter().map(String::as_str).collect::<Vec<_>>());
    cx.host().stand::<Hierarchy>().moved();
    cx.run_until_parked();
}

fn is_drawn(cx: &TestAppContext, address: &str) -> bool {
    cx.find(&format!("filed-{address}")).is_some()
}

fn rooms_drawn(cx: &TestAppContext) -> Vec<&'static str> {
    (ROOMS.into_iter())
        .filter(|room| is_drawn(cx, &format!("chat/{room}")))
        .collect()
}

fn press_the_fold(cx: &mut TestAppContext, room: &str) {
    cx.simulate_click(&format!("filed-chat/{room}-folds"));
    cx.run_until_parked();
}

#[test]
fn a_room_that_is_over_is_gone_with_all_under_it_until_it_goes_on() {
    for touch in [false, true] {
        let tree = a_page_two_rooms_deep_and_a_room_that_holds_only_a_room();
        let (mut cx, _chat) = over_rooms(&tree, touch);
        assert_eq!(rooms_drawn(&cx), AT_THE_TOP, "each room starts folded");
        press_the_fold(&mut cx, "halo");
        press_the_fold(&mut cx, "run");
        let unfolded = ["general", "halo", "run", "jobs", "closed"];
        assert_eq!(rooms_drawn(&cx), unfolded);
        assert!(is_drawn(&cx, PAGE));

        are_over(&mut cx, &tree, &["run"]);
        assert_eq!(rooms_drawn(&cx), AT_THE_TOP);
        assert!(!is_drawn(&cx, PAGE), "it left with the room it is under");

        are_over(&mut cx, &tree, &["halo", "closed"]);
        assert_eq!(rooms_drawn(&cx), ["general", "jobs"]);
        assert!(!is_drawn(&cx, PAGE), "it is two rooms deep in what is over");

        are_over(&mut cx, &tree, &[]);
        assert_eq!(rooms_drawn(&cx), unfolded);
        assert!(is_drawn(&cx, PAGE), "it is back as it was left");
    }
}

#[test]
fn a_room_filed_nowhere_that_is_over_leaves_ungrouped() {
    let tree = Rc::new(Tree::default());
    let ungrouped = ["general", "halo", "closed"].map(|room| format!("chat/{room}"));
    tree.ungrouped.borrow_mut().extend(ungrouped);
    let (mut cx, chat) = over_rooms(&tree, false);
    chat.lists("chat", rooms(&["general"]));
    cx.host().stream::<WatchSlotRail>().send(chat_on_the_rail());
    cx.run_until_parked();
    super::phone::in_resources(&mut cx);
    super::phone::tap(&mut cx, "app-chat");
    super::phone::tap(&mut cx, "ungrouped-chat");
    assert_eq!(rooms_drawn(&cx), ["general", "halo", "closed"]);

    are_over(&mut cx, &tree, &["halo", "closed"]);
    assert_eq!(rooms_drawn(&cx), ["general"]);
}

#[test]
fn what_left_every_list_is_not_put_on_desk_and_a_star_holds_it_there() {
    let tree = a_page_two_rooms_deep_and_a_room_that_holds_only_a_room();
    let (mut cx, chat) = over_rooms(&tree, false);
    let said = [
        thing("general", "general"),
        thing("halo", "halo").leaves_lists(),
    ];
    chat.says("chat", said.to_vec());
    cx.run_until_parked();
    for room in ["halo", "general"] {
        cx.simulate_clicks(&format!("filed-chat/{room}"), 2);
        cx.run_until_parked();
    }
    let is_on_desk = |cx: &TestAppContext, room| super::groups::is_drawn(cx, room);
    assert!(is_on_desk(&cx, "general") & !is_on_desk(&cx, "halo"));
    right_press(&mut cx, "filed-chat/halo");
    assert!(cx.find("sidebar-menu/desk").is_none());
    cx.simulate_click("sidebar-menu/star");
    cx.run_until_parked();
    assert!(is_on_desk(&cx, "halo"));
}

/// Lets the first or the second of two rows go on a half of the other, and answers where it was filed.
fn filed_by_letting_go(held: &str, over: &str, below: bool) -> Option<(Parent, hierarchy::Spot)> {
    let tree = Rc::new(Tree::default());
    at_the_top(&tree, "chat/notes");
    at_the_top(&tree, "chat/plans");
    let mut cx = TestAppContext::new();
    workspace_host(&cx, &tree);
    cx.host().never::<Submit<Hierarchy>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();

    let top_of = |row: &str| if row == "filed-chat/notes" { 0. } else { 40. };
    for row in ["filed-chat/notes", "filed-chat/plans"] {
        cx.simulate_bounds(&format!("bounds-{row}"), (0., top_of(row)), (200., 40.));
    }
    let half = if below { 30. } else { 10. };
    let_go(
        &mut cx,
        (held, top_of(held) + 20.),
        (over, top_of(over) + half),
    );
    let sent = cx.host().requests::<Submit<Hierarchy>>();
    assert!(sent.len() <= 1, "{sent:?}");
    sent.into_iter().next().map(|op| match op {
        hierarchy::Op::File { filings } => {
            let filing = filings.into_iter().next().expect("one filing");
            (filing.parent, filing.spot)
        }
        other => panic!("{other:?}"),
    })
}

#[test]
fn a_row_let_go_where_it_stands_sends_nothing() {
    use hierarchy::{Child, Spot};
    let (notes, plans) = ("filed-chat/notes", "filed-chat/plans");
    let (above, below) = (false, true);
    assert_eq!(filed_by_letting_go(plans, notes, below), None);
    assert_eq!(filed_by_letting_go(notes, plans, above), None);
    let before_it = Spot::Before(Child::Entry("chat/notes".to_owned()));
    let filed = filed_by_letting_go(plans, notes, above);
    assert_eq!(filed, Some((Parent::Top, before_it)));
}
