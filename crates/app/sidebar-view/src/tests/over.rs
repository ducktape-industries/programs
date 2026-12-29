//! What is over in the tree, a room archived among them: Workspace draws none of it, and what still goes
//! on under it in its place, where a row let go beside it lands as it is drawn.
use super::names::started;
use super::*;
use view::methods::Submit;

const PAGE: &str = "@ducktape-industries/pages/7";
const ROOMS: [&str; 6] = ["general", "halo", "run", "jobs", "done", "closed"];
const AT_THE_TOP: [&str; 4] = ["general", "halo", "jobs", "closed"];
const ALL_BUT_GENERAL: [&str; 5] = ["halo", "run", "jobs", "done", "closed"];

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
fn a_room_that_is_over_is_gone_and_the_page_under_it_stands_in_its_place_until_it_goes_on() {
    for touch in [false, true] {
        let tree = a_page_two_rooms_deep_and_a_room_that_holds_only_a_room();
        let (mut cx, _chat) = over_rooms(&tree, touch);
        assert_eq!(rooms_drawn(&cx), AT_THE_TOP, "each room starts folded");
        assert!(!is_drawn(&cx, PAGE));

        are_over(&mut cx, &tree, &ALL_BUT_GENERAL);
        assert_eq!(rooms_drawn(&cx), ["general"]);
        assert!(is_drawn(&cx, PAGE), "it is found with nothing unfolded");

        are_over(&mut cx, &tree, &[]);
        assert_eq!(rooms_drawn(&cx), AT_THE_TOP);
        assert!(!is_drawn(&cx, PAGE), "it is where it was filed");
    }
}

#[test]
fn a_page_seen_under_an_unfolded_room_is_still_seen_as_that_room_is_over() {
    for touch in [false, true] {
        let tree = Rc::new(Tree::default());
        at_the_top(&tree, "chat/run");
        put_under(&tree, "chat/run", "chat/halo");
        put_under(&tree, "chat/halo", PAGE);
        let (mut cx, _chat) = over_rooms(&tree, touch);
        press_the_fold(&mut cx, "run");
        press_the_fold(&mut cx, "halo");
        assert!(is_drawn(&cx, PAGE));

        are_over(&mut cx, &tree, &["halo"]);
        assert_eq!(rooms_drawn(&cx), ["run"]);
        assert!(is_drawn(&cx, PAGE), "it stands right under the other");
        are_over(&mut cx, &tree, &["halo", "run"]);
        assert!(is_drawn(&cx, PAGE), "and at the top as that is over too");
    }
}

#[test]
fn a_room_filed_nowhere_that_is_over_leaves_ungrouped_and_the_page_under_it_stands_there() {
    let tree = Rc::new(Tree::default());
    put_under(&tree, "chat/halo", PAGE);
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
    assert!(is_drawn(&cx, PAGE));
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

const ALONE: &str = "@ducktape-industries/pages/1";
const FIRST_OF_TWO: &str = "@ducktape-industries/pages/2";
const LAST_OF_TWO: &str = "@ducktape-industries/pages/3";
const AT_THE_END: &str = "@ducktape-industries/pages/4";

/// Lets a row go on the top or the bottom half of another, in a tree that draws the first page, the notes,
/// two pages of one room, a folder and the last page, and answers where it was filed.
fn filed_by_letting_go(held: &str, over: &str, below: bool) -> Option<(Parent, hierarchy::Spot)> {
    let tree = Rc::new(Tree::default());
    at_the_top(&tree, "chat/closed");
    put_under(&tree, "chat/closed", ALONE);
    at_the_top(&tree, "chat/notes");
    at_the_top(&tree, "chat/halo");
    put_under(&tree, "chat/halo", FIRST_OF_TWO);
    put_under(&tree, "chat/halo", LAST_OF_TWO);
    tree.put(Parent::Top, folder(1, "tf"));
    at_the_top(&tree, "chat/done");
    put_under(&tree, "chat/done", AT_THE_END);
    tree.ends(&["chat/closed", "chat/halo", "chat/done"]);
    let mut cx = TestAppContext::new();
    workspace_host(&cx, &tree);
    cx.host().never::<Submit<Hierarchy>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();

    let pages = [ALONE, FIRST_OF_TWO, LAST_OF_TWO, AT_THE_END].map(|page| format!("filed-{page}"));
    let [alone, first_of_two, last_of_two, at_the_end] = pages;
    let notes = "filed-chat/notes".to_owned();
    let tf = "folder-1".to_owned();
    let rows = [alone, notes, first_of_two, last_of_two, tf, at_the_end];
    let top_of = |row: &str| {
        let at = rows.iter().position(|drawn| drawn == row);
        40. * at.expect("a row of the tree") as f32
    };
    for row in &rows {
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
        hierarchy::Op::MoveFolder { parent, spot, .. } => {
            (parent.map_or(Parent::Top, Parent::Folder), spot)
        }
        other => panic!("{other:?}"),
    })
}

#[test]
fn a_row_let_go_beside_what_stands_for_a_room_that_is_over_is_filed_where_it_is_drawn() {
    use hierarchy::{Child, Spot};
    let row = |address: &str| format!("filed-{address}");
    let page = |address: &str| Child::Entry(address.to_owned());
    let notes = Child::Entry("chat/notes".to_owned());
    let (above, below) = (false, true);
    let cases = [
        (
            row("chat/notes"),
            ALONE,
            above,
            Some((Parent::Top, Spot::First)),
        ),
        (
            row("chat/notes"),
            AT_THE_END,
            below,
            Some((Parent::Top, Spot::Last)),
        ),
        (
            row("chat/notes"),
            LAST_OF_TWO,
            below,
            Some((Parent::Top, Spot::Before(Child::Folder(1)))),
        ),
        (
            row("chat/notes"),
            FIRST_OF_TWO,
            below,
            Some((
                Parent::Entry("chat/halo".to_owned()),
                Spot::After(page(FIRST_OF_TWO)),
            )),
        ),
        (
            row(LAST_OF_TWO),
            ALONE,
            below,
            Some((Parent::Top, Spot::Before(notes.clone()))),
        ),
        (
            "folder-1".to_owned(),
            FIRST_OF_TWO,
            above,
            Some((Parent::Top, Spot::After(notes))),
        ),
        ("folder-1".to_owned(), FIRST_OF_TWO, below, None),
        (row("chat/notes"), FIRST_OF_TWO, above, None),
        (row(FIRST_OF_TWO), LAST_OF_TWO, above, None),
    ];
    for (held, over, half, filed) in cases {
        let by_letting_go = filed_by_letting_go(&held, &row(over), half);
        assert_eq!(
            by_letting_go, filed,
            "{held} on {over}, below its middle: {half}"
        );
    }
}
