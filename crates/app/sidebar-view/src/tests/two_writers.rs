//! The workspace tree changed by two people at once, from the sidebar of one: his words come back to
//! him when the network refuses them or their folder goes, and he puts back nothing he left alone.
use super::*;
use crate::{MENU, NAMING};
use view::methods::{Submit, Submitted};

fn refused(code: &str) -> Submitted {
    Submitted::Refused {
        frame: [0; 32],
        until: 9,
        refusal: view::prelude::Error::new(code, "a folder says what it is for"),
    }
}

fn answers(cx: &TestAppContext, answer: Submitted) {
    cx.host()
        .handle::<Submit<Hierarchy>>(move |_| Ok(answer.clone()));
}

fn sent(cx: &TestAppContext) -> Vec<hierarchy::Op> {
    cx.host().requests::<Submit<Hierarchy>>()
}

fn says(cx: &TestAppContext, words: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(words))
}

fn standing_under(folder: u64, name: &str, parent: Option<u64>) -> Placed {
    let Placed::Folder(row) = super::folder(folder, name) else {
        unreachable!("a folder's row")
    };
    Placed::Folder(hierarchy::Folder { parent, ..row })
}

impl Tree {
    fn deletes(&self, folder: u64) {
        let another = |(_, placed): &(Parent, Placed)| !matches!(placed, Placed::Folder(row) if row.id == folder);
        self.rows.borrow_mut().retain(another);
        self.height.set(self.height.get() + 1);
    }

    fn stands(&self, folder: u64, name: &str, under: Option<u64>) {
        self.deletes(folder);
        let parent = under.map_or(Parent::Top, Parent::Folder);
        self.put(parent, standing_under(folder, name, under));
    }
}

fn two_folders() -> (TestAppContext, Rc<Tree>) {
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Top, folder(2, "ops"));
    shared(&cx, &tree);
    cx.host().stand::<Hierarchy>().moved();
    cx.host().never::<Submit<Hierarchy>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    (cx, tree)
}

fn heard(cx: &mut TestAppContext) {
    cx.host().stand::<Hierarchy>().moved();
    cx.run_until_parked();
}

fn begins(cx: &mut TestAppContext, line: &str, offer: &str) {
    right_press(cx, line);
    cx.simulate_click(&format!("{MENU}/{offer}"));
    cx.run_until_parked();
}

fn writes(cx: &mut TestAppContext, words: &str) {
    cx.simulate_input(NAMING, words);
    cx.simulate_submit(NAMING);
    cx.run_until_parked();
}

#[test]
fn a_name_or_description_left_as_it_opened_never_puts_back_what_another_changed() {
    let (mut cx, tree) = two_folders();
    begins(&mut cx, "folder-1", "rename");
    tree.stands(1, "releases", None);
    heard(&mut cx);
    assert_eq!(cx.field_text(NAMING).as_deref(), Some("tf"));
    cx.simulate_submit(NAMING);
    cx.run_until_parked();
    assert!(cx.has_text("releases"), "{:?}", cx.texts());
    begins(&mut cx, "folder-2", "describe");
    cx.simulate_submit(NAMING);
    cx.run_until_parked();
    assert_eq!(sent(&cx), []);
    begins(&mut cx, "folder-1", "rename");
    writes(&mut cx, "tf");
    let back = hierarchy::Op::RenameFolder {
        folder: 1,
        name: "tf".into(),
    };
    assert_eq!(sent(&cx), [back], "said on purpose, it is sent");
}

#[test]
fn a_new_folder_in_a_folded_one_shows_its_field_before_what_the_folder_holds_is_read() {
    let (mut cx, _tree) = two_folders();
    cx.host().never::<Asked<Hierarchy>>();
    begins(&mut cx, "folder-1", "folder");
    assert!(cx.find(NAMING).is_some(), "{:?}", cx.texts());

    let (mut cx, _tree) = two_folders();
    cx.host().refuse::<Asked<Hierarchy>>("internal", "no node");
    begins(&mut cx, "folder-1", "folder");
    assert!(cx.find(NAMING).is_some(), "{:?}", cx.texts());
    assert!(says(&cx, "no node"), "{:?}", cx.texts());
}

#[test]
fn a_refused_name_is_in_its_field_again_and_one_more_press_sends_it() {
    for (line, offer) in [("folder-1", "describe"), ("folder-1", "folder")] {
        let (mut cx, _tree) = two_folders();
        cx.simulate_click("folder-1");
        cx.run_until_parked();
        begins(&mut cx, line, offer);
        answers(&cx, refused(error::code::INVALID_INPUT));
        writes(&mut cx, "Release notes");
        let typed = cx.field_text(NAMING);
        assert_eq!(typed.as_deref(), Some("Release notes"), "{offer}");
        assert!(
            says(&cx, "a folder says what it is for"),
            "{:?}",
            cx.texts()
        );
        cx.host()
            .handle::<Submit<Hierarchy>>(|_| Ok(view::testing::applied(Vec::new())));
        cx.simulate_submit(NAMING);
        cx.run_until_parked();
        assert_eq!(sent(&cx).len(), 2, "{offer}");
        assert!(cx.find(NAMING).is_none());
        assert!(cx.find("workspace-refused").is_none());
    }
}

#[test]
fn a_name_refused_while_its_folder_is_out_of_sight_in_resources_is_said_and_opens_no_field() {
    for offer in ["rename", "describe", "folder"] {
        let (mut cx, _tree) = two_folders();
        cx.simulate_click("folder-1");
        cx.run_until_parked();
        begins(&mut cx, "folder-1", offer);
        writes(&mut cx, "Release notes");
        cx.simulate_click("mode-resources");
        cx.run_until_parked();
        answers(&cx, refused(error::code::INVALID_INPUT));
        cx.host().answer_held::<Submit<Hierarchy>>();
        cx.run_until_parked();
        cx.simulate_click("mode-workspace");
        cx.run_until_parked();
        assert!(cx.find("folder-1").is_some());
        assert!(cx.find(NAMING).is_none(), "{offer}");
        assert!(says(&cx, "You wrote: “Release notes”."), "{:?}", cx.texts());
    }
}

#[test]
fn a_refused_name_never_takes_the_field_the_person_writes_in_now() {
    let (mut cx, _tree) = two_folders();
    begins(&mut cx, "folder-1", "rename");
    writes(&mut cx, "Release notes");
    begins(&mut cx, "folder-2", "rename");
    cx.simulate_input(NAMING, "Operations");
    answers(&cx, refused(error::code::INVALID_INPUT));
    cx.host().answer_held::<Submit<Hierarchy>>();
    cx.run_until_parked();
    assert_eq!(cx.field_text(NAMING).as_deref(), Some("Operations"));
    assert!(says(&cx, "You wrote: “Release notes”."), "{:?}", cx.texts());
}

#[test]
fn a_name_nobody_can_say_was_taken_is_said_and_not_offered_again() {
    let (mut cx, _tree) = two_folders();
    cx.simulate_click("folder-1");
    cx.run_until_parked();
    begins(&mut cx, "folder-1", "folder");
    let in_doubt = Submitted::InDoubt {
        frame: [0; 32],
        until: 9,
    };
    answers(&cx, in_doubt);
    writes(&mut cx, "Release notes");
    assert!(
        cx.find(NAMING).is_none(),
        "a second press may make a second"
    );
    assert!(says(&cx, "You wrote: “Release notes”."), "{:?}", cx.texts());
}

#[test]
fn a_name_sent_for_a_folder_someone_deleted_says_so_with_the_words() {
    let (mut cx, _tree) = two_folders();
    begins(&mut cx, "folder-1", "rename");
    answers(&cx, refused(error::code::NOT_FOUND));
    writes(&mut cx, "Release notes");
    assert!(cx.find(NAMING).is_none());
    let said = "that folder was deleted. You wrote: “Release notes”.";
    assert!(says(&cx, said), "{:?}", cx.texts());
}

#[test]
fn a_folder_deleted_while_its_name_is_written_gives_the_words_back() {
    let (mut cx, tree) = two_folders();
    begins(&mut cx, "folder-1", "rename");
    cx.simulate_input(NAMING, "Release notes");
    tree.deletes(1);
    heard(&mut cx);
    assert!(cx.find(NAMING).is_none());
    let said = "That folder was deleted. You wrote: “Release notes”.";
    cx.simulate_seconds(15);
    assert!(says(&cx, said), "{:?}", cx.texts());
    cx.simulate_click("workspace-refused");
    cx.run_until_parked();
    assert!(!says(&cx, said));
}

#[test]
fn a_folder_moved_while_its_name_is_written_keeps_the_field_where_it_went() {
    let (mut cx, tree) = two_folders();
    cx.simulate_click("folder-2");
    cx.run_until_parked();
    begins(&mut cx, "folder-1", "rename");
    cx.simulate_input(NAMING, "Release notes");
    let inside = Question::Level(Parent::Folder(2));
    tree.hold(Question::Level(Parent::Folder(2)));
    tree.stands(1, "tf", Some(2));
    heard(&mut cx);
    assert!(!says(&cx, "You wrote"), "{:?}", cx.texts());
    tree.let_go(&inside);
    heard(&mut cx);
    assert_eq!(cx.field_text(NAMING).as_deref(), Some("Release notes"));
}

#[test]
fn a_folder_moved_out_of_sight_while_its_name_is_written_gives_the_words_back() {
    let (mut cx, tree) = two_folders();
    begins(&mut cx, "folder-1", "rename");
    cx.simulate_input(NAMING, "Release notes");
    tree.stands(1, "tf", Some(2));
    heard(&mut cx);
    let said = "That folder was moved. You wrote: “Release notes”.";
    assert!(says(&cx, said), "{:?}", cx.texts());
}

#[test]
fn a_folder_let_go_wears_the_name_another_gave_it_meanwhile() {
    let (mut cx, tree) = two_folders();
    cx.simulate_bounds("bounds-folder-1", (0., 40.), (200., 40.));
    cx.simulate_bounds("bounds-folder-2", (0., 80.), (200., 40.));
    let_go(&mut cx, ("folder-2", 100.), ("folder-1", 45.));
    assert!(drawn_after(&cx, "ops", "tf"));
    tree.stands(2, "operations", None);
    heard(&mut cx);
    assert!(drawn_after(&cx, "operations", "tf"), "{:?}", cx.texts());
}

#[test]
fn a_line_let_go_beside_one_that_just_left_says_to_put_it_there_again() {
    let (mut cx, _tree) = two_folders();
    answers(&cx, refused(error::code::STALE));
    cx.simulate_bounds("bounds-folder-1", (0., 40.), (200., 40.));
    cx.simulate_bounds("bounds-folder-2", (0., 80.), (200., 40.));
    let_go(&mut cx, ("folder-2", 100.), ("folder-1", 45.));
    assert!(drawn_after(&cx, "tf", "ops"), "it is back where it was");
    assert!(says(&cx, "Put it there again."), "{:?}", cx.texts());
}

#[test]
fn a_line_moved_within_a_personal_workspace_is_never_shown_to_others_by_the_move() {
    let mut cx = TestAppContext::new();
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "mine"));
    tree.put(Parent::Folder(1), standing_under(3, "drafts", Some(1)));
    tree.put(Parent::Folder(1), filed("chat/notes", Parent::Folder(1)));
    tree.kept.borrow_mut().insert(1);
    shared(&cx, &tree);
    let _node = cx.host().stand::<Hierarchy>();
    cx.host().never::<Submit<Hierarchy>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    cx.simulate_click("folder-1");
    cx.run_until_parked();
    cx.simulate_bounds("bounds-folder-3", (0., 40.), (200., 40.));
    cx.simulate_bounds("bounds-filed-chat/notes", (0., 80.), (200., 40.));
    let_go(&mut cx, ("filed-chat/notes", 100.), ("folder-3", 60.));
    let filings = vec![hierarchy::Filing {
        address: "chat/notes".to_owned(),
        parent: Parent::Folder(3),
        spot: hierarchy::Spot::Last,
    }];
    assert_eq!(sent(&cx), [hierarchy::Op::FileKept { filings }]);
}
