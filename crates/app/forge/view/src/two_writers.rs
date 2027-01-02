//! Two people at one repository: what one leaves alone is never sent over the other's choice, the
//! words of an edit outlive the branch they were for, and a press someone else came before says what
//! stands.
use super::*;
use ci_tests::{BUTTON, Checks, OWNER, press, says};
use view::methods::{ChainFacts, ChainStatus};

const CLEAN: &[u8] = b"refs/heads/clean";

fn someone_deletes_clean(cx: &mut TestAppContext) {
    cx.host().handle::<Ask>(|query| {
        let mut said = answer(&query, "default");
        if let Reply::RefsNamed(refs) = &mut said {
            refs.retain(|held| held.name != CLEAN);
        }
        Ok(said)
    });
    cx.host().stand::<forge::Forge>().moved();
    cx.run_until_parked();
}

#[test]
fn saving_settings_nobody_touched_sends_nothing() {
    let (mut cx, _view) = opened_as("default", 1);
    press(&mut cx, "forge-tab-settings");
    press(&mut cx, "forge-settings-save");
    assert!(cx.host().requests::<SubmitForge>().is_empty());

    press(&mut cx, "forge-settings-force");
    press(&mut cx, "forge-settings-force");
    press(&mut cx, "forge-settings-save");
    assert!(cx.host().requests::<SubmitForge>().is_empty());
}

#[test]
fn an_edit_of_a_branch_someone_deleted_keeps_its_words_and_goes_to_a_new_branch() {
    let (mut cx, view) = opened("default");
    press(&mut cx, "forge-ref-picker");
    press(&mut cx, "forge-ref-refs/heads/clean");
    press(&mut cx, "forge-tab-code");
    cx.update(&view, |forge, _, cx| {
        let file = b"src/config.rs".to_vec();
        forge.open_file(file, screen_tests::RUST_OID.to_owned(), cx);
    });
    cx.run_until_parked();
    press(&mut cx, "forge-editor-edit");
    cx.simulate_input("forge-edit-text", "// mine");
    press(&mut cx, "forge-edit-commit");
    cx.assert_fitted_sheet("forge-commit");
    press(&mut cx, "forge-commit-to-head");
    cx.assert_fitted_sheet("forge-commit");
    cx.simulate_input("forge-commit-message", "Say it plainly");
    let words =
        |view: &Entity<Forge>| view.read(|forge| forge.open_edit().map(|edit| edit.text.text()));
    let mine = words(&view).expect("the edit is open");
    assert!(mine.contains("// mine"), "{mine}");

    someone_deletes_clean(&mut cx);
    cx.host().never::<ChainStatus>();
    cx.host().never::<ChainFacts>();
    press(&mut cx, "forge-commit-go");

    let why = "clean was deleted since this edit began: commit it to a new branch instead";
    assert!(says(&cx, why), "{:?}", cx.texts());
    assert_eq!(words(&view), Some(mine.clone()));
    assert!(cx.host().requests::<ChainStatus>().is_empty());

    cx.simulate_input("forge-commit-branch", "plainly");
    press(&mut cx, "forge-commit-go");
    assert_eq!(cx.host().requests::<ChainStatus>().len(), 1, "it is sent");
    let asked = cx.host().requests::<ChainFacts>();
    let newest = asked.iter().filter(|asked| asked.before.is_none());
    assert_eq!(newest.count(), 1, "it is dated by the newest block");
    assert_eq!(words(&view), Some(mine));
}

#[test]
fn turning_ci_on_second_says_nothing_of_a_next_push_once_the_first_started_the_checks() {
    for mut cx in Checks::off(0).on_both(OWNER) {
        cx.host()
            .handle::<Ask>(|query| Ok(answer(&query, "default")));
        cx.host().stand::<forge::Forge>().moved();

        press(&mut cx, BUTTON);

        assert!(!says(&cx, say!(ci_is_on_it_begins)), "{:?}", cx.texts());
        assert!(
            !says(&cx, say!(workflow_files_are_here_but)),
            "{:?}",
            cx.texts()
        );
    }
}
