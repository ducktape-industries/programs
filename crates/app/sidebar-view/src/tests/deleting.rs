//! What a person reads before a folder goes, and what is sent of what they pick.
use hierarchy::{Child, Fate, Leaving, Sends};
use view::methods::{BulkStep, Bulked, Call, HostSession, NamedSubmit, OpBulk, Session, Submitted};

use super::network::Network;
use super::phone::{hold, tap};
use super::*;

const ALL: &str = "sidebar-delete/all";
const ALONE: &str = "sidebar-delete/folder";
const CANCEL: &str = "sidebar-delete/cancel";
const CANCELLED: &str = "Cancelled: 1 unfinished task.";
const CLOSED: &str = "Closed: 1 channel. Nobody can write there, and agents hear nothing there. To open one again, ask an agent and approve the request it sends you.";

fn sends(program: &str, does: &str) -> Sends {
    Sends {
        program: program.to_owned(),
        payload: does.as_bytes().to_vec(),
    }
}

fn unfiled(item: &str) -> Sends {
    sends("hierarchy", &format!("unfile {item}"))
}

/// A thing in a shared folder: what is not gone comes out of it by an op of the hierarchy's.
fn thing_in_it(item: &str, fate: Fate) -> Leaving {
    let program = item.split('/').next().unwrap_or_default();
    let goes = sends(program, &format!("end {item}"));
    let with_all = match fate {
        Fate::Gone => vec![goes],
        Fate::Ended => vec![goes, unfiled(item)],
        Fate::OverAlready | Fate::Stays => vec![unfiled(item)],
    };
    Leaving {
        child: Child::Entry(item.to_owned()),
        fate,
        with_all: Some(with_all),
        alone: Some(vec![unfiled(item)]),
    }
}

fn folder_in_it(folder: u64) -> Leaving {
    let deletes = Some(vec![sends("hierarchy", &format!("delete {folder}"))]);
    Leaving {
        child: Child::Folder(folder),
        fate: Fate::Gone,
        with_all: deletes.clone(),
        alone: deletes,
    }
}

fn first_days_folder() -> Vec<Leaving> {
    vec![
        thing_in_it("pages/1", Fate::Gone),
        thing_in_it("pages/2", Fate::Gone),
        thing_in_it("task/7", Fate::Ended),
        thing_in_it("task/8", Fate::OverAlready),
        thing_in_it("chat/founders", Fate::Ended),
        thing_in_it("sketch/3", Fate::Gone),
        thing_in_it("pages/9", Fate::Stays),
        folder_in_it(4),
        folder_in_it(1),
    ]
}

fn sidebar_with(leaving: Vec<Leaving>, kept: Option<u64>) -> TestAppContext {
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, "Tutorials"));
    tree.put(Parent::Top, folder(2, "Mine"));
    tree.put(Parent::Folder(2), folder(3, "Drafts"));
    tree.kept.borrow_mut().extend(kept);
    *tree.emptying.borrow_mut() = leaving;
    let mut cx = TestAppContext::new();
    workspace_host(&cx, &tree);
    cx.host().fills(tasks_trait::NAME, Some("task"));
    cx.host().fills(rooms_trait::NAME, Some("chat"));
    seated_where(
        &mut cx,
        vec![(pages_contract::PROGRAM.to_owned(), "pages".to_owned())],
    );
    cx
}

fn done(outputs: usize) -> Bulked {
    Bulked::Applied {
        frame: [1; 32],
        until: 9,
        outputs: vec![Vec::new(); outputs],
    }
}

fn applies(cx: &TestAppContext) {
    cx.host()
        .handle::<OpBulk>(|steps: Vec<BulkStep>| Ok(done(steps.len())));
    cx.host().handle::<NamedSubmit>(|_| {
        Ok(Submitted::Applied {
            frame: [1; 32],
            until: 9,
            output: Vec::new(),
        })
    });
}

fn press_delete(cx: &mut TestAppContext, folder: &str) {
    right_press(cx, folder);
    cx.simulate_click("sidebar-menu/delete");
    cx.run_until_parked();
}

fn press(cx: &mut TestAppContext, name: &str) {
    cx.simulate_click(name);
    cx.run_until_parked();
}

fn sent(cx: &TestAppContext) -> Vec<Vec<String>> {
    let says = |step: &BulkStep| String::from_utf8_lossy(&step.body).into_owned();
    let acts = cx.host().requests::<OpBulk>();
    acts.iter()
        .map(|steps| steps.iter().map(says).collect())
        .collect()
}

fn sent_alone(cx: &TestAppContext) -> Vec<Call> {
    cx.host().requests::<NamedSubmit>()
}

fn reads(cx: &TestAppContext, line: &str) {
    assert!(cx.has_text(line), "{line:?} is not in {:?}", cx.texts());
}

#[test]
fn a_folder_with_things_in_it_says_what_becomes_of_each_before_anything_is_sent() {
    let mut cx = sidebar_with(first_days_folder(), None);
    applies(&cx);
    press_delete(&mut cx, "folder-1");
    for line in [
        "Delete the folder Tutorials?",
        "The folders inside it are deleted too, with either delete button. What they hold is treated like everything else here.",
        "Deleted: 2 pages. You can bring them back from Deleted pages.",
        CANCELLED,
        CLOSED,
        "Deleted: 1 item in sketch.",
        "Not deleted: anything not listed above, such as what other people made. It moves to Ungrouped.",
        "If you delete the folder only, the pages, tasks, channels and anything else in it move to Ungrouped.",
    ] {
        reads(&cx, line);
    }
    assert!(sent(&cx).is_empty(), "{:?}", sent(&cx));

    press(&mut cx, ALL);
    assert!(cx.find(ALL).is_none(), "{:?}", cx.texts());
    assert_eq!(
        sent(&cx),
        [vec![
            "end pages/1",
            "end pages/2",
            "end task/7",
            "unfile task/7",
            "unfile task/8",
            "end chat/founders",
            "unfile chat/founders",
            "end sketch/3",
            "unfile pages/9",
            "delete 4",
            "delete 1",
        ]]
    );
}

#[test]
fn another_account_on_this_network_reads_what_becomes_of_tasks_and_channels_too() {
    let mut cx = sidebar_with(first_days_folder(), None);
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(READER + 1),
        connected: true,
        ..Session::default()
    });
    cx.run_until_parked();
    press_delete(&mut cx, "folder-1");
    reads(&cx, CANCELLED);
    reads(&cx, CLOSED);
}

#[test]
fn the_folder_alone_goes_with_every_thing_kept_and_cancel_sends_nothing() {
    let mut cx = sidebar_with(first_days_folder(), None);
    applies(&cx);
    press_delete(&mut cx, "folder-1");
    press(&mut cx, CANCEL);
    assert!(cx.find(ALL).is_none(), "{:?}", cx.texts());
    assert!(sent(&cx).is_empty(), "{:?}", sent(&cx));

    press_delete(&mut cx, "folder-1");
    cx.simulate_dismiss("sidebar-menu-overlay");
    cx.run_until_parked();
    assert!(
        cx.find(ALL).is_none(),
        "a press beside it leaves the folder"
    );

    press_delete(&mut cx, "folder-1");
    press(&mut cx, ALONE);
    let sent = sent(&cx).concat();
    let kept = sent.iter().filter(|op| op.starts_with("unfile")).count();
    let folders = sent.iter().filter(|op| op.starts_with("delete")).count();
    assert_eq!((kept, folders, sent.len()), (7, 2, 9), "{sent:?}");
}

#[test]
fn a_folder_a_person_sees_nothing_in_goes_at_once() {
    let over = thing_in_it("task/8", Fate::OverAlready);
    for leaving in [vec![folder_in_it(1)], vec![over.clone(), folder_in_it(1)]] {
        let ops = leaving.len();
        let mut cx = sidebar_with(leaving, None);
        applies(&cx);
        press_delete(&mut cx, "folder-1");
        assert!(cx.find(ALONE).is_none(), "{:?}", cx.texts());
        assert_eq!(sent_alone(&cx).len() + sent(&cx).concat().len(), ops);
    }
}

#[test]
fn where_nothing_is_theirs_to_take_away_the_folder_goes_alone_or_not_at_all() {
    let leaving = vec![thing_in_it("pages/9", Fate::Stays), folder_in_it(1)];
    let mut cx = sidebar_with(leaving, None);
    press_delete(&mut cx, "folder-1");
    assert!(cx.find(ALL).is_none(), "{:?}", cx.texts());
    assert!(cx.find(ALONE).is_some(), "{:?}", cx.texts());
    assert!(!cx.has_text("If you delete everything in it:"));
}

#[test]
fn a_folder_of_many_goes_a_page_after_another_and_stops_where_one_is_refused() {
    let page = store::LISTED as usize;
    let mut leaving: Vec<Leaving> = (0..page * 2)
        .map(|at| thing_in_it(&format!("pages/{at}"), Fate::Gone))
        .collect();
    leaving.push(folder_in_it(1));
    let mut cx = sidebar_with(leaving, None);
    let refused = view::host::Error::new(error::code::WRONG_STATE, "the page is held");
    let refusal = refused.clone();
    cx.host().handle::<OpBulk>(move |steps: Vec<BulkStep>| {
        Ok(match steps[0].body == b"end pages/0" {
            true => done(steps.len()),
            false => Bulked::Refused {
                frame: [1; 32],
                until: 9,
                step: 0,
                refusal: refusal.clone(),
            },
        })
    });
    press_delete(&mut cx, "folder-1");
    press(&mut cx, ALL);
    let sizes: Vec<usize> = sent(&cx).iter().map(Vec::len).collect();
    assert_eq!(sizes, [page, page]);
    assert!(sent_alone(&cx).is_empty(), "the folder is not sent for");
    let texts = cx.texts().join(" ");
    assert!(texts.contains("the page is held"), "{texts}");
}

#[test]
fn a_personal_workspace_says_what_would_be_shown_and_sends_nothing() {
    let mut held_back = thing_in_it("task/7", Fate::Ended);
    (held_back.with_all, held_back.alone) = (None, None);
    let mut cx = sidebar_with(vec![held_back, folder_in_it(2)], Some(2));
    let named = Network::of(&cx, &[], &["task"]);
    named.labels("task", &[("7", "Order the paint")]);
    cx.run_until_parked();
    press_delete(&mut cx, "folder-2");
    reads(&cx, "You can’t delete Mine yet");
    reads(
        &cx,
        "Order the paint can’t be deleted together with the workspace. Without the workspace it would move to Ungrouped, where everyone can see it. Nothing has moved, and it is still private.",
    );
    let offers = [ALL, ALONE, CANCEL].map(|name| cx.find(name).is_some());
    assert_eq!(offers, [false; 3], "{:?}", cx.texts());
    press(&mut cx, "sidebar-delete/close");
    assert!(cx.find("sidebar-delete/close").is_none());
    assert!(sent(&cx).is_empty() & sent_alone(&cx).is_empty());
}

#[test]
fn what_stays_of_a_folder_within_a_personal_workspace_goes_to_its_top() {
    let leaving = vec![
        thing_in_it("task/7", Fate::Ended),
        thing_in_it("pages/9", Fate::Stays),
        folder_in_it(3),
    ];
    let mut cx = sidebar_with(leaving, Some(2));
    press_delete(&mut cx, "folder-3");
    reads(
        &cx,
        "Not deleted: anything not listed above, such as what other people made. It moves to the top of Mine.",
    );
    reads(
        &cx,
        "If you delete the folder only, the pages, tasks, channels and anything else in it move to the top of Mine and stay private.",
    );
}

#[test]
fn what_is_in_a_folder_that_cannot_be_read_is_said_and_nothing_goes() {
    let mut cx = sidebar_with(Vec::new(), None);
    let refused = || view::host::Error::new(error::code::INVALID_INPUT, "no such question");
    cx.host()
        .handle::<Asked<Hierarchy>>(move |_| Err(refused()));
    press_delete(&mut cx, "folder-1");
    let texts = cx.texts().join(" ");
    assert!(texts.contains("no such question"), "{texts}");
    assert!(sent(&cx).is_empty() & sent_alone(&cx).is_empty());
}

#[test]
fn under_a_finger_it_is_a_sheet_that_back_closes() {
    let mut cx = sidebar_with(first_days_folder(), None);
    applies(&cx);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    super::phone::turned_to(&mut cx, "workspace");
    hold(&mut cx, "folder-1");
    tap(&mut cx, "sidebar-menu/delete");
    reads(&cx, "Delete the folder Tutorials?");
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find(ALL).is_none(), "{:?}", cx.texts());

    hold(&mut cx, "folder-1");
    tap(&mut cx, "sidebar-menu/delete");
    tap(&mut cx, ALL);
    assert!(cx.find(ALL).is_none(), "{:?}", cx.texts());
    assert_eq!(sent(&cx).concat().len(), 11);
}

#[test]
fn the_question_is_korean_where_its_reader_is() {
    let mut cx = sidebar_with(first_days_folder(), None);
    cx.simulate_locale(&["ko-KR"]);
    cx.run_until_parked();
    press_delete(&mut cx, "folder-1");
    reads(&cx, "Tutorials 폴더를 지울까요?");
    reads(
        &cx,
        "지워지는 페이지: 2개. ‘지운 페이지’에서 되살릴 수 있습니다.",
    );
    let given = ["Tutorials", "Mine", "Drafts", "sketch"];
    assert_eq!(cx.left_in_english(&given), [""; 0]);
}
