//! Of all the places the reader takes part in, the sidebar asks about those that go with a row on the
//! screen, as rows come and go. Each place here holds a message at 5 that somebody else wrote.
use messaging_trait::{Address, Places, Query, Resource};
use resource_trait::{Described, Label, What};
use view::methods::{ReadPlace, ReadPlaces, WatchReadPlaces};
use view::testing::StreamSender;

use super::*;

const SAID: u64 = 5;
const FACE: &str = "icons/messages-square.svg";

struct Reading {
    cx: TestAppContext,
    view: view::Entity<Sidebar>,
    openings: Openings,
    places: StreamSender<WatchReadPlaces>,
}

fn each_place_holds_a_message(cx: &TestAppContext) {
    (cx.host()).handle_or_hold::<Asked<messaging_trait::Asked>>(|query| {
        let Query::Heads {
            of: Places::Unread(read),
            ..
        } = query
        else {
            return None;
        };
        let unread = read.into_iter().filter(|(_, read)| read.timeline < SAID);
        Some(Ok(are_at(unread.map(|(at, _)| at))))
    });
}

/// A room's label is its id, that of a talk on a time the event before its first `-`. The bed `r8f2` goes
/// by an id that says nothing of its link, `roses`.
fn reading(tree: Tree) -> Reading {
    let mut cx = TestAppContext::new();
    workspace_host(&cx, &Rc::new(tree));
    desk_dots::without_origins(&cx);
    each_place_holds_a_message(&cx);
    (cx.host()).handle::<Asked<resource_trait::Asked>>(|query| match query {
        resource_trait::Query::Describe {
            what: What::Object { kind, id, .. },
        } => {
            let thing = match kind.as_str() {
                "time" => id.split('-').next().unwrap_or_default().to_owned(),
                "bed" if id == "r8f2" => "roses".to_owned(),
                _ => id.clone(),
            };
            Ok(resource_trait::Reply::Described(Some(Described {
                at: Address::of(Resource::new("", &kind, &id)),
                seq: None,
                label: Some(Label {
                    title: thing.clone(),
                    path: vec![thing],
                }),
            })))
        }
        resource_trait::Query::Describe {
            what: What::Link { tail },
        } => {
            let bed = Address::of(Resource::new("garden", "bed", "r8f2"));
            let about = (tail == ["roses"]).then_some(Described {
                at: bed,
                seq: None,
                label: None,
            });
            Ok(resource_trait::Reply::Described(about))
        }
        other => panic!("the sidebar asked a thing's program {other:?}"),
    });
    let rail = cx.host().stream::<WatchSlotRail>();
    let places = cx.host().stream::<WatchReadPlaces>();
    let (view, openings) = seated_view(&mut cx);
    rail.send(wearing(&[("chat", FACE), ("calendar", FACE)]));
    cx.run_until_parked();
    Reading {
        cx,
        view,
        openings,
        places,
    }
}

fn read(program: &str, kind: &str, id: &str, through: u64) -> ReadPlace {
    let at = Address::of(Resource::new(program, kind, id));
    ReadPlace {
        conversation: messaging_trait::link::path(&at, None).join("/"),
        read_to: through,
        since: 1,
        ..ReadPlace::default()
    }
}

impl Reading {
    fn told(&mut self, places: impl IntoIterator<Item = ReadPlace>) {
        self.places.send(ReadPlaces {
            places: places.into_iter().collect(),
        });
        self.cx.run_until_parked();
    }

    fn opens(&mut self, program: &str, item: &str) {
        self.openings.send(opened(0, program, item, item));
        self.cx.run_until_parked();
    }

    fn presses(&mut self, key: &str) {
        self.cx.simulate_click(key);
        self.cx.run_until_parked();
    }

    /// The ids of the places each question named.
    fn asked(&self) -> Vec<Vec<String>> {
        let asked = self.cx.host().requests::<Asked<messaging_trait::Asked>>();
        (asked.into_iter())
            .filter_map(|asked| match asked {
                Query::Heads {
                    of: Places::Unread(read),
                    ..
                } => Some(read.into_iter().map(|(at, _)| at.resource.id).collect()),
                _ => None,
            })
            .collect()
    }

    fn links_asked(&self) -> usize {
        let asked = self.cx.host().requests::<Asked<resource_trait::Asked>>();
        let links = asked.iter().filter(|asked| {
            matches!(
                asked,
                resource_trait::Query::Describe {
                    what: What::Link { .. }
                }
            )
        });
        links.count()
    }

    fn is_unread(&self, program: &str, item: &str) -> bool {
        (self.view).read(|sidebar| sidebar.desk.rows.is_unread(program, item))
    }
}

#[test]
fn only_the_places_under_the_rows_on_the_screen_are_asked_about_of_the_thousands_read() {
    const READ: usize = 5_000;
    let room = |at: usize| format!("room-{at}");
    let on_desk: Vec<String> = (0..30).map(|at| room(at * 100)).collect();
    let tree = Tree::default();
    tree.put(Parent::Top, filed("chat/room-4999"));
    let mut sidebar = reading(tree);
    for room in &on_desk {
        sidebar.opens("chat", room);
    }
    sidebar.told((0..READ).map(|at| read("chat", "room", &room(at), 1)));

    let with_a_row: BTreeSet<String> = on_desk.iter().cloned().chain([room(4_999)]).collect();
    let asked = sidebar.asked();
    assert_eq!(asked.iter().map(Vec::len).collect::<Vec<_>>(), [20, 11]);
    assert_eq!(
        asked.into_iter().flatten().collect::<BTreeSet<_>>(),
        with_a_row
    );
    let labels = sidebar.cx.host().requests::<Asked<resource_trait::Asked>>();
    assert_eq!(labels.len(), with_a_row.len());
    for room in &with_a_row {
        assert!(sidebar.is_unread("chat", room), "{room}");
    }
}

#[test]
fn a_folder_unfolded_asks_about_what_it_shows_and_folded_asks_no_more() {
    let tree = Tree::default();
    tree.put(Parent::Top, folder(1, "App"));
    tree.put(Parent::Folder(1), filed("chat/notes"));
    let mut sidebar = reading(tree);
    sidebar.told(["notes", "general"].map(|room| read("chat", "room", room, 1)));
    assert_eq!(sidebar.asked(), [["notes"]]);
    assert!(sidebar.is_unread("chat", "notes"));

    sidebar.presses("folder-1");
    sidebar.told([read("chat", "room", "notes", 2)]);
    assert_eq!(sidebar.asked().len(), 1);

    sidebar.presses("folder-1");
    assert_eq!(sidebar.asked(), [["notes"], ["notes"]]);
    assert!(sidebar.is_unread("chat", "notes"));
}

#[test]
fn a_row_that_comes_asks_about_its_place_and_one_taken_away_leaves_the_others_lit() {
    let mut sidebar = reading(Tree::default());
    sidebar.told(["notes", "general"].map(|room| read("chat", "room", room, 1)));
    assert!(sidebar.asked().is_empty());

    sidebar.opens("chat", "notes");
    assert_eq!(sidebar.asked(), [["notes"]]);
    sidebar.opens("chat", "general");
    assert!(sidebar.is_unread("chat", "notes"));
    assert!(sidebar.is_unread("chat", "general"));

    let before = sidebar.asked().len();
    sidebar.presses(&format!("remove-{}", open_key("chat", "general")));
    sidebar.told([read("chat", "room", "general", 2)]);
    assert_eq!(sidebar.asked().len(), before);
    assert!(sidebar.is_unread("chat", "notes"));
}

#[test]
fn a_row_wears_its_dot_until_every_talk_within_its_thing_is_read() {
    let mut sidebar = reading(Tree::default());
    sidebar.opens("calendar", "12");
    sidebar.told(["12-0-1", "12-0-2", "13-0-1"].map(|time| read("calendar", "time", time, 1)));
    assert_eq!(sidebar.asked(), [["12-0-1", "12-0-2"]]);
    assert!(sidebar.is_unread("calendar", "12"));

    sidebar.told([read("calendar", "time", "12-0-1", SAID)]);
    assert!(sidebar.is_unread("calendar", "12"));
    sidebar.told([read("calendar", "time", "12-0-2", SAID)]);
    assert!(!sidebar.is_unread("calendar", "12"));
}

#[test]
fn a_place_whose_id_says_nothing_of_its_row_is_found_by_the_link_of_the_row() {
    let mut sidebar = reading(Tree::default());
    for row in ["roses", "tulips"] {
        sidebar.opens("garden", row);
    }
    sidebar.told((0..40).map(|bed| read("garden", "bed", &format!("k{bed}"), 1)));
    assert!(sidebar.asked().is_empty());
    assert_eq!(sidebar.links_asked(), 2);

    sidebar.told([read("garden", "bed", "r8f2", 1)]);
    assert_eq!(sidebar.asked(), [["r8f2"]]);
    assert!(sidebar.is_unread("garden", "roses"));
    assert!(!sidebar.is_unread("garden", "tulips"));

    sidebar.presses(&format!("remove-{}", open_key("garden", "roses")));
    sidebar.opens("garden", "roses");
    assert_eq!(sidebar.asked(), [["r8f2"], ["r8f2"]]);
    assert!(sidebar.is_unread("garden", "roses"));
}

#[test]
fn a_desk_full_of_what_was_never_opened_asks_about_the_few_places_and_no_link() {
    let mut sidebar = reading(Tree::default());
    sidebar.opens("garden", "roses");
    for row in 0..30 {
        sidebar.opens("garden", &format!("never-opened-{row}"));
        sidebar.opens("chat", &format!("never-opened-{row}"));
    }
    sidebar.opens("chat", "notes");
    sidebar.told([read("chat", "room", "notes", 1)]);
    assert_eq!(sidebar.asked(), [["notes"]]);

    sidebar.told([read("garden", "bed", "r8f2", 1)]);
    assert_eq!(sidebar.asked()[1..], [["notes", "r8f2"]]);
    assert!(sidebar.is_unread("garden", "roses"));
    assert!(!sidebar.is_unread("garden", "never-opened-0"));
    assert_eq!(sidebar.links_asked(), 0);

    // three pages, but a label for each bed unread too: the links are fewer questions
    sidebar.told((0..40).map(|bed| read("garden", "bed", &format!("k{bed}"), 1)));
    assert_eq!(sidebar.links_asked(), 31);
    let beds = sidebar.asked().into_iter().flatten();
    assert_eq!(beds.filter(|bed| bed.starts_with('k')).count(), 0);
    assert!(sidebar.is_unread("garden", "roses"));
}

#[test]
fn a_place_named_by_its_programs_former_id_is_asked_about_once_the_new_one_is_heard() {
    const NOW: &str = "ducktape-industries/chat";
    let mut sidebar = reading(Tree::default());
    sidebar.opens(NOW, "notes");
    sidebar.told([read("chat", "room", "notes", 1)]);
    assert!(sidebar.asked().is_empty());

    let view = sidebar.view.clone();
    sidebar.cx.update(&view, |sidebar, _, cx| {
        sidebar.desk.rows.renames_heard(chat_renamed());
        cx.notify();
    });
    sidebar.cx.run_until_parked();
    assert_eq!(sidebar.asked(), [["notes"]]);
    assert!(sidebar.is_unread(NOW, "notes"));
}

#[test]
fn new_code_keeps_no_light_of_a_row_that_left() {
    let mut sidebar = reading(Tree::default());
    for room in ["notes", "general"] {
        sidebar.opens("chat", room);
    }
    let both = || ["notes", "general"].map(|room| read("chat", "room", room, 1));
    sidebar.told(both());
    let Reading { mut cx, places, .. } = sidebar;
    let state = cx.snapshot().expect("the sidebar hands its state on");
    let view = (cx.restore::<Sidebar>(&state)).expect("new code takes it");
    cx.run_until_parked();
    cx.simulate_click(&format!("remove-{}", open_key("chat", "general")));
    cx.run_until_parked();
    places.send(ReadPlaces {
        places: both().into(),
    });
    cx.run_until_parked();
    let lit = view.read(|sidebar| {
        let lit = sidebar.desk.rows.involved.iter();
        lit.map(|lit| lit.item.clone()).collect::<Vec<_>>()
    });
    assert_eq!(lit, ["notes"]);
}

#[test]
fn a_phone_asks_about_what_the_list_of_an_app_shows_once_it_is_entered() {
    let Workspace { mut cx, view, .. } = phone::phone();
    desk_dots::without_origins(&cx);
    each_place_holds_a_message(&cx);
    called(&cx, |id| Some(id.to_owned()));
    Network::of(&cx, &["chat"], &[]).lists("chat", rooms(&["listed"]));
    let places = cx.host().stream::<WatchReadPlaces>();
    phone::turned_to(&mut cx, "resources");
    places.send(ReadPlaces {
        places: ["listed", "elsewhere"]
            .map(|room| read("chat", "room", room, 1))
            .into(),
    });
    cx.run_until_parked();
    let is_unread = |room: &str| view.read(|sidebar| sidebar.desk.rows.is_unread("chat", room));
    assert!(!is_unread("listed"));
    phone::tap(&mut cx, "app-chat");
    assert!(is_unread("listed"));
    assert!(!is_unread("elsewhere"));
}
