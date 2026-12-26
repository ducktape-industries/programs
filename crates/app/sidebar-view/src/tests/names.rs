//! What a thing is called while its title is written, told late, opened again or not told yet, and
//! what Desk says above its rows while a hand is there.
use super::*;
use view::methods::{
    Endings, ListRow, SetSlotFindable, SetSlotTrails, SlotEndings, SlotListed, SlotTitles,
    StoreChanges, Titles, WatchSlotTitled, WatchSlotWindows,
};
use view::testing::StreamSender;

struct Named {
    cx: TestAppContext,
    openings: Openings,
    shown: StreamSender<WatchSlotWindows>,
    titles: StreamSender<SlotTitles>,
    endings: StreamSender<SlotEndings>,
}

impl Named {
    fn by(program: &str, tree: Tree) -> Named {
        let mut cx = TestAppContext::new();
        let (openings, shown) = (openings(&cx), cx.host().stream::<WatchSlotWindows>());
        let titled = cx.host().stream::<WatchSlotTitled>();
        let titles = cx.host().stream::<SlotTitles>();
        let endings = cx.host().stream::<SlotEndings>();
        shared(&cx, &Rc::new(tree));
        cx.open::<Sidebar>();
        titled.send(SlotListed {
            programs: vec![program.into()],
        });
        cx.run_until_parked();
        Named {
            cx,
            openings,
            shown,
            titles,
            endings,
        }
    }

    fn opens(&mut self, showing: SlotShowing) {
        self.openings.send(showing);
        self.cx.run_until_parked();
    }

    fn shows(&mut self, panes: &[(u32, &str, &str)]) {
        self.shown.send(windows(1, 1, panes));
        self.cx.run_until_parked();
    }

    fn tells(&mut self, rows: &[(&str, &str)]) {
        let row = |(item, title): &(&str, &str)| ListRow {
            item: (*item).to_owned(),
            title: (*title).to_owned(),
        };
        self.titles.send(Titles {
            rows: rows.iter().map(row).collect(),
        });
        self.cx.run_until_parked();
    }

    fn on_desk(&self, program: &str, item: &str) -> String {
        let row = shared_row(&self.cx, &open_key(program, item)).expect("its row on Desk");
        assert!(self.cx.has_text(&row.title), "{:?}", self.cx.texts());
        row.title
    }
}

#[test]
fn a_title_typed_in_its_pane_is_not_taken_back_to_its_first_letter_by_what_is_told_late() {
    let mut held = Named::by("pages", Tree::default());
    held.opens(opened(1, "pages", "7", "Untitled"));
    held.shows(&[(1, "pages", "7")]);
    held.tells(&[("7", "Untitled")]);
    for typed in ["T", "The har", "The harbor"] {
        held.opens(retitled(1, "pages", "7", typed));
        assert_eq!(held.on_desk("pages", "7"), typed);
    }
    held.tells(&[("7", "T")]);
    assert_eq!(held.on_desk("pages", "7"), "The harbor");

    held.shows(&[]);
    held.tells(&[("7", "The harbour")]);
    assert_eq!(
        held.on_desk("pages", "7"),
        "The harbour",
        "with its pane gone the program names it again"
    );
}

#[test]
fn a_thing_opened_again_keeps_the_name_its_program_told() {
    let mut held = Named::by("files", Tree::default());
    held.opens(opened(1, "files", "home/dana", "/home/dana"));
    held.tells(&[("home/dana", "Home")]);
    assert_eq!(held.on_desk("files", "home/dana"), "Home");
    held.opens(opened(1, "files", "shared", "Shared"));
    held.opens(opened(1, "files", "home/dana", "/home/dana"));
    assert_eq!(held.on_desk("files", "home/dana"), "Home");
}

#[test]
fn an_unfolded_folder_and_a_trail_wait_for_the_names_and_never_say_an_id() {
    let tree = Tree::default();
    let harbor = Parent::Entry("pages/701".to_owned());
    tree.put(Parent::Top, folder(1, "launch"));
    for page in ["pages/701", "pages/702", "pages/703"] {
        tree.put(Parent::Folder(1), filed(page, Parent::Folder(1)));
    }
    tree.put(harbor.clone(), filed("chat/notes", harbor));
    let mut held = Named::by("pages", tree);
    held.shows(&[(1, "chat", "notes")]);
    held.cx.simulate_click("folder-1");
    held.cx.run_until_parked();

    let reads = |held: &Named| held.cx.find("held-end-Folder(1)").is_some();
    let drawn = |held: &Named| {
        let is_drawn = |page: &&str| held.cx.find(&format!("filed-pages/{page}")).is_some();
        ["701", "702", "703"].into_iter().filter(is_drawn).count()
    };
    let within = |held: &Named| {
        let told = held.cx.host().requests::<SetSlotTrails>();
        let last = told.last().and_then(|told| told.rows.first().cloned());
        last.map(|trail| trail.within)
    };
    assert_eq!((drawn(&held), reads(&held)), (0, true));
    assert_eq!(within(&held), None);

    held.tells(&[("701", "The harbor"), ("702", "Tides")]);
    assert_eq!((drawn(&held), reads(&held)), (2, false));
    assert_eq!(
        within(&held),
        Some(vec!["launch".to_owned(), "The harbor".to_owned()])
    );
    let findable = held.cx.host().requests::<SetSlotFindable>();
    let ids = (findable.iter().flat_map(|told| &told.rows))
        .filter(|row| row.title.starts_with("70"))
        .count();
    assert_eq!(ids, 0, "{findable:?}");
    assert!(!held.cx.texts().iter().any(|text| text.starts_with("70")));

    for (ended, left) in [(vec!["702".to_owned()], 1), (Vec::new(), 2)] {
        held.endings.send(Endings { items: ended });
        held.cx.run_until_parked();
        assert_eq!(
            drawn(&held),
            left,
            "one that is there again is listed again"
        );
    }
}

#[test]
fn a_note_of_desk_comes_in_once_no_hand_is_there_and_the_rows_go_along_as_it_does() {
    const NOTE: &str = "files-settings/started-again";
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
    let store_changes = cx.host().stream::<StoreChanges>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    let stands = |cx: &TestAppContext| cx.find("desk-started-again").is_some();
    let folds = |cx: &TestAppContext| {
        let motion = cx.interactivity("sidebar-notes-held").motion.clone();
        motion.is_some_and(|motion| motion.height.is_some())
    };
    cx.simulate_hover("sidebar", true);
    cx.host().keep(NOTE, &true);
    store_changes.send(NOTE.to_string());
    cx.run_until_parked();
    assert!(!stands(&cx) & folds(&cx));
    let heard = cx.heard();
    let is_told = |said: &String| said.contains("Your Desk started again");
    assert!(heard.iter().any(is_told), "{heard:?}");

    cx.simulate_click("sidebar-new");
    cx.run_until_parked();
    cx.simulate_bounds("sidebar-menu-anchor", (160., 0.), (24., 24.));
    cx.simulate_hover("sidebar", false);
    cx.run_until_parked();
    assert!(!stands(&cx), "the + menu is open over it");
    cx.simulate_click("sidebar-menu/folder");
    cx.run_until_parked();
    assert!(!stands(&cx), "a name is being written");
    cx.simulate_field_key(crate::NAMING, "escape");
    cx.run_until_parked();
    assert!(stands(&cx), "{:?}", cx.texts());

    cx.simulate_hover("sidebar", true);
    cx.run_until_parked();
    assert!(stands(&cx), "what stands stays under a hand");
    cx.simulate_click("desk-started-again-heard");
    cx.run_until_parked();
    assert!(!stands(&cx) & folds(&cx));
}
