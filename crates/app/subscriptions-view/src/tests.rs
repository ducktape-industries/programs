//! Now's screen against the fake network `newest_view::testing` keeps: a line an account, what moves
//! as someone acts, how long ago each was, and the pages read as the reader scrolls.
use newest_view::testing::{
    ADA, BEN, CLO, COMPUTE, DOV, Kept, READER, a_busy_network, did, posted, serve,
};
use subscriptions::Subscriptions;
use view::methods::{ChainHeads, Head, HostSession, HostShowing, HostTitle, LinkOpen, Session};
use view::prelude::Query as Asked;
use view::testing::TestAppContext;

use super::*;

const MERGED: &str = "@ducktape-industries/forge/programs/change/9";
const KEPT_FILE: &str = "@ducktape-industries/files/home/dov/kept";

fn opened(kept: &Kept) -> TestAppContext {
    let cx = TestAppContext::new();
    serve(&cx, kept);
    shown(cx)
}

fn shown(mut cx: TestAppContext) -> TestAppContext {
    let session = cx.host().stream::<HostSession>();
    cx.open::<Now>();
    cx.simulate_resize(800., 600.);
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(READER),
        ..Session::default()
    });
    cx.run_until_parked();
    cx
}

fn at(cx: &mut TestAppContext, seconds: u64) {
    cx.host().stream::<ChainHeads>().send(Head {
        height: seconds,
        time: 1_000 * seconds,
        id: [0; 32],
    });
    cx.run_until_parked();
}

fn hear(cx: &mut TestAppContext, kept: &Kept, newest: subscriptions::Newest) {
    kept.borrow_mut().retain(|held| held.by != newest.by);
    kept.borrow_mut().push(newest);
    cx.host().stand::<Subscriptions>().moved();
    cx.run_until_parked();
}

fn accounts(cx: &TestAppContext) -> Vec<u64> {
    let Some(lines) = cx.find("now-lines") else {
        return Vec::new();
    };
    let named = lines.children().iter().filter_map(|node| node.key());
    named
        .filter_map(|key| key.strip_prefix("now-")?.parse().ok())
        .collect()
}

fn says(cx: &TestAppContext, account: u64) -> Vec<String> {
    let mut nodes = vec![cx.node(&format!("now-{account}"))];
    let mut said = Vec::new();
    while let Some(node) = nodes.pop() {
        said.extend(node.text().map(str::to_owned));
        nodes.extend(node.children().iter().rev());
    }
    said.retain(|words| !words.is_empty());
    said
}

fn comes_in(cx: &TestAppContext, account: u64) -> bool {
    let motion = cx.interactivity(&format!("now-{account}")).motion.clone();
    let motion = motion.expect("a line slides");
    assert!(motion.layout.is_some());
    motion.enter.is_some()
}

fn reads(cx: &TestAppContext) -> usize {
    cx.host().requests::<Asked<Subscriptions>>().len()
}

#[test]
fn each_account_has_one_line_newest_first_and_the_reader_has_theirs() {
    let kept = a_busy_network();
    kept.borrow_mut().push(did(6, COMPUTE, MERGED, "merged"));
    let mut cx = opened(&kept);
    at(&mut cx, 65);
    assert_eq!(
        accounts(&cx),
        [READER, ADA, BEN, CLO],
        "nothing a program did by itself, nor what its program names to no one ({DOV})"
    );
    let theirs = |account: u64, words: &str, place: &str, ago: &str| {
        [format!("account {account}").as_str(), words, place, ago].map(str::to_owned)
    };
    assert_eq!(
        says(&cx, READER),
        theirs(READER, "Done: Ship the film", "Tasks", "1m")
    );
    assert_eq!(says(&cx, ADA), theirs(ADA, "said 121", "tf-alive", "1m"));
    let reviewed = "Reviewed programs #7 · Faster lists · open";
    assert_eq!(says(&cx, BEN), theirs(BEN, reviewed, "Forge", "1m"));
}

#[test]
fn a_press_on_a_line_opens_what_was_done() {
    let mut cx = opened(&a_busy_network());
    let line = cx.interactivity(&format!("now-{CLO}")).aria.clone();
    assert_eq!(
        line.label.as_deref(),
        Some("account 18, Tasks: Done: Ship the film")
    );
    cx.simulate_click(&format!("now-{CLO}"));
    cx.run_until_parked();
    let task = "duck://testnet-0a1b2c3d/@ducktape-industries/task/12";
    assert_eq!(cx.host().requests::<LinkOpen>(), [task]);
}

#[test]
fn who_acts_moves_to_the_top_and_only_an_account_not_seen_before_comes_in() {
    let kept = a_busy_network();
    let mut cx = opened(&kept);
    for account in accounts(&cx) {
        assert!(!comes_in(&cx, account), "what is first shown stands still");
    }
    hear(&mut cx, &kept, did(6, BEN, MERGED, "merged"));
    assert_eq!(accounts(&cx), [BEN, READER, ADA, CLO]);
    assert_eq!(says(&cx, BEN)[1], "Merged programs #9 · A calmer sidebar");
    assert!(!comes_in(&cx, BEN), "the row that stood there slides");

    hear(&mut cx, &kept, posted(7, 300, 122));
    assert_eq!(accounts(&cx), [300, BEN, READER, ADA, CLO]);
    assert!(comes_in(&cx, 300));
}

#[test]
fn how_long_ago_follows_the_chains_time_and_draws_only_where_it_reads_otherwise() {
    let kept = a_busy_network();
    kept.borrow_mut().retain(|newest| newest.by != CLO);
    let unrecorded = subscriptions::Newest {
        time: Default::default(),
        ..did(1, CLO, MERGED, "merged")
    };
    kept.borrow_mut().push(unrecorded);
    let mut cx = opened(&kept);
    at(&mut cx, 3_700);
    let ago = |cx: &TestAppContext, account: u64| says(cx, account).get(3).cloned();
    assert_eq!(ago(&cx, ADA).as_deref(), Some("1h"));
    assert_eq!(ago(&cx, CLO), None, "kept before its time was recorded");
    let (renders, asked) = (cx.renders(), reads(&cx));
    at(&mut cx, 3_760);
    assert_eq!(cx.renders(), renders, "an hour ago still");
    at(&mut cx, 7_300);
    assert_eq!(ago(&cx, ADA).as_deref(), Some("2h"));
    assert_eq!(reads(&cx), asked, "and nothing was asked again");
}

#[test]
fn the_end_of_the_list_reads_on_past_a_page_the_reader_may_see_nothing_of() {
    let kept = Kept::default();
    let everyone = (1..=20).map(|n| did(60 + n, 200 + n, MERGED, "merged"));
    let hidden = (1..=20).map(|n| did(30 + n, 400 + n, KEPT_FILE, "changed"));
    kept.borrow_mut().extend(everyone.chain(hidden));
    kept.borrow_mut().push(did(1, CLO, MERGED, "merged"));
    let mut cx = opened(&kept);
    assert_eq!(accounts(&cx).len(), 20, "the first page alone");
    assert_eq!(reads(&cx), 1);
    cx.simulate_bounds("now-rest-20", (0., 560.), (800., 36.));
    cx.run_until_parked();
    assert_eq!(accounts(&cx).last(), Some(&CLO));
    assert_eq!(accounts(&cx).len(), 21);
    assert_eq!(reads(&cx), 3);
    assert!(
        cx.find("now-rest-reading").is_none(),
        "and that is everyone"
    );
    for account in accounts(&cx) {
        assert!(
            !comes_in(&cx, account),
            "a scroll moves nothing ({account})"
        );
    }
}

#[test]
fn a_page_refused_on_the_way_says_so_under_the_lines_and_is_asked_again() {
    let kept = Kept::default();
    let everyone = (1..=21).map(|n| did(n, 200 + n, MERGED, "merged"));
    kept.borrow_mut().extend(everyone);
    let mut cx = opened(&kept);
    cx.host()
        .refuse::<Asked<Subscriptions>>("busy", "not at the moment");
    cx.simulate_bounds("now-rest-20", (0., 560.), (800., 36.));
    cx.run_until_parked();
    assert_eq!(accounts(&cx).len(), 20, "the lines read stay");
    serve(&cx, &kept);
    cx.simulate_click("now-rest-retry");
    cx.run_until_parked();
    assert_eq!(accounts(&cx).len(), 21);
}

#[test]
fn a_network_where_nobody_did_anything_says_so_until_someone_does() {
    let kept = Kept::default();
    let mut cx = opened(&kept);
    assert!(cx.has_text("All quiet"), "{:?}", cx.texts());
    hear(&mut cx, &kept, posted(1, ADA, 121));
    assert!(cx.find("now-quiet").is_none());
    assert_eq!(accounts(&cx), [ADA]);
}

#[test]
fn a_refused_read_says_why_and_try_again_reads_it() {
    let kept = a_busy_network();
    let cx = TestAppContext::new();
    serve(&cx, &kept);
    cx.host()
        .refuse::<Asked<Subscriptions>>("busy", "not at the moment");
    let mut cx = shown(cx);
    assert!(accounts(&cx).is_empty());
    serve(&cx, &kept);
    cx.simulate_click("now-retry");
    cx.run_until_parked();
    assert_eq!(accounts(&cx), [READER, ADA, BEN, CLO]);
}

#[test]
fn a_narrow_pane_and_a_phone_say_the_words_under_the_name_and_a_phone_beats() {
    let kept = a_busy_network();
    let mut cx = opened(&kept);
    let words_come_last = |cx: &TestAppContext| {
        let said = says(cx, ADA);
        said.last().is_some_and(|last| last == "said 121")
    };
    assert!(!words_come_last(&cx));
    cx.simulate_resize(360., 600.);
    cx.run_until_parked();
    assert!(words_come_last(&cx));
    assert!(cx.find("now-beat-5").is_none());

    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert!(words_come_last(&cx));
    let beats = |cx: &TestAppContext, n: u64| {
        let motion = cx.interactivity(&format!("now-beat-{n}")).motion.clone();
        motion.is_some_and(|motion| motion.enter.is_some())
    };
    assert!(!beats(&cx, 5), "what stood there already");
    hear(&mut cx, &kept, did(6, BEN, MERGED, "merged"));
    assert!(beats(&cx, 6));
}

#[test]
fn the_screen_says_where_it_is_so_desk_and_a_link_find_it_again() {
    let cx = opened(&a_busy_network());
    assert_eq!(cx.host().requests::<HostShowing>(), ["now"]);
    assert_eq!(cx.host().requests::<HostTitle>(), ["Now"]);
}

#[test]
fn another_reader_is_read_anew() {
    let mut cx = opened(&a_busy_network());
    let asked = reads(&cx);
    let session = cx.host().stream::<HostSession>();
    let seat = |account: u64| Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(account),
        ..Session::default()
    };
    session.send(seat(READER));
    cx.run_until_parked();
    assert_eq!(reads(&cx), asked, "the same reader asks nothing");
    session.send(seat(READER + 1));
    cx.run_until_parked();
    assert_eq!(reads(&cx), asked + 1);
}
