//! What a thing is called while its title is written, told late, opened again or not told yet, what
//! Workspace calls its rows as the sidebar starts, and what Desk says above its rows while a hand
//! is there.
use super::phone::turned_to;
use super::*;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::labels::{Labels, LinkPreviews};
use view::methods::{
    BlobSection, Call, Endings, ListRow, NamedQuery, Sectioned, SetSlotFindable, SetSlotTrails,
    SlotEndings, SlotListed, SlotTitles, StoreChanges, Titles, WatchSlotTitled, WatchSlotWindows,
};
use view::testing::StreamSender;
use view::wire::manifest::MANIFEST_SECTION;

fn titles(rows: &[(&str, &str)]) -> Titles {
    let row = |(item, title): &(&str, &str)| ListRow {
        item: (*item).to_owned(),
        title: (*title).to_owned(),
        ..ListRow::default()
    };
    Titles {
        rows: rows.iter().map(row).collect(),
    }
}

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
        self.titles.send(titles(rows));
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

/// Workspace asks for the title before the row is there, and nothing tells it a second time.
#[test]
fn a_row_a_notice_raises_goes_by_the_title_its_program_told_before() {
    let tree = Tree::default();
    tree.put(Parent::Top, filed("pages/p4", Parent::Top));
    let (mut cx, _session) = apart::a_page_of_notices_out_over(tree);
    let titled = cx.host().stream::<WatchSlotTitled>();
    let told = cx.host().stream::<SlotTitles>();
    titled.send(SlotListed {
        programs: vec!["pages".into()],
    });
    cx.run_until_parked();
    told.send(titles(&[("p4", "The harbor")]));
    cx.run_until_parked();
    for _ in 0..3 {
        apart::answers_what_is_out(&mut cx);
    }
    let row = shared_row(&cx, &open_key("pages", "p4")).expect("its row on Desk");
    assert_eq!(row.title, "The harbor");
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

    let reads = |held: &Named| held.cx.find("held-end-Folder(1)").is_some();
    let drawn = |held: &Named| {
        let is_drawn = |page: &&str| held.cx.find(&format!("filed-pages/{page}")).is_some();
        ["701", "702", "703"].into_iter().filter(is_drawn).count()
    };
    let says_an_id = |held: &Named| {
        let mut texts = held.cx.texts().into_iter();
        texts.any(|text| text.starts_with("70"))
    };
    let within = |held: &Named| {
        let told = held.cx.host().requests::<SetSlotTrails>();
        let last = told.last().and_then(|told| told.rows.first().cloned());
        last.map(|trail| trail.within)
    };
    assert_eq!((drawn(&held), reads(&held)), (3, false));
    assert!(!says_an_id(&held), "{:?}", held.cx.texts());
    assert_eq!(within(&held), None);

    held.tells(&[("701", "The harbor"), ("702", "Tides")]);
    assert_eq!(drawn(&held), 2, "one told to have no title is not drawn");
    assert_eq!(
        within(&held),
        Some(vec!["launch".to_owned(), "The harbor".to_owned()])
    );
    let findable = held.cx.host().requests::<SetSlotFindable>();
    let ids = (findable.iter().flat_map(|told| &told.rows))
        .filter(|row| row.title.starts_with("70"))
        .count();
    assert_eq!(ids, 0, "{findable:?}");
    assert!(!says_an_id(&held), "{:?}", held.cx.texts());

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
fn what_its_own_program_is_asked_for_is_left_out_of_search_but_for_a_title_only_this_device_knows()
{
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, filed("chat/general", Parent::Top));
    tree.put(Parent::Top, filed("chat/sealed", Parent::Top));
    let cx = TestAppContext::new();
    workspace_host(&cx, &tree);
    let mut held = Started::on(cx, false);
    held.hears_chats_notifier();
    let sealed = ListRow {
        item: "sealed".into(),
        title: "The lease".into(),
        only_here: true,
    };
    let mut told = titles(&[("general", "#general")]);
    told.rows.push(sealed);
    held.titles.send(told);
    held.cx.run_until_parked();
    let findable = |held: &Started| {
        let told = held.cx.host().requests::<SetSlotFindable>().pop();
        let rows = told.expect("what is filed is findable").rows;
        rows.into_iter().map(|row| row.title).collect::<Vec<_>>()
    };
    assert_eq!(findable(&held), ["#general", "The lease"]);

    finding::network_finds(&held.cx.host(), vec![("chat", vec![Vec::new()])]);
    held.cx.run_until_parked();
    assert_eq!(findable(&held), ["The lease"]);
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

/// The sidebar as an app starts it: Workspace is read before any program's notifier is heard.
pub(super) struct Started {
    pub(super) cx: TestAppContext,
    titled: StreamSender<WatchSlotTitled>,
    titles: StreamSender<SlotTitles>,
    endings: StreamSender<SlotEndings>,
}

const FILED: [&str; 3] = ["chat/founders", "chat/closed", "chat/qa"];

fn rooms_over_a_folder() -> Rc<Tree> {
    let tree = Rc::new(Tree::default());
    for room in FILED {
        tree.put(Parent::Top, filed(room, Parent::Top));
    }
    tree.put(Parent::Top, folder(1, "launch"));
    tree
}

impl Started {
    pub(super) fn on(mut cx: TestAppContext, touch: bool) -> Started {
        use view::methods::{HostSession, Session};
        let session = cx.host().stream::<HostSession>();
        let titled = cx.host().stream::<WatchSlotTitled>();
        let titles = cx.host().stream::<SlotTitles>();
        let endings = cx.host().stream::<SlotEndings>();
        cx.open::<Sidebar>();
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
        }
        session.send(Session {
            chain_id: "testnet#0a1b2c3d".into(),
            ..Session::default()
        });
        cx.run_until_parked();
        if touch {
            turned_to(&mut cx, "workspace");
        }
        Started {
            cx,
            titled,
            titles,
            endings,
        }
    }

    pub(super) fn hears_chats_notifier(&mut self) {
        self.titled.send(SlotListed {
            programs: vec!["chat".into()],
        });
        self.cx.run_until_parked();
    }

    pub(super) fn tells(&mut self, titled: &[(&str, &str)], ended: &[&str]) {
        self.titles.send(titles(titled));
        self.endings.send(Endings {
            items: ended.iter().map(|item| (*item).to_owned()).collect(),
        });
        self.cx.run_until_parked();
    }

    fn rooms_called(&self) -> Vec<(&'static str, String)> {
        let called = |room: &'static str| {
            let row = self.cx.find(&format!("filed-{room}"))?;
            let label = row.interactivity()?.aria.label.as_ref()?;
            Some((room, label.to_string()))
        };
        FILED.into_iter().filter_map(called).collect()
    }
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Asks {
    Other(u8),
    LinkPreviews(LinkPreviews),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Answers {
    Other(u8),
    LinkPreviews(Labels),
}

/// A program that labels its links and has no notifier.
struct Labelling;

impl program::Program for Labelling {
    const NAME: &'static str = "labelling";
    type Op = super::glances::Does;
    type Query = Asks;
    type Reply = Answers;
    const TABLES: &'static [program::schema::Table] = &[];

    fn query(_: &program::QueryCtx, _: Asks) -> Result<Answers, program::Error> {
        Ok(Answers::Other(0))
    }
}

/// `chat` with no notifier, whose view is called Rooms and offers its path `closed` as a screen.
fn labels_its_links(cx: &TestAppContext, labels: &'static [(&'static str, &'static str)]) {
    cx.host().handle::<Asked<Programs>>(|query| {
        Ok(match query {
            programs::Query::Program(program) => programs::Reply::Program {
                height: 1,
                entry: Some(programs::Entry {
                    program,
                    code: BlobId::Sha256([1; 32]),
                    params: Vec::new(),
                }),
            },
            programs::Query::Roster => programs::Reply::Roster {
                height: 1,
                programs: Vec::new(),
                views: Vec::new(),
            },
            programs::Query::Renames(_) => programs::Reply::Renames(Vec::new()),
            programs::Query::Views { .. } => view::testing::no_view_alone(),
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host().handle::<BlobSection>(|asked| {
        let section = match asked.name == MANIFEST_SECTION {
            true => view::testing::manifest_naming("Rooms", &[("closed", "Closed rooms")]),
            false => abi::encode(&program::schema::interface::<Labelling>()),
        };
        Ok(Some(Sectioned {
            section: Some(section),
        }))
    });
    cx.host().handle::<NamedQuery>(move |call: Call| {
        let Ok(Asks::LinkPreviews(asked)) = abi::decode(&call.body) else {
            panic!("{} is asked for its labels alone", call.target);
        };
        let items = (asked.paths.into_iter())
            .map(|path| {
                let named = labels.iter().find(|(item, _)| path == [*item]);
                let label = named.map(|(_, label)| (*label).to_owned());
                (path, label)
            })
            .collect();
        Ok(abi::encode(&Answers::LinkPreviews(Labels {
            height: 1,
            items,
            next: None,
        })))
    });
}

#[test]
fn a_row_stands_in_its_place_from_the_first_drawing_until_its_program_names_it() {
    for touch in [false, true] {
        let cx = TestAppContext::new();
        workspace_host(&cx, &rooms_over_a_folder());
        let mut started = Started::on(cx, touch);
        let unread = FILED.map(|room| (room, crate::words::READING.to_owned()));
        assert_eq!(started.rooms_called(), unread, "no notifier is heard yet");
        started.hears_chats_notifier();
        assert_eq!(
            started.rooms_called(),
            unread,
            "it is heard, and has told nothing"
        );
        let texts = started.cx.texts();
        let says_an_id = |text: &String| FILED.contains(&format!("chat/{text}").as_str());
        assert!(!texts.iter().any(says_an_id), "{texts:?}");

        let told = [
            ("founders", "#founders"),
            ("closed", "#closed"),
            ("qa", "#qa"),
        ];
        started.tells(&told, &[]);
        let named = FILED.map(|room| (room, room.replace("chat/", "#")));
        assert_eq!(started.rooms_called(), named);
    }
}

#[test]
fn a_sidebar_that_starts_again_draws_each_row_at_once_as_its_program_told_it_last() {
    for touch in [false, true] {
        let tree = rooms_over_a_folder();
        let cx = TestAppContext::new();
        workspace_host(&cx, &tree);
        let mut first = Started::on(cx, touch);
        first.hears_chats_notifier();
        first.tells(&[("founders", "#founders")], &["closed"]);
        let left = [("chat/founders", "#founders".to_owned())];
        assert_eq!(first.rooms_called(), left);

        let mut again = Started::on(on_the_same_device(&first.cx, &tree), touch);
        assert_eq!(again.rooms_called(), left, "before any notifier is heard");
        again.hears_chats_notifier();
        assert_eq!(again.rooms_called(), left, "and while it has told nothing");
        again.tells(
            &[("founders", "#start"), ("closed", "#open"), ("qa", "#qa")],
            &[],
        );
        let told_since = [
            ("chat/founders", "#start".to_owned()),
            ("chat/closed", "#open".to_owned()),
            ("chat/qa", "#qa".to_owned()),
        ];
        assert_eq!(again.rooms_called(), told_since, "what it tells now stands");
    }
}

#[test]
fn a_name_kept_for_what_is_under_an_archived_row_outlasts_a_start_not_yet_told_what_it_holds() {
    let under = Parent::Entry("chat/qa".to_owned());
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, filed("chat/qa", Parent::Top));
    tree.put(under.clone(), filed("chat/closed", under));
    let cx = TestAppContext::new();
    workspace_host(&cx, &tree);
    let mut first = Started::on(cx, false);
    first.hears_chats_notifier();
    first.tells(&[("qa", "#qa"), ("closed", "#closed")], &["qa"]);
    let both = [
        ("chat/closed", "#closed".to_owned()),
        ("chat/qa", "#qa".to_owned()),
    ];
    assert_eq!(first.rooms_called(), both[1..]);

    let cx = on_the_same_device(&first.cx, &tree);
    let answering = tree.clone();
    (cx.host()).handle_or_hold::<Asked<Hierarchy>>(move |asked| match asked {
        hierarchy::Query::Holds { .. } => None,
        asked => Some(Ok(answering.answer(asked))),
    });
    let mut again = Started::on(cx, false);
    assert!(again.rooms_called().is_empty());
    shared(&again.cx, &tree);
    again.cx.host().answer_held::<Asked<Hierarchy>>();
    again.cx.run_until_parked();
    again.cx.simulate_click("filed-chat/qa-folds");
    again.cx.run_until_parked();
    assert_eq!(again.rooms_called(), both, "before any notifier is heard");
}

#[test]
fn a_thing_whose_program_tells_no_titles_goes_by_its_links_label_and_keeps_it() {
    let cx = TestAppContext::new();
    workspace_host(&cx, &rooms_over_a_folder());
    labels_its_links(&cx, &[("founders", "#founders"), ("qa", "#qa")]);
    let mut started = Started::on(cx, false);
    let labelled = [
        ("chat/founders", "#founders".to_owned()),
        ("chat/closed", "Closed rooms".to_owned()),
        ("chat/qa", "#qa".to_owned()),
    ];
    assert_eq!(started.rooms_called(), labelled);
    started.hears_chats_notifier();
    assert_eq!(started.rooms_called(), labelled, "until its title is told");
    started.tells(&[("founders", "#founders"), ("qa", "#qa")], &[]);
    let told = [
        ("chat/founders", "#founders".to_owned()),
        ("chat/qa", "#qa".to_owned()),
    ];
    assert_eq!(started.rooms_called(), told);
}

#[test]
fn a_filed_link_that_nothing_names_reads_as_its_app_and_where_in_it() {
    let cx = TestAppContext::new();
    workspace_host(&cx, &rooms_over_a_folder());
    labels_its_links(&cx, &[("qa", "#qa")]);
    let started = Started::on(cx, false);
    let read = [
        ("chat/founders", "Rooms · founders".to_owned()),
        ("chat/closed", "Closed rooms".to_owned()),
        ("chat/qa", "#qa".to_owned()),
    ];
    assert_eq!(started.rooms_called(), read);
}
