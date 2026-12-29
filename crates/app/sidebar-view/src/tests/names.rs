//! What a thing is called while its title is written, told late, opened again or not told yet, what
//! Workspace calls its rows as the sidebar starts, and what Desk says above its rows while a hand
//! is there.
use super::network::{Network, rooms, thing};
use super::phone::turned_to;
use super::*;
use view::methods::{SetSlotFindable, SetSlotTrails, StoreChanges, WatchSlotWindows};
use view::testing::StreamSender;

struct Named {
    cx: TestAppContext,
    openings: Openings,
    shown: StreamSender<WatchSlotWindows>,
}

impl Named {
    fn on(tree: Tree) -> Named {
        let mut cx = TestAppContext::new();
        shared(&cx, &Rc::new(tree));
        let openings = seated(&mut cx);
        let shown = cx.host().stream::<WatchSlotWindows>();
        Named {
            cx,
            openings,
            shown,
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

    /// What its row on Desk reads as on this device.
    fn on_desk(&self, program: &str, item: &str) -> String {
        let row = self.cx.find(&format!("row-{}", open_key(program, item)));
        let row = row.expect("its row on Desk");
        let label = (row.interactivity()).and_then(|row| row.aria.label.clone());
        let label = label.expect("a row is called something").to_string();
        assert!(self.cx.has_text(&label), "{:?}", self.cx.texts());
        label
    }

    /// The title its row keeps for every device of the account.
    fn kept(&self, program: &str, item: &str) -> String {
        let row = shared_row(&self.cx, &open_key(program, item));
        row.expect("its row on Desk").title
    }
}

#[test]
fn a_title_typed_in_its_pane_is_not_taken_back_to_its_first_letter_by_what_is_told_late() {
    let mut held = Named::on(Tree::default());
    let pages = Network::of(&held.cx, &["pages"], &[]);
    let tells = |held: &mut Named, title: &str| {
        pages.says("pages", vec![thing("7", title)]);
        held.cx.run_until_parked();
    };
    held.opens(opened(1, "pages", "7", "Untitled"));
    held.shows(&[(1, "pages", "7")]);
    tells(&mut held, "Untitled");
    for typed in ["T", "The har", "The harbor"] {
        held.opens(retitled(1, "pages", "7", typed));
        assert_eq!(held.on_desk("pages", "7"), typed);
    }
    assert_eq!(held.kept("pages", "7"), "Untitled", "its program's word");
    tells(&mut held, "T");
    assert_eq!(held.on_desk("pages", "7"), "The harbor");
    assert_eq!(held.kept("pages", "7"), "T");

    held.shows(&[]);
    assert_eq!(
        held.on_desk("pages", "7"),
        "The harbor",
        "nothing is told yet"
    );
    tells(&mut held, "The harbour");
    assert_eq!(
        held.on_desk("pages", "7"),
        "The harbour",
        "with its pane gone the program names it again"
    );
}

#[test]
fn a_thing_opened_again_keeps_the_name_its_program_told() {
    let mut held = Named::on(Tree::default());
    let files = Network::of(&held.cx, &["files"], &[]);
    files.says("files", vec![thing("home/dana", "Home")]);
    held.opens(opened(1, "files", "home/dana", "/home/dana"));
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
    let network = Network::of(&cx, &["pages"], &[]);
    network.says("pages", vec![thing("p4", "The harbor")]);
    cx.run_until_parked();
    for _ in 0..3 {
        apart::answers_what_is_out(&mut cx);
    }
    let row = shared_row(&cx, &open_key("pages", "p4")).expect("its row on Desk");
    assert_eq!(row.title, "The harbor");
}

#[test]
fn a_thing_nobody_named_reads_untitled_and_one_gone_unnamed_keeps_the_name_its_star_held() {
    let mut held = Named::on(Tree::default());
    let pages = Network::of(&held.cx, &["pages"], &[]);
    pages.says("pages", vec![thing("7", ""), thing("8", "Tides")]);
    held.opens(opened(1, "pages", "7", ""));
    held.opens(opened(1, "pages", "8", ""));
    assert_eq!(held.on_desk("pages", "7"), "Untitled");
    assert_eq!(held.kept("pages", "7"), "", "each device words it");
    let tides = open_key("pages", "8");
    held.cx.simulate_click(&format!("star-{tides}"));
    held.cx.run_until_parked();

    let gone = ["7", "8"].map(|page| thing(page, "").leaves_lists());
    pages.says("pages", gone.to_vec());
    held.cx.run_until_parked();
    assert_eq!(shared_row(&held.cx, &open_key("pages", "7")), None);
    assert_eq!(held.on_desk("pages", "8"), "Tides");
}

#[test]
fn a_line_nobody_named_goes_on_desk_without_the_word_this_device_draws() {
    let tree = Tree::default();
    tree.put(Parent::Top, filed("pages/7", Parent::Top));
    let mut held = Named::on(tree);
    let pages = Network::of(&held.cx, &["pages"], &[]);
    pages.says("pages", vec![thing("7", "")]);
    held.cx.run_until_parked();
    held.cx.simulate_clicks("filed-pages/7", 2);
    held.cx.run_until_parked();
    assert_eq!(held.on_desk("pages", "7"), "Untitled");
    assert_eq!(held.kept("pages", "7"), "");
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
    let mut held = Named::on(tree);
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

    let pages = Network::of(&held.cx, &["pages"], &[]);
    let harbor = thing("701", "The harbor");
    let gone = |page: &str, title: &str| thing(page, title).leaves_lists();
    let said = vec![harbor.clone(), thing("702", "Tides"), gone("703", "")];
    pages.says("pages", said);
    held.cx.run_until_parked();
    assert_eq!(drawn(&held), 2, "one that is not the reader's is not drawn");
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

    for (tides, left) in [(gone("702", "Tides"), 1), (thing("702", "Tides"), 2)] {
        pages.says("pages", vec![harbor.clone(), tides, gone("703", "")]);
        held.cx.run_until_parked();
        assert_eq!(
            drawn(&held),
            left,
            "one that is there again is listed again"
        );
    }
}

#[test]
fn search_is_offered_what_no_program_finds_by_the_name_it_goes_by_here() {
    let tree = Rc::new(Tree::default());
    for filed_there in ["chat/general", "chat/sealed", "chat/closed", "attic/7"] {
        tree.put(Parent::Top, filed(filed_there, Parent::Top));
    }
    let cx = TestAppContext::new();
    workspace_host(&cx, &tree);
    let mut cx = started(cx, false);
    let network = Network::of(&cx, &["chat"], &["attic"]);
    let said = vec![
        thing("general", "#general").found(),
        thing("sealed", "The lease"),
        thing("closed", "#closed").leaves_lists(),
    ];
    network.says("chat", said);
    network.labels("attic", &[("7", "Old lamp")]);
    cx.run_until_parked();
    let told = cx.host().requests::<SetSlotFindable>().pop();
    let rows = told.expect("what is filed is findable").rows;
    let offered: Vec<&str> = rows.iter().map(|row| &*row.title).collect();
    assert_eq!(offered, ["The lease", "Old lamp"]);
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

const FILED: [&str; 3] = ["chat/founders", "chat/closed", "chat/qa"];

fn rooms_over_a_folder() -> Rc<Tree> {
    let tree = Rc::new(Tree::default());
    for room in FILED {
        tree.put(Parent::Top, filed(room, Parent::Top));
    }
    tree.put(Parent::Top, folder(1, "launch"));
    tree
}

/// The sidebar as an app starts it, where nobody is signed in.
pub(super) fn started(mut cx: TestAppContext, touch: bool) -> TestAppContext {
    use view::methods::{HostSession, Session};
    let session = cx.host().stream::<HostSession>();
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
    cx
}

fn rooms_called(cx: &TestAppContext) -> Vec<(&'static str, String)> {
    let called = |room: &'static str| {
        let row = cx.find(&format!("filed-{room}"))?;
        let label = row.interactivity()?.aria.label.as_ref()?;
        Some((room, label.to_string()))
    };
    FILED.into_iter().filter_map(called).collect()
}

#[test]
fn a_row_stands_in_its_place_from_the_first_drawing_until_its_program_names_it() {
    for touch in [false, true] {
        let cx = TestAppContext::new();
        workspace_host(&cx, &rooms_over_a_folder());
        let mut cx = started(cx, touch);
        let unread = FILED.map(|room| (room, crate::words::READING.to_owned()));
        assert_eq!(rooms_called(&cx), unread, "its program has said nothing");
        let texts = cx.texts();
        let says_an_id = |text: &String| FILED.contains(&format!("chat/{text}").as_str());
        assert!(!texts.iter().any(says_an_id), "{texts:?}");

        let network = Network::of(&cx, &["chat"], &[]);
        network.says("chat", rooms(&["founders", "closed", "qa"]));
        cx.run_until_parked();
        let named = FILED.map(|room| (room, room.replace("chat/", "#")));
        assert_eq!(rooms_called(&cx), named);
    }
}

#[test]
fn a_sidebar_that_starts_again_draws_each_row_at_once_as_its_program_told_it_last() {
    for touch in [false, true] {
        let tree = rooms_over_a_folder();
        let cx = TestAppContext::new();
        workspace_host(&cx, &tree);
        let network = Network::of(&cx, &["chat"], &[]);
        let closed = ["closed", "qa"].map(|room| thing(room, "").leaves_lists());
        let said = [rooms(&["founders"]), closed.to_vec()].concat();
        network.says("chat", said);
        let first = started(cx, touch);
        let left = [("chat/founders", "#founders".to_owned())];
        assert_eq!(rooms_called(&first), left);

        let mut again = started(on_the_same_device(&first, &tree), touch);
        assert_eq!(rooms_called(&again), left, "before its program answers");
        let network = Network::of(&again, &["chat"], &[]);
        let told_since = [("founders", "#start"), ("closed", "#open"), ("qa", "#qa")];
        let said = told_since.map(|(room, title)| thing(room, title));
        network.says("chat", said.to_vec());
        again.run_until_parked();
        let told_since = told_since.map(|(_, title)| title.to_owned());
        let called: Vec<String> = (rooms_called(&again).into_iter())
            .map(|(_, title)| title)
            .collect();
        assert_eq!(called, told_since, "what it tells now stands");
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
    let network = Network::of(&cx, &["chat"], &[]);
    let archived = thing("qa", "#qa").leaves_lists();
    network.says("chat", vec![archived, thing("closed", "#closed")]);
    let first = started(cx, false);
    let both = [
        ("chat/closed", "#closed".to_owned()),
        ("chat/qa", "#qa".to_owned()),
    ];
    assert_eq!(rooms_called(&first), both[1..]);

    let cx = on_the_same_device(&first, &tree);
    let answering = tree.clone();
    (cx.host()).handle_or_hold::<Asked<Hierarchy>>(move |asked| match asked {
        hierarchy::Query::Holds { .. } => None,
        asked => Some(Ok(answering.answer(asked))),
    });
    let mut again = started(cx, false);
    assert!(rooms_called(&again).is_empty());
    shared(&again, &tree);
    again.host().answer_held::<Asked<Hierarchy>>();
    again.run_until_parked();
    again.simulate_click("filed-chat/qa-folds");
    again.run_until_parked();
    assert_eq!(rooms_called(&again), both, "before its program is heard");
}

#[test]
fn a_program_that_refuses_to_say_takes_back_nothing_it_said_before() {
    for touch in [false, true] {
        let tree = rooms_over_a_folder();
        let cx = TestAppContext::new();
        workspace_host(&cx, &tree);
        let network = Network::of(&cx, &["chat"], &[]);
        let closed = thing("closed", "").leaves_lists();
        network.says("chat", [rooms(&["founders", "qa"]), vec![closed]].concat());
        let first = started(cx, touch);
        let said = ["founders", "qa"].map(|room| format!("#{room}"));
        let named = |cx: &TestAppContext| -> Vec<String> {
            let called = rooms_called(cx).into_iter();
            called.map(|(_, title)| title).collect()
        };
        assert_eq!(named(&first), said);

        let cx = on_the_same_device(&first, &tree);
        let network = Network::of(&cx, &["chat"], &[]);
        network.refuses_things();
        assert_eq!(named(&started(cx, touch)), said);
    }
}

#[test]
fn a_thing_whose_program_only_refused_to_say_goes_by_its_links_label() {
    let cx = TestAppContext::new();
    workspace_host(&cx, &rooms_over_a_folder());
    let network = Network::of(&cx, &["chat"], &[]);
    network.refuses_things();
    network.labels("chat", &[("founders", "#founders"), ("qa", "#qa")]);
    network.views("Rooms", &[("closed", "Closed rooms")]);
    let labelled = [
        ("chat/founders", "#founders".to_owned()),
        ("chat/closed", "Closed rooms".to_owned()),
        ("chat/qa", "#qa".to_owned()),
    ];
    assert_eq!(rooms_called(&started(cx, false)), labelled);
}

#[test]
fn a_thing_its_program_says_nothing_of_goes_by_its_links_label_until_code_that_does_runs() {
    let cx = TestAppContext::new();
    workspace_host(&cx, &rooms_over_a_folder());
    let network = Network::of(&cx, &[], &["chat"]);
    network.labels("chat", &[("founders", "#founders"), ("qa", "#qa")]);
    network.views("Rooms", &[("closed", "Closed rooms")]);
    let mut cx = started(cx, false);
    let labelled = [
        ("chat/founders", "#founders".to_owned()),
        ("chat/closed", "Closed rooms".to_owned()),
        ("chat/qa", "#qa".to_owned()),
    ];
    assert_eq!(rooms_called(&cx), labelled);

    let network = Network::of(&cx, &["chat"], &[]);
    let gone = thing("closed", "#closed").leaves_lists();
    let said = vec![thing("founders", "#start"), gone, thing("qa", "#qa")];
    network.says("chat", said);
    cx.run_until_parked();
    let told = [
        ("chat/founders", "#start".to_owned()),
        ("chat/qa", "#qa".to_owned()),
    ];
    assert_eq!(rooms_called(&cx), told);
}

#[test]
fn a_filed_link_that_nothing_names_reads_as_its_app_and_where_in_it() {
    let cx = TestAppContext::new();
    workspace_host(&cx, &rooms_over_a_folder());
    let network = Network::of(&cx, &[], &["chat"]);
    network.labels("chat", &[("qa", "#qa")]);
    network.views("Rooms", &[("closed", "Closed rooms")]);
    let read = [
        ("chat/founders", "Rooms · founders".to_owned()),
        ("chat/closed", "Closed rooms".to_owned()),
        ("chat/qa", "#qa".to_owned()),
    ];
    assert_eq!(rooms_called(&started(cx, false)), read);
}
