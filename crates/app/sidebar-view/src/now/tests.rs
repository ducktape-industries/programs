//! Now against the fake network `newest_view::testing` keeps: which activities make a line and in
//! what words, what comes in, slides and beats when a newer one is heard, the one row it is under a
//! finger until it is pressed, and what its head opens where Now has a screen of its own.
use std::cell::RefCell;
use std::rc::Rc;

use newest_view::testing::{
    self, ADA, BEN, CLO, COMPUTE, Kept, LINKS_BARE, READER, SAYS_ITS_ROOMS_TITLE, a_busy_network,
    did, posted,
};
use subscriptions::Newest;
use view::methods::{HostSession, LinkPlace, Session, SlotRail, SlotRow, WatchSlotRail};
use view::prelude::Query as Asked;
use view::testing::TestAppContext;
use view::wire::Node;

use super::*;

fn serve(cx: &TestAppContext, kept: &Kept) {
    let tree = Rc::new(crate::tests::Tree::default());
    crate::tests::shared(cx, &tree);
    cx.host().never::<Asked<notifications_trait::Asked>>();
    testing::serve(cx, kept);
}

fn opened(kept: &Kept, account: Option<u64>) -> TestAppContext {
    let cx = TestAppContext::new();
    serve(&cx, kept);
    seated(cx, account)
}

fn seated(mut cx: TestAppContext, account: Option<u64>) -> TestAppContext {
    let session = cx.host().stream::<HostSession>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account,
        ..Session::default()
    });
    cx.run_until_parked();
    cx
}

pub(crate) fn under_a_finger(kept: &Kept) -> TestAppContext {
    let mut cx = opened(kept, Some(READER));
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    cx
}

fn press(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

fn turned_to(cx: &mut TestAppContext, place: &str) {
    let dock = cx.host().stream::<view::methods::HostRoute>();
    dock.send(place.to_owned());
    cx.run_until_parked();
}

const LINES: &str = "sidebar-now-lines";

fn stands_in_now(cx: &TestAppContext) -> Vec<String> {
    let now = cx.find("sidebar-now").expect("Now");
    let head = now.children().first();
    let lines = cx.find("now-lines").into_iter();
    let lines = lines.flat_map(|lines| lines.children());
    let named = head.into_iter().chain(lines).filter_map(|node| node.key());
    named.map(str::to_owned).collect()
}

fn says(cx: &TestAppContext, n: u64) -> Option<Vec<String>> {
    let mut nodes = vec![cx.find(&format!("now-{n}"))?];
    let mut said = Vec::new();
    while let Some(node) = nodes.pop() {
        said.extend(node.text().map(str::to_owned));
        nodes.extend(node.children().iter().rev());
    }
    Some(said)
}

#[test]
fn now_shows_the_newest_three_the_reader_may_read_and_none_of_their_own() {
    let cx = opened(&a_busy_network(), Some(READER));
    assert_eq!(
        says(&cx, 1).unwrap(),
        ["Done: Ship the film", "task"],
        "how a thing stands, where the word is no verb"
    );
    assert_eq!(
        says(&cx, 2).unwrap(),
        ["Reviewed programs #7 · Faster lists · open", "forge"]
    );
    assert_eq!(says(&cx, 3).unwrap(), ["said 121", "tf-alive"]);
    assert_eq!(says(&cx, 4), None, "its program names it to no one");
    assert_eq!(says(&cx, 5), None, "the reader's own");
    assert!(
        cx.find("now-head").is_none(),
        "beside a pointer nothing folds"
    );
    for n in [1, 2, 3] {
        let motion = cx.interactivity(&format!("now-{n}")).motion.clone();
        let motion = motion.expect("a line slides");
        assert!(motion.enter.is_none(), "a line first shown stands still");
        assert!(motion.repeat.is_none(), "nothing in Now keeps moving");
    }
    let beat = cx.interactivity("now-beat-3").motion.clone();
    assert!(beat.is_none_or(|beat| beat.enter.is_none()));
}

#[test]
fn what_was_asked_for_is_told_by_what_came_of_it_once_it_is_over() {
    for (kind, task, says_so) in [
        ("asked", 12, "Asked for Ship the film"),
        ("started", 90, "Started Cut the trailer"),
        ("ended", 12, "Done: Ship the film"),
        ("withdrawn", 12, "Done: Ship the film"),
    ] {
        let kept = a_busy_network();
        let task = format!("@ducktape-industries/task/{task}");
        kept.borrow_mut().push(did(6, CLO, &task, kind));
        let cx = opened(&kept, Some(READER));
        assert_eq!(says(&cx, 6).unwrap(), [says_so, "task"], "{kind}");
    }
}

#[test]
fn a_place_called_by_the_very_words_said_there_is_told_by_its_program() {
    let kept = a_busy_network();
    let asked = posted(6, CLO, SAYS_ITS_ROOMS_TITLE);
    kept.borrow_mut().push(asked);
    let cx = opened(&kept, Some(READER));
    assert_eq!(says(&cx, 6).unwrap(), ["tf · alive", "chat"]);
}

#[test]
fn a_link_that_stands_bare_in_a_message_is_told_as_a_room_tells_it() {
    let kept = a_busy_network();
    kept.borrow_mut().push(posted(6, CLO, LINKS_BARE));
    let cx = opened(&kept, Some(READER));
    let words = "Look at Ship the film. Then Files · home/dov/kept. And Now";
    assert_eq!(says(&cx, 6).unwrap(), [words, "tf-alive"]);
}

#[test]
fn whoever_asked_to_merge_a_change_is_said_to_have_asked_in_words() {
    let kept = a_busy_network();
    let change = "@ducktape-industries/forge/programs/change/7";
    kept.borrow_mut().push(did(6, CLO, change, "merge_asked"));
    let cx = opened(&kept, Some(READER));
    let asked = "Asked to merge programs #7 · Faster lists · open";
    assert_eq!(says(&cx, 6).unwrap(), [asked, "forge"]);
}

#[test]
fn a_line_is_said_in_the_language_read_now_and_not_in_the_one_it_came_in() {
    let kept = a_busy_network();
    let under_way = "@ducktape-industries/task/90";
    kept.borrow_mut().push(did(6, CLO, under_way, "status"));
    let mut cx = opened(&kept, Some(READER));
    let english = [
        (2, ["Reviewed programs #7 · Faster lists · open", "forge"]),
        (6, ["Under way: Cut the trailer", "task"]),
    ];
    let korean = [
        (2, ["검토: programs #7 · Faster lists · open", "forge"]),
        (6, ["진행 중: Cut the trailer", "task"]),
    ];
    let reads = asked(&cx).len();
    for (language, lines) in [("en-GB", english), ("ko-KR", korean), ("en-GB", english)] {
        cx.simulate_locale(&[language]);
        cx.run_until_parked();
        for (n, line) in lines {
            assert_eq!(says(&cx, n).unwrap(), line, "read in {language}");
        }
    }
    let read_since = asked(&cx).len() - reads;
    assert_eq!(
        read_since, 0,
        "the lines it holds are said again, not asked for"
    );
}

#[test]
fn what_a_program_did_by_itself_is_no_line_and_takes_no_place_of_the_three() {
    let kept = a_busy_network();
    let merged = "@ducktape-industries/forge/programs/change/9";
    kept.borrow_mut().push(did(6, COMPUTE, merged, "merged"));
    let cx = opened(&kept, Some(READER));
    assert_eq!(says(&cx, 6), None);
    for n in [1, 2, 3] {
        assert!(says(&cx, n).is_some(), "line {n}");
    }
}

fn holds(node: &view::wire::Node, key: &str) -> bool {
    node.key() == Some(key) || node.children().iter().any(|child| holds(child, key))
}

#[test]
fn now_stands_above_desks_rows_on_a_phone_and_in_no_other_place() {
    let mut cx = under_a_finger(&a_busy_network());
    assert_eq!(says(&cx, 3).unwrap(), ["said 121", "tf-alive"]);
    assert!(cx.find("phone-desk").is_some(), "the phone's first place");
    let desk = cx.find("phone-column").expect("what scrolls");
    let stands_at = |id: &str| (desk.children().iter()).position(|node| holds(node, id));
    assert!(stands_at("sidebar-now").expect("Now") < stands_at("desk-tabs").expect("the tabs"));
    turned_to(&mut cx, "workspace");
    assert!(cx.find("sidebar-now").is_none());
}

#[test]
fn now_asks_as_many_rows_as_it_shows_however_many_accounts_did_something() {
    for accounts in [10, 200] {
        let path = "@ducktape-industries/files/home/dov/kept";
        let mut kept: Vec<Newest> = (1..=accounts)
            .map(|n| did(n, 100 + n, path, "changed"))
            .collect();
        for (n, by) in (accounts + 1..).zip([ADA, BEN, CLO]) {
            kept.push(posted(n, by, 121));
        }
        let cx = opened(&Rc::new(RefCell::new(kept)), Some(READER));
        assert_eq!(asked(&cx), [4], "of {accounts} accounts");
        for n in accounts + 1..=accounts + 3 {
            assert!(says(&cx, n).is_some(), "line {n} of {accounts}");
        }
    }
}

fn asked(cx: &TestAppContext) -> Vec<u64> {
    let asked = cx.host().requests::<Asked<subscriptions_trait::Asked>>();
    (asked.into_iter())
        .map(|query| match query {
            subscriptions_trait::Query::Newest { page } => page.limit(),
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn now_reads_on_to_the_end_of_a_page_and_fewer_than_three_lines_are_an_answer() {
    let unread = |n: u64| {
        did(
            n,
            100 + n,
            "@ducktape-industries/files/home/dov/kept",
            "changed",
        )
    };
    let kept: Vec<Newest> = [posted(1, ADA, 121)]
        .into_iter()
        .chain((2..=20).map(unread))
        .collect();
    let kept = Rc::new(RefCell::new(kept));
    let mut cx = opened(&kept, Some(READER));
    assert!(says(&cx, 1).is_some(), "the last row of the page");
    assert_eq!(asked(&cx), [4, 16], "the rest of the page is one question");
    kept.borrow_mut().push(unread(21));
    cx.host().stand::<subscriptions_trait::Asked>().moved();
    cx.run_until_parked();
    assert!(cx.find("sidebar-now").is_none());
    let once_more = [4, 16, 16];
    assert_eq!(asked(&cx), once_more, "its first four rows stand");
}

#[test]
fn a_newer_activity_comes_in_below_the_rest_and_the_dot_beats_once() {
    let kept = a_busy_network();
    let mut cx = opened(&kept, Some(READER));
    kept.borrow_mut().retain(|newest| newest.by != BEN);
    kept.borrow_mut().push(did(
        6,
        BEN,
        "@ducktape-industries/forge/programs/change/9",
        "merged",
    ));
    cx.host().stand::<subscriptions_trait::Asked>().moved();
    cx.run_until_parked();
    assert_eq!(says(&cx, 2), None, "each account has one line");
    assert_eq!(
        says(&cx, 6).unwrap(),
        ["Merged programs #9 · A calmer sidebar", "forge"],
        "the state its title ends in is what was done"
    );
    let comes = |n: u64| {
        let motion = cx.interactivity(&format!("now-{n}")).motion.clone();
        let motion = motion.expect("a line slides");
        let leaves_over_the_line_above = motion.exit.is_some();
        assert!(motion.moves.is_some() & !leaves_over_the_line_above);
        motion.enter.is_some()
    };
    assert_eq!([1, 3, 6].map(comes), [false, false, true]);
    let lines = cx.style("now-lines").overflow.y;
    assert_eq!(
        lines,
        Some(view::wire::gpui::Overflow::Hidden),
        "under the line below"
    );
    let beat = cx.interactivity("now-beat-6").motion.clone();
    let beat = beat.expect("the dot beats");
    assert!(beat.enter.is_some() & beat.repeat.is_none());

    cx.simulate_click("now-6");
    cx.run_until_parked();
    assert_eq!(cx.host().visited(LinkPlace::Here).len(), 1);
}

const ROOM: &str = "sidebar-now-room";

fn in_px(rems: f32) -> f32 {
    (rems * view::design::ROOT as f32).round()
}

/// How many pixels tall Now stands on a computer: its lines, or the room it keeps for them.
fn tall(cx: &TestAppContext) -> f32 {
    fn rems(cx: &TestAppContext, node: &Node) -> f32 {
        let style = node.style().map(|style| &cx.styles()[style]);
        let set = style.and_then(|style| style.size.height.or(style.min_size.height));
        match set {
            Some(view::Length::Definite(own)) => f32::from(own.to_pixels(px(0.).into(), px(1.))),
            _ => node.children().iter().map(|child| rems(cx, child)).sum(),
        }
    }
    in_px(rems(cx, cx.node("sidebar-now-held")))
}

fn is_reading(cx: &TestAppContext) -> bool {
    cx.find("sidebar-now-reading").is_some()
}

/// Under Now stand Desk and the + of Folders: what comes in late there takes the place of what
/// the person is about to press.
#[test]
fn now_has_its_room_before_its_lines_and_their_coming_moves_nothing() {
    for kept in [3, 1] {
        let net = a_busy_network();
        if kept == 1 {
            net.borrow_mut().retain(|newest| newest.by == ADA);
        }
        let cx = TestAppContext::new();
        serve(&cx, &net);
        cx.host().never::<Asked<subscriptions_trait::Asked>>();
        let mut cx = seated(cx, Some(READER));
        assert!(is_reading(&cx));
        assert!(cx.has_text("Now"), "{:?}", cx.texts());
        let room = tall(&cx);
        assert_eq!(
            room,
            in_px(view::design::POINTER.row.0 + 3. * now_line::HEIGHT.0)
        );
        cx.simulate_hover("sidebar", true);
        testing::serve(&cx, &net);
        cx.host().answer_held::<Asked<subscriptions_trait::Asked>>();
        cx.run_until_parked();
        assert!(!is_reading(&cx));
        assert_eq!(stands_in_now(&cx).len(), kept);
        assert_eq!(tall(&cx), room, "{kept} came under a hand");
        cx.simulate_hover("sidebar", false);
        cx.run_until_parked();
        let lines = in_px(view::design::POINTER.row.0 + kept as f32 * now_line::HEIGHT.0);
        assert_eq!(tall(&cx), lines, "{kept}");
    }
}

#[test]
fn nows_room_goes_and_comes_only_while_the_sidebar_is_left_alone() {
    let net: Kept = Kept::default();
    let cx = TestAppContext::new();
    serve(&cx, &net);
    cx.host().never::<Asked<subscriptions_trait::Asked>>();
    let mut cx = seated(cx, Some(READER));
    let room = tall(&cx);
    cx.simulate_hover("sidebar", true);
    testing::serve(&cx, &net);
    cx.host().answer_held::<Asked<subscriptions_trait::Asked>>();
    cx.run_until_parked();
    assert_eq!((is_reading(&cx), tall(&cx)), (false, room));
    cx.simulate_hover("sidebar", false);
    cx.run_until_parked();
    assert_eq!(tall(&cx), 0., "nobody did anything here");
    let folds = cx.interactivity(ROOM).motion.clone();
    assert!(folds.is_some_and(|motion| motion.height.is_some()));

    cx.simulate_hover("sidebar", true);
    net.borrow_mut().push(posted(1, ADA, 121));
    cx.host().stand::<subscriptions_trait::Asked>().moved();
    cx.run_until_parked();
    assert_eq!((says(&cx, 1), tall(&cx)), (None, 0.), "under a hand");
    cx.simulate_hover("sidebar", false);
    cx.run_until_parked();
    assert!(says(&cx, 1).is_some());
}

#[test]
fn a_network_that_keeps_no_newest_shows_no_now() {
    let kept = a_busy_network();
    let mut cx = TestAppContext::new();
    serve(&cx, &kept);
    cx.host().handle::<Asked<subscriptions_trait::Asked>>(|_| {
        Err(view::host::Error::new("unknown_query", "no such query"))
    });
    let session = cx.host().stream::<HostSession>();
    cx.open::<Sidebar>();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(READER),
        ..Session::default()
    });
    cx.run_until_parked();
    assert!(cx.find("sidebar-now").is_none());
    assert!(cx.node(ROOM).children().is_empty(), "nor room for one");
}

#[test]
fn under_a_finger_now_is_one_row_until_a_press_unfolds_it_and_one_on_its_head_folds_it() {
    let mut cx = under_a_finger(&a_busy_network());
    let one_row = ["now-head"];
    assert_eq!(stands_in_now(&cx), one_row);
    assert_eq!([1, 2].map(|n| says(&cx, n)), [None, None]);
    let hit = view::design::TOUCH.hit;
    assert_eq!(cx.style("now-head").min_size.height, Some(hit.into()));
    let head = cx.interactivity("now-head").aria.clone();
    assert_eq!(head.expanded, Some(false));
    let said = "Now. account 21: said 121, tf-alive";
    assert_eq!(head.label.as_deref(), Some(said));

    press(&mut cx, "now-head");
    assert_eq!(stands_in_now(&cx), ["now-head", "now-1", "now-2", "now-3"]);
    assert_eq!(cx.interactivity("now-head").aria.expanded, Some(true));
    for n in [1, 2, 3] {
        let row = format!("now-{n}");
        assert_eq!(cx.style(&row).size.height, Some(hit.into()));
        let motion = cx.interactivity(&row).motion.clone();
        let came = motion.is_some_and(|motion| motion.enter.is_some());
        assert!(!came, "line {n} was there and only unfolds");
    }
    assert!(cx.host().visited(LinkPlace::Here).is_empty());

    press(&mut cx, "now-1");
    let opened = cx.host().visited(LinkPlace::Here);
    let task = "duck://testnet-0a1b2c3d/@ducktape-industries/task/12";
    assert_eq!(
        opened.iter().map(|open| open.as_str()).collect::<Vec<_>>(),
        [task]
    );
    press(&mut cx, "now-head");
    assert_eq!(stands_in_now(&cx), one_row);
}

#[test]
fn under_a_finger_the_lines_unfold_and_fold_by_a_height_that_grows_and_shrinks() {
    let mut cx = under_a_finger(&a_busy_network());
    let held = |cx: &TestAppContext| {
        let motion = cx.interactivity(LINES).motion.clone();
        let folds = motion.is_some_and(|motion| motion.height.is_some());
        (folds, cx.node(LINES).children().len())
    };
    assert_eq!(held(&cx), (true, 0), "folded, and there to unfold");
    press(&mut cx, "now-head");
    assert_eq!(held(&cx), (true, 1));
    press(&mut cx, "now-head");
    assert_eq!(held(&cx), (true, 0), "there still, to fold away");
}

#[test]
fn a_newer_activity_rolls_the_one_row_over_and_coming_back_to_desk_rolls_nothing() {
    let kept = a_busy_network();
    let mut cx = under_a_finger(&kept);
    let enters = |cx: &TestAppContext, id: &str| {
        let motion = cx.interactivity(id).motion.clone();
        motion.is_some_and(|motion| motion.enter.is_some())
    };
    assert!(!enters(&cx, "now-3"), "a line first shown stands still");
    let merged = "@ducktape-industries/forge/programs/change/9";
    kept.borrow_mut().retain(|newest| newest.by != BEN);
    kept.borrow_mut().push(did(6, BEN, merged, "merged"));
    cx.host().stand::<subscriptions_trait::Asked>().moved();
    cx.run_until_parked();
    assert_eq!(
        says(&cx, 6).unwrap(),
        ["Merged programs #9 · A calmer sidebar", "forge"]
    );
    assert_eq!(says(&cx, 3), None);
    assert!(cx.find("now-was-3").is_some(), "the line before it leaves");
    for id in ["now-6", "now-was-3", "now-beat-6"] {
        assert!(enters(&cx, id), "{id}");
    }
    press(&mut cx, "now-head");
    for id in ["now-1", "now-3", "now-6"] {
        assert!(!enters(&cx, id), "{id} came before Now unfolded");
    }
    press(&mut cx, "now-head");
    assert!(!enters(&cx, "now-6"), "nor does folding roll it in again");

    kept.borrow_mut().retain(|newest| newest.by != ADA);
    kept.borrow_mut().push(posted(7, ADA, 122));
    cx.host().stand::<subscriptions_trait::Asked>().moved();
    cx.run_until_parked();
    assert!(enters(&cx, "now-7") & enters(&cx, "now-was-6"));
    assert!(cx.find("now-was-3").is_none());
    turned_to(&mut cx, "workspace");
    turned_to(&mut cx, "desk");
    assert!(cx.find("now-was-6").is_none());
    for id in ["now-7", "now-beat-7"] {
        assert!(!enters(&cx, id), "{id}");
    }
}

fn another_account_reads(cx: &mut TestAppContext) {
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(READER + 1),
        ..Session::default()
    });
    cx.run_until_parked();
}

#[test]
fn now_starts_folded_again_for_another_account() {
    let mut cx = under_a_finger(&a_busy_network());
    press(&mut cx, "now-head");
    assert!(says(&cx, 1).is_some());
    another_account_reads(&mut cx);
    assert_eq!(stands_in_now(&cx), ["now-head"]);
    assert_eq!(cx.interactivity("now-head").aria.expanded, Some(false));
}

#[test]
fn new_code_draws_the_lines_that_stood_before_it_is_told_anything() {
    let mut cx = opened(&a_busy_network(), Some(READER));
    let (lines, texts) = (stands_in_now(&cx), cx.texts());
    assert!(says(&cx, 3).is_some(), "{texts:?}");
    crate::tests::taken_over(&mut cx);
    assert_eq!(stands_in_now(&cx), lines);
    assert_eq!(cx.texts(), texts);
}

const ALONE: &str = "duck://testnet-0a1b2c3d/@ducktape-industries/subscriptions/now";

fn with_a_screen(cx: &mut TestAppContext) {
    cx.host().stream::<WatchSlotRail>().send(SlotRail {
        rows: vec![SlotRow {
            program: subscriptions::PROGRAM.into(),
            label: "Now".into(),
            ..SlotRow::default()
        }],
    });
    cx.run_until_parked();
}

fn links_opened(cx: &TestAppContext) -> Vec<String> {
    cx.host().visited(LinkPlace::Here)
}

#[test]
fn a_press_on_nows_head_opens_the_screen_of_now_alone() {
    let mut cx = opened(&a_busy_network(), Some(READER));
    assert!(
        cx.find("now-all").is_none(),
        "a network whose subscriptions has no screen offers none"
    );
    with_a_screen(&mut cx);
    let head = cx.interactivity("now-all").aria.clone();
    assert_eq!(head.label.as_deref(), Some("Now: See all"));
    press(&mut cx, "now-all");
    assert_eq!(links_opened(&cx), [ALONE]);
}

#[test]
fn another_account_on_this_network_opens_the_screen_of_now_too() {
    let mut cx = opened(&a_busy_network(), Some(READER));
    with_a_screen(&mut cx);
    another_account_reads(&mut cx);
    press(&mut cx, "now-all");
    assert_eq!(links_opened(&cx), [ALONE]);
}

#[test]
fn under_a_finger_the_head_opens_the_screen_and_its_chevron_alone_folds_now() {
    let mut cx = under_a_finger(&a_busy_network());
    with_a_screen(&mut cx);
    assert!(cx.find("now-all").is_none(), "one row, whose press unfolds");
    press(&mut cx, "now-head");
    assert!(links_opened(&cx).is_empty());
    assert_eq!(cx.interactivity("now-fold").aria.expanded, Some(true));
    press(&mut cx, "now-all");
    assert_eq!(links_opened(&cx), [ALONE]);
    assert!(says(&cx, 1).is_some(), "Now stays unfolded");
    press(&mut cx, "now-fold");
    assert_eq!(stands_in_now(&cx), ["now-head"]);
    assert_eq!(links_opened(&cx), [ALONE]);
}
