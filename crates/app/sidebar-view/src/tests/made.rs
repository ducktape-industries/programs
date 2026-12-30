//! What is made with + here, on a computer and under a finger: the list goes to its row however far down
//! that is, and lights it once.
use view::methods::{Creatable, Creatables, Created, SlotCreate, Submit, WatchSlotCreatables};
use view::testing::Standings;
use view::wire;

use super::phone::{hold, tap, turned_to};
use super::*;

const MADE: &str = "filed-chat/new";
const FOLDER: &str = "folder-1";
const NEW: &str = "sidebar-menu/new-chat";

struct Making {
    cx: TestAppContext,
    tree: Rc<Tree>,
    node: Standings<Hierarchy>,
    openings: Openings,
    phone: bool,
}

impl Making {
    /// A folder at the top, and three pages of rooms after it.
    fn on(phone: bool) -> Self {
        let mut cx = TestAppContext::new();
        let tree = Rc::new(Tree::default());
        tree.put(Parent::Top, folder(1, "releases"));
        tree.put(Parent::Folder(1), filed("chat/first", Parent::Folder(1)));
        shared(&cx, &tree);
        cx.simulate_touch(phone);
        if phone {
            cx.simulate_resize(390., 844.);
        }
        let node = cx.host().stand::<Hierarchy>();
        let creatables = cx.host().stream::<WatchSlotCreatables>();
        let openings = openings(&cx);
        let view = cx.open::<Sidebar>();
        cx.run_until_parked();
        let fits = cx.update(&view, |_, _, cx| crate::fits(cx));
        for at in 0..3 * fits {
            tree.put(Parent::Top, filed(&format!("chat/{at}"), Parent::Top));
        }
        creatables.send(Creatables {
            rows: vec![Creatable {
                program: "chat".into(),
                label: "Chat".into(),
                said: None,
            }],
        });
        let mut making = Making {
            cx,
            tree,
            node,
            openings,
            phone,
        };
        making.creates();
        making.files();
        if phone {
            turned_to(&mut making.cx, "workspace");
        }
        making.has_moved();
        assert!(making.cx.find("filed-chat/0").is_some());
        making
    }

    fn creates(&self) {
        let tree = self.tree.clone();
        self.cx.host().handle::<SlotCreate>(move |_| {
            tree.refile("chat/new", Parent::Top);
            Ok(Created::Made("new".into()))
        });
    }

    fn files(&self) {
        let tree = self.tree.clone();
        self.cx.host().handle::<Submit<Hierarchy>>(move |op| {
            let hierarchy::Op::File { filings } = op else {
                panic!("making a room sent {op:?}");
            };
            for filing in filings {
                tree.refile(&filing.address, filing.parent);
            }
            Ok(view::testing::applied(Vec::new()))
        });
    }

    fn has_moved(&mut self) {
        self.node.moved();
        self.cx.run_until_parked();
    }

    fn press(&mut self, key: &str) {
        match self.phone {
            true => tap(&mut self.cx, key),
            false => {
                self.cx.simulate_click(key);
                self.cx.run_until_parked();
            }
        }
    }

    fn makes_a_room(&mut self) {
        self.press("sidebar-new");
        if !self.phone {
            let anchor = "sidebar-menu-anchor";
            self.cx.simulate_bounds(anchor, (160., 0.), (24., 24.));
            self.cx.run_until_parked();
        }
        self.press(NEW);
        self.has_moved();
    }

    /// The page it is made on slides over the sidebar before there is a room.
    fn makes_a_room_on_a_page_over_it(&mut self) {
        self.cx.host().never::<SlotCreate>();
        self.makes_a_room();
        self.is_drawn(false);
        self.creates();
        self.cx.host().answer_held::<SlotCreate>();
        self.has_moved();
    }

    fn makes_a_room_in_the_folder(&mut self) {
        match self.phone {
            true => hold(&mut self.cx, FOLDER),
            false => right_press(&mut self.cx, FOLDER),
        }
        self.press(NEW);
        self.has_moved();
    }

    fn opens(&mut self, item: &str) {
        self.openings.send(opened(0, "chat", item, item));
        self.cx.run_until_parked();
    }

    fn is_drawn(&mut self, drawn: bool) {
        self.cx.simulate_drawn(drawn);
        self.cx.run_until_parked();
    }

    fn is_listed(&self) -> bool {
        self.cx.find(MADE).is_some()
    }

    /// The list has come to its row, which an app does after a press only where that is selected too.
    fn is_shown(&self) -> bool {
        let is_light = |child: &wire::Node| child.key() == Some("newly-made");
        let is_lit = self.is_listed() && self.cx.node(MADE).children().iter().any(is_light);
        if is_lit {
            let aria = self.cx.interactivity(MADE).aria.clone();
            assert!(aria.active_descendant & (aria.selected == Some(true)));
        }
        is_lit
    }
}

#[test]
fn the_list_goes_to_what_was_made_pages_below_and_lights_it_until_another_thing_is_opened() {
    for phone in [false, true] {
        let mut making = Making::on(phone);
        making.makes_a_room();
        assert!(making.is_shown(), "{:?}", making.cx.texts());
        making.opens("new");
        assert!(making.is_shown(), "its own page came up beside it");
        making.opens("first");
        assert!(making.is_listed() & !making.is_shown());
    }
}

#[test]
fn what_was_made_from_resources_on_a_computer_turns_the_sidebar_to_workspace() {
    let mut making = Making::on(false);
    making.press("mode-resources");
    assert!(making.cx.find(FOLDER).is_none());
    making.makes_a_room();
    assert!(making.is_shown(), "{:?}", making.cx.texts());
}

#[test]
fn under_the_page_that_opened_over_it_the_row_waits_to_be_lit_until_the_person_is_back() {
    let mut making = Making::on(true);
    making.makes_a_room_on_a_page_over_it();
    making.opens("new");
    assert!(!making.is_shown());
    making.is_drawn(true);
    assert!(making.is_shown(), "{:?}", making.cx.texts());
    making.is_drawn(false);
    making.is_drawn(true);
    assert!(making.is_listed() & !making.is_shown(), "it was lit once");

    making.makes_a_room_on_a_page_over_it();
    making.opens("first");
    making.is_drawn(true);
    assert!(!making.is_shown(), "the person went on from it");
}

#[test]
fn what_was_made_in_a_folder_is_lit_there_once_it_was_filed_and_not_again_as_that_unfolds() {
    for phone in [false, true] {
        let mut making = Making::on(phone);
        making.press(FOLDER);
        assert!(making.cx.find("filed-chat/first").is_none(), "it is folded");
        making.cx.host().never::<Submit<Hierarchy>>();
        making.makes_a_room_in_the_folder();
        assert!(making.cx.find("filed-chat/first").is_some());
        assert!(!making.is_shown(), "it is on its way into the folder");

        making.files();
        making.cx.host().answer_held::<Submit<Hierarchy>>();
        making.has_moved();
        assert!(making.is_shown(), "{:?}", making.cx.texts());
        let level = making.cx.interactivity(MADE).aria.level;
        assert_eq!(level, Some(2), "under the folder");

        for _ in 0..2 {
            making.press(FOLDER);
        }
        assert!(making.is_listed() & !making.is_shown());
    }
}
