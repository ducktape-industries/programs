use compute::{Call, Delivery, Offer as Offered, PageResponse, Query, Queued, Reply, Want};
use view::prelude::Query as Asked;
use view::testing::TestAppContext;

use super::*;

mod screens;

const NODE: [u8; 32] = [0xab; 32];
const SHORT: &str = "abababab";

fn body() -> Vec<u8> {
    let body = serde_json::json!({
        "label": "check 7 programs/gates/gates",
        "toolchain": "rust-1.96.1",
        "command": ["sh", "-c", "cargo test"],
        "env": {"FEATURE_SETS": "forge:program"},
        "inputs": [{"path": "programs", "forge": {"repo": "programs", "commit": "11"}}],
        "keep": {"outputs": "blobs"},
    });
    serde_json::to_vec(&body).unwrap()
}

fn ask(account: u64) -> Vec<u8> {
    abi::encode(&compute::Run {
        account,
        body: body(),
        want: Want::default(),
        every: 32_000,
        keep: "/home/ducktape-industries/forge-ci/checks/programs/11/gates/gates-1".into(),
    })
}

fn offered() -> Offered {
    Offered {
        read: vec!["/nix/store".into()],
        toolchains: vec![("rust-1.96.1".into(), "/opt/rust".into())],
        connect: Some(Vec::new()),
    }
}

fn handed(id: u64, account: u64) -> Call {
    Call {
        id,
        requester: "ducktape-industries/forge-ci".into(),
        ask: ask(account),
        node: NODE.to_vec(),
        delivery: Delivery::Events { deliver: vec![2] },
        assigned: 91,
    }
}

fn queued(id: u64, account: u64) -> Queued {
    Queued {
        id,
        requester: "harness".into(),
        ask: ask(account),
        delivery: Delivery::Events { deliver: vec![9] },
        made: 97,
    }
}

fn page<T>(items: Vec<T>, more: bool) -> PageResponse<T> {
    PageResponse {
        height: 100,
        items,
        next: more.then(|| vec![1]),
    }
}

fn answer(query: Query, more: bool, offers: bool) -> Result<Reply, Error> {
    match query {
        Query::Offers { .. } => Ok(Reply::Offers(page(
            match offers {
                true => vec![(NODE.to_vec(), offered())],
                false => Vec::new(),
            },
            more,
        ))),
        Query::Handed { node, page: asked } if node == NODE => {
            let most = u64::from(abi::role::halo::MAX_PAGE);
            assert_eq!(asked.limit, Some(most), "a page of the node's runs");
            Ok(Reply::Handed(page(vec![handed(41, 21)], false)))
        }
        Query::Terms { node } if node == NODE => Ok(Reply::Terms(compute::Terms {
            labels: vec!["host=lat1".into()],
            reserved: false,
            callers: None,
        })),
        Query::Queued { .. } => Ok(Reply::Queued(page(
            match offers {
                true => vec![queued(42, 17)],
                false => Vec::new(),
            },
            false,
        ))),
        other => panic!("unexpected compute query: {other:?}"),
    }
}

fn named(cx: &TestAppContext) {
    cx.host().handle::<Asked<identity::Identity>>(|query| {
        let tech = identity::Profile {
            number: 21,
            name: "tech".into(),
            kind: identity::Kind::User,
        };
        let answer = identity::mock::found(&[tech.into()], &query);
        Ok(answer.unwrap_or_else(|| panic!("unexpected identity query: {query:?}")))
    });
}

fn opened_with(more: bool, offers: bool, touch: bool) -> TestAppContext {
    let mut cx = TestAppContext::new();
    named(&cx);
    cx.host()
        .handle::<Asked<compute::Compute>>(move |query| answer(query, more, offers));
    cx.open::<Compute>();
    cx.simulate_touch(touch);
    cx.run_until_parked();
    cx
}

fn opened(more: bool) -> TestAppContext {
    opened_with(more, true, false)
}

fn offer_limits(cx: &TestAppContext) -> Vec<Option<u64>> {
    let asked = cx.host().requests::<Asked<compute::Compute>>();
    let limit = |query: &Query| match query {
        Query::Offers { page } => Some(page.limit),
        _ => None,
    };
    asked.iter().filter_map(limit).collect()
}

fn has(cx: &TestAppContext, lines: &[&str]) {
    for line in lines {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

fn lacks(cx: &TestAppContext, lines: &[&str]) {
    for line in lines {
        assert!(!cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

#[test]
fn a_desktop_shows_the_offers_beside_the_chosen_nodes_runs_and_the_queue() {
    let cx = opened(false);
    has(
        &cx,
        &[
            "Compute",
            "1 running · 1 queued · block 100",
            "Offers",
            &format!("node {SHORT}"),
            "host=lat1 · 1 running",
            "Open",
            "rust-1.96.1",
            "/nix/store",
            "no network",
            "Running",
            "#41",
            "tech · account 21",
            "check 7 programs/gates/gates",
            "Queued",
            "#42",
            "account 17",
        ],
    );
    lacks(&cx, &["Show more", "Run 41"]);
}

#[test]
fn the_board_follows_what_compute_answers() {
    let mut cx = opened(false);
    lacks(&cx, &["Show more"]);
    cx.host()
        .handle::<Asked<compute::Compute>>(|query| answer(query, true, true));
    cx.host().stand::<compute::Compute>().moved();
    cx.run_until_parked();
    has(&cx, &["Show more"]);
}

#[test]
fn pressing_a_run_opens_what_it_runs_and_who_asked_and_close_puts_it_away() {
    let mut cx = opened(false);
    cx.simulate_resize(1100., 700.);
    cx.run_until_parked();
    cx.simulate_click("run-41");
    cx.run_until_parked();
    has(
        &cx,
        &[
            "Run 41",
            "Who asked",
            "ducktape-industries/forge-ci",
            "claimed at 91",
            "sh -c cargo test",
            "programs",
            "FEATURE_SETS",
            "/home/ducktape-industries/forge-ci/checks/programs/11/gates/gates-1",
        ],
    );
    cx.simulate_click("run-close");
    cx.run_until_parked();
    lacks(&cx, &["Run 41"]);
    cx.simulate_click("run-42");
    cx.run_until_parked();
    has(&cx, &["Run 42", "harness", "asked at 97"]);
}

#[test]
fn show_more_reads_a_page_of_offers_longer_by_twenty() {
    let mut cx = opened(true);
    assert_eq!(offer_limits(&cx), [Some(PAGE)]);
    cx.simulate_click("more");
    cx.run_until_parked();
    assert_eq!(offer_limits(&cx), [Some(PAGE), Some(2 * PAGE)]);
}

#[test]
fn a_refusal_is_shown_and_retried() {
    let mut cx = TestAppContext::new();
    named(&cx);
    cx.host()
        .refuse::<Asked<compute::Compute>>("unavailable", "The node is away.");
    cx.open::<Compute>();
    cx.run_until_parked();
    has(&cx, &["The node is away."]);
    cx.host()
        .handle::<Asked<compute::Compute>>(|query| answer(query, false, true));
    cx.simulate_click("compute-retry");
    cx.run_until_parked();
    has(&cx, &["#41"]);
}

#[test]
fn the_page_says_what_runs_builds_and_links_how_to_add_one_with_offers_or_none() {
    for (offers, touch) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut cx = opened_with(false, offers, touch);
        assert_eq!(cx.has_text("No compute offered"), !offers);
        let said = cx.texts();
        let told = |line: &&String| line.contains("run on a Linux computer or a Mac");
        assert_eq!(said.iter().filter(told).count(), 1, "{said:?}");
        cx.simulate_click("add-computer");
        cx.run_until_parked();
        assert_eq!(
            cx.host().visited(view::methods::LinkPlace::Here),
            ["https://ducktape.industries/start.html#compute"]
        );
    }
}

#[test]
fn a_phone_goes_from_compute_to_a_node_to_a_run_and_every_page_fits() {
    let mut cx = opened_with(false, true, true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    has(
        &cx,
        &[&format!("node {SHORT}"), "Queued", "#42 · account 17"],
    );
    let fits = |cx: &TestAppContext| {
        let dense = cx.dense().to_vec();
        view::testing::assert_fits(cx.root(), cx.styles(), &dense, 390., &design::TOUCH);
    };
    fits(&cx);
    cx.simulate_click(&format!("offer-{SHORT}"));
    cx.run_until_parked();
    has(&cx, &["Running", "#41 · tech · account 21"]);
    fits(&cx);
    cx.simulate_click("run-41");
    cx.run_until_parked();
    has(&cx, &["Run 41", "Who asked"]);
    fits(&cx);
}

type Nodes = &'static [(u8, &'static [u64])];

fn stands(cx: &mut TestAppContext, nodes: Nodes, waiting: &'static [u64]) {
    cx.host()
        .handle::<Asked<compute::Compute>>(move |query| match query {
            Query::Offers { .. } => {
                let nodes = nodes.iter().map(|(at, _)| (vec![*at; 32], offered()));
                Ok(Reply::Offers(page(nodes.collect(), false)))
            }
            Query::Handed { node, .. } => {
                let runs = nodes.iter().find(|(at, _)| node == [*at; 32]);
                let runs = runs.map_or(&[][..], |(_, runs)| *runs);
                let runs = runs.iter().map(|id| handed(*id, 21)).collect();
                Ok(Reply::Handed(page(runs, false)))
            }
            Query::Terms { .. } => Ok(Reply::Terms(compute::Terms {
                labels: Vec::new(),
                reserved: false,
                callers: None,
            })),
            Query::Queued { .. } => {
                let runs = waiting.iter().map(|id| queued(*id, 17)).collect();
                Ok(Reply::Queued(page(runs, false)))
            }
            other => panic!("unexpected compute query: {other:?}"),
        });
    cx.host().stand::<compute::Compute>().moved();
    cx.run_until_parked();
}

fn a_phone_on(nodes: Nodes, waiting: &'static [u64], presses: &[&str]) -> TestAppContext {
    let mut cx = opened_with(false, true, true);
    stands(&mut cx, nodes, waiting);
    for pressed in presses {
        cx.simulate_click(pressed);
        cx.run_until_parked();
    }
    cx
}

#[test]
fn a_run_that_ends_while_its_page_is_open_goes_back_to_the_page_it_was_opened_from() {
    let nodes: Nodes = &[(1, &[41]), (2, &[])];
    let mut queued = a_phone_on(nodes, &[42], &["run-42"]);
    has(&queued, &["Run 42"]);
    stands(&mut queued, nodes, &[]);
    lacks(&queued, &["Run 42"]);
    has(&queued, &["Offers"]);
    assert_eq!(queued.back_handler(), None, "Compute has no page under it");

    let mut running = a_phone_on(nodes, &[], &["offer-01010101", "run-41"]);
    has(&running, &["Run 41"]);
    stands(&mut running, &[(1, &[]), (2, &[])], &[]);
    lacks(&running, &["Run 41", "Offers"]);
    has(&running, &["This node runs nothing now."]);
    running.simulate_back();
    running.run_until_parked();
    has(&running, &["Offers"]);
    assert_eq!(running.back_handler(), None);
}

#[test]
fn a_run_that_starts_while_its_page_is_open_stays_and_leads_back_where_it_was_opened() {
    let mut cx = a_phone_on(&[(1, &[])], &[42], &["run-42"]);
    has(&cx, &["Run 42", "Queued"]);
    stands(&mut cx, &[(1, &[42])], &[]);
    has(&cx, &["Run 42", "Running"]);
    cx.simulate_back();
    cx.run_until_parked();
    has(&cx, &["Offers"]);
}

#[test]
fn a_run_on_its_way_from_the_queue_to_a_node_is_shown_again_once_the_node_has_it() {
    let mut cx = a_phone_on(&[(1, &[])], &[42], &["run-42"]);
    stands(&mut cx, &[(1, &[])], &[]);
    lacks(&cx, &["Run 42"]);
    has(&cx, &["Offers"]);
    stands(&mut cx, &[(1, &[42])], &[]);
    has(&cx, &["Run 42", "Running"]);
}

#[test]
fn the_page_of_a_node_that_offers_no_more_is_left_and_no_other_node_s_takes_its_place() {
    let mut cx = a_phone_on(&[(1, &[]), (2, &[])], &[], &["offer-02020202"]);
    lacks(&cx, &["Offers"]);
    stands(&mut cx, &[(1, &[])], &[]);
    has(&cx, &["Offers"]);
    assert_eq!(cx.back_handler(), None);
}

#[test]
fn an_answer_that_moves_no_word_of_the_board_draws_nothing() {
    let nodes: Nodes = &[(1, &[41])];
    let mut cx = a_phone_on(nodes, &[42], &[]);
    let drawn = cx.renders();
    stands(&mut cx, nodes, &[42]);
    assert_eq!(cx.renders(), drawn);
}

#[test]
fn the_offer_row_says_which_is_picked() {
    let cx = opened(false);
    let id = format!("offer-{SHORT}");
    assert_eq!(
        cx.interactivity(&id).aria.toggled,
        Some(view::Toggled::True),
    );
    assert_eq!(cx.style(&id).flex_shrink, Some(0.));
}

#[test]
fn a_run_whose_ask_does_not_read_says_so() {
    let what = run_of(5, "harness".into(), b"\x01", Placed::Queued, 3);
    assert_eq!(what.account, None);
    assert!(what.what.unread.is_some());
    let garbled = compute::Run {
        account: 17,
        body: b"not json".to_vec(),
        want: Want::default(),
        every: 32_000,
        keep: "/shared/jobs/9".into(),
    };
    let what = what_of(garbled);
    assert!(what.unread.is_some());
    assert_eq!(what.kept.as_deref(), Some("/shared/jobs/9"));
}

fn holds_the_keys(cx: &TestAppContext, key: &str) -> bool {
    let held = cx.focused().and_then(view::wire::Node::identity);
    held.is_some() && held == cx.node(key).identity()
}

#[test]
fn a_row_says_what_it_shows_and_an_opened_run_takes_the_keys_and_gives_them_back() {
    let says = "Running, asked by tech · account 21, check 7 programs/gates/gates, claimed at 91";
    for touch in [false, true] {
        let mut cx = opened_with(false, true, touch);
        let offer = format!("offer-{SHORT}");
        let offered = cx.interactivity(&offer).aria.description.clone();
        assert_eq!(offered.as_deref(), Some("Open, host=lat1 · 1 running"));
        if touch {
            cx.simulate_click(&offer);
            cx.run_until_parked();
        }
        let run = cx.interactivity("run-41").aria.description.clone();
        assert_eq!(run.as_deref(), Some(says), "touch {touch}");
        let key = cx.interactivity("offer-key").aria.value.clone();
        assert_eq!(key.as_deref(), Some(&*design::spelled(&abi::hex(&NODE))));
    }
    let mut cx = opened(false);
    cx.simulate_resize(1100., 700.);
    cx.run_until_parked();
    cx.simulate_focus("run-41");
    cx.simulate_click("run-41");
    cx.run_until_parked();
    assert!(holds_the_keys(&cx, "run-close"));
    let toggled = cx.interactivity("run-41").aria.toggled;
    assert_eq!(toggled, Some(view::Toggled::True));
    cx.simulate_click("run-close");
    cx.run_until_parked();
    assert!(holds_the_keys(&cx, "run-41"));
}

#[test]
fn larger_letters_turn_the_offers_the_offer_and_its_run_into_pages_the_keys_follow() {
    let offer = format!("offer-{SHORT}");
    for width in [567., 353.] {
        let mut cx = opened(false);
        cx.simulate_resize(width, 420.);
        cx.run_until_parked();
        let mut turns = |press: &str, held: &str, gone: &str| {
            cx.simulate_focus(press);
            cx.simulate_click(press);
            cx.run_until_parked();
            assert!(holds_the_keys(&cx, held), "{held} at {width}");
            assert!(cx.find(gone).is_none(), "{gone} at {width}");
        };
        turns(&offer, "compute-offer-page-back", &offer);
        turns("run-41", "compute-run-page-back", "run-41");
        turns("compute-run-page-back", "run-41", "compute-run-page");
        turns("compute-offer-page-back", &offer, "run-41");
    }
}

#[test]
fn a_run_that_leaves_the_board_while_it_is_open_is_said() {
    let nodes: Nodes = &[(1, &[41])];
    let mut cx = opened(false);
    stands(&mut cx, nodes, &[]);
    cx.simulate_click("run-41");
    cx.run_until_parked();
    let left = |cx: &TestAppContext| {
        let said = cx.heard();
        said.iter()
            .any(|words| words == "Run 41 has left the list.")
    };
    assert!(!left(&cx), "{:?}", cx.heard());
    stands(&mut cx, &[(1, &[])], &[]);
    assert!(left(&cx), "{:?}", cx.heard());
}
