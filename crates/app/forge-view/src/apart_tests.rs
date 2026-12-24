//! What one repository, change or page holds never shows in another, whatever is answered after the
//! reader moved on; and what only a draw knows it lacks is asked for once.
use super::*;
use crate::commit::{Pushed, Sent};
use view::methods::{CodeOpen, HostLog};

const CONFIG: &[u8] = b"src/config.rs";

fn reads(cx: &mut TestAppContext, view: &Entity<Forge>, repo: &str) {
    cx.update(view, |forge, _, cx| {
        forge.open_repo(repo.to_owned(), cx);
        forge.open_tab(RepoTab::Code, cx);
    });
    cx.run_until_parked();
    cx.update(view, |forge, _, cx| {
        forge.open_file(CONFIG.to_vec(), screen_tests::RUST_OID.to_owned(), cx);
    });
    cx.run_until_parked();
}

fn commits_to_a_new_branch(cx: &mut TestAppContext, view: &Entity<Forge>) {
    cx.simulate_click("forge-editor-edit");
    cx.run_until_parked();
    cx.simulate_click("forge-edit-commit");
    cx.run_until_parked();
    view.read(|forge| assert!(forge.open_edit().is_some_and(|edit| edit.commit.is_some())));
}

fn answered(cx: &mut TestAppContext, view: &Entity<Forge>, repo: &str, pushed: Pushed) {
    cx.update(view, |forge, _, cx| {
        let editor = forge.editors[repo].clone();
        let edit = editor.get().edits[0].key();
        let sent = Sent {
            target: b"refs/heads/edit/config-rs".to_vec(),
            browsed: b"refs/heads/main".to_vec(),
            message: "Update config.rs".to_owned(),
        };
        editor.update(cx, |editor, cx| {
            editor.committed(&edit, Ok(pushed), sent, cx);
        });
    });
    cx.run_until_parked();
}

fn is_on(cx: &TestAppContext, switch: &str) -> bool {
    cx.interactivity(switch).aria.toggled == Some(view::Toggled::True)
}

fn saved_as(query: &Query, settle: impl Fn(&mut forge::Settings)) -> Reply {
    let mut said = answer(query, "default");
    if let Reply::Repo { repo, .. } = &mut said {
        settle(&mut repo.repo.settings);
    }
    said
}

fn says(cx: &TestAppContext, said: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(said))
}

#[test]
fn each_repository_keeps_its_own_open_files_trail_and_edits() {
    let (mut cx, view) = booted("many");
    reads(&mut cx, &view, "programs");
    cx.update(&view, |forge, _, cx| {
        forge.jump(CONFIG.to_vec(), screen_tests::RUST_OID.to_owned(), 20, cx);
    });
    cx.run_until_parked();
    cx.simulate_click("forge-editor-edit");
    cx.run_until_parked();
    assert!(!disabled(&cx, "forge-editor-back"));
    assert!(cx.find("forge-edit-cancel").is_some());

    reads(&mut cx, &view, "app");
    assert!(disabled(&cx, "forge-editor-back"), "nothing to go back to");
    assert!(cx.find("forge-edit-cancel").is_none(), "nobody edits it");

    reads(&mut cx, &view, "programs");
    assert!(!disabled(&cx, "forge-editor-back"));
    assert!(cx.find("forge-edit-cancel").is_some());
}

#[test]
fn a_commit_that_lands_after_the_reader_left_opens_its_change_where_it_was_made() {
    let (mut cx, view) = booted("many");
    reads(&mut cx, &view, "programs");
    commits_to_a_new_branch(&mut cx, &view);
    reads(&mut cx, &view, "app");
    cx.host().never::<SubmitForge>();

    let landed = Pushed::Landed {
        commit: "a".repeat(40),
        blob: "b".repeat(40),
    };
    answered(&mut cx, &view, "programs", landed);

    let opened = cx.host().requests::<SubmitForge>();
    assert!(
        matches!(&opened[..], [Op::ChangeOpen { repo, .. }] if repo == "programs"),
        "{opened:?}"
    );
    let on_code = cx.interactivity("forge-tab-code").aria.selected;
    assert_eq!(on_code, Some(true), "the reader stays where they are");
    view.read(|forge| assert_eq!(forge.nav().repo.as_deref(), Some("app")));

    for (repo, waits) in [("app", false), ("programs", true)] {
        cx.update(&view, |forge, _, cx| {
            forge.open_repo(repo.to_owned(), cx);
            forge.open_tab(RepoTab::Changes, cx);
        });
        cx.run_until_parked();
        assert_eq!(says(&cx, "Opening “Update config.rs”"), waits, "{repo}");
    }
}

#[test]
fn a_commit_refused_after_the_reader_left_says_whose_it_was_and_keeps_the_edit() {
    let (mut cx, view) = booted("many");
    reads(&mut cx, &view, "programs");
    commits_to_a_new_branch(&mut cx, &view);
    reads(&mut cx, &view, "app");

    let refused = Pushed::Refused("stale info".to_owned());
    answered(&mut cx, &view, "programs", refused);
    let whose = "Committing src/config.rs in programs";
    assert!(says(&cx, whose), "{:?}", cx.texts());
    assert!(cx.find("forge-edit-cancel").is_none(), "app has no edit");

    reads(&mut cx, &view, "programs");
    view.read(|forge| assert!(forge.open_edit().is_some_and(|edit| edit.commit.is_some())));
}

#[test]
fn settings_opened_before_the_repository_is_read_show_what_forge_answers() {
    let (mut cx, view) = booted_as("default", 1);
    cx.host().never::<Ask>();
    cx.update(&view, |forge, _, cx| {
        forge.open_repo("project".to_owned(), cx);
        forge.open_tab(RepoTab::Settings, cx);
    });
    cx.run_until_parked();
    assert!(cx.find("forge-settings-force").is_none());

    let forced = |query| Ok(saved_as(&query, |settings| settings.allow_force = true));
    cx.host().handle::<Ask>(forced);
    cx.host().answer_held::<Ask>();
    cx.run_until_parked();
    assert!(is_on(&cx, "forge-settings-force"));
    assert!(!is_on(&cx, "forge-settings-delete"));
}

#[test]
fn saving_a_setting_keeps_what_someone_else_changed_since_the_form_opened() {
    let (mut cx, _view) = opened_as("default", 1);
    cx.simulate_click("forge-tab-settings");
    cx.run_until_parked();
    cx.simulate_click("forge-settings-force");
    cx.run_until_parked();
    assert!(!is_on(&cx, "forge-settings-delete"));

    let theirs = |query| Ok(saved_as(&query, |settings| settings.allow_delete = true));
    cx.host().handle::<Ask>(theirs);
    cx.host().stand::<forge::Forge>().moved();
    cx.run_until_parked();
    assert!(is_on(&cx, "forge-settings-force"), "mine");
    assert!(is_on(&cx, "forge-settings-delete"), "theirs");

    cx.simulate_click("forge-settings-save");
    cx.run_until_parked();
    let sent = cx.host().requests::<SubmitForge>();
    let keeps_both = |op: &Op| match op {
        Op::Configure { settings, .. } => settings.allow_force && settings.allow_delete,
        _ => false,
    };
    assert!(sent.iter().any(keeps_both), "{sent:?}");
}

fn the_key_holds_another_account(cx: &mut TestAppContext) {
    let next = seat(b"reviewer", Some(9));
    cx.host().stream::<HostSession>().send(next);
    cx.run_until_parked();
}

#[test]
fn what_one_account_left_saving_shows_and_says_nothing_to_the_next() {
    let (mut cx, _view) = opened_as("default", 1);
    cx.simulate_click("forge-tab-settings");
    cx.run_until_parked();
    cx.simulate_click("forge-settings-force");
    cx.host().never::<SubmitForge>();
    cx.simulate_click("forge-settings-save");
    cx.run_until_parked();
    assert!(says(&cx, crate::words::SUBMITTING), "{:?}", cx.texts());

    the_key_holds_another_account(&mut cx);
    assert!(!says(&cx, crate::words::SUBMITTING), "{:?}", cx.texts());
    assert!(!is_on(&cx, "forge-settings-force"), "what the first picked");

    cx.host()
        .refuse::<SubmitForge>("refused", "the ledger is full");
    cx.host().answer_held::<SubmitForge>();
    cx.run_until_parked();
    assert!(!says(&cx, "the ledger is full"), "{:?}", cx.texts());
}

#[test]
fn a_session_that_names_no_account_leaves_what_was_picked_and_sent() {
    let (mut cx, _view) = opened_as("default", 1);
    cx.simulate_click("forge-tab-settings");
    cx.run_until_parked();
    cx.simulate_click("forge-settings-force");
    cx.host().never::<SubmitForge>();
    cx.simulate_click("forge-settings-save");
    cx.run_until_parked();
    let unnamed = seat(b"reviewer", None);
    cx.host().stream::<HostSession>().send(unnamed);
    cx.run_until_parked();
    assert!(says(&cx, crate::words::SUBMITTING), "{:?}", cx.texts());
    assert!(is_on(&cx, "forge-settings-force"));
}

#[test]
fn a_commit_that_lands_once_another_account_is_here_opens_no_change_as_them() {
    let (mut cx, view) = booted("many");
    reads(&mut cx, &view, "programs");
    commits_to_a_new_branch(&mut cx, &view);
    the_key_holds_another_account(&mut cx);
    let landed = Pushed::Landed {
        commit: "a".repeat(40),
        blob: "b".repeat(40),
    };
    answered(&mut cx, &view, "programs", landed);
    let sent = cx.host().requests::<SubmitForge>();
    assert!(sent.is_empty(), "{sent:?}");
}

#[test]
fn a_file_the_host_refuses_to_colour_is_asked_for_once_and_reads_plain() {
    let (mut cx, view) = booted("many");
    cx.host()
        .refuse::<CodeOpen>("oversize", "the text is too long");
    reads(&mut cx, &view, "programs");
    for _ in 0..2 {
        cx.update(&view, |_, _, cx| cx.notify());
        cx.run_until_parked();
    }
    assert_eq!(cx.host().requests::<CodeOpen>().len(), 1);
    assert!(says(&cx, "impl Config {"), "{:?}", cx.texts());
    let logged = cx.host().requests::<HostLog>();
    let says_why = |line: &String| line.contains("a file's colours refused");
    assert!(logged.iter().any(says_why), "{logged:?}");
}

#[test]
fn a_link_in_a_changes_words_is_asked_for_once_by_the_page_that_draws_it() {
    type Programs = ProgramQuery<programs::Programs>;
    let (mut cx, view) = opened("default");
    cx.host().handle::<Ask>(|query| {
        let mut said = answer(&query, "default");
        if let Reply::Change { change, .. } = &mut said {
            change.body = "Follows duck://testnet-0a1b2c3d/notes/7".into();
        }
        Ok(said)
    });
    cx.host().never::<Programs>();
    let asked = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Programs>().into_iter();
        let of_notes = programs::Query::Program("notes".into());
        asked.filter(|query| *query == of_notes).count()
    };
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    assert_eq!(asked(&cx), 0);

    cx.simulate_click("forge-change-1");
    cx.run_until_parked();
    assert_eq!(asked(&cx), 1);
    for _ in 0..2 {
        cx.update(&view, |_, _, cx| cx.notify());
        cx.run_until_parked();
    }
    assert_eq!(asked(&cx), 1);
}
