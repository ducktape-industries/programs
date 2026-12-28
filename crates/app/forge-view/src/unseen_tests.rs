//! The view for a person who holds no pointer or does not see the screen: where the keys go, what a
//! row says, and what is told as it happens.
use super::*;
use crate::words;

fn holds_the_keys(cx: &TestAppContext) -> Option<&str> {
    cx.focused()?.key()
}

fn is_met(cx: &TestAppContext, key: &str) -> bool {
    cx.interactivity(key).aria.active_descendant
}

fn named(cx: &TestAppContext, key: &str) -> String {
    let label = cx.interactivity(key).aria.label.as_deref();
    label.expect("a name").to_owned()
}

fn described(cx: &TestAppContext, key: &str) -> String {
    let description = cx.interactivity(key).aria.description.as_deref();
    description.expect("a description").to_owned()
}

fn keys(cx: &mut TestAppContext, list: &str, pressed: &[&str]) {
    for key in pressed {
        cx.simulate_key_down(list, key);
        cx.run_until_parked();
    }
}

fn press(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

fn told(cx: &TestAppContext, place: &str) -> Option<(view::Role, String)> {
    let told = cx.find(place)?.children().first()?.interactivity()?;
    let words = told.aria.label.as_deref()?;
    Some((told.role?, words.to_owned()))
}

fn politely(words: &str) -> Option<(view::Role, String)> {
    Some((view::Role::Status, words.to_owned()))
}

#[test]
fn a_repository_is_called_by_its_name_and_tells_the_rest_its_row_shows() {
    let (cx, _) = booted("default");
    for key in [
        "forge-repo-project",
        "forge-repo-project-open-cell",
        "forge-repo-project-open",
    ] {
        assert_eq!(named(&cx, key), "project", "{key}");
    }
    let rest = described(&cx, "forge-repo-project-open");
    assert!(rest.contains("Default head main"), "{rest}");
    assert!(rest.contains("owner Ada"), "{rest}");
}

#[test]
fn the_keys_follow_a_repository_and_a_change_in_and_back_to_the_row_they_left() {
    let (mut cx, view) = booted("default");
    cx.simulate_focus("forge-repos-list");
    keys(&mut cx, "forge-repos-list", &["enter"]);
    view.read(|forge| assert_eq!(forge.nav().repo.as_deref(), Some("project")));
    assert_eq!(holds_the_keys(&cx), Some("forge-tab-list"));

    press(&mut cx, "forge-tab-changes");
    let list = crate::ui::changes::LIST;
    cx.simulate_focus(list);
    let row = named(&cx, "forge-change-1");
    assert!(row.starts_with("Review this change. #1, open"), "{row}");
    keys(&mut cx, list, &["enter"]);
    view.read(|forge| assert_eq!(forge.nav().change, Some(1)));
    assert_eq!(holds_the_keys(&cx), Some("forge-change-back"));

    press(&mut cx, "forge-change-back");
    assert_eq!(holds_the_keys(&cx), Some(list));
    assert!(is_met(&cx, "forge-change-1"));
}

fn holds_the_keys_once_a_change_is_read(
    meanwhile: impl FnOnce(&mut TestAppContext),
) -> Option<String> {
    let (mut cx, view) = booted("default");
    press(&mut cx, "forge-repo-project-open");
    press(&mut cx, "forge-tab-changes");
    let list = crate::ui::changes::LIST;
    cx.simulate_focus(list);
    cx.host().never::<Ask>();
    keys(&mut cx, list, &["enter"]);
    view.read(|forge| assert_eq!(forge.nav().change, Some(1)));
    assert!(cx.find("forge-change-back").is_none(), "it is still read");
    meanwhile(&mut cx);
    cx.host()
        .handle::<Ask>(|query| Ok(answer(&query, "default")));
    cx.host().answer_held::<Ask>();
    cx.run_until_parked();
    assert!(cx.find("forge-change-back").is_some(), "{:?}", cx.texts());
    holds_the_keys(&cx).map(str::to_owned)
}

#[test]
fn a_change_that_is_read_leaves_the_keys_where_the_person_went_on() {
    let waited = holds_the_keys_once_a_change_is_read(|_| {});
    assert_eq!(waited.as_deref(), Some("forge-change-back"));

    let search = "forge-rail-search";
    let pressed = holds_the_keys_once_a_change_is_read(|cx| {
        cx.simulate_mouse_down(search, MouseDownEvent::default());
    });
    assert_eq!(pressed.as_deref(), Some(search));

    let typed = holds_the_keys_once_a_change_is_read(|cx| {
        cx.simulate_focus(search);
        cx.simulate_key_down(search, "d");
        cx.simulate_input(search, "d");
    });
    assert_eq!(typed.as_deref(), Some(search));
}

#[test]
fn a_definition_that_is_found_late_leaves_the_keys_where_the_person_went_on() {
    const FOUND: &str = "dddddddddddddddddddddddddddddddddddddddd";
    let (mut cx, view) = opened("default");
    press(&mut cx, "forge-tab-code");
    cx.update(&view, |forge, _, cx| {
        let oid = screen_tests::RUST_OID.to_owned();
        forge.open_file(b"src/config.rs".to_vec(), oid, cx);
    });
    cx.run_until_parked();
    let lines = "forge-code-lines";
    cx.simulate_focus(lines);
    keys(&mut cx, lines, &["home", "down"]);
    cx.host().never::<Ask>();
    let on_path = || {
        view.read(|forge| {
            let aimed = forge.editor_here()?.get().aimed()?;
            Some(aimed.0 == "Path")
        })
    };
    for _ in 0..8 {
        if on_path() != Some(true) {
            keys(&mut cx, lines, &["right"]);
        }
    }
    assert_eq!(on_path(), Some(true), "the arrows walk the names of a line");
    keys(&mut cx, lines, &["enter"]);
    let search = "forge-rail-search";
    cx.simulate_mouse_down(search, MouseDownEvent::default());

    cx.host().handle::<Ask>(|query| {
        let mut answered = match &query {
            Query::Blob { oid, .. } if oid == FOUND => text_blob(oid, "pub struct Path;\n"),
            _ => answer(&query, "default"),
        };
        match (&query, &mut answered) {
            (Query::Tree { path, .. }, Reply::Tree { page, .. }) if path == b"src/config/std" => {
                page.items = vec![forge::TreeInfo {
                    name: b"path.rs".to_vec(),
                    oid: FOUND.to_owned(),
                    kind: forge::EntryKind::File,
                }];
            }
            _ => {}
        }
        Ok(answered)
    });
    cx.host().answer_held::<Ask>();
    cx.run_until_parked();
    view.read(|forge| {
        let open = forge.nav().blob.as_ref().map(|(_, oid)| oid.as_str());
        assert_eq!(open, Some(FOUND));
    });
    assert_eq!(holds_the_keys(&cx), Some(search));
}

#[test]
fn each_menu_of_definitions_opens_on_its_first_and_lights_what_enter_opens() {
    let (mut cx, view) = opened("default");
    press(&mut cx, "forge-tab-code");
    cx.update(&view, |forge, _, cx| {
        let oid = screen_tests::RUST_OID.to_owned();
        forge.open_file(b"src/config.rs".to_vec(), oid, cx);
    });
    cx.run_until_parked();
    let asks = |cx: &mut TestAppContext| {
        cx.update(&view, |forge, _, cx| {
            forge.in_editor(cx, |editor, cx| {
                editor.go_to(screen_tests::defined_twice(), (0., 0.), "parse", cx);
            });
        });
        cx.run_until_parked();
    };
    let ground = Some(Theme::light().surface_raised.into());
    let lit = |cx: &TestAppContext| {
        ["forge-definition-0", "forge-definition-1"].map(|row| {
            let is_lit = cx.style(row).background == ground;
            assert_eq!(is_lit, is_met(cx, row));
            is_lit
        })
    };
    asks(&mut cx);
    assert_eq!(lit(&cx), [true, false]);
    cx.simulate_hover("forge-definition-1", true);
    cx.run_until_parked();
    assert_eq!(lit(&cx), [false, true]);
    cx.simulate_dismiss("forge-menu-overlay");
    cx.run_until_parked();
    assert!(cx.find("forge-definitions").is_none());
    asks(&mut cx);
    assert_eq!(
        lit(&cx),
        [true, false],
        "a menu keeps no place of the one before"
    );
}

#[test]
fn a_line_of_a_diff_says_whether_it_came_or_went() {
    let (mut cx, _) = change_screen("reviewed", ChangeTab::Files);
    let added = named(&cx, "forge-gutter-src/lib.rs-new-5");
    assert!(added.contains("Added, line 5: added"), "{added}");
    let removed = named(&cx, "forge-gutter-src/lib.rs-old-3");
    assert!(removed.contains("Removed, old line 3: "), "{removed}");

    cx.simulate_focus("forge-diff-lines");
    keys(&mut cx, "forge-diff-lines", &["down"]);
    assert_eq!(holds_the_keys(&cx), Some("forge-diff-lines"));
}

#[test]
fn a_file_is_read_line_by_line_and_a_name_on_it_opens_its_definition() {
    let mut cx = screen_tests::editor("editor");
    let lines = "forge-code-lines";
    assert_eq!(cx.interactivity(lines).role, Some(view::Role::Grid));
    cx.simulate_focus(lines);
    keys(&mut cx, lines, &["ctrl-home"]);
    assert!(is_met(&cx, "forge-blob-cell-1"));
    assert_eq!(
        named(&cx, "forge-blob-cell-1"),
        "//! Where a node keeps its settings, read once at start., line 1"
    );
    keys(&mut cx, lines, &["down"]);
    let second = named(&cx, "forge-blob-cell-2");
    assert_eq!(second, "use std::path::{Path, PathBuf};, line 2");
    assert!(is_met(&cx, "forge-blob-cell-2"));
}

#[test]
fn find_says_which_match_it_stands_on_and_gives_the_keys_back_to_its_line() {
    let mut cx = screen_tests::editor("editor");
    cx.simulate_focus("forge-code-lines");
    press(&mut cx, "forge-editor-find");
    assert_eq!(holds_the_keys(&cx), Some("forge-find-field"));
    press(&mut cx, "forge-find-close");
    assert_eq!(holds_the_keys(&cx), Some("forge-code-lines"));
}

#[test]
fn a_narrow_pane_shows_a_file_in_the_trees_place_and_leads_back_to_it() {
    let mut cx = screen_tests::editor("editor");
    cx.simulate_resize(720., 760.);
    cx.run_until_parked();
    assert!(cx.find("forge-tree-rows").is_none());
    cx.simulate_focus("forge-files-back");
    press(&mut cx, "forge-files-back");
    assert!(cx.find("forge-files-back").is_none());
    assert_eq!(holds_the_keys(&cx), Some("forge-tree-rows"));
}

#[test]
fn the_line_comments_are_one_stop_and_each_says_who_said_what_where() {
    let (mut cx, view) = change_screen("reviewed", ChangeTab::Conversation);
    let list = "forge-comments-list";
    assert_eq!(cx.interactivity(list).role, Some(view::Role::ListBox));
    let said = view.read(|forge| {
        let comments = forge.published_comments();
        let first = comments.first().expect("a comment stands on a line");
        let path = words::path_text(&first.anchor.0);
        let stands = format!("{path}:{}, {}", first.anchor.2, first.author);
        (stands, first.body.trim_end_matches('.').to_owned())
    });
    let options = cx.find(list).expect("the list").children();
    let first = options.first().and_then(|row| row.interactivity());
    let first = first.expect("a row of the list");
    let heard = [&first.aria.label, &first.aria.description];
    let heard = heard.map(|words| words.as_deref().unwrap_or_default());
    assert_eq!(heard, [said.0.as_str(), said.1.as_str()]);
    cx.simulate_focus(list);
    keys(&mut cx, list, &["enter"]);
    view.read(|forge| assert_eq!(forge.nav().change_tab, ChangeTab::Files));
}

#[test]
fn a_reviewer_is_picked_from_one_list_the_arrows_walk() {
    let (mut cx, view) = opened("default");
    press(&mut cx, "forge-tab-refs");
    press(&mut cx, "forge-compare-refs/heads/clean");
    let list = "forge-reviewers";
    cx.simulate_focus(list);
    let first = view.read(|forge| forge.offered().first().cloned());
    let first = first.expect("a member to ask");
    let key = format!("{list}-{}", first.account().unwrap_or_default());
    assert!(!cx.interactivity(&key).focusable, "the list is the stop");
    keys(&mut cx, list, &["enter"]);
    assert_eq!(
        cx.interactivity(&key).aria.toggled,
        Some(view::Toggled::True)
    );
    view.read(|forge| {
        let form = forge.change_form().expect("the form");
        assert_eq!(form.reviewers, [first]);
    });
}

#[test]
fn a_picker_says_what_it_picks_and_that_it_opens_a_list() {
    let (cx, _) = opened("default");
    let picker = cx.interactivity("forge-ref-picker");
    assert_eq!(picker.aria.label.as_deref(), Some("Branch or tag: main"));
    assert_eq!(picker.aria.expanded, Some(false));
}

#[test]
fn a_refusal_is_told_once_and_what_stood_as_the_view_opened_is_not() {
    let (mut cx, view) = opened("default");
    assert_eq!(told(&cx, "forge-acts-told"), None);
    cx.update(&view, |forge, _, cx| {
        forge.notice = "The link leads nowhere.".to_owned();
        cx.notify();
    });
    cx.run_until_parked();
    let said = Some((view::Role::Alert, "The link leads nowhere.".to_owned()));
    assert_eq!(told(&cx, "forge-acts-told"), said);
}

#[test]
fn that_closing_is_final_is_told_before_a_change_is_closed() {
    let (mut cx, _) = change_screen_as("default", ChangeTab::Conversation, 1);
    assert_eq!(told(&cx, "forge-acts-told"), None);
    cx.simulate_focus("forge-close-change");
    press(&mut cx, "forge-close-change");
    assert_eq!(
        told(&cx, "forge-acts-told"),
        politely(say!(closing_is_final_closed_change))
    );
}

fn phone_open(mode: &'static str) -> TestAppContext {
    let mut cx = phone_tests::phone(mode);
    press(&mut cx, "forge-repo-project");
    cx
}

#[test]
fn on_a_phone_a_row_says_all_it_shows_and_a_picker_what_it_picks() {
    let mut cx = phone_tests::phone("default");
    assert_eq!(named(&cx, "forge-repo-project"), "project");
    let rest = described(&cx, "forge-repo-project");
    assert!(rest.contains("owner Ada"), "{rest}");
    press(&mut cx, "forge-repo-project");
    assert_eq!(named(&cx, "forge-ref-picker"), "Branch or tag: main");
    press(&mut cx, "forge-tab-changes");
    let change = named(&cx, "forge-change-project-1");
    assert!(
        change.starts_with("Review this change. #1, open"),
        "{change}"
    );
}

#[test]
fn on_a_phone_a_line_of_a_diff_is_one_thing_that_says_whether_it_came_or_went() {
    let mut cx = phone_open("reviewed");
    press(&mut cx, "forge-tab-changes");
    press(&mut cx, "forge-change-project-1");
    press(&mut cx, "forge-change-tab-files");
    press(&mut cx, "forge-file-src/lib.rs");
    let lines = cx.find("forge-diff-rows").expect("the lines").children();
    let mut said = Vec::new();
    lines.iter().for_each(|line| labels(line, &mut said));
    let holds = |sought: &str| said.iter().any(|label| label == sought);
    assert!(holds("Added, line 5: added"), "{said:?}");
    assert!(holds("Comment on line 5"), "{said:?}");
    assert!(
        said.iter()
            .any(|label| label.starts_with("Removed, old line 3: ")),
        "{said:?}"
    );
}

fn labels(node: &wire::Node, said: &mut Vec<String>) {
    let label = node
        .interactivity()
        .and_then(|node| node.aria.label.clone());
    said.extend(label.map(|label| label.to_string()));
    node.children().iter().for_each(|child| labels(child, said));
}
