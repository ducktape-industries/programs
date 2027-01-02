//! What a press on a page of Forge opens, copies, reads again or puts away, on both designs.
use super::phone_tests::{change, phone, refuse_writes, repository};
use super::{answer, booted, change_screen, configure, focused, opened, opened_as};
use crate::api::Ask;
use crate::state::ChangeTab;
use crate::words;
use forge::{ChangeState, CheckState, CommitStatus, Principal, Query, Reply, Revision};
use view::host::Error;
use view::methods::{ClipboardWrite, LinkPlace, Query as Asked};
use view::testing::TestAppContext;
use view::wire::Node;

const NETWORK: &str = "duck://testnet-0a1b2c3d";
const COMMIT: &str = "26607f522099476177a45a8058a93108fba5a84d";
const CONTEXT: &str = "gates.toml#tests";
const MERGED: &str = "7d1c0b6a5f4e3d2c1b0a99887766554433221100";
const LOG: &str = "/home/ducktape-industries/forge-ci/checks/programs/c/gates/tests-1/log";

fn press(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

fn is_drawn(cx: &TestAppContext, key: &str) -> bool {
    cx.find(key).is_some()
}

fn answers_all_but(cx: &TestAppContext, refused: fn(&Query) -> bool) {
    cx.host().handle::<Ask>(move |query| match refused(&query) {
        true => Err(Error::new("internal", "forge is behind")),
        false => Ok(answer(&query, "default")),
    });
}

fn checked(cx: &mut TestAppContext, url: &'static str) {
    cx.host().handle::<Ask>(move |query| {
        let mut answered = answer(&query, "default");
        if let Reply::Statuses { page, .. } = &mut answered {
            page.items = vec![CommitStatus {
                reporter: Principal::Root,
                context: CONTEXT.to_owned(),
                state: CheckState::Failed,
                url: Some(url.to_owned()),
                height: 1,
            }];
        }
        Ok(answered)
    });
    cx.host().stand::<forge::Forge>().moved();
    cx.run_until_parked();
}

#[test]
fn a_checks_log_opens_in_files_from_its_row() {
    let (desktop, view) = change_screen("default", ChangeTab::Conversation);
    let who = view.read(|forge| forge.principal_name(&Principal::Root));
    let row = format!("forge-check-head-{who}-{CONTEXT}");
    let kept = format!("{NETWORK}/@ducktape-industries/files{LOG}");
    for (mut cx, key) in [(desktop, format!("{row}-log")), (change("default"), row)] {
        cx.host()
            .fills(files_trait::NAME, Some("ducktape-industries/files"));
        checked(&mut cx, LOG);
        assert!(!cx.has_text(LOG), "{key}: {:?}", cx.texts());
        press(&mut cx, &key);
        let gone_to = cx.host().visited(LinkPlace::Here);
        assert_eq!(gone_to, std::slice::from_ref(&kept), "{key}");

        checked(&mut cx, "job 7");
        assert!(cx.has_text("job 7"), "{key}: {:?}", cx.texts());
    }
}

#[test]
fn checks_that_could_not_be_read_are_read_again_by_a_press() {
    let to_the_change = [
        (opened("default").0, "forge-change-1"),
        (repository("default"), "forge-change-project-1"),
    ];
    for (mut cx, row) in to_the_change {
        answers_all_but(&cx, |query| matches!(query, Query::Statuses { .. }));
        press(&mut cx, "forge-tab-changes");
        press(&mut cx, row);
        assert!(is_drawn(&cx, "forge-checks-refused"), "{:?}", cx.texts());
        answers_all_but(&cx, |_| false);
        press(&mut cx, "forge-checks-retry");
        assert!(!is_drawn(&cx, "forge-checks-refused"), "{:?}", cx.texts());
        assert!(cx.has_text("1 of 2 passed"), "{:?}", cx.texts());
    }
}

#[test]
fn a_change_that_could_not_be_compared_is_compared_again_by_a_press() {
    let to_the_change = [
        (opened("default").0, "forge-change-1"),
        (repository("default"), "forge-change-project-1"),
    ];
    for (mut cx, row) in to_the_change {
        answers_all_but(&cx, |query| matches!(query, Query::Compare { .. }));
        press(&mut cx, "forge-tab-changes");
        press(&mut cx, row);
        press(&mut cx, "forge-change-tab-files");
        assert!(is_drawn(&cx, "forge-compare-refused"), "{:?}", cx.texts());
        assert!(!is_drawn(&cx, "forge-files-comparing"));
        answers_all_but(&cx, |_| false);
        press(&mut cx, "forge-compare-retry");
        assert!(!is_drawn(&cx, "forge-compare-refused"), "{:?}", cx.texts());
        assert!(!is_drawn(&cx, "forge-files-comparing"), "{:?}", cx.texts());
    }
}

#[test]
fn a_closed_change_whose_branch_is_gone_says_so_and_compares_nothing() {
    let to_the_change = [
        (opened("default").0, "forge-change-1"),
        (repository("default"), "forge-change-project-1"),
    ];
    for (mut cx, row) in to_the_change {
        cx.host().handle::<Ask>(|query| {
            let mut answered = answer(&query, "default");
            if let Reply::Change {
                change,
                source_head,
                ..
            } = &mut answered
            {
                change.state = ChangeState::Closed;
                *source_head = None;
            }
            Ok(answered)
        });
        press(&mut cx, "forge-tab-changes");
        press(&mut cx, row);
        for tab in ["forge-change-tab-files", "forge-change-tab-commits"] {
            press(&mut cx, tab);
            assert!(cx.has_text("Branch feature is gone"), "{:?}", cx.texts());
            assert!(!is_drawn(&cx, "forge-files-comparing"), "{tab}");
        }
        assert!(!cx.is_reading(words::COMPARING.said()), "{:?}", cx.texts());
    }
}

#[test]
fn a_conversation_that_could_not_be_read_is_read_again_by_a_press() {
    let to_the_change = [
        (opened("default").0, "forge-change-1"),
        (repository("default"), "forge-change-project-1"),
    ];
    for (mut cx, row) in to_the_change {
        let host = cx.host();
        host.handle::<Asked<messaging_trait::Asked>>(|query| match query {
            messaging_trait::Query::Messages { .. } => {
                Err(Error::new("not_connected", "the node is not connected"))
            }
            query => Ok(super::chat_answer(query)),
        });
        press(&mut cx, "forge-tab-changes");
        press(&mut cx, row);
        assert!(
            is_drawn(&cx, "forge-conversation-refused"),
            "{:?}",
            cx.texts()
        );
        cx.host()
            .handle::<Asked<messaging_trait::Asked>>(|query| Ok(super::chat_answer(query)));
        press(&mut cx, "forge-conversation-retry");
        assert!(cx.has_text("Reading it now"), "{:?}", cx.texts());
    }
}

#[test]
fn a_folder_that_could_not_be_read_is_read_again_from_its_row() {
    let mut cx = opened("default").0;
    press(&mut cx, "forge-ref-picker");
    press(&mut cx, "forge-ref-refs/heads/clean");
    press(&mut cx, "forge-tab-code");
    answers_all_but(
        &cx,
        |query| matches!(query, Query::Tree { path, .. } if path == b"src"),
    );
    press(&mut cx, "forge-tree-src");
    assert!(is_drawn(&cx, "forge-tree-src-refused"), "{:?}", cx.texts());
    cx.simulate_input("forge-tree-search", "nowhere");
    cx.run_until_parked();
    let is_said = is_drawn(&cx, "forge-tree-no-file");
    assert!(!is_said, "the folder nobody read may hold it");
    cx.simulate_input("forge-tree-search", "");
    answers_all_but(&cx, |_| false);
    press(&mut cx, "forge-tree-src-retry");
    assert!(!is_drawn(&cx, "forge-tree-src-refused"), "{:?}", cx.texts());
    assert!(is_drawn(&cx, "forge-tree-src"), "{:?}", cx.texts());
}

#[test]
fn a_press_for_more_says_it_is_reading_and_reads_again_what_was_refused() {
    let is_past_the_first = |query: &Query| match query {
        Query::RepoCards { page } => page.after.is_some(),
        _ => false,
    };
    let answers = |cx: &TestAppContext| {
        cx.host()
            .handle::<Ask>(|query| Ok(answer(&query, "many-cards")));
    };
    for mut cx in [booted("many-cards").0, phone("many-cards")] {
        cx.run_until_parked();
        cx.host()
            .handle::<Ask>(move |query| match is_past_the_first(&query) {
                true => Err(Error::new("internal", "forge is behind")),
                false => Ok(answer(&query, "many-cards")),
            });
        press(&mut cx, "forge-repos-more");
        assert!(
            is_drawn(&cx, "forge-repos-more-refused"),
            "{:?}",
            cx.texts()
        );

        cx.host().never::<Ask>();
        press(&mut cx, "forge-repos-more-retry");
        assert!(cx.interactivity("forge-repos-more").aria.busy);
        assert!(!is_drawn(&cx, "forge-repos-more-refused"));

        answers(&cx);
        cx.host().answer_held::<Ask>();
        cx.run_until_parked();
        assert!(!cx.interactivity("forge-repos-more").aria.busy);
        assert!(!is_drawn(&cx, "forge-repos-more-refused"));
    }
}

fn to_the_repository() -> [(TestAppContext, &'static str); 2] {
    [
        (booted("default").0, "forge-repo-project-open"),
        (phone("default"), "forge-repo-project"),
    ]
}

#[test]
fn a_repository_the_network_has_not_says_so_and_leads_to_those_it_has() {
    for (mut cx, row) in to_the_repository() {
        cx.host().handle::<Ask>(|query| match query {
            Query::RepoCards { .. } => Ok(answer(&query, "default")),
            _ => Err(Error::new("not_found", "no repository named project")),
        });
        press(&mut cx, row);
        let said = "No repository named project";
        assert!(cx.has_text(said), "{:?}", cx.texts());
        for gone in ["forge-tabs", "forge-tab-readme", "forge-repo-copy"] {
            assert!(!is_drawn(&cx, gone), "{gone}: {:?}", cx.texts());
        }
        if row.ends_with("-open") {
            assert_eq!(focused(&cx).as_deref(), Some("forge-absent-list"));
        }
        press(&mut cx, "forge-absent-list");
        assert!(!cx.has_text(said), "{:?}", cx.texts());
        assert!(is_drawn(&cx, row), "{:?}", cx.texts());
    }
}

#[test]
fn a_branch_that_could_not_be_read_says_why_on_every_tab_and_is_read_again_by_a_press() {
    for (mut cx, row) in to_the_repository() {
        answers_all_but(&cx, |query| matches!(query, Query::RefsNamed { .. }));
        press(&mut cx, row);
        let says_why = |cx: &TestAppContext| cx.has_text("forge is behind");
        for tab in ["readme", "code", "commits"] {
            press(&mut cx, &format!("forge-tab-{tab}"));
            assert!(says_why(&cx), "{tab}: {:?}", cx.texts());
        }
        answers_all_but(&cx, |_| false);
        press(&mut cx, "forge-log-retry");
        assert!(!says_why(&cx), "{:?}", cx.texts());
        assert!(is_drawn(&cx, "forge-log"), "{:?}", cx.texts());
    }
}

fn answers_past(cx: &TestAppContext, held: fn(&Query) -> bool) {
    cx.host()
        .handle_or_hold::<Ask>(move |query| (!held(&query)).then(|| Ok(answer(&query, "default"))));
    cx.host().answer_held::<Ask>();
}

#[test]
fn a_repository_opens_under_one_notice_until_its_readme_is_read() {
    let reads: [fn(&Query) -> bool; 3] = [
        |query| {
            matches!(
                query,
                Query::RefsNamed { .. } | Query::Tree { .. } | Query::Blob { .. }
            )
        },
        |query| matches!(query, Query::Tree { .. } | Query::Blob { .. }),
        |query| matches!(query, Query::Blob { .. }),
    ];
    for (mut cx, row) in to_the_repository() {
        answers_past(&cx, reads[0]);
        press(&mut cx, row);
        for held in reads {
            answers_past(&cx, held);
            cx.run_until_parked();
            assert!(is_drawn(&cx, "forge-readme-loading"), "{:?}", cx.texts());
            assert_eq!(cx.reading(), [words::READING_README.said]);
        }
        answers_past(&cx, |_| false);
        cx.run_until_parked();
        assert!(!is_drawn(&cx, "forge-readme-loading"), "{:?}", cx.texts());
    }
}

fn said_in(node: &Node) -> Vec<&str> {
    let within = node.children().iter().flat_map(said_in);
    node.text().into_iter().chain(within).collect()
}

#[test]
fn the_changes_tab_counts_from_the_list_until_the_repository_is_counted() {
    for (mut cx, row) in to_the_repository() {
        let Reply::RepoCards { page, .. } = answer(&crate::sync::repos_query(), "default") else {
            panic!("a page of cards");
        };
        let listed = page.items[0].open_changes.to_string();
        answers_past(&cx, |query| matches!(query, Query::RepoCard { .. }));
        press(&mut cx, row);
        let said = said_in(cx.node("forge-tab-changes"));
        assert_eq!(said, ["Changes", listed.as_str()]);
    }
}

#[test]
fn about_says_why_the_repository_or_its_writers_could_not_be_read_and_reads_them_again() {
    for (mut cx, row) in to_the_repository() {
        answers_all_but(&cx, |query| matches!(query, Query::Repo { .. }));
        cx.host()
            .refuse::<Asked<ownership_role::Contract>>("internal", "ownership is behind");
        press(&mut cx, row);
        press(&mut cx, "forge-dock-about");
        assert!(is_drawn(&cx, "forge-about-refused"), "{:?}", cx.texts());
        answers_all_but(&cx, |_| false);
        press(&mut cx, "forge-about-retry");
        assert!(!is_drawn(&cx, "forge-about-refused"), "{:?}", cx.texts());
        assert!(
            is_drawn(&cx, "forge-about-writers-refused"),
            "{:?}",
            cx.texts()
        );
        configure(&mut cx, "default");
        press(&mut cx, "forge-about-writers-retry");
        assert!(!is_drawn(&cx, "forge-about-writers-refused"));
        assert!(cx.has_text("Wren"), "{:?}", cx.texts());
    }
}

#[test]
fn a_name_no_repository_has_says_so_beside_the_one_open() {
    let mut cx = opened("default").0;
    cx.simulate_input("forge-rail-search", "zzz");
    cx.run_until_parked();
    let said = say!(no_repository_here_has_this);
    assert!(cx.has_text(said), "{:?}", cx.texts());
    cx.simulate_input("forge-rail-search", "");
    cx.run_until_parked();
    assert!(!cx.has_text(said), "{:?}", cx.texts());
}

#[test]
fn a_name_no_member_has_says_so_where_write_access_is_granted() {
    let mut cx = opened_as("default", 1).0;
    press(&mut cx, "forge-tab-settings");
    assert!(
        !cx.has_text(say!(no_member_has_this_name)),
        "{:?}",
        cx.texts()
    );
    cx.simulate_input("forge-settings-grant-input", "zzz");
    cx.run_until_parked();
    assert!(
        cx.has_text(say!(no_member_has_this_name)),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_write_that_was_refused_goes_once_it_was_read_or_by_its_own_press() {
    for is_read in [false, true] {
        let mut cx = opened_as("default", 1).0;
        refuse_writes(&mut cx);
        press(&mut cx, "forge-tab-settings");
        press(&mut cx, "forge-settings-force");
        press(&mut cx, "forge-settings-save");
        assert!(is_drawn(&cx, "forge-pending-1"), "{:?}", cx.texts());
        assert!(cx.lies_over_content("forge-pending-1"));
        match is_read {
            true => cx.simulate_seconds(15),
            false => press(&mut cx, "forge-pending-1-dismiss"),
        }
        assert!(!is_drawn(&cx, "forge-pending-1"), "{:?}", cx.texts());
    }
}

#[test]
fn a_line_comment_opens_the_file_it_stands_on() {
    let (mut cx, view) = change_screen("reviewed", ChangeTab::Conversation);
    let review = view.read(|forge| {
        let (_, _, _, reviews) = forge.change().expect("the change landed");
        let mut reviews = reviews.items.iter();
        let review = reviews.find(|review| !review.draft.comments.is_empty());
        review.map(|review| review.id).expect("one is on a line")
    });
    press(&mut cx, &format!("forge-review-{review}-comment-0"));
    view.read(|forge| {
        assert_eq!(forge.nav().change_tab, ChangeTab::Files);
        assert_eq!(forge.nav().diff_path.as_deref(), Some(&b"src/lib.rs"[..]));
    });
}

#[test]
fn a_commits_parent_opens_from_its_facts() {
    let (mut cx, view) = change_screen("default", ChangeTab::Commits);
    press(&mut cx, &format!("forge-commit-{COMMIT}"));
    let commit = view.read(|forge| forge.commit(COMMIT));
    let parent = commit.expect("the commit landed").parents.remove(0);
    press(&mut cx, &format!("forge-commit-parent-{parent}"));
    view.read(|forge| assert_eq!(forge.nav().commit, Some(parent)));
}

#[test]
fn what_a_person_takes_from_forge_is_copied_whole() {
    let address = format!("{NETWORK}/@ducktape-industries/forge/project");
    let copies = |mut cx: TestAppContext, key: &str, whole: &str| {
        cx.host().handle::<ClipboardWrite>(|_| Ok(()));
        press(&mut cx, key);
        let copied = cx.host().requests::<ClipboardWrite>();
        assert_eq!(copied, [whole.to_owned()], "{key}");
    };
    copies(opened("default").0, "forge-repo-copy", &address);
    let of_the_change = change_screen("default", ChangeTab::Conversation).0;
    copies(of_the_change, "forge-change-from", "feature");

    let mut on_a_commit = change_screen("default", ChangeTab::Commits).0;
    press(&mut on_a_commit, &format!("forge-commit-{COMMIT}"));
    copies(on_a_commit, "forge-commit-copy", COMMIT);
    let mut on_a_phone = repository("default");
    press(&mut on_a_phone, "forge-tab-commits");
    press(&mut on_a_phone, &format!("forge-commit-{COMMIT}"));
    copies(on_a_phone, "forge-commit-copy", COMMIT);

    let push = format!("git push {address} main");
    for mut cx in [opened("unborn").0, repository("unborn")] {
        press(&mut cx, "forge-tab-code");
        copies(cx, "forge-push-copy", &push);
    }
}

#[test]
fn an_empty_repository_says_how_git_is_set_up_before_the_first_push() {
    for mut cx in [opened("unborn").0, repository("unborn")] {
        press(&mut cx, "forge-tab-code");
        press(&mut cx, "forge-git-guide");
        let visited = cx.host().visited(LinkPlace::Here);
        assert_eq!(visited, ["https://ducktape.industries/docs/git"]);
    }
}

#[test]
fn an_empty_repository_leads_to_the_guide_of_whoever_the_network_gets_ducktape_from() {
    for mut cx in [opened("unborn").0, repository("unborn")] {
        cx.host().handle::<Asked<profile_trait::Asked>>(|query| {
            let profile_trait::Query::Entries { names } = query else {
                panic!("unexpected profile query: {query:?}");
            };
            assert_eq!(names, [profile_trait::PUBLISHER]);
            let site = profile_trait::Value::Text("https://ducktape.example.org".into());
            Ok(profile_trait::Reply::Entries(vec![Some(site)]))
        });
        cx.run_until_parked();
        press(&mut cx, "forge-tab-code");
        press(&mut cx, "forge-git-guide");
        let visited = cx.host().visited(LinkPlace::Here);
        assert_eq!(visited, ["https://ducktape.example.org/docs/git"]);
    }
}

#[test]
fn a_search_over_changes_that_finds_none_says_where_it_looked() {
    for mut cx in [opened("default").0, repository("default")] {
        press(&mut cx, "forge-tab-changes");
        cx.simulate_input("forge-changes-search", "nothing like this");
        cx.run_until_parked();
        assert!(cx.has_text("No change found"), "{:?}", cx.texts());
        let looked = "No title under Open matches. Only titles are searched.";
        assert!(cx.has_text(looked), "{:?}", cx.texts());
    }
}

#[test]
fn a_change_merged_as_another_commit_keeps_what_was_said_of_its_own_head() {
    let to_the_change = [
        (opened("default").0, "forge-change-1"),
        (repository("default"), "forge-change-project-1"),
    ];
    for (mut cx, row) in to_the_change {
        cx.host().handle::<Ask>(|query| {
            let mut answered = answer(&query, "reviewed");
            if let Reply::Change {
                change,
                source_head,
                target_head,
                ..
            } = &mut answered
            {
                change.state = ChangeState::Merged;
                change.merge_oid = Some(MERGED.to_owned());
                change.merged_heads = Some(forge::MergedHeads {
                    source: source_head.replace(MERGED.to_owned()).unwrap(),
                    target: target_head.clone().unwrap(),
                });
            }
            Ok(answered)
        });
        press(&mut cx, "forge-tab-changes");
        press(&mut cx, row);
        if is_drawn(&cx, "forge-change-tab-details") {
            press(&mut cx, "forge-change-tab-details");
        }
        let said = cx.texts();
        let says = |words: &str| said.iter().any(|text| text.contains(words));
        assert!(says("Merged as"), "{said:?}");
        assert!(!says("utdated"), "{said:?}");
        assert!(!says("Mergeability"), "{said:?}");
    }
}

#[test]
fn a_form_opened_again_forgets_what_was_wrong_with_it() {
    let (mut cx, _) = opened("default");
    press(&mut cx, "forge-tab-refs");
    press(&mut cx, "forge-compare-refs/heads/clean");
    press(&mut cx, "forge-change-submit");
    assert!(cx.has_text("A change needs a title"), "{:?}", cx.texts());
    press(&mut cx, "forge-change-cancel");
    press(&mut cx, "forge-tab-refs");
    press(&mut cx, "forge-compare-refs/heads/clean");
    assert!(is_drawn(&cx, "forge-change-title"));
    assert!(!cx.has_text("A change needs a title"), "{:?}", cx.texts());
}

#[test]
fn a_form_sent_without_its_name_puts_the_keys_where_it_is_typed() {
    let holds_the_keys = |cx: &TestAppContext| cx.focused()?.key().map(str::to_owned);
    let mut cx = booted("default").0;
    press(&mut cx, "forge-new-repo");
    cx.simulate_focus("forge-new-repo-submit");
    press(&mut cx, "forge-new-repo-submit");
    let held = holds_the_keys(&cx);
    assert_eq!(held.as_deref(), Some("forge-new-repo-name"));

    let mut cx = opened("default").0;
    press(&mut cx, "forge-tab-refs");
    press(&mut cx, "forge-compare-refs/heads/clean");
    cx.simulate_focus("forge-change-submit");
    press(&mut cx, "forge-change-submit");
    let held = holds_the_keys(&cx);
    assert_eq!(held.as_deref(), Some("forge-change-title"));
}

#[test]
fn a_sheet_of_refs_that_lists_none_says_so() {
    let mut cx = repository("default");
    press(&mut cx, "forge-ref-picker");
    cx.simulate_input("forge-ref-picker-filter", "zzz");
    cx.run_until_parked();
    assert!(cx.has_text("No branches match"), "{:?}", cx.texts());

    let mut cx = repository("default");
    press(&mut cx, "forge-tab-settings");
    press(&mut cx, "forge-settings-head");
    press(&mut cx, "forge-settings-head-tags");
    assert!(
        cx.has_text(say!(default_head_is_always_branch)),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_dropdown_hangs_under_its_button_wherever_it_was_pressed() {
    let (mut cx, view) = opened("default");
    cx.simulate_bounds("forge-ref-picker-place", (40., 100.), (120., 28.));
    press(&mut cx, "forge-ref-picker");
    let at = view.read(|forge| forge.on_page.dropdown.as_ref().map(|menu| menu.at));
    assert_eq!(at, Some((40., 132.)));
}

#[test]
fn a_change_whose_author_is_not_named_yet_says_its_branches_alone() {
    let listed = super::changes(&forge::ChangeFilter::default(), "default");
    let summary = &listed[0];
    let ends = words::wanted(summary, "");
    assert!(!ends.contains('·'), "{ends}");
    assert_eq!(words::wanted(summary, "ada"), format!("{ends} · ada"));
}

fn times_it_says_how_they_compare(cx: &TestAppContext) -> usize {
    let two = Query::Compare {
        repo: "project".into(),
        from: Revision::Ref(b"refs/heads/clean".to_vec()),
        into: Revision::Ref(b"refs/heads/main".to_vec()),
    };
    let Reply::Compare { comparison, .. } = answer(&two, "default") else {
        panic!("the fixture compares two branches");
    };
    let said = words::compared(&comparison);
    cx.texts().iter().filter(|text| **text == said).count()
}

#[test]
fn compare_opens_a_change_that_says_how_its_branches_stand_with_no_other_press() {
    const SHAPE: &str = "forge-ref-comparing-new-change";
    for mut cx in [opened("default").0, repository("default")] {
        cx.host().handle_or_hold::<Ask>(|query| {
            let is_answered = !matches!(query, Query::Compare { .. });
            is_answered.then(|| Ok(answer(&query, "default")))
        });
        press(&mut cx, "forge-tab-refs");
        press(&mut cx, "forge-compare-refs/heads/clean");
        assert!(is_drawn(&cx, SHAPE), "{:?}", cx.texts());
        let without = times_it_says_how_they_compare(&cx);
        cx.host()
            .handle::<Ask>(|query| Ok(answer(&query, "default")));
        cx.host().answer_held::<Ask>();
        cx.run_until_parked();
        assert!(!is_drawn(&cx, SHAPE), "{:?}", cx.texts());
        assert_eq!(
            times_it_says_how_they_compare(&cx),
            without + 1,
            "{:?}",
            cx.texts()
        );
    }
}

#[test]
fn a_new_change_whose_branches_do_not_compare_says_why() {
    for mut cx in [opened("default").0, repository("default")] {
        answers_all_but(&cx, |query| matches!(query, Query::Compare { .. }));
        press(&mut cx, "forge-tab-refs");
        press(&mut cx, "forge-compare-refs/heads/clean");
        assert!(cx.has_text("forge is behind"), "{:?}", cx.texts());
    }
}

#[test]
fn a_branch_still_compared_says_so_in_its_own_row() {
    for mut cx in [opened("default").0, repository("default")] {
        cx.host().handle_or_hold::<Ask>(|query| {
            let is_answered = !matches!(query, Query::Compares { .. });
            is_answered.then(|| Ok(answer(&query, "default")))
        });
        press(&mut cx, "forge-tab-refs");
        let said = cx.texts();
        assert!(!cx.has_text("Comparing branches"), "{said:?}");
        assert!(cx.is_reading(say!(comparing)), "{said:?}");
    }
}
