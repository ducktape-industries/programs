//! A place that shows one page after another keeps the one before until the next is read, on both
//! designs: no page is empty for a moment, and what is said beside it stands still.
use super::phone_tests::{change, repository};
use super::*;
use identity_role::Reference;
use view::design;

const COMMIT: &str = "forge-commit-26607f522099476177a45a8058a93108fba5a84d";

fn press(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

fn pages(cx: &TestAppContext, place: &str) -> Vec<String> {
    let pages = cx.node(place).children().iter();
    let named = pages.filter_map(|page| page.key());
    named.map(str::to_owned).collect()
}

fn answers(cx: &mut TestAppContext) {
    cx.host()
        .handle::<Ask>(|query| Ok(answer(&query, "default")));
    cx.host().answer_held::<Ask>();
    cx.run_until_parked();
}

fn said_in(node: &wire::Node) -> Vec<&str> {
    let within = node.children().iter().flat_map(said_in);
    node.text().into_iter().chain(within).collect()
}

fn on_both() -> [TestAppContext; 2] {
    [opened("default").0, repository("default")]
}

#[test]
fn the_list_stands_until_the_repository_and_that_until_the_change_is_read() {
    let mut cx = booted("default").0;
    cx.host().never::<Ask>();
    press(&mut cx, "forge-repo-project-open");
    let columns = "forge-columns";
    assert_eq!(pages(&cx, columns), ["every repository", "a repository"]);
    answers(&mut cx);
    assert_eq!(pages(&cx, columns), ["a repository"]);

    press(&mut cx, "forge-tab-changes");
    cx.host().never::<Ask>();
    press(&mut cx, "forge-change-1");
    assert_eq!(pages(&cx, columns), ["a repository"], "the rail stands");
    let shown = "forge-shown";
    let project = "repo/project";
    assert_eq!(pages(&cx, shown), [project, "change/project#1"]);
    answers(&mut cx);
    assert_eq!(pages(&cx, shown), ["change/project#1"]);
}

#[test]
fn a_tab_stands_until_the_branch_picked_is_read() {
    let place = "forge-tab-shown";
    for tab in ["readme", "code", "commits"] {
        for mut cx in on_both() {
            press(&mut cx, &format!("forge-tab-{tab}"));
            press(&mut cx, "forge-ref-picker");
            cx.host().never::<Ask>();
            press(&mut cx, "forge-ref-refs/heads/clean");
            let picked = format!("{tab} refs/heads/clean");
            let before = format!("{tab} refs/heads/main");
            assert_eq!(pages(&cx, place), [before, picked.clone()]);
            answers(&mut cx);
            assert_eq!(pages(&cx, place), [picked]);
        }
    }
}

#[test]
fn the_tab_pressed_is_picked_at_once_over_the_page_that_stands() {
    for mut cx in on_both() {
        cx.host().never::<Ask>();
        press(&mut cx, "forge-tab-changes");
        let place = "forge-tab-shown";
        assert_eq!(pages(&cx, place), ["readme refs/heads/main", "changes"]);
        let tab = cx.interactivity("forge-tab-changes");
        assert_eq!(tab.aria.selected, Some(true));
        answers(&mut cx);
        assert_eq!(pages(&cx, place), ["changes"]);
    }
}

#[test]
fn a_list_stands_until_the_rows_of_the_choice_pressed_are_read() {
    for mut cx in on_both() {
        press(&mut cx, "forge-tab-changes");
        cx.host().never::<Ask>();
        press(&mut cx, "forge-filter-closed");
        let place = "forge-changes-shown";
        assert_eq!(pages(&cx, place), ["open", "closed"]);
        answers(&mut cx);
        assert_eq!(pages(&cx, place), ["closed"]);
    }
    let mut cx = repository("default");
    press(&mut cx, "forge-tab-refs");
    cx.host().never::<Ask>();
    press(&mut cx, "forge-refs-tags");
    let place = "forge-refs-shown";
    assert_eq!(pages(&cx, place), ["branches", "tags"]);
    answers(&mut cx);
    assert_eq!(pages(&cx, place), ["tags"]);
}

#[test]
fn a_list_asks_at_once_for_every_name_it_waits_for() {
    const MANY: &str = "many-changes";
    const PEOPLE: std::ops::Range<u64> = 1000..1040;
    for mut cx in [opened(MANY).0, repository(MANY)] {
        cx.host().handle::<Ask>(|query| {
            let mut answered = answer(&query, MANY);
            if let Reply::ChangesListed(page) = &mut answered {
                for (change, author) in page.items.iter_mut().zip(PEOPLE.cycle()) {
                    change.author = forge::Principal::Account(author);
                }
            }
            Ok(answered)
        });
        press(&mut cx, "forge-tab-changes");
        let asked = cx.host().requests::<ProgramQuery<Identity>>().into_iter();
        let of_people = asked.filter_map(|query| match query {
            identity_role::Query::Who { are } => {
                let is_one = |who: &&Reference| matches!(who, Reference::Account(number) if PEOPLE.contains(number));
                Some(are.iter().filter(is_one).count())
            }
            _ => None,
        });
        let of_people: Vec<usize> = of_people.filter(|people| *people > 0).collect();
        let named: usize = of_people.iter().sum();
        let all = PEOPLE.count();
        assert!(all <= named && named < 2 * all, "in turn: {of_people:?}");
        assert_eq!(pages(&cx, "forge-tab-shown"), ["changes"]);
    }
}

#[test]
fn a_changes_tab_stands_until_the_one_pressed_is_read() {
    let desktop = change_screen("default", ChangeTab::Conversation).0;
    let designs = [
        (desktop, "forge-change-body"),
        (change("default"), "forge-change-tab-shown"),
    ];
    for (mut cx, place) in designs {
        cx.host().never::<Ask>();
        press(&mut cx, "forge-change-tab-commits");
        assert_eq!(pages(&cx, place), ["conversation", "commits"]);
        answers(&mut cx);
        assert_eq!(pages(&cx, place), ["commits"]);
    }
}

fn a_tree() -> TestAppContext {
    let mut cx = opened("default").0;
    press(&mut cx, "forge-ref-picker");
    press(&mut cx, "forge-ref-refs/heads/clean");
    press(&mut cx, "forge-tab-code");
    cx
}

#[test]
fn a_file_stands_until_the_next_is_read() {
    let mut cx = a_tree();
    press(&mut cx, "forge-tree-README.md");
    cx.host().never::<Ask>();
    press(&mut cx, "forge-tree-empty.txt");
    let place = "forge-file-shown";
    assert_eq!(pages(&cx, place), ["file/README.md", "file/empty.txt"]);
    answers(&mut cx);
    assert_eq!(pages(&cx, place), ["file/empty.txt"]);
}

#[test]
fn a_folder_opens_in_one_go_once_it_is_read() {
    let mut cx = a_tree();
    cx.host().never::<Ask>();
    let src = "forge-tree-src";
    let rows = |cx: &TestAppContext| match cx.node("forge-tree-list") {
        wire::Node::UniformList { count, .. } => *count,
        other => panic!("the tree is no list: {other:?}"),
    };
    let shut = rows(&cx);
    press(&mut cx, src);
    assert!(cx.interactivity(src).aria.busy);
    assert_eq!(rows(&cx), shut, "no row says that it is read");
    answers(&mut cx);
    assert!(!cx.interactivity(src).aria.busy);
    assert!(rows(&cx) > shut);
}

#[test]
fn a_change_counts_what_each_tab_holds_whichever_is_open() {
    let tabs = ["conversation", "commits", "files"].map(|tab| format!("forge-change-tab-{tab}"));
    let counts = |cx: &TestAppContext| {
        let said = tabs.iter().map(|tab| said_in(cx.node(tab)).join(" "));
        said.collect::<Vec<_>>()
    };
    let desktop = change_screen("default", ChangeTab::Files).0;
    for mut cx in [desktop, change("default")] {
        let counted = counts(&cx);
        let is_read = |said: &String| said.contains(' ') && !said.ends_with(" 0");
        assert!(counted.iter().all(is_read), "{counted:?}");
        for tab in &tabs {
            press(&mut cx, tab);
            assert_eq!(counts(&cx), counted, "{tab}");
        }
    }
}

#[test]
fn a_long_commit_message_scrolls_over_the_files_it_changed() {
    let mut cx = opened("default").0;
    cx.host().handle::<Ask>(|query| {
        let mut answered = answer(&query, "default");
        if let Reply::Log { page, .. } = &mut answered {
            for commit in &mut page.items {
                let why = "It was counted twice.\n".repeat(80);
                commit.message = format!("Count once\n\n{why}").into_bytes();
            }
        }
        Ok(answered)
    });
    press(&mut cx, "forge-tab-commits");
    press(&mut cx, COMMIT);
    let title = said_in(cx.node("forge-commit-title"));
    assert_eq!(title, ["Count once"]);
    let message = "forge-commit-message";
    let said = said_in(cx.node(message)).concat();
    assert!(said.starts_with("It was counted twice."), "{said}");
    let height = view::testing::drawn_px(cx.style(message).max_size.height);
    assert!(height.is_some_and(|height| height < 200.), "{height:?}");
    assert!(cx.find("forge-commit-diff-files").is_some());
}

#[test]
fn on_a_phone_a_commit_says_its_time_in_one_piece() {
    let mut cx = repository("default");
    press(&mut cx, "forge-tab-commits");
    let Reply::Log { page, .. } = reply("log") else {
        panic!("the log fixture is a log");
    };
    let at = page.items[0].author.time as u64 * 1000;
    let time = format!("{}, {}", design::day(at), design::clock(at));
    let texts = cx.texts();
    assert!(
        texts.iter().any(|text| text.starts_with(&time)),
        "{texts:?}"
    );
}

#[test]
fn on_a_phone_a_review_under_way_is_finished_from_its_files() {
    let mut cx = change("default");
    press(&mut cx, "forge-change-tab-files");
    let finish = "forge-finish-review";
    assert!(cx.find(finish).is_none(), "nobody reviews yet");
    press(&mut cx, "forge-change-tab-conversation");
    press(&mut cx, "forge-start-review");
    press(&mut cx, "forge-change-tab-files");
    press(&mut cx, finish);
    assert!(cx.find("forge-review-body").is_some(), "{:?}", cx.texts());
}

#[test]
fn on_a_phone_a_reply_that_comes_brings_the_conversation_to_its_end() {
    type Talks = messaging_trait::Asked;
    let mut cx = change("default");
    cx.simulate_input("forge-reply", "Looks good");
    press(&mut cx, "forge-reply-send");
    let went_to_the_end = |cx: &TestAppContext| {
        let asked = cx.host().requests::<view::methods::HostWidget>();
        let ends =
            |asked: &wire::WidgetCommand| matches!(asked, wire::WidgetCommand::SnapEnd { .. });
        asked.iter().filter(|asked| ends(asked)).count()
    };
    assert_eq!(went_to_the_end(&cx), 0, "it is not among the lines yet");

    let sent = cx.host().requests::<Submit<Talks>>();
    let [messaging_trait::Op::Post(messaging_trait::Post { message_id, .. })] = sent.as_slice()
    else {
        panic!("one reply is sent: {sent:?}");
    };
    let posted = messaging_trait::Message {
        message_id: message_id.clone(),
        ..message(99, forge::Principal::Account(2), "Looks good")
    };
    cx.host().handle::<ProgramQuery<Talks>>(move |query| {
        let mut answered = chat_answer(query);
        if let messaging_trait::Reply::Messages(page) = &mut answered {
            page.items.insert(0, posted.clone());
        }
        Ok(answered)
    });
    cx.host().stand::<Talks>().moved();
    cx.run_until_parked();
    assert_eq!(went_to_the_end(&cx), 1);
}
