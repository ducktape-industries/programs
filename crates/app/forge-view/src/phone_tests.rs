//! Forge under a finger (`ui::phone`): each phone screen in the states the
//! Expo app draws it (full, empty, being read, refused) and each of its
//! actions; the width sweep at 360, 390 and 430 (SPEC §8.1d-1); and the
//! desktop kept under a pointer at every width.
use super::*;
use view::testing;

pub(super) fn phone(mode: &'static str) -> TestAppContext {
    let mut cx = TestAppContext::new();
    configure(&mut cx, mode);
    seat_phone(cx)
}

fn phone_answered(
    answer: impl Fn(&Query) -> Result<Reply, view::host::Error> + 'static,
) -> TestAppContext {
    let mut cx = TestAppContext::new();
    configure(&mut cx, "default");
    cx.host().handle::<Ask>(move |query| answer(&query));
    seat_phone(cx)
}

pub(super) fn phone_with(account: u64, hosted: impl FnOnce(&mut TestAppContext)) -> TestAppContext {
    let mut cx = TestAppContext::new();
    hosted(&mut cx);
    seat_view(cx, Some(account)).0
}

fn seat_phone(cx: TestAppContext) -> TestAppContext {
    seat_view(cx, Some(1)).0
}

fn phone_view(mode: &'static str) -> (TestAppContext, Entity<Forge>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx, mode);
    seat_view(cx, Some(1))
}

fn seat_view(mut cx: TestAppContext, account: Option<u64>) -> (TestAppContext, Entity<Forge>) {
    let props = cx.host().stream::<HostSession>();
    let view = cx.open::<Forge>();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    props.send(seat(b"owner", account));
    cx.run_until_parked();
    (cx, view)
}

pub(super) fn refuse_writes(cx: &mut TestAppContext) {
    cx.host().handle::<SubmitForge>(|_| {
        Ok(view::methods::Submitted::Refused {
            frame: [0; 32],
            until: 0,
            refusal: refusal("refused-stale"),
        })
    });
}

fn shown_settings(view: &Entity<Forge>) -> forge::Settings {
    view.read(|forge| forge.repo().map(|(info, _)| info.repo.settings.clone()))
        .expect("the repository is read")
}

fn settings_edit(
    head: Option<&[u8]>,
    allow_force: Option<bool>,
    allow_delete: Option<bool>,
) -> forge::Op {
    forge::Op::SettingsEdit {
        repo: "project".into(),
        head: head.map(<[u8]>::to_vec),
        allow_force,
        allow_delete,
    }
}

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

pub(super) fn repository(mode: &'static str) -> TestAppContext {
    let mut cx = phone(mode);
    press(&mut cx, "forge-repo-project");
    cx
}

pub(super) fn change(mode: &'static str) -> TestAppContext {
    change_of(repository(mode))
}

pub(super) fn change_as(account: u64) -> TestAppContext {
    let mut cx = phone_with(account, |cx| configure(cx, "default"));
    press(&mut cx, "forge-repo-project");
    change_of(cx)
}

fn change_of(mut cx: TestAppContext) -> TestAppContext {
    press(&mut cx, "forge-tab-changes");
    press(&mut cx, "forge-change-project-1");
    cx
}

fn file(mode: &'static str) -> TestAppContext {
    let mut cx = change(mode);
    press(&mut cx, "forge-change-tab-files");
    press(&mut cx, "forge-file-src/lib.rs");
    cx
}

fn submitted(cx: &TestAppContext) -> Vec<forge::Op> {
    cx.host().requests::<SubmitForge>()
}

#[test]
fn the_root_lists_what_needs_my_judgment_then_every_repository() {
    let cx = phone("default");
    assert!(cx.find("forge-page-repos").is_some());
    assert_eq!(
        cx.back_handler(),
        None,
        "the root has nothing to go back to"
    );
    assert!(cx.has_text("Forge"));
    assert!(cx.has_text("testnet · Ada"), "{:?}", cx.texts());
    assert!(cx.has_text("Needs my judgment"));
    assert!(cx.find("forge-judgment-list").is_some());
    assert!(cx.has_text("Repositories"));
    assert!(cx.find("forge-repo-project").is_some());
}

#[test]
fn a_network_without_repositories_says_how_one_begins() {
    let cx = phone("empty");
    assert!(cx.has_text("No repositories yet"));
    assert!(cx.has_text("Create one with New repository, then push to it."));
}

#[test]
fn a_filter_that_keeps_no_repository_says_nothing_matches() {
    let mut cx = phone("default");
    cx.simulate_input("forge-repos-search", "nothing-by-this-name");
    cx.run_until_parked();
    assert!(cx.has_text("Nothing matches"));
    assert!(cx.find("forge-repo-project").is_none());
}

#[test]
fn the_repositories_say_so_while_they_are_read() {
    let mut cx = TestAppContext::new();
    configure(&mut cx, "default");
    cx.host().never::<Ask>();
    let cx = seat_phone(cx);
    assert!(cx.is_reading("Reading the repositories"));
}

#[test]
fn a_refused_repository_list_says_why_and_retries() {
    let mut cx = phone_answered(|_| Err(refusal("refused-object-not-held")));
    let sentence = "object ffffffffffffffffffffffffffffffffffffffff is not held by this node";
    assert!(cx.has_text(sentence), "{:?}", cx.texts());
    let asked = cx.host().requests::<Ask>().len();
    press(&mut cx, "forge-repos-list-retry");
    assert!(
        cx.host().requests::<Ask>().len() > asked,
        "Retry asks again"
    );
}

#[test]
fn new_repository_opens_a_sheet_that_refuses_a_bad_name_then_creates() {
    let mut cx = phone("default");
    press(&mut cx, "forge-new-repo");
    cx.assert_fitted_sheet("forge-new-repo-sheet");
    assert!(
        cx.find("forge-new-repo-head").is_some(),
        "the sheet's head is drawn over its form"
    );
    assert!(cx.back_handler().is_some(), "Back closes the sheet");
    press(&mut cx, "forge-new-repo-create");
    assert!(cx.has_text("Give the repository a name."));
    cx.assert_fitted_sheet("forge-new-repo-sheet");
    cx.simulate_input("forge-new-repo-name", "garden.git");
    cx.run_until_parked();
    assert!(
        cx.has_text(say!(letters_digits_dot_dash_underscore)),
        "it may go on as garden.github"
    );
    cx.simulate_input("forge-new-repo-name", "bad name");
    cx.run_until_parked();
    let refusal = "No spaces. Use letters, digits, dot, dash, underscore.";
    assert!(cx.has_text(refusal), "{:?}", cx.texts());
    let view::wire::Node::Field { options, .. } = cx.node("forge-new-repo-name") else {
        panic!("the name is a field");
    };
    assert_eq!(options.invalid, Some(view::accesskit::Invalid::True));
    assert_eq!(
        options.description.as_deref(),
        Some(refusal),
        "a screen reader hears why"
    );
    cx.simulate_input("forge-new-repo-name", "garden");
    press(&mut cx, "forge-new-repo-create");
    assert!(cx.find("forge-new-repo-sheet").is_none());
    assert!(
        submitted(&cx)
            .iter()
            .any(|op| matches!(op, forge::Op::Create { repo, .. } if repo == "garden"))
    );
}

#[test]
fn a_repository_names_its_owner_its_ref_and_six_tabs() {
    let cx = repository("default");
    assert!(cx.find("forge-page-repo").is_some());
    assert!(cx.find("forge-page-repo-back").is_some());
    assert!(cx.back_handler().is_some());
    assert!(cx.find("forge-ref-picker").is_some(), "the ref button");
    for tab in ["readme", "code", "commits", "changes", "refs", "settings"] {
        assert!(cx.find(&format!("forge-tab-{tab}")).is_some(), "{tab}");
    }
    assert!(
        cx.find("forge-readme-body").is_some(),
        "it opens on its README"
    );
}

#[test]
fn a_readme_and_a_change_draw_their_fences_as_their_pictures() {
    let mut cx = repository("pictured");
    let oid = readme_oid(&cx);
    let readme = format!("forge-blob-{oid}-forge-readme-body");
    shows_the_documents_pictures(&mut cx, &readme);
    let mut cx = change("pictured");
    shows_the_documents_pictures(&mut cx, "project#1-body-forge-change-body");
}

#[test]
fn about_opens_as_a_sheet_and_back_closes_it_first() {
    let mut cx = repository("default");
    press(&mut cx, "forge-dock-about");
    cx.assert_fitted_sheet("forge-about-sheet");
    assert!(cx.has_text("Default head"));
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("forge-about-sheet").is_none());
    assert!(cx.find("forge-page-repo").is_some(), "the page stays");
}

#[test]
fn back_closes_what_is_drawn_not_an_about_left_open_under_a_change() {
    let mut cx = repository("default");
    press(&mut cx, "forge-dock-about");
    press(&mut cx, "forge-tab-changes");
    press(&mut cx, "forge-change-project-1");
    assert!(
        cx.find("forge-about-sheet").is_none(),
        "a change has no About"
    );
    cx.simulate_back();
    cx.run_until_parked();
    assert!(
        cx.find("forge-page-change").is_none(),
        "Back pops the change"
    );
    assert!(cx.find("forge-page-repo").is_some());
}

#[test]
fn copy_puts_the_address_on_the_clipboard_and_its_glyph_says_so() {
    let mut cx = repository("default");
    cx.host()
        .handle::<view::methods::ClipboardWrite>(|_| Ok(()));
    press(&mut cx, "forge-repo-copy");
    assert_eq!(cx.answers(), [(1, "Address copied")]);
    assert_eq!(
        cx.interactivity("forge-repo-copy").aria.label.as_deref(),
        Some("Copy the address")
    );
}

#[test]
fn the_ref_button_opens_the_ref_sheet_and_a_pick_closes_it() {
    let mut cx = repository("default");
    press(&mut cx, "forge-ref-picker");
    assert!(cx.find("forge-ref-picker-sheet").is_some());
    assert!(cx.has_text("Pick a ref"));
    press(&mut cx, "forge-ref-refs/heads/clean");
    assert!(cx.find("forge-ref-picker-sheet").is_none());
    assert!(cx.has_text("clean"));
}

#[test]
fn every_tab_draws_its_body() {
    let mut cx = repository("default");
    for (tab, body) in [
        ("code", "forge-tree-list"),
        ("commits", "forge-log-list"),
        ("changes", "forge-change-list"),
        ("refs", "forge-refs-list"),
        ("settings", "forge-settings"),
        ("readme", "forge-readme-body"),
    ] {
        press(&mut cx, &format!("forge-tab-{tab}"));
        assert!(cx.find(body).is_some(), "{tab} draws {body}");
    }
}

#[test]
fn a_list_and_the_tabs_claim_the_one_enter_opens_and_say_its_place() {
    let mut cx = repository("default");
    let claimed = |cx: &TestAppContext, list: &str| {
        let mut claimed = Vec::new();
        claims(cx.node(list), &mut claimed);
        claimed
    };
    for (tab, list) in [
        ("code", "forge-tree-list"),
        ("commits", "forge-log-list"),
        ("changes", "forge-change-list"),
        ("refs", "forge-refs-list"),
    ] {
        press(&mut cx, &format!("forge-tab-{tab}"));
        let [(role, at)] = claimed(&cx, list)[..] else {
            panic!("{list}: {:?}", claimed(&cx, list))
        };
        assert_eq!((role, at), (Role::ListBoxOption, 1), "{list}");
    }
    assert_eq!(claimed(&cx, "forge-tab-list"), [(Role::Tab, 5)]);
}

fn claims(node: &wire::Node, claimed: &mut Vec<(Role, usize)>) {
    if let Some(on) = node.interactivity().filter(|on| on.aria.active_descendant) {
        claimed.extend(on.role.zip(on.aria.position_in_set));
    }
    for child in node.children() {
        claims(child, claimed);
    }
}

#[test]
fn a_change_shows_its_state_who_wants_what_and_four_tabs() {
    let cx = change("default");
    assert!(cx.find("forge-page-change").is_some());
    assert!(cx.find("forge-change-state").is_some());
    assert!(
        cx.texts().iter().any(|text| text.contains(" wants ")),
        "{:?}",
        cx.texts()
    );
    for tab in ["conversation", "commits", "files", "details"] {
        assert!(
            cx.find(&format!("forge-change-tab-{tab}")).is_some(),
            "{tab}"
        );
    }
    assert!(cx.find("forge-merge").is_some());
    assert!(cx.find("forge-start-review").is_some());
    assert!(cx.find("forge-reply").is_some());
}

#[test]
fn the_strip_counts_every_tab_whichever_is_open() {
    let mut cx = change("reviewed");
    let said = |cx: &TestAppContext, tab: &str| -> Vec<String> {
        let tab = cx.node(&format!("forge-change-tab-{tab}"));
        marked(tab).into_iter().map(|(text, _)| text).collect()
    };
    assert_eq!(said(&cx, "files").len(), 2, "{:?}", said(&cx, "files"));
    press(&mut cx, "forge-change-tab-files");
    let conversation = said(&cx, "conversation");
    assert_eq!(conversation.len(), 2, "{conversation:?}");
}

#[test]
fn the_conversation_lists_the_reviews_as_advisory_and_the_replies() {
    let cx = change("reviewed");
    assert!(cx.has_text("Reviews"));
    assert!(cx.has_text("advisory"));
    assert!(cx.has_text("Replies"));
    assert!(!cx.has_text("Nobody has reviewed this change yet."));
}

#[test]
fn a_change_nobody_reviewed_says_so() {
    let cx = change("default");
    assert!(
        cx.has_text("Nobody has reviewed this change yet."),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_refused_change_says_why_in_its_place() {
    let cx = {
        let mut cx = phone_answered(|query| match query {
            Query::Change { .. } => Err(refusal("refused-object-not-held")),
            other => Ok(answer(other, "default")),
        });
        press(&mut cx, "forge-repo-project");
        press(&mut cx, "forge-tab-changes");
        press(&mut cx, "forge-change-project-1");
        cx
    };
    assert!(
        cx.find("forge-change-refused").is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("forge-change-retry").is_some());
}

#[test]
fn start_review_pins_a_review_and_opens_the_files() {
    let mut cx = change("default");
    press(&mut cx, "forge-start-review");
    assert!(cx.find("forge-files").is_some(), "the Files tab");
    assert!(cx.has_text("Tick a file once you have read it."));
}

#[test]
fn a_changes_actions_are_not_drawn_as_the_phones_more() {
    let cx = change("default");
    let row = format!("{:?}", cx.node("forge-page-change-title"));
    assert!(!row.contains("icons/ellipsis.svg"), "{row}");
    let actions = format!("{:?}", cx.node("forge-change-actions"));
    assert!(actions.contains("icons/ellipsis-vertical.svg"), "{actions}");
    let name = &cx.interactivity("forge-change-actions").aria.label;
    assert_eq!(name.as_deref(), Some("Actions"));
}

#[test]
fn a_changes_link_copied_from_its_actions_is_answered_on_their_button() {
    let mut cx = change("default");
    cx.host()
        .handle::<view::methods::ClipboardWrite>(|_| Ok(()));
    press(&mut cx, "forge-change-actions");
    press(&mut cx, "forge-change-copy-link");
    assert!(cx.find("forge-change-actions-sheet").is_none());
    assert_eq!(cx.answers(), [(1, "Link copied")]);
    let actions = format!("{:?}", cx.node("forge-change-actions"));
    assert!(actions.contains("Link copied"), "{actions}");
}

#[test]
fn a_merged_changes_actions_fit_the_one_copy_link_row() {
    let mut cx = change("merged");
    press(&mut cx, "forge-change-actions");
    assert!(cx.find("forge-change-copy-link").is_some());
    assert!(cx.find("forge-change-edit").is_none());
    assert!(cx.find("forge-change-close").is_none());
    cx.assert_fitted_sheet("forge-change-actions-sheet");
}

#[test]
fn actions_offer_edit_close_and_copy_link_and_close_asks_again() {
    use view::wire::gpui::TouchPhase::{Ended, Moved, Started};
    let mut cx = change("default");
    press(&mut cx, "forge-change-actions");
    assert!(
        matches!(cx.node("forge-change-actions-sheet"),
            view::wire::Node::Sheet { label: Some(label), .. } if label == "Actions"),
        "the sheet is named as its control"
    );
    assert!(cx.find("forge-change-edit").is_some());
    assert!(cx.find("forge-change-copy-link").is_some());
    cx.assert_fitted_sheet("forge-change-actions-sheet");
    press(&mut cx, "forge-change-close");
    assert!(cx.has_text("Closing is final: a closed change cannot be reopened."));
    cx.assert_fitted_sheet("forge-change-actions-sheet");
    assert!(submitted(&cx).is_empty(), "the first press only asks");
    let steps = [(Started, 0.), (Moved, 120.), (Ended, 0.)];
    let glides = [(Moved, 300.), (Ended, 0.)];
    cx.simulate_bounds("forge-close-confirm-room", (0., 0.), (300., 44.));
    for (phase, by) in steps.into_iter().chain(glides) {
        cx.simulate_pan("forge-close-confirm", phase, by);
    }
    assert!(submitted(&cx).is_empty(), "a flick does not carry it there");
    cx.simulate_slide_to("forge-close-confirm");
    assert!(
        submitted(&cx)
            .iter()
            .any(|op| matches!(op, forge::Op::ChangeClose { n: 1, .. }))
    );
    assert!(cx.find("forge-change-actions-sheet").is_none());
}

#[test]
fn the_files_tab_lists_each_file_and_a_tick_marks_it_read() {
    let mut cx = change("default");
    press(&mut cx, "forge-change-tab-files");
    assert!(cx.find("forge-file-src/lib.rs").is_some());
    assert!(cx.find("forge-all-files").is_some());
    press(&mut cx, "forge-viewed-src/lib.rs");
    assert!(
        cx.find("forge-page-change").is_some(),
        "the tick does not open the file"
    );
    assert_eq!(
        cx.interactivity("forge-viewed-src/lib.rs").aria.toggled,
        Some(view::Toggled::True)
    );
}

#[test]
fn details_name_the_reviews_the_merge_status_and_the_line_comments() {
    let mut cx = change("reviewed");
    press(&mut cx, "forge-change-tab-details");
    assert!(cx.find("forge-details").is_some());
    for said in [
        "Merge status",
        "Mergeability",
        "Source head",
        "Line comments",
    ] {
        assert!(cx.has_text(said), "{said}");
    }
}

#[test]
fn a_file_page_walks_its_files_and_says_how_to_comment() {
    let cx = file("default");
    assert!(cx.find("forge-page-file").is_some());
    assert!(cx.has_text("lib.rs"));
    assert!(cx.find("forge-file-previous").is_some());
    assert!(cx.find("forge-file-next").is_some());
    assert!(cx.has_text("Comment on any line by pressing its number."));
}

#[test]
fn pressing_a_line_number_opens_the_composer_and_stage_keeps_the_comment() {
    let mut cx = file("default");
    let first = (0..64)
        .map(|index| format!("forge-diff-gutter-{index}"))
        .find(|id| cx.find(id).is_some())
        .unwrap_or_else(|| panic!("no line number to press"));
    press(&mut cx, &first);
    assert!(cx.find("forge-comment-body").is_some(), "the composer");
    cx.simulate_input("forge-comment-body", "trim first");
    press(&mut cx, "forge-comment-stage");
    assert!(cx.has_text("Reviewing · 1 staged"));
    assert!(cx.has_text("Your pending comment"));
}

#[test]
fn a_published_comment_sits_under_its_line() {
    let cx = file("reviewed");
    let texts = cx.texts();
    let under_a_line = |text: &&String| text.starts_with("line ") && !text.contains("block");
    let said = texts.iter().find(under_a_line);
    let parts = said.map(|text| text.split(" · ").count());
    assert_eq!(parts, Some(3), "the line, its side and when: {texts:?}");
}

#[test]
fn finish_review_opens_the_sheet_and_submit_sends_one_review() {
    let mut cx = change("default");
    press(&mut cx, "forge-start-review");
    press(&mut cx, "forge-change-tab-conversation");
    press(&mut cx, "forge-finish-review");
    cx.assert_fitted_sheet("forge-finish-sheet");
    assert!(cx.has_text("Finish your review"));
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.starts_with("0 line comments staged against "))
    );
    press(&mut cx, "forge-verdict-approve");
    press(&mut cx, "forge-submit-review");
    let sent = submitted(&cx);
    assert!(sent.iter().any(|op| matches!(op, forge::Op::ReviewSubmit { review, .. } if review.verdict == forge::Verdict::Approve)));
}

#[test]
fn an_empty_comment_review_says_say_something_or_discard() {
    let mut cx = change("default");
    press(&mut cx, "forge-start-review");
    press(&mut cx, "forge-change-tab-conversation");
    press(&mut cx, "forge-finish-review");
    let before = submitted(&cx).len();
    press(&mut cx, "forge-verdict-comment");
    press(&mut cx, "forge-submit-review");
    assert_eq!(submitted(&cx).len(), before);
    assert!(
        cx.has_text("Say something, or discard."),
        "{:?}",
        cx.texts()
    );
    let words = |cx: &TestAppContext| cx.style("forge-submit-review").text.color;
    let empty = words(&cx);
    cx.simulate_input("forge-review-body", "Looks right");
    cx.run_until_parked();
    assert_ne!(words(&cx), empty, "it stands out once it says something");
}

#[test]
fn a_merged_changes_files_offer_no_review() {
    for (mode, is_offered) in [("default", true), ("merged", false)] {
        let mut cx = change(mode);
        press(&mut cx, "forge-change-tab-files");
        press(&mut cx, "forge-file-src/lib.rs");
        assert!(cx.find("forge-page-file").is_some());
        let start = cx.find("forge-start-review");
        assert_eq!(start.is_some(), is_offered, "{mode}");
    }
}

#[test]
fn a_change_of_one_file_says_one_file() {
    let mut cx = phone_answered(|query| {
        Ok(match query {
            Query::Diff { .. } => release_diff(1, 2),
            query => answer(query, "default"),
        })
    });
    press(&mut cx, "forge-repo-project");
    let mut cx = change_of(cx);
    press(&mut cx, "forge-change-tab-files");
    press(&mut cx, "forge-all-files");
    let texts = cx.texts();
    assert!(
        texts.iter().any(|text| text.ends_with(" · 1 file")),
        "{texts:?}"
    );
}

#[test]
fn a_change_says_what_its_author_wants_only_once_it_says_who() {
    let mut cx = phone_with(1, |cx| {
        configure(cx, "default");
        cx.host().never::<ProgramQuery<Identity>>();
    });
    let link = "project/change/1".to_owned();
    cx.host().stream::<view::methods::HostRoute>().send(link);
    cx.run_until_parked();
    let wants = "forge-change-wants";
    assert_eq!(cx.style(wants).opacity, Some(0.));
    let host = cx.host();
    host.handle::<ProgramQuery<Identity>>(|query| Ok(known(&query)));
    host.answer_held::<ProgramQuery<Identity>>();
    cx.run_until_parked();
    assert_eq!(cx.style(wants).opacity, None);
    assert!(cx.texts().iter().any(|text| text.starts_with("Ada wants")));
}

#[test]
fn a_change_its_reader_may_not_merge_says_who_may() {
    let on_two_accounts = [(1, false), (2, true)];
    for (account, is_left_to_others) in on_two_accounts {
        let cx = change_as(account);
        assert_eq!(disabled(&cx, "forge-merge"), is_left_to_others);
        let says = cx.has_text(&words::MERGED_BY_WRITERS);
        assert_eq!(says, is_left_to_others, "{:?}", cx.texts());
    }
}

#[test]
fn whoever_may_open_a_change_may_open_one_from_a_branch() {
    let mut cx = phone_with(2, |cx| configure(cx, "default"));
    press(&mut cx, "forge-repo-project");
    press(&mut cx, "forge-tab-refs");
    assert!(!disabled(&cx, "forge-compare-refs/heads/clean"));
    let start = cx.interactivity("forge-compare-refs/heads/clean");
    assert_eq!(start.aria.label.as_deref(), Some("New change from clean"));
}

#[test]
fn whoever_only_reads_on_a_phone_is_offered_nothing_that_writes() {
    for only_reads in [false, true] {
        let mut cx = TestAppContext::new();
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        configure(&mut cx, "default");
        let mut cx = match only_reads {
            true => visited(cx).0,
            false => seat_phone(cx),
        };
        let offered = |cx: &TestAppContext, controls: &[&str]| {
            for control in controls {
                assert_eq!(cx.find(control).is_some(), !only_reads, "{control}");
            }
        };
        offered(&cx, &["forge-new-repo"]);
        press(&mut cx, "forge-repo-project");
        press(&mut cx, "forge-tab-refs");
        assert!(cx.find("forge-refs-list").is_some());
        offered(&cx, &["forge-compare-refs/heads/clean"]);
        press(&mut cx, "forge-tab-changes");
        assert!(cx.find("forge-filter-closed").is_some());
        let mine = [
            "forge-new-change",
            "forge-filter-judgment",
            "forge-filter-authored",
            "forge-filter-involves",
        ];
        offered(&cx, &mine);
        press(&mut cx, "forge-change-project-1");
        offered(&cx, &["forge-merge", "forge-start-review", "forge-reply"]);
        press(&mut cx, "forge-change-tab-files");
        press(&mut cx, "forge-file-src/lib.rs");
        offered(&cx, &["forge-start-review"]);
    }
}

#[test]
fn discard_drops_the_review() {
    let mut cx = change("default");
    press(&mut cx, "forge-start-review");
    press(&mut cx, "forge-change-tab-conversation");
    press(&mut cx, "forge-finish-review");
    press(&mut cx, "forge-discard-review-sheet");
    assert!(cx.find("forge-finish-sheet").is_none());
    assert!(
        cx.find("forge-start-review").is_some(),
        "no review under way"
    );
}

#[test]
fn a_commit_shows_its_facts_its_files_and_their_diff() {
    let mut cx = repository("default");
    press(&mut cx, "forge-tab-commits");
    press(
        &mut cx,
        "forge-commit-26607f522099476177a45a8058a93108fba5a84d",
    );
    assert!(cx.find("forge-page-commit").is_some());
    for said in ["Commit", "Tree", "Parents", "Author", "Files"] {
        assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
    }
    assert!(cx.find("forge-commit-diff").is_some());
}

#[test]
fn a_folder_opens_on_its_own_page_and_its_crumb_goes_back() {
    let mut cx = repository("default");
    press(&mut cx, "forge-tab-code");
    press(&mut cx, "forge-tree-src");
    assert!(cx.find("forge-page-folder").is_some(), "{:?}", cx.texts());
    assert!(cx.has_text("src/"));
    assert!(cx.find("forge-folder-bar").is_some());
    press(&mut cx, "forge-crumb-0");
    assert!(cx.find("forge-page-folder").is_none());
    assert!(cx.find("forge-tree-src").is_some(), "the tab's root again");
    press(&mut cx, "forge-tree-src");
    cx.simulate_back();
    cx.run_until_parked();
    assert!(
        cx.find("forge-page-folder").is_none(),
        "Back pops the folder"
    );
    assert!(cx.find("forge-page-repo").is_some());
}

#[test]
fn a_filter_that_finds_no_file_among_the_folders_it_keeps_says_so() {
    let mut cx = repository("default");
    press(&mut cx, "forge-tab-code");
    press(&mut cx, "forge-tree-README.md");
    cx.simulate_back();
    cx.run_until_parked();
    let is_said = |cx: &TestAppContext| cx.find("forge-tree-no-file").is_some();
    assert!(cx.find("forge-recent").is_some(), "{:?}", cx.texts());
    assert!(!is_said(&cx));
    let mut type_in = |words: &str| {
        cx.simulate_input("forge-tree-search", words);
        cx.run_until_parked();
        assert!(cx.find("forge-tree-src").is_some(), "a folder stays");
        assert_eq!(cx.find("forge-recent").is_none(), !words.is_empty());
        (is_said(&cx), cx.find("forge-tree-README.md").is_some())
    };
    assert_eq!(type_in("nowhere"), (true, false));
    assert_eq!(type_in("read"), (false, true));
    assert_eq!(type_in(""), (false, true));
}

fn nested() -> (TestAppContext, Entity<Forge>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx, "default");
    cx.host().handle::<Ask>(|query| {
        let mut reply = answer(&query, "default");
        let inner: &[u8] = match &query {
            Query::Tree {
                path,
                page: PageRequest { after: None, .. },
                ..
            } => match path.as_slice() {
                b"" => b"a",
                b"a" => b"b",
                b"a/b" => b"c",
                _ => return Ok(reply),
            },
            _ => return Ok(reply),
        };
        if let Reply::Tree { page, .. } = &mut reply {
            page.items.push(forge::TreeInfo {
                name: inner.to_vec(),
                oid: format!("{:040x}", inner[0]),
                kind: forge::EntryKind::Directory,
            });
        }
        Ok(reply)
    });
    seat_view(cx, Some(1))
}

fn nested_view() -> (TestAppContext, Entity<Forge>) {
    let (mut cx, view) = nested();
    press(&mut cx, "forge-repo-project");
    press(&mut cx, "forge-tab-code");
    (cx, view)
}

fn no_visit_is_before(cx: &mut TestAppContext) {
    cx.host().stream::<view::methods::HostBefore>().send(false);
    cx.run_until_parked();
}

fn walk(cx: &mut TestAppContext, paths: &[&str]) {
    for path in paths {
        press(cx, &format!("forge-tree-{path}"));
    }
}

fn folder_page(cx: &TestAppContext, view: &Entity<Forge>) -> (Option<u32>, Vec<u8>) {
    let depth = cx.interactivity("forge-page-folder").page;
    (
        depth,
        view.read(|forge| forge.nav().folder.clone()).unwrap(),
    )
}

#[test]
fn each_folder_is_a_page_over_its_parent_and_back_walks_up_one() {
    let (mut cx, view) = nested_view();
    assert_eq!(
        cx.interactivity("forge-page-repo").page,
        Some(1),
        "the Code tab, over the repositories"
    );
    for (up, path) in [(1, "a"), (2, "a/b"), (3, "a/b/c")] {
        walk(&mut cx, &[path]);
        assert_eq!(folder_page(&cx, &view), (Some(1 + up), path.into()));
    }
    walk(&mut cx, &["a/b/c/lib.rs"]);
    assert_eq!(cx.interactivity("forge-page-blob").page, Some(5));
    for (up, path) in [(3, "a/b/c"), (2, "a/b"), (1, "a")] {
        cx.simulate_back();
        cx.run_until_parked();
        assert_eq!(folder_page(&cx, &view), (Some(1 + up), path.into()));
    }
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("forge-page-folder").is_none());
    assert_eq!(cx.interactivity("forge-page-repo").page, Some(1));
}

#[test]
fn a_crumb_pops_every_folder_under_it() {
    let (mut cx, view) = nested_view();
    walk(&mut cx, &["a", "a/b", "a/b/c"]);
    press(&mut cx, "forge-crumb-1");
    assert_eq!(folder_page(&cx, &view), (Some(2), b"a".to_vec()));
}

#[test]
fn a_link_into_a_folder_lands_at_its_depth_over_its_parents() {
    let (mut cx, view) = nested_view();
    cx.update(&view, |forge, _, cx| forge.follow_link(b"", "a/b", cx));
    cx.run_until_parked();
    assert_eq!(folder_page(&cx, &view), (Some(3), b"a/b".to_vec()));
    assert_eq!(
        cx.back_handler(),
        None,
        "the window's, to where it was pressed"
    );
    no_visit_is_before(&mut cx);
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(folder_page(&cx, &view), (Some(2), b"a".to_vec()));
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(cx.interactivity("forge-page-repo").page, Some(1));
}

#[test]
fn a_link_stands_at_its_depth_while_its_folder_is_read() {
    let (mut cx, view) = nested_view();
    cx.host().never::<Ask>();
    cx.update(&view, |forge, _, cx| forge.follow_link(b"", "a/b", cx));
    cx.run_until_parked();
    assert_eq!(cx.interactivity("forge-page-landing").page, Some(3));
    assert!(
        cx.is_reading(&crate::words::READING_TREE.said),
        "{:?}",
        cx.texts()
    );
    no_visit_is_before(&mut cx);
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(folder_page(&cx, &view), (Some(2), b"a".to_vec()));
    view.read(|forge| assert_eq!(forge.nav().goto, None));
}

#[test]
fn a_route_into_a_path_opens_it_at_its_depth() {
    let (mut cx, view) = nested();
    let route = |cx: &mut TestAppContext, to: &str| {
        cx.update(&view, |forge, _, cx| forge.open_route(to, cx));
        cx.run_until_parked();
    };
    route(&mut cx, "project/a/b");
    assert_eq!(folder_page(&cx, &view), (Some(3), b"a/b".to_vec()));
    route(&mut cx, "project/a/b/lib.rs");
    assert_eq!(cx.interactivity("forge-page-blob").page, Some(4));
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(folder_page(&cx, &view), (Some(3), b"a/b".to_vec()));
    route(&mut cx, "project/1");
    assert!(cx.find("forge-page-change").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_readme_link_leaves_the_code_tabs_pages() {
    let (mut cx, view) = nested_view();
    walk(&mut cx, &["a", "a/b", "a/b/lib.rs"]);
    cx.update(&view, |forge, _, cx| {
        forge.follow_link(b"a/b", "../../README.md", cx)
    });
    cx.run_until_parked();
    assert_eq!(cx.interactivity("forge-page-repo").page, Some(1));
    view.read(|forge| assert_eq!(forge.nav().tab, RepoTab::Readme));
    press(&mut cx, "forge-tab-code");
    assert_eq!(cx.interactivity("forge-page-repo").page, Some(1));
    assert!(cx.find("forge-tree-a").is_some(), "the Code tab's root");
}

#[test]
fn a_file_shows_its_lines_and_wrap_flips() {
    let mut cx = repository("default");
    press(&mut cx, "forge-tab-code");
    press(&mut cx, "forge-tree-empty.txt");
    assert!(cx.find("forge-page-blob").is_some());
    assert!(cx.find("forge-blob-lines").is_some(), "{:?}", cx.texts());
    press(&mut cx, "forge-wrap");
    assert!(cx.find("forge-blob-lines").is_some());
}

#[test]
fn a_markdown_file_reads_as_its_document_until_source() {
    let mut cx = repository("default");
    press(&mut cx, "forge-tab-code");
    press(&mut cx, "forge-tree-README.md");
    assert!(cx.find("forge-blob-document").is_some());
    press(&mut cx, "forge-source");
    assert!(cx.find("forge-blob-lines").is_some());
    assert!(
        cx.find("forge-wrap").is_some(),
        "Wrap once the source shows"
    );
}

#[test]
fn a_schema_file_reads_as_its_shapes_until_source() {
    let (mut cx, view) = phone_view("default");
    press(&mut cx, "forge-repo-project");
    press(&mut cx, "forge-tab-code");
    cx.update(&view, |forge, _, cx| {
        let oid = crate::tests::SCHEMA_OID.to_owned();
        forge.open_file(crate::tests::SCHEMA_PATH.to_vec(), oid, cx);
    });
    cx.run_until_parked();
    assert!(cx.find("forge-blob-schema").is_some(), "{:?}", cx.texts());
    assert!(cx.find("forge-wrap").is_none(), "no Wrap while it is drawn");
    press(&mut cx, "forge-schema-Op/Post/2");
    assert!(cx.find("forge-schema-Op/Post/2-opened").is_some());
    press(&mut cx, "forge-source");
    assert!(cx.find("forge-blob-schema").is_none());
    assert!(cx.find("forge-blob-lines").is_some());
}

#[test]
fn edit_opens_the_form_filled_and_save_sends_the_edit() {
    let mut cx = change("default");
    press(&mut cx, "forge-change-actions");
    press(&mut cx, "forge-change-edit");
    assert!(cx.find("forge-page-change-form").is_some());
    assert!(cx.has_text("Edit change #1"));
    cx.simulate_input("forge-change-title", "Clean up");
    press(&mut cx, "forge-change-send");
    assert!(
        submitted(&cx)
            .iter()
            .any(|op| matches!(op, forge::Op::ChangeAmend { n: 1, .. }))
    );
}

#[test]
fn a_branch_opens_the_new_change_its_button_names_and_a_blank_title_is_refused() {
    let mut cx = repository("default");
    press(&mut cx, "forge-tab-refs");
    assert!(cx.has_text("New change"));
    press(&mut cx, "forge-compare-refs/heads/clean");
    assert!(cx.find("forge-change-title").is_some());
    assert!(cx.has_text("New change"));
    press(&mut cx, "forge-change-send");
    assert!(cx.has_text("A change needs a title"));
    cx.simulate_input("forge-change-title", "Clean up");
    assert!(
        !cx.has_text("A change needs a title"),
        "typing takes the refusal away"
    );
}

#[test]
fn new_change_from_the_changes_tab_picks_its_source_on_the_ref_sheet() {
    let mut cx = repository("default");
    press(&mut cx, "forge-tab-changes");
    press(&mut cx, "forge-new-change");
    assert!(cx.has_text("Pick a source"));
    assert!(!cx.texts().iter().any(|text| text.contains(" ahead · ")));
    press(&mut cx, "forge-change-from");
    assert!(cx.find("forge-change-from-sheet").is_some());
    assert!(cx.has_text("Source"));
    press(&mut cx, "forge-ref-refs/heads/clean");
    assert!(
        cx.find("forge-change-from-sheet").is_none(),
        "a pick closes it"
    );
    assert!(cx.has_text("clean"));
    assert!(
        cx.texts().iter().any(|text| text.contains(" ahead · ")),
        "{:?}",
        cx.texts()
    );
    cx.simulate_input("forge-change-title", "Clean up");
    press(&mut cx, "forge-change-send");
    let opened = submitted(&cx).into_iter().find_map(|op| match op {
        forge::Op::ChangeOpen { from, into, .. } => Some((from, into)),
        _ => None,
    });
    assert_eq!(
        opened,
        Some((
            forge::Revision::Ref(b"refs/heads/clean".to_vec()),
            b"refs/heads/main".to_vec()
        ))
    );
}

#[test]
fn a_refused_setting_leaves_the_switches_on_and_the_next_flip_sends_what_shows() {
    let (mut cx, view) = phone_view("default");
    refuse_writes(&mut cx);
    press(&mut cx, "forge-repo-project");
    press(&mut cx, "forge-tab-settings");
    let shown = shown_settings(&view);
    press(&mut cx, "forge-settings-force");
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.starts_with("Saving these settings · That didn’t go through: ")),
        "{:?}",
        cx.texts()
    );
    for control in ["forge-settings-force", "forge-settings-delete"] {
        assert!(!disabled(&cx, control), "{control} stays on");
    }
    press(&mut cx, "forge-settings-force");
    let flipped = settings_edit(None, Some(!shown.allow_force), None);
    assert_eq!(submitted(&cx), [flipped.clone(), flipped]);
    let rows = |cx: &TestAppContext| {
        (1..=2)
            .filter(|id| cx.find(&format!("forge-pending-{id}")).is_some())
            .count()
    };
    assert_eq!(rows(&cx), 2);
    assert!(cx.lies_over_content("forge-pending-1"));
    press(&mut cx, "forge-pending-1-dismiss");
    assert_eq!(rows(&cx), 1, "Dismiss takes its row away");
    cx.simulate_seconds(15);
    assert_eq!(rows(&cx), 0, "the other goes once it was read");
}

#[test]
fn the_delete_switch_saves_the_settings_on_screen_with_it_flipped() {
    let (mut cx, view) = phone_view("default");
    press(&mut cx, "forge-repo-project");
    press(&mut cx, "forge-tab-settings");
    let shown = shown_settings(&view);
    cx.host().never::<SubmitForge>();
    press(&mut cx, "forge-settings-delete");
    let flipped = settings_edit(None, None, Some(!shown.allow_delete));
    assert_eq!(submitted(&cx), [flipped]);
    assert!(cx.has_text("Saving these settings"), "{:?}", cx.texts());
    assert!(
        disabled(&cx, "forge-settings-force"),
        "nothing else is sent while it is on its way"
    );
}

#[test]
fn default_head_opens_branches_and_tags_and_a_pick_saves_it() {
    let mut cx = repository("default");
    press(&mut cx, "forge-tab-settings");
    press(&mut cx, "forge-settings-head");
    assert!(cx.find("forge-settings-head-sheet").is_some());
    assert!(
        cx.find("forge-settings-head-kind").is_some(),
        "Branches | Tags"
    );
    press(&mut cx, "forge-ref-refs/heads/clean");
    assert!(cx.find("forge-settings-head-sheet").is_none());
    let head = settings_edit(Some(b"refs/heads/clean"), None, None);
    assert_eq!(submitted(&cx), [head]);
}

#[test]
fn revoke_takes_a_writer_away() {
    let mut cx = repository("default");
    press(&mut cx, "forge-tab-settings");
    press(&mut cx, "forge-revoke-Wren");
    assert_eq!(amended_lists(&cx), [(vec![], vec![9])]);
}

#[test]
fn grant_picks_a_member_on_the_people_sheet() {
    let mut cx = repository("default");
    press(&mut cx, "forge-tab-settings");
    press(&mut cx, "forge-grant");
    assert!(cx.find("forge-grant-sheet").is_some());
    assert!(cx.find("forge-grant-sheet-1").is_none(), "not the owner");
    assert!(cx.find("forge-grant-sheet-9").is_none(), "not a writer");
    press(&mut cx, "forge-grant-sheet-2");
    assert!(cx.find("forge-grant-sheet").is_none());
    assert_eq!(amended_lists(&cx), [(vec![2], vec![])]);
}

#[test]
fn a_filter_chip_reads_its_changes() {
    let mut cx = repository("default");
    press(&mut cx, "forge-tab-changes");
    press(&mut cx, "forge-filter-closed");
    assert!(cx.host().requests::<Ask>().iter().any(|query| matches!(
        query,
        Query::ChangesListed {
            filter: ChangeFilter {
                state: Some(ChangeState::Closed),
                ..
            },
            ..
        }
    )));
    assert!(cx.find("forge-change-list").is_some(), "{:?}", cx.texts());
}

#[test]
fn the_judgment_chip_keeps_this_repositorys_changes() {
    let mut cx = repository("default");
    press(&mut cx, "forge-tab-changes");
    press(&mut cx, "forge-filter-judgment");
    let Reply::ReviewRequests { page, .. } = reply("review-requests") else {
        panic!("review requests answer review requests");
    };
    for item in &page.items {
        let row = format!("forge-change-{}-{}", item.repo, item.n);
        assert_eq!(cx.find(&row).is_some(), item.repo == "project", "{row}");
    }
}

#[test]
fn a_reader_without_an_account_is_told_the_judgment_needs_one() {
    let mut cx = TestAppContext::new();
    configure(&mut cx, "default");
    let (mut cx, _) = seat_view(cx, None);
    press(&mut cx, "forge-repo-project");
    press(&mut cx, "forge-tab-changes");
    press(&mut cx, "forge-filter-judgment");
    let asks_for_one = |cx: &TestAppContext| {
        cx.has_text("With an account, the changes that involve you show here.")
    };
    assert!(cx.find("forge-changes-no-account").is_some());
    assert!(asks_for_one(&cx), "{:?}", cx.texts());
    let sessions = cx.host().stream::<HostSession>();
    sessions.refuse("unavailable", "the key is locked");
    cx.run_until_parked();
    cx.simulate_seconds(15);
    assert!(
        cx.find("forge-session-unread").is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(!asks_for_one(&cx), "{:?}", cx.texts());
}

#[test]
fn the_refs_chips_switch_kinds_and_a_row_browses_its_ref() {
    let (mut cx, view) = phone_view("default");
    press(&mut cx, "forge-repo-project");
    press(&mut cx, "forge-tab-refs");
    assert!(cx.find("forge-ref-row-refs/heads/main").is_some());
    press(&mut cx, "forge-refs-tags");
    assert!(
        cx.find("forge-ref-row-refs/heads/main").is_none(),
        "tags alone"
    );
    press(&mut cx, "forge-refs-branches");
    press(&mut cx, "forge-ref-row-refs/heads/clean");
    view.read(|forge| assert_eq!(forge.nav().rev.as_deref(), Some(&b"refs/heads/clean"[..])));
    assert!(
        cx.texts().iter().any(|text| text.ends_with(" · browsing")),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_reply_keeps_its_text_until_it_lands() {
    let (mut cx, view) = phone_view("default");
    cx.host().never::<Submit<messaging_trait::Asked>>();
    press(&mut cx, "forge-repo-project");
    press(&mut cx, "forge-tab-changes");
    press(&mut cx, "forge-change-project-1");
    cx.simulate_input("forge-reply", "Looks good");
    press(&mut cx, "forge-reply-send");
    assert!(cx.has_text("Replying"), "{:?}", cx.texts());
    view.read(|forge| assert_eq!(forge.reply().unwrap().text(), "Looks good"));
    assert!(disabled(&cx, "forge-reply-send"), "Send waits");
    let mut cx = change("default");
    cx.simulate_input("forge-reply", "Looks good");
    press(&mut cx, "forge-reply-send");
    assert_eq!(
        cx.host().requests::<Submit<messaging_trait::Asked>>().len(),
        1
    );
    assert!(!cx.has_text("Replying"));
    assert!(
        disabled(&cx, "forge-reply-send"),
        "an empty box sends nothing"
    );
}

#[test]
fn a_refused_reply_says_why_and_keeps_its_text() {
    let (mut cx, view) = phone_view("default");
    cx.host().handle::<Submit<messaging_trait::Asked>>(|_| {
        Ok(view::methods::Submitted::Refused {
            frame: [0; 32],
            until: 0,
            refusal: refusal("refused-stale"),
        })
    });
    press(&mut cx, "forge-repo-project");
    press(&mut cx, "forge-tab-changes");
    press(&mut cx, "forge-change-project-1");
    cx.simulate_input("forge-reply", "Looks good");
    press(&mut cx, "forge-reply-send");
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.starts_with("Replying · That didn’t go through: ")),
        "{:?}",
        cx.texts()
    );
    view.read(|forge| assert_eq!(forge.reply().unwrap().text(), "Looks good"));
    assert!(!disabled(&cx, "forge-reply-send"), "it may be sent again");
}

#[test]
fn back_from_close_for_good_leaves_actions_on_its_list() {
    let mut cx = change("default");
    press(&mut cx, "forge-change-actions");
    press(&mut cx, "forge-change-close");
    assert!(cx.find("forge-close-confirm").is_some());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("forge-change-actions-sheet").is_none());
    press(&mut cx, "forge-change-actions");
    for row in [
        "forge-change-edit",
        "forge-change-close",
        "forge-change-copy-link",
    ] {
        assert!(cx.find(row).is_some(), "{row}");
    }
    assert!(cx.find("forge-close-confirm").is_none());
}

#[test]
fn reviewers_are_added_from_the_people_sheet_and_removed_by_their_chip() {
    let mut cx = repository("default");
    press(&mut cx, "forge-tab-changes");
    press(&mut cx, "forge-new-change");
    press(&mut cx, "forge-change-add-reviewer");
    assert!(cx.find("forge-reviewers-sheet").is_some());
    press(&mut cx, "forge-reviewers-sheet-4");
    assert!(cx.find("forge-reviewers-sheet").is_none());
    assert!(cx.find("forge-reviewer-Tal").is_some());
    press(&mut cx, "forge-change-add-reviewer");
    assert!(
        cx.find("forge-reviewers-sheet-4").is_none(),
        "one asked is not offered again"
    );
    cx.simulate_dismiss("forge-reviewers-sheet");
    cx.run_until_parked();
    press(&mut cx, "forge-reviewer-Tal");
    assert!(cx.find("forge-reviewer-Tal").is_none());
}

#[test]
fn a_diff_of_several_pages_opens_on_its_first_under_a_finger() {
    let mut cx = TestAppContext::new();
    configure(&mut cx, "wide");
    cx.host().handle_or_hold::<Ask>(|query| {
        let is_answered = !asks_the_rest(&query);
        is_answered.then(|| Ok(answer_in_pages(&query)))
    });
    let mut cx = seat_phone(cx);
    press(&mut cx, "forge-repo-project");
    let mut cx = change_of(cx);
    press(&mut cx, "forge-change-tab-files");
    press(&mut cx, "forge-all-files");
    let said = cx.texts();
    assert!(
        said.iter().any(|text| text.ends_with("264 files")),
        "{said:?}"
    );
    assert!(cx.find("forge-diff-rows").is_some(), "{said:?}");
}

#[test]
fn a_commit_whose_diff_is_refused_part_way_shows_why_and_no_row_being_read() {
    fn rows(cx: &TestAppContext) -> usize {
        match cx.find("forge-commit-diff-rows") {
            Some(wire::Node::List { item_count, .. }) => *item_count,
            other => panic!("the commit is no list: {other:?}"),
        }
    }
    let mut cx = TestAppContext::new();
    configure(&mut cx, "wide");
    cx.host()
        .handle::<Ask>(|query| match asks_the_rest(&query) {
            true => Err(refusal("refused-capacity")),
            false => Ok(answer_in_pages(&query)),
        });
    let mut cx = seat_phone(cx);
    press(&mut cx, "forge-repo-project");
    press(&mut cx, "forge-tab-commits");
    press(
        &mut cx,
        "forge-commit-26607f522099476177a45a8058a93108fba5a84d",
    );
    let why = refusal("refused-capacity").message;
    assert!(cx.has_text(&why), "{:?}", cx.texts());
    assert_eq!(rows(&cx), 1, "its head, which says why");
    cx.host().handle::<Ask>(|query| Ok(answer_in_pages(&query)));
    press(&mut cx, "forge-commit-files-retry");
    assert!(rows(&cx) > 264, "every file, read again");
}

#[test]
fn all_files_shows_every_file_on_one_page() {
    let mut cx = change("default");
    press(&mut cx, "forge-change-tab-files");
    press(&mut cx, "forge-all-files");
    assert!(cx.find("forge-page-file").is_some());
    assert!(cx.has_text("All files"));
    assert!(
        cx.texts().iter().any(|text| text.ends_with(" files")),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("forge-file-previous").is_none());
    assert!(cx.find("forge-diff").is_some());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("forge-page-change").is_some());
}

#[test]
fn a_link_opens_its_folder_or_file_page_or_says_the_ref_lacks_it() {
    let (mut cx, view) = phone_view("default");
    press(&mut cx, "forge-repo-project");
    no_visit_is_before(&mut cx);
    let follow = |cx: &mut TestAppContext, dest: &str| {
        cx.update(&view, |forge, _, cx| forge.follow_link(b"", dest, cx));
        cx.run_until_parked();
    };
    follow(&mut cx, "src");
    assert!(cx.find("forge-page-folder").is_some(), "{:?}", cx.texts());
    let inside = view.read(|forge| {
        let query = forge.tree_query(b"src".to_vec())?;
        match forge.ready(&query)? {
            Reply::Tree { page, .. } => page
                .items
                .iter()
                .find(|entry| entry.kind != forge::EntryKind::Directory)
                .map(|entry| entry.name.clone()),
            _ => None,
        }
    });
    let inside = String::from_utf8(inside.expect("a file inside src")).unwrap();
    follow(&mut cx, &format!("src/{inside}"));
    assert!(cx.find("forge-page-blob").is_some());
    view.read(|forge| {
        assert_eq!(forge.nav().folder.as_deref(), Some(&b"src"[..]));
        assert!(forge.nav().expanded.is_empty(), "no tree unfolds");
    });
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("forge-page-folder").is_some(), "Back to its folder");
    follow(&mut cx, "missing.md");
    assert!(cx.find("forge-page-missing").is_some());
    assert!(cx.has_text("No missing.md on this ref."));
    assert!(cx.has_text("The Code tab has this ref's files."));
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("forge-page-missing").is_none());
}

#[test]
fn an_unborn_repository_says_how_to_push_and_holds_no_refs() {
    let mut cx = repository("unborn");
    assert!(
        cx.find("forge-tree-no-commits").is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("No commits yet"));
    press(&mut cx, "forge-tab-refs");
    assert!(cx.has_text("No refs"));
    assert!(cx.has_text("Nothing has been pushed to this repository yet."));
}

#[test]
fn a_root_without_a_readme_says_where_one_goes() {
    let mut cx = phone_answered(|query| match query {
        Query::Tree { path, .. } if path.is_empty() => Ok(reply("tree-directory")),
        other => Ok(answer(other, "default")),
    });
    press(&mut cx, "forge-repo-project");
    assert!(cx.find("forge-readme-none").is_some(), "{:?}", cx.texts());
    assert!(cx.has_text("No README"));
}

#[test]
fn a_readme_that_is_not_text_says_so() {
    let mut cx = phone_answered(|query| match query {
        Query::Blob { .. } => Ok(reply("blob-binary")),
        other => Ok(answer(other, "default")),
    });
    press(&mut cx, "forge-repo-project");
    assert!(cx.has_text("This README is not text."), "{:?}", cx.texts());
}

#[test]
fn a_file_that_is_not_text_says_why() {
    const GITLINK: &str = "6666666666666666666666666666666666666666";
    let (mut cx, view) = {
        let mut cx = TestAppContext::new();
        configure(&mut cx, "default");
        cx.host().handle::<Ask>(|query| match &query {
            Query::Blob { oid, .. } if oid == GITLINK => {
                let mut gitlink = reply("blob");
                if let Reply::Blob { blob, .. } = &mut gitlink {
                    blob.content = forge::Content::Gitlink;
                }
                Ok(gitlink)
            }
            other => Ok(answer(other, "default")),
        });
        seat_view(cx, Some(1))
    };
    press(&mut cx, "forge-repo-project");
    press(&mut cx, "forge-tab-code");
    for (path, oid, said) in [
        (
            "image.bin",
            "95d586e774a04676a07a142f0e2f97a4f32562cb",
            "Binary file",
        ),
        (
            "large.txt",
            "b90a09e55e43808905fe881245853c1b35b3fb82",
            "Too large to show",
        ),
        (
            "vendor",
            GITLINK,
            "This entry points at another repository.",
        ),
    ] {
        cx.update(&view, |forge, _, cx| {
            forge.open_file(path.as_bytes().to_vec(), oid.into(), cx)
        });
        cx.run_until_parked();
        assert!(cx.find("forge-blob-unreadable").is_some(), "{path}");
        assert!(cx.has_text(said), "{path}: {:?}", cx.texts());
        cx.simulate_back();
        cx.run_until_parked();
    }
}

#[test]
fn a_refused_tree_history_refs_or_diff_says_why_and_retries() {
    let refused = |what: fn(&Query) -> bool| {
        phone_answered(move |query| match what(query) {
            true => Err(refusal("refused-object-not-held")),
            false => Ok(answer(query, "default")),
        })
    };
    let mut cx = refused(|query| matches!(query, Query::Tree { .. }));
    press(&mut cx, "forge-repo-project");
    press(&mut cx, "forge-tab-code");
    assert!(cx.find("forge-tree-refused").is_some(), "{:?}", cx.texts());
    assert!(cx.find("forge-tree-retry").is_some());
    let mut cx = refused(|query| matches!(query, Query::Log { .. }));
    press(&mut cx, "forge-repo-project");
    press(&mut cx, "forge-tab-commits");
    assert!(cx.find("forge-log-refused").is_some(), "{:?}", cx.texts());
    let mut cx = refused(|query| matches!(query, Query::RefsUnder { .. }));
    press(&mut cx, "forge-repo-project");
    press(&mut cx, "forge-tab-refs");
    assert!(
        cx.find("forge-refs-list-refused").is_some(),
        "{:?}",
        cx.texts()
    );
    let mut cx = refused(|query| matches!(query, Query::Diff { .. }));
    press(&mut cx, "forge-repo-project");
    press(&mut cx, "forge-tab-changes");
    press(&mut cx, "forge-change-project-1");
    press(&mut cx, "forge-change-tab-files");
    assert!(cx.find("forge-diff-refused").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_refused_commit_says_why_and_retries() {
    let (mut cx, view) = {
        let mut cx = TestAppContext::new();
        configure(&mut cx, "default");
        cx.host().handle::<Ask>(|query| match &query {
            Query::Log {
                from: forge::Revision::Oid(_),
                ..
            } => Err(refusal("refused-object-not-held")),
            other => Ok(answer(other, "default")),
        });
        seat_view(cx, Some(1))
    };
    press(&mut cx, "forge-repo-project");
    press(&mut cx, "forge-tab-commits");
    cx.update(&view, |forge, _, cx| {
        forge.open_commit(Some("f".repeat(40)), cx)
    });
    cx.run_until_parked();
    assert!(
        cx.find("forge-commit-refused").is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(!cx.is_reading("Reading the commit"));
    let asked = cx.host().requests::<Ask>().len();
    press(&mut cx, "forge-commit-retry");
    assert!(
        cx.host().requests::<Ask>().len() > asked,
        "Retry asks again"
    );
}

#[test]
fn forge_fits_every_phone() {
    let mut cx = phone("reviewed");
    testing::sweep(&mut cx, |cx| {
        assert_eq!(cx.back_handler(), None, "nothing to go back to");
        press(cx, "forge-new-repo");
        cx.simulate_back();
        press(cx, "forge-repo-project");
        press(cx, "forge-dock-about");
        cx.simulate_back();
        press(cx, "forge-ref-picker");
        cx.simulate_dismiss("forge-ref-picker-sheet");
        for tab in ["code", "commits", "changes", "refs", "settings"] {
            press(cx, &format!("forge-tab-{tab}"));
        }
        press(cx, "forge-settings-head");
        cx.simulate_dismiss("forge-settings-head-sheet");
        press(cx, "forge-grant");
        cx.simulate_dismiss("forge-grant-sheet");
        press(cx, "forge-tab-commits");
        press(cx, "forge-commit-26607f522099476177a45a8058a93108fba5a84d");
        cx.simulate_back();
        cx.run_until_parked();
        press(cx, "forge-tab-code");
        press(cx, "forge-tree-README.md");
        cx.simulate_back();
        cx.run_until_parked();
        press(cx, "forge-tree-src");
        cx.simulate_back();
        cx.run_until_parked();
        press(cx, "forge-tab-changes");
        press(cx, "forge-new-change");
        press(cx, "forge-change-from");
        cx.simulate_dismiss("forge-change-from-sheet");
        press(cx, "forge-change-add-reviewer");
        cx.simulate_dismiss("forge-reviewers-sheet");
        cx.simulate_back();
        cx.run_until_parked();
        press(cx, "forge-change-project-1");
        press(cx, "forge-change-actions");
        press(cx, "forge-change-close");
        cx.simulate_dismiss("forge-change-actions-sheet");
        for tab in ["commits", "details", "files"] {
            press(cx, &format!("forge-change-tab-{tab}"));
        }
        press(cx, "forge-all-files");
        cx.simulate_back();
        cx.run_until_parked();
        press(cx, "forge-file-src/lib.rs");
        press(cx, "forge-start-review");
        press(cx, "forge-finish-review");
        cx.simulate_dismiss("forge-finish-sheet");
        press(cx, "forge-discard-review");
        let mut popped = 0;
        while cx.back_handler().is_some() {
            cx.simulate_back();
            cx.run_until_parked();
            popped += 1;
            assert!(popped < 8, "Back never reaches the root");
        }
        assert!(cx.find("forge-page-repos").is_some());
    });
}

#[test]
fn a_pointer_keeps_the_desktop_at_every_width() {
    let (mut cx, _) = opened("default");
    for width in [360., 640., 1180.] {
        cx.simulate_resize(width, 760.);
        cx.run_until_parked();
        assert!(cx.find("forge-columns").is_some(), "the desktop at {width}");
        assert!(
            cx.find("forge-page-repo").is_none(),
            "no phone page at {width}"
        );
    }
}

#[test]
fn an_archived_repository_wears_its_badge_on_the_phone() {
    let mut cx = phone("archived");
    press(&mut cx, "forge-repo-project");
    assert!(cx.find("forge-repo-archived").is_some(), "{:?}", cx.texts());
    let mut cx = phone("default");
    press(&mut cx, "forge-repo-project");
    assert!(cx.find("forge-repo-archived").is_none());
}

#[test]
fn a_change_lists_its_checks_under_its_body() {
    let cx = change("default");
    assert!(cx.find("forge-checks-head").is_some(), "{:?}", cx.texts());
    assert!(
        cx.find("forge-checks-preview").is_none(),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("Passed"), "{:?}", cx.texts());
    assert!(cx.find("forge-checks-preview-stale").is_none());
    for moved in ["outdated", "target-moved"] {
        let cx = change(moved);
        assert!(
            cx.find("forge-checks-preview-stale").is_none(),
            "{moved}: {:?}",
            cx.texts()
        );
    }
}

#[test]
fn checks_on_a_change_are_shown_and_read_in_korean_on_both_screens() {
    use forge::CheckState::*;
    let states = [
        (Pending, "진행 중"),
        (Passed, "통과"),
        (Failed, "실패"),
        (Errored, "실행 오류"),
        (Superseded { by: None }, "대체됨"),
    ];
    let desktop = change_screen("default", ChangeTab::Conversation).0;
    for mut cx in [desktop, change("default")] {
        let checks = states.clone();
        cx.host().handle::<Ask>(move |query| {
            let mut answered = answer(&query, "default");
            if let Reply::Statuses { page, .. } = &mut answered {
                page.items = checks
                    .iter()
                    .enumerate()
                    .map(|(i, (state, _))| forge::CommitStatus {
                        reporter: forge::Principal::Account(1),
                        context: format!("job-{i}"),
                        state: state.clone(),
                        url: None,
                        height: 1,
                    })
                    .collect();
            }
            Ok(answered)
        });
        cx.host().stand::<forge::Forge>().moved();
        cx.simulate_locale(&["ko-KR"]);
        cx.run_until_parked();
        for (i, (_, word)) in states.iter().enumerate() {
            let row = format!("forge-check-head-Ada-job-{i}");
            let badge = cx.node(&format!("{row}-state"));
            let [wire::Node::Text(text)] = badge.children() else {
                panic!("expected a badge on {row}");
            };
            assert_eq!(text.content, *word);
            let mark = cx.interactivity(&format!("{row}-mark"));
            assert_eq!(mark.aria.label.as_deref(), Some(*word));
            let said = format!("Ada / job-{i}. {word}");
            let label = &cx.interactivity(&row).aria.label;
            assert_eq!(label.as_deref(), Some(said.as_str()));
        }
    }
}

fn is_closing(mark: &wire::Node) -> bool {
    let motion = mark.interactivity().and_then(|mark| mark.motion.as_ref());
    motion.is_some_and(|motion| motion.enter.is_some()) || mark.children().iter().any(is_closing)
}

#[test]
fn a_check_that_ends_while_shown_closes_its_ring_and_one_ended_before_stands_closed() {
    let desktop = change_screen("default", ChangeTab::Conversation).0;
    for mut cx in [desktop, change("default")] {
        let closing = |cx: &TestAppContext, check: &str| {
            is_closing(cx.node(&format!("forge-check-head-{check}-mark")))
        };
        assert!(!closing(&cx, "Rae-check.toml#check") && !closing(&cx, "Ada-build.sh#lane"));
        cx.host().handle::<Ask>(|query| {
            let mut answered = answer(&query, "default");
            if let Reply::Statuses { page, .. } = &mut answered {
                let ends =
                    |check: &mut forge::CommitStatus| check.state = forge::CheckState::Passed;
                page.items.iter_mut().for_each(ends);
            }
            Ok(answered)
        });
        cx.host().stand::<forge::Forge>().moved();
        cx.run_until_parked();
        assert!(closing(&cx, "Rae-check.toml#check"), "{:?}", cx.texts());
        assert!(!closing(&cx, "Ada-build.sh#lane"));
    }
}

#[test]
fn a_change_a_link_landed_on_names_its_repository_and_opens_it_in_a_visit_of_its_own() {
    use view::methods::{HostNavigate, HostRoute, Navigation};
    let (mut cx, view) = phone_view("default");
    let link = "project/change/1".to_owned();
    cx.host().stream::<HostRoute>().send(link);
    cx.run_until_parked();
    let way = format!("{:?}", cx.node("forge-page-change-list"));
    assert!(way.contains("project"), "{way}");
    press(&mut cx, "forge-page-change-list");
    let place = view.read(|forge| {
        assert_eq!(forge.nav().change, None);
        assert_eq!(forge.repo_name(), "project");
        forge.page_name()
    });
    assert!(cx.find("forge-page-repo").is_some(), "{:?}", cx.texts());
    let steps = cx.host().requests::<HostNavigate>();
    assert_eq!(steps.last(), Some(&Navigation::Visit(place)));
}
