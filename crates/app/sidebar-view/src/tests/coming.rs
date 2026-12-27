//! A Desk row that comes on a device that showed it before: it names its folder from its first
//! drawing, and no name after it moves aside.
use view::methods::{HostSession, Session};

use super::*;

fn names_its_folder(cx: &TestAppContext, room: &str) -> bool {
    let place = cx.find(&format!("place-{}", open_key("chat", room)));
    place.is_some_and(|place| format!("{place:?}").contains("App /"))
}

fn seated(cx: &mut TestAppContext) -> Openings {
    let session = cx.host().stream::<HostSession>();
    let openings = openings(cx);
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(READER),
        ..Session::default()
    });
    cx.run_until_parked();
    openings
}

#[test]
fn a_row_names_the_folder_this_device_knew_it_in_until_the_hierarchy_says() {
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "App"));
    tree.put(Parent::Folder(1), filed("chat/notes", Parent::Folder(1)));
    let mut first = TestAppContext::new();
    workspace_host(&first, &tree);
    let openings = seated(&mut first);
    openings.send(opened(0, "chat", "notes", "#notes"));
    openings.send(opened(0, "chat", "general", "#general"));
    first.run_until_parked();
    let named = |cx: &TestAppContext| ["notes", "general"].map(|room| names_its_folder(cx, room));
    assert_eq!(named(&first), [true, false]);

    let mut again = on_the_same_device(&first, &tree);
    again.host().never::<Asked<Hierarchy>>();
    seated(&mut again);
    let row = format!("row-{}", open_key("chat", "general"));
    assert!(again.find(&row).is_some(), "{:?}", again.texts());
    assert_eq!(named(&again), [true, false]);

    tree.refile("chat/notes", Parent::Top);
    let mut moved = on_the_same_device(&first, &tree);
    seated(&mut moved);
    assert_eq!(named(&moved), [false, false], "it is in no folder now");
}
