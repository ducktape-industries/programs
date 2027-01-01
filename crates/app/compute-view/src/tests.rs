use abi::open::{Later, Open};
use abi::role::halo::Share;
use compute::{Call, Delivery, Offer as Offered, PageResponse, Query, Queued, Reply, State, Want};
use identity_role::{Known, Reference};
use metrics_trait::Asked as Metrics;
use view::methods::{ClipboardWrite, Head, HostSession, LinkPlace, NodeStatus, Session};
use view::prelude::Query as Asked;
use view::testing::TestAppContext;

use super::*;

mod measured;
mod screens;

/// A computer that goes by the name attic.
const NODE: [u8; 32] = [0xab; 32];
const ATTIC: u64 = 140;
const SHORT: &str = "abababab";
const TIP: u64 = 100;
const NOW: u64 = 1_800_000_000_000;
const KEPT: &str = "/home/ducktape-industries/forge-ci/checks/programs/11/gates/gates-1";

/// What the clock said as a block came, a minute a block.
fn came(block: u64) -> String {
    design::clock(NOW - (TIP - block) * 60_000)
}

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
        keep: KEPT.into(),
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
        height: TIP,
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
        Query::Run { id: 41 } => Ok(Reply::Run(Some(State::Handed {
            call: handed(41, 21),
            stopping: false,
        }))),
        Query::Run { id: 42 } => Ok(Reply::Run(Some(State::Queued(queued(42, 17))))),
        Query::Uses { .. } => Ok(Reply::Uses(page(Vec::new(), false))),
        Query::EndedRuns { .. } => Ok(Reply::EndedRuns(Vec::new())),
        other => panic!("unexpected compute query: {other:?}"),
    }
}

fn named(cx: &TestAppContext) {
    cx.host()
        .handle::<Asked<identity_role::Contract>>(|mut query| {
            let named = |number: u64, name: &str| {
                Known::from(identity_role::Profile {
                    number,
                    name: name.into(),
                    kind: identity_role::Kind::User,
                })
            };
            let known = [named(21, "tech"), named(ATTIC, "attic")];
            if let identity_role::Query::Who { are } = &mut query {
                let attic = Reference::Key(NODE.to_vec());
                let its_key = are.iter_mut().filter(|named| **named == attic);
                its_key.for_each(|named| *named = Reference::Account(ATTIC));
            }
            let answer = identity_role::mock::found(&known, &query);
            Ok(answer.unwrap_or_else(|| panic!("unexpected identity query: {query:?}")))
        });
    cx.host().fills(metrics_trait::NAME, None);
    cx.host()
        .fills(files_trait::NAME, Some("ducktape-industries/files"));
    lent(cx, None, None);
    let status = NodeStatus {
        height: TIP,
        block_time_ms: 60_000,
        ..NodeStatus::default()
    };
    cx.host().at_tip(status, NOW);
}

/// How much of each computer its owner lets the network use.
fn lent(cx: &TestAppContext, share: Option<Share>, most: Option<Share>) {
    use halo_role::{Computer, Contract, Lent, Query, Reply};
    let computer = share.map(|share| Computer {
        key: NODE.to_vec(),
        owner: None,
        since: 1,
        beside: None,
        runs: None,
        lent: Open::of(&Lent {
            share: Open::of(&share),
            most: most.as_ref().map(Open::of),
            anyone: Later(false),
        }),
    });
    cx.host()
        .handle::<Asked<Contract>>(move |query| match query {
            Query::Computers { .. } => Ok(Reply::Computers {
                computers: computer.iter().map(Open::of).collect(),
                next: None,
            }),
            other => panic!("unexpected halo query: {other:?}"),
        });
}

fn opened_with(more: bool, offers: bool, touch: bool) -> TestAppContext {
    let mut cx = TestAppContext::new();
    named(&cx);
    cx.host()
        .handle::<Asked<compute::Compute>>(move |query| answer(query, more, offers));
    cx.open::<Compute>();
    cx.host().stream::<HostSession>().send(Session {
        chain_id: "garage#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.host().stream::<ChainHeads>().send(Head {
        time: NOW,
        ..Head::default()
    });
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
            "1 running · 1 queued",
            "Computers",
            "attic",
            "1 running",
            "Open",
            "host=lat1",
            "rust-1.96.1",
            "/nix/store",
            "its computer only",
            "Running",
            "#41",
            "tech",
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
            &format!("claimed at {}", came(91)),
            "sh -c cargo test",
            "programs",
            "FEATURE_SETS",
            KEPT,
        ],
    );
    let taken = [
        ("run-command", "sh -c cargo test".to_owned()),
        ("run-folder", KEPT.to_owned()),
        ("offer-key", "ab".repeat(32)),
    ];
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    for (id, _) in &taken {
        cx.simulate_click(id);
        cx.run_until_parked();
    }
    let copied = cx.host().requests::<ClipboardWrite>();
    assert_eq!(copied, taken.map(|(_, value)| value));
    cx.simulate_click("run-close");
    cx.run_until_parked();
    lacks(&cx, &["Run 41"]);
    cx.simulate_click("run-42");
    cx.run_until_parked();
    has(
        &cx,
        &["Run 42", "harness", &format!("asked at {}", came(97))],
    );
}

#[test]
fn show_more_reads_a_page_of_offers_longer_by_twenty() {
    let mut cx = opened(true);
    assert_eq!(offer_limits(&cx), [Some(PAGE)]);
    cx.host().never::<Asked<compute::Compute>>();
    cx.simulate_click("more");
    cx.run_until_parked();
    let is_busy = |cx: &TestAppContext| cx.interactivity("more").aria.busy;
    assert!(is_busy(&cx), "its rows are on their way");
    cx.host()
        .handle::<Asked<compute::Compute>>(|query| answer(query, true, true));
    cx.host().answer_held::<Asked<compute::Compute>>();
    cx.run_until_parked();
    assert_eq!(offer_limits(&cx), [Some(PAGE), Some(2 * PAGE)]);
    assert!(!is_busy(&cx));
}

#[test]
fn a_page_of_offers_refused_says_why_and_try_again_asks_for_the_same_page() {
    let mut cx = opened(true);
    let refuse = |cx: &TestAppContext| {
        cx.host()
            .refuse::<Asked<compute::Compute>>("unavailable", "The node is away.");
    };
    refuse(&cx);
    cx.simulate_click("more");
    cx.run_until_parked();
    has(&cx, &["The node is away.", "#41"]);
    cx.simulate_click("more-retry");
    cx.run_until_parked();
    has(&cx, &["The node is away."]);
    cx.host()
        .handle::<Asked<compute::Compute>>(|query| answer(query, true, true));
    cx.simulate_click("more-retry");
    cx.run_until_parked();
    assert!(!cx.has_text("The node is away."));
    let mut limits = offer_limits(&cx);
    limits.dedup();
    assert_eq!(limits, [Some(PAGE), Some(2 * PAGE)]);
}

#[test]
fn the_compute_title_stays_put_as_the_first_counts_arrive() {
    for (touch, width, height) in [(true, 390., 844.), (false, 1440., 900.)] {
        let heading = |cx: &TestAppContext, counts: &str| {
            let laid = view::testing::laid::laid_within(cx.root(), cx.styles(), (width, height));
            let caption = "compute-page-caption";
            assert!(laid.place(caption).unwrap().height() > 0.);
            assert_eq!(cx.node(caption).children()[0].text(), Some(counts));
            let title = laid.place("compute-page-heading").unwrap();
            (title.left, title.top)
        };
        for (language, title, empty, busy) in [
            (
                "en",
                "Compute",
                "0 running · 0 queued",
                "1 running · 1 queued",
            ),
            (
                "ko",
                "컴퓨팅",
                "0개 실행 중 · 0개 대기",
                "1개 실행 중 · 1개 대기",
            ),
        ] {
            for (offers, counts) in [(false, empty), (true, busy)] {
                let mut cx = TestAppContext::new();
                named(&cx);
                cx.simulate_locale(&[language]);
                cx.host().never::<Asked<compute::Compute>>();
                cx.open::<Compute>();
                cx.simulate_touch(touch);
                cx.simulate_resize(width, height);
                cx.run_until_parked();
                has(&cx, &[title]);
                let before = heading(&cx, "");
                cx.host()
                    .handle::<Asked<compute::Compute>>(move |query| answer(query, false, offers));
                cx.host().answer_held::<Asked<compute::Compute>>();
                cx.run_until_parked();
                has(&cx, &[title]);
                assert_eq!(heading(&cx, counts), before);
            }
        }
    }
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
    assert!(cx.find("compute-page-caption").is_none());
    cx.host()
        .handle::<Asked<compute::Compute>>(|query| answer(query, false, true));
    cx.simulate_click("compute-retry");
    cx.run_until_parked();
    has(&cx, &["#41", "1 running · 1 queued"]);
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

fn people_get_ducktape_from(cx: &mut TestAppContext, site: &'static str) {
    use profile_trait::{PUBLISHER, Query, Reply, Value};
    cx.host()
        .handle::<Asked<profile_trait::Asked>>(move |query| {
            let Query::Entries { names } = query else {
                panic!("unexpected profile query: {query:?}");
            };
            assert_eq!(names, [PUBLISHER]);
            Ok(Reply::Entries(vec![Some(Value::Text(site.into()))]))
        });
    cx.host().stand::<profile_trait::Asked>().moved();
    cx.run_until_parked();
}

#[test]
fn a_network_that_names_where_its_people_get_ducktape_leads_there_from_the_next_press() {
    for touch in [false, true] {
        let mut cx = opened_with(false, true, touch);
        for site in ["https://ducktape.example.org", "https://example.org/duck"] {
            people_get_ducktape_from(&mut cx, site);
            cx.simulate_click("add-computer");
            cx.run_until_parked();
            let visited = cx.host().visited(LinkPlace::Here);
            let guide = format!("{site}/start.html#compute");
            assert_eq!(visited.last(), Some(&guide));
        }
    }
}

#[test]
fn a_phone_goes_from_compute_to_a_node_to_a_run_and_every_page_fits() {
    let mut cx = opened_with(false, true, true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    has(
        &cx,
        &[
            "attic",
            "Queued",
            &format!("#42 · account 17 · asked at {}", came(97)),
        ],
    );
    let fits = |cx: &TestAppContext| {
        let dense = cx.dense().to_vec();
        view::testing::assert_fits(cx.root(), cx.styles(), &dense, 390., &design::TOUCH);
    };
    fits(&cx);
    cx.simulate_click(&format!("offer-{SHORT}"));
    cx.run_until_parked();
    let ran = format!("#41 · tech · claimed at {}", came(91));
    has(&cx, &["Running", &ran]);
    fits(&cx);
    cx.simulate_click("run-41");
    cx.run_until_parked();
    has(&cx, &["Run 41", "Who asked"]);
    fits(&cx);
}

type Nodes = &'static [(u8, &'static [u64])];

fn stands(cx: &mut TestAppContext, nodes: Nodes, waiting: &'static [u64]) {
    stands_with(cx, nodes, waiting, &[]);
}

/// The board, and the runs that are open though no list read then holds them.
fn stands_with(
    cx: &mut TestAppContext,
    nodes: Nodes,
    waiting: &'static [u64],
    between: &'static [u64],
) {
    answers(cx, nodes, waiting, between);
    cx.host().stand::<compute::Compute>().moved();
    cx.run_until_parked();
}

fn answers(cx: &TestAppContext, nodes: Nodes, waiting: &'static [u64], between: &'static [u64]) {
    let given = |at: u8, id: u64| Call {
        node: vec![at; 32],
        ..handed(id, 21)
    };
    cx.host()
        .handle::<Asked<compute::Compute>>(move |query| match query {
            Query::Offers { .. } => {
                let nodes = nodes.iter().map(|(at, _)| (vec![*at; 32], offered()));
                Ok(Reply::Offers(page(nodes.collect(), false)))
            }
            Query::Handed { node, .. } => {
                let runs = nodes.iter().find(|(at, _)| node == [*at; 32]);
                let runs = runs.map(|(at, runs)| runs.iter().map(move |id| given(*at, *id)));
                let runs = runs.into_iter().flatten().collect();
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
            Query::Run { id } => {
                let node = nodes.iter().find(|(_, runs)| runs.contains(&id));
                let handed = node.map(|(at, _)| State::Handed {
                    call: given(*at, id),
                    stopping: false,
                });
                let waits = waiting.contains(&id) | between.contains(&id);
                let waits = waits.then(|| State::Queued(queued(id, 17)));
                Ok(Reply::Run(handed.or(waits)))
            }
            Query::Uses { .. } => Ok(Reply::Uses(page(Vec::new(), false))),
            Query::EndedRuns { .. } => Ok(Reply::EndedRuns(Vec::new())),
            other => panic!("unexpected compute query: {other:?}"),
        });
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
fn a_run_that_ends_while_its_page_is_open_stays_there_and_opens_what_it_kept() {
    let nodes: Nodes = &[(1, &[41]), (2, &[])];
    let mut queued = a_phone_on(nodes, &[42], &["run-42"]);
    has(&queued, &["Run 42", "Queued"]);
    stands(&mut queued, nodes, &[]);
    has(&queued, &["Run 42", "Ended"]);
    queued.simulate_back();
    queued.run_until_parked();
    has(&queued, &["Computers"]);
    assert_eq!(queued.back_handler(), None, "Compute has no page under it");

    let mut running = a_phone_on(nodes, &[], &["offer-01010101", "run-41"]);
    has(&running, &["Run 41", "Running", KEPT]);
    lacks(&running, &["Open in Files"]);
    let none: Nodes = &[(1, &[]), (2, &[])];
    stands(&mut running, none, &[]);
    has(&running, &["Run 41", "Ended", KEPT]);
    stands(&mut running, none, &[]);
    has(&running, &["Run 41", "Ended"]);
    running.simulate_click("run-kept");
    let link = format!("duck://garage-0a1b2c3d/@ducktape-industries/files{KEPT}");
    assert_eq!(running.host().visited(LinkPlace::Here), [link]);
    running.simulate_back();
    running.run_until_parked();
    has(&running, &["This computer runs nothing now."]);
    running.simulate_back();
    running.run_until_parked();
    has(&running, &["Computers"]);
    assert_eq!(running.back_handler(), None);
}

#[test]
fn a_run_opened_while_the_board_is_read_again_stays_as_it_ends_and_as_its_node_leaves() {
    let mut cx = a_phone_on(&[(1, &[41])], &[], &["offer-01010101"]);
    cx.host().never::<Asked<compute::Compute>>();
    cx.host().stand::<compute::Compute>().moved();
    cx.run_until_parked();
    cx.simulate_click("run-41");
    cx.run_until_parked();
    has(&cx, &["Run 41", "Running"]);
    answers(&cx, &[(1, &[])], &[], &[]);
    cx.host().answer_held::<Asked<compute::Compute>>();
    cx.run_until_parked();
    has(&cx, &["Run 41", "Ended", KEPT]);
    stands(&mut cx, &[], &[]);
    has(&cx, &["Run 41", "Ended", KEPT]);
    cx.simulate_back();
    cx.run_until_parked();
    has(&cx, &["No compute offered"]);
}

#[test]
fn a_run_that_starts_while_its_page_is_open_stays_and_leads_back_where_it_was_opened() {
    let mut cx = a_phone_on(&[(1, &[])], &[42], &["run-42"]);
    has(&cx, &["Run 42", "Queued"]);
    stands(&mut cx, &[(1, &[42])], &[]);
    has(&cx, &["Run 42", "Running"]);
    cx.simulate_back();
    cx.run_until_parked();
    has(&cx, &["Computers"]);
}

#[test]
fn a_run_on_its_way_from_the_queue_to_a_node_stays_as_it_stood_until_the_node_has_it() {
    let mut cx = a_phone_on(&[(1, &[])], &[42], &["run-42"]);
    stands_with(&mut cx, &[(1, &[])], &[], &[42]);
    has(&cx, &["Run 42", "Queued"]);
    lacks(&cx, &["Ended"]);
    stands(&mut cx, &[(1, &[42])], &[]);
    has(&cx, &["Run 42", "Running"]);
}

#[test]
fn the_page_of_a_node_that_offers_no_more_is_left_and_no_other_node_s_takes_its_place() {
    let mut cx = a_phone_on(&[(1, &[]), (2, &[])], &[], &["offer-02020202"]);
    lacks(&cx, &["Computers"]);
    stands(&mut cx, &[(1, &[])], &[]);
    has(&cx, &["Computers"]);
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
fn a_run_keeps_its_figures_and_its_time_whole_however_narrow_the_table() {
    let cx = opened(false);
    let width = |cell: &view::wire::Node| {
        let style = cell.style().expect("a cell has its width");
        view::testing::drawn_px(cx.styles()[style].size.width)
    };
    let widths: Vec<_> = cx.node("run-41").children().iter().map(width).collect();
    let kept = [Some(80.), Some(80.), Some(72.)];
    assert_eq!(widths[..3], [Some(64.), None, None]);
    assert_eq!(widths[3..], kept);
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
    let says = format!(
        "Running, asked by tech, check 7 programs/gates/gates, claimed at {}",
        came(91)
    );
    for touch in [false, true] {
        let mut cx = opened_with(false, true, touch);
        let offer = format!("offer-{SHORT}");
        let offered = cx.interactivity(&offer).aria.description.clone();
        assert_eq!(offered.as_deref(), Some("Open, 1 running"));
        if touch {
            cx.simulate_click(&offer);
            cx.run_until_parked();
        }
        let run = cx.interactivity("run-41").aria.description.clone();
        assert_eq!(run.as_deref(), Some(&*says), "touch {touch}");
        let key = cx.interactivity("offer-key").aria.description.clone();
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
fn a_run_that_ends_while_it_is_open_is_said() {
    let nodes: Nodes = &[(1, &[41])];
    let mut cx = opened(false);
    stands(&mut cx, nodes, &[]);
    cx.simulate_click("run-41");
    cx.run_until_parked();
    let ended = |cx: &TestAppContext| {
        let said = cx.heard();
        said.iter().any(|words| words == "Run 41 ended.")
    };
    assert!(!ended(&cx), "{:?}", cx.heard());
    stands(&mut cx, &[(1, &[])], &[]);
    assert!(ended(&cx), "{:?}", cx.heard());
}
