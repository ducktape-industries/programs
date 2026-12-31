//! Nodes as a view: what it asks the host, and what the list and the picked pane draw from the
//! answers. The row words themselves are `tests/rows.rs`.
use super::*;
use abi::open::Open;
use node_wire::{Network, PeerStatus, tells};
use std::collections::BTreeSet;
use validators_role::{Computer, Contract as Validators, Role};
use view::methods::{ChainHeads, ChainStatus, ClipboardWrite, Head, NodeStatus, Query, Tells};
use view::testing::{StreamSender, TestAppContext};

mod computers;
mod health;
mod heard;
mod meet;
mod network;
mod parts;
mod phone;
mod places;
mod processing;
mod pulse;
mod refused;
mod rows;
mod screens;
mod seat;
mod sections;
mod taking;
mod together;
mod voting;

const THIS: [u8; 2] = [0xab, 0xcd];
const OTHER: [u8; 2] = [0x9c, 0x1e];
const UNLISTED: [u8; 2] = [0x5f, 0x0a];
const RESIDENT: [u8; 2] = [0x01, 0x02];
/// What brings programs in on the network of these tests.
const SOFTWARE: &str = "example/software";
/// Who counts the votes there.
const VALSET: &str = "valset";

fn status() -> NodeStatus {
    NodeStatus {
        chain_id: "Workshop".into(),
        time: 100,
        block_time_ms: 1000,
        epoch_length: 100,
        height: 4200,
        tip: [0xab; 32],
        root: [0xcd; 32],
        epoch: 42,
        identity: THIS.to_vec(),
        contract: 7,
    }
}

fn seen(height: u64) -> Network {
    let peer = |key: [u8; 2], signed| PeerStatus {
        key: key.to_vec(),
        signed,
    };
    Network {
        height,
        members: vec![
            peer(RESIDENT, None),
            peer(UNLISTED, Some(3871)),
            peer(OTHER, Some(height - 1)),
            peer(THIS, Some(height)),
        ],
    }
}

fn facts(page: FactsAsk) -> FactsPage {
    let end = page.before.unwrap_or(4201);
    FactsPage {
        blocks: (end.saturating_sub(u64::from(page.limit))..end)
            .rev()
            .map(|height| Facts {
                height,
                time: height * 1000,
                id: [height as u8; 32],
                parent: [height.wrapping_sub(1) as u8; 32],
                txs: (height % 5) as u32,
                ..Facts::default()
            })
            .collect(),
        listed_from: Some(0),
    }
}

fn unreported(cx: &TestAppContext) {
    cx.host().refuse::<Tells<tells::SlowBlocks>>(
        view::methods::refusal::UNKNOWN_REQUEST,
        "This host does not report slow blocks",
    );
    cx.host().refuse::<Tells<tells::Traffic>>(
        view::methods::refusal::UNKNOWN_REQUEST,
        "This host does not report traffic",
    );
    cx.host().refuse::<Tells<tells::Storage>>(
        view::methods::refusal::UNKNOWN_REQUEST,
        "This host does not report storage",
    );
}

fn no_computers(cx: &TestAppContext) {
    cx.host()
        .handle::<Query<halo_contract::Contract>>(|query| Ok(none_of(query)));
}

/// What a network says of its computers where it has none.
fn none_of(query: halo_contract::Query) -> halo_contract::Reply {
    use halo_contract::{Query as Asked, Reply};
    match query {
        Asked::Computers { .. } => Reply::Computers {
            computers: Vec::new(),
            next: None,
        },
        Asked::Nodes { .. } => Reply::Nodes {
            height: 4200,
            nodes: Vec::new(),
            next: None,
        },
        Asked::Asking { .. } => Reply::Asking {
            height: 4200,
            nodes: Vec::new(),
            next: None,
        },
        Asked::LentTo { .. } => Reply::LentTo {
            height: 4200,
            accounts: Vec::new(),
            next: None,
        },
        Asked::Node { .. } => Reply::Node(None),
        Asked::Beside { .. } => Reply::Beside(None),
        other => panic!("unexpected query: {other:?}"),
    }
}

fn node(cx: &mut TestAppContext) {
    cx.simulate_resize(1200., 680.);
    cx.host().handle::<ChainStatus>(|()| Ok(status()));
    cx.host().handle::<ChainFacts>(|page| Ok(facts(page)));
    unreported(cx);
    cx.host()
        .handle::<Tells<tells::Network>>(|()| Ok(seen(4200)));
    no_computers(cx);
    serve_identity(cx, Vec::new(), Vec::new());
    cx.host().fills(software_trait::NAME, Some(SOFTWARE));
    cx.host().fills(abi::role::VALIDATORS, Some(VALSET));
}

fn serve_identity(
    cx: &TestAppContext,
    keys: Vec<(Vec<u8>, u64)>,
    profiles: Vec<identity_role::Profile>,
) {
    let accounts: Vec<identity_role::Account> = profiles
        .iter()
        .map(|profile| account_of(profile, &keys))
        .collect();
    cx.host()
        .handle::<Query<identity_role::Contract>>(move |query| {
            if let identity_role::Query::NodeInvite { .. } = query {
                let stands = identity_role::NodeInvite {
                    owner: 1,
                    asks: false,
                };
                let stands = abi::open::Open::of(&stands);
                return Ok(identity_role::Reply::NodeInvite(Some(stands)));
            }
            let answer = identity_role::mock::held(&accounts, &query);
            Ok(answer.unwrap_or_else(|| panic!("unexpected query: {query:?}")))
        });
}

fn account_of(profile: &identity_role::Profile, keys: &[(Vec<u8>, u64)]) -> identity_role::Account {
    let held: Vec<identity_role::Key> = keys
        .iter()
        .filter(|(_, number)| *number == profile.number)
        .map(|(key, _)| identity_role::Key {
            scheme: abi::Scheme::Ed25519,
            key: key.clone(),
            label: None,
            added_at: 0,
        })
        .collect();
    let control = match &profile.kind {
        identity_role::Kind::User if held.is_empty() => identity_role::mock::user(profile.number),
        identity_role::Kind::User => identity_role::Control::User { keys: held },
        identity_role::Kind::Program {
            manager,
            category,
            standing,
            script,
        } => identity_role::Control::Program {
            manager: *manager,
            category: *category,
            life: match standing {
                identity_role::Standing::Active => identity_role::Life::Active { keys: held },
                identity_role::Standing::Suspended => identity_role::Life::Suspended { keys: held },
                identity_role::Standing::Revoked => identity_role::Life::Revoked,
            },
            script: script.clone(),
        },
        identity_role::Kind::System(program) => identity_role::Control::System {
            program: program.clone(),
        },
        identity_role::Kind::Foreign { link, account } => identity_role::Control::Foreign {
            link: *link,
            account: *account,
        },
    };
    identity_role::Account {
        number: profile.number,
        card: identity_role::Card {
            name: profile.name.clone(),
            avatar: None,
            bio: None,
            updated_at: 0,
        },
        control,
    }
}

/// A computer as the network lists it, saying nothing of how it stands before a vote.
fn computer(key: &[u8], address: Option<&str>, role: Role) -> Computer {
    Computer {
        key: key.to_vec(),
        role: Some(role),
        address: address.map(str::to_owned),
        halo: String::new(),
        signs: role == Role::Validator,
        speaks: Vec::new(),
        runs: None,
        seating: None,
    }
}

fn computers_of(computers: &[Computer]) -> validators_role::Reply {
    validators_role::Reply::Computers(validators_role::PageRows {
        items: computers.iter().map(Open::of).collect(),
        next: None,
    })
}

fn page<T>(items: Vec<T>) -> validators_role::PageResponse<T> {
    validators_role::PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn serve_set(cx: &TestAppContext, computers: Vec<Computer>) {
    cx.host()
        .handle::<Query<Validators>>(move |query| match query {
            validators_role::Query::Computers { .. } => Ok(computers_of(&computers)),
            other => panic!("unexpected query: {other:?}"),
        });
}

fn respond(cx: &mut TestAppContext) {
    let computers = vec![
        computer(&THIS, Some("10.0.0.1:4000"), Role::Validator),
        computer(&OTHER, Some("10.0.0.2:4000"), Role::Validator),
        computer(&UNLISTED, None, Role::Validator),
        computer(&RESIDENT, Some("10.0.0.9:4000"), Role::Resident),
    ];
    serve_set(cx, computers);
}

fn head() -> Head {
    Head {
        height: 4200,
        time: 100,
        id: [0xab; 32],
    }
}

fn ready() -> (TestAppContext, StreamSender<ChainHeads>) {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let heads = cx.host().stream::<ChainHeads>();
    respond(&mut cx);
    cx.open::<Nodes>();
    cx.run_until_parked();
    (cx, heads)
}

fn reads_aloud(node: &view::wire::Node, figure: &str) -> bool {
    let label = match node {
        view::wire::Node::Container(container) => container.interactivity.as_ref(),
        _ => None,
    };
    let label = label.and_then(|of| of.aria.label.as_deref());
    label == Some(figure)
        || node
            .children()
            .iter()
            .any(|child| reads_aloud(child, figure))
}

fn is_disabled(cx: &TestAppContext, id: &str) -> bool {
    cx.interactivity(id).aria.disabled == Some(true)
}

fn texts_of(cx: &TestAppContext, key: &str) -> Vec<String> {
    let node = cx.find(key).unwrap_or_else(|| panic!("no {key}"));
    let mut texts = Vec::new();
    collect(node, &mut texts);
    texts
}

fn collect(node: &view::wire::Node, texts: &mut Vec<String>) {
    use view::wire::Node;
    match node {
        Node::Text(text) => texts.push(text.content.to_string()),
        Node::Container(container) => {
            for child in &container.children {
                collect(child, texts);
            }
        }
        _ => {}
    }
}

fn shows(cx: &TestAppContext, text: &str) -> bool {
    cx.texts().iter().any(|shown| shown.contains(text))
}

fn click(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn title_off_back(cx: &TestAppContext) -> f32 {
    let laid = view::testing::laid::laid(cx.root(), cx.styles(), 390.);
    let middle = |key: &str| {
        let place = laid.place(key).unwrap();
        (place.top + place.bottom) / 2.
    };
    (middle("nodes-picked-heading") - middle("nodes-picked-back")).abs()
}

fn point_at(cx: &mut TestAppContext, nodes: &Entity<Nodes>, height: u64) {
    cx.update(nodes, |view, _, cx| {
        tell(&view.history, cx, |history, cx| history.pick(height, cx))
    });
    cx.run_until_parked();
}

#[test]
fn the_root_tracks_the_shared_theme() {
    let (mut cx, _) = ready();
    let dark = view::Theme::dark();
    cx.set_global(dark);
    let style = cx.style("nodes");
    assert_eq!(
        style
            .background
            .as_ref()
            .and_then(|fill| fill.color())
            .and_then(|background| background.as_solid()),
        Some(dark.background)
    );
    assert_eq!(style.text.color, Some(dark.foreground));
}

#[test]
fn the_network_pane_reads_height_block_time_throughput_and_validators() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let _heads = cx.host().stream::<ChainHeads>();
    cx.host()
        .refuse::<ChainStatus>("unavailable", "The node is unavailable. Try again.");
    respond(&mut cx);
    cx.open::<Nodes>();
    cx.run_until_parked();
    assert!(cx.has_text("The node is unavailable. Try again."));
    assert!(cx.find("nodes-row-0").is_some(), "the members stay");
    cx.host().handle::<ChainStatus>(|()| Ok(status()));
    click(&mut cx, "nodes-status-retry");
    for text in [
        "Workshop",
        "Connected",
        "Height",
        "Epoch 42 · next in 2 minutes",
        "Save interval",
        "1.0 s",
        "mean of heights 4,101–4,200",
        "Transactions",
        "2.0 / s",
        "200 at heights 4,101–4,200",
        "2 of 3 in sync",
        "1 quiet · 1 resident",
        "2 of 3 validators in sync · 1 resident · height 4,200",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(reads_aloud(cx.root(), "4,200"));
}

#[test]
fn every_key_is_one_row_validators_first() {
    let (cx, _) = ready();
    assert_eq!(texts_of(&cx, "nodes-validators"), ["Validators", "3"]);
    assert_eq!(texts_of(&cx, "nodes-residents"), ["Residents", "1"]);
    let rows: Vec<_> = (0..4)
        .map(|index| texts_of(&cx, &format!("nodes-row-{index}"))[0].clone())
        .collect();
    assert_eq!(rows, ["abcd", "9c1e", "5f0a", "0102"]);
    let Some(view::wire::Node::Container(view::wire::ContainerNode {
        interactivity: Some(interactivity),
        ..
    })) = cx.find("nodes-validators")
    else {
        panic!("group heading is a native container");
    };
    assert_eq!(interactivity.role, Some(view::Role::Heading));
}

#[test]
fn a_row_picks_its_member_and_the_network_row_picks_the_network() {
    let (mut cx, _) = ready();
    assert!(
        cx.find("nodes-health").is_some(),
        "the network is picked first"
    );
    click(&mut cx, "nodes-row-1");
    assert!(cx.find("nodes-health").is_none());
    assert!(cx.find("nodes-peer").is_some());
    assert!(shows(&cx, "1 behind the newest"));
    assert!(shows(
        &cx,
        "A node reports its disk and history only to a client connected to it"
    ));
    click(&mut cx, "nodes-row-0");
    assert!(cx.find("nodes-this").is_some(), "this node's own pane");
    click(&mut cx, "nodes-network");
    assert!(cx.find("nodes-health").is_some());
}

#[test]
fn the_route_here_opens_this_nodes_pane() {
    let (mut cx, _) = ready();
    let routes = cx.host().stream::<view::methods::HostRoute>();
    assert!(cx.find("nodes-this").is_none());
    routes.send("here".into());
    cx.run_until_parked();
    assert!(cx.find("nodes-this").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_node_that_is_no_member_shows_its_own_page_and_nothing_to_vote_on() {
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        node(&mut cx);
        let other = computer(&OTHER, Some("10.0.0.2:4000"), Role::Validator);
        serve_set(&cx, vec![other]);
        let routes = cx.host().stream::<view::methods::HostRoute>();
        cx.open::<Nodes>();
        cx.simulate_touch(touch);
        routes.send("here".into());
        cx.run_until_parked();
        assert!(cx.find("nodes-this").is_some(), "{:?}", cx.texts());
        assert!(cx.has_text("this node · not a member"), "{:?}", cx.texts());
        for id in ["nodes-gone", "nodes-promote", "nodes-remove"] {
            assert!(cx.find(id).is_none(), "{id}: {:?}", cx.texts());
        }
    }
}

#[test]
fn a_key_no_computer_has_is_said_so_once() {
    for touch in [false, true] {
        let (mut cx, _) = ready();
        cx.simulate_touch(touch);
        let routes = cx.host().stream::<view::methods::HostRoute>();
        routes.send(format!("node/{}", abi::hex(&[0x77, 0x77])));
        cx.run_until_parked();
        let said = say!(no_computer_has_this_key);
        let times = cx.texts().iter().filter(|text| *text == said).count();
        assert_eq!(times, 1, "{:?}", cx.texts());
    }
}

#[test]
fn on_a_phone_a_computer_that_is_gone_or_unread_keeps_no_second_line() {
    for is_refused in [false, true] {
        let (mut cx, _) = ready();
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        if is_refused {
            cx.host()
                .refuse::<Query<halo_contract::Contract>>("unavailable", "no");
        }
        let routes = cx.host().stream::<view::methods::HostRoute>();
        routes.send(format!("node/{}", abi::hex(&[0x77, 0x77])));
        cx.run_until_parked();
        let drawn = match is_refused {
            true => "nodes-other-unread-refused",
            false => "nodes-gone",
        };
        assert!(cx.find(drawn).is_some(), "{:?}", cx.texts());
        assert!(cx.find("nodes-picked-caption").is_none());
        let off = title_off_back(&cx);
        assert!(off < 2., "{off}");
    }
}

/// Nodes as it was kept, before anything answers it again.
fn comes_back(kept: &[u8]) -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.host().fills(abi::role::VALIDATORS, Some(VALSET));
    cx.host().never::<ChainStatus>();
    cx.host().never::<Tells<tells::Network>>();
    cx.host().never::<Tells<tells::Traffic>>();
    cx.host().never::<Tells<tells::Storage>>();
    cx.host().never::<Query<Validators>>();
    cx.host().never::<Query<halo_contract::Contract>>();
    cx.host().never::<Query<identity_role::Contract>>();
    cx.restore::<Nodes>(kept).unwrap();
    cx.run_until_parked();
    cx
}

fn here_on_a_phone(cx: &mut TestAppContext) {
    let routes = cx.host().stream::<view::methods::HostRoute>();
    cx.open::<Nodes>();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    routes.send("here".into());
    cx.run_until_parked();
    assert!(cx.find("nodes-page").is_none(), "no list on the way");
    assert_eq!(cx.interactivity("nodes-here").page, Some(1));
}

#[test]
fn on_a_phone_the_route_here_opens_this_nodes_page_and_no_list_on_the_way() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    respond(&mut cx);
    cx.host().never::<ChainStatus>();
    here_on_a_phone(&mut cx);
    cx.host().handle::<ChainStatus>(|()| Ok(status()));
    cx.host().answer_held::<ChainStatus>();
    cx.run_until_parked();
    assert!(cx.find("nodes-this").is_some(), "{:?}", cx.texts());
    assert_eq!(cx.interactivity("nodes-picked").page, Some(1));
    assert_eq!(cx.back_handler(), None, "one link is one visit");
    let steps = cx.host().requests::<view::methods::HostNavigate>();
    let this = format!("member/{}", abi::hex(&THIS));
    let one_visit = [
        view::methods::Navigation::Visit(b"here".to_vec()),
        view::methods::Navigation::Replace(this.into_bytes()),
    ];
    assert_eq!(steps, one_visit);
}

#[test]
fn a_status_refused_to_the_route_here_says_why_there_and_back_leads_to_the_list() {
    for goes_back in [true, false] {
        let mut cx = TestAppContext::new();
        node(&mut cx);
        respond(&mut cx);
        cx.host().never::<ChainStatus>();
        here_on_a_phone(&mut cx);
        cx.host().stream::<view::methods::HostBefore>().send(false);
        cx.host()
            .refuse::<ChainStatus>("unavailable", "the node is catching up");
        cx.host().answer_held::<ChainStatus>();
        cx.run_until_parked();
        assert!(
            cx.find("nodes-status-refused").is_some(),
            "{:?}",
            cx.texts()
        );
        cx.host().handle::<ChainStatus>(|()| Ok(status()));
        match goes_back {
            true => cx.simulate_back(),
            false => cx.simulate_click("nodes-status-retry"),
        }
        cx.run_until_parked();
        assert_eq!(cx.find("nodes-page").is_some(), goes_back);
        assert_eq!(cx.find("nodes-this").is_some(), !goes_back);
    }
}

#[test]
fn loading_waits_for_the_host() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    cx.host().never::<Query<Validators>>();
    cx.open::<Nodes>();
    cx.run_until_parked();
    assert!(cx.is_reading("Reading the members"));
}

#[test]
fn an_empty_set_says_so() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    serve_set(&cx, Vec::new());
    cx.open::<Nodes>();
    cx.run_until_parked();
    assert!(cx.has_text("No members"));
}

#[test]
fn a_refusal_shows_its_sentence_and_retry_asks_again() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    cx.host()
        .refuse::<Query<Validators>>("unavailable", "valset is not running here");
    cx.open::<Nodes>();
    cx.run_until_parked();
    assert!(cx.has_text("valset is not running here"));
    respond(&mut cx);
    click(&mut cx, "nodes-retry");
    assert!(shows(&cx, "10.0.0.1:4000"), "{:?}", cx.texts());
}

#[test]
fn a_nodes_whole_key_and_its_address_are_copied_from_its_pane() {
    let (mut cx, _heads) = ready();
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    for (row, key, address) in [
        ("nodes-row-0", "abcd", "10.0.0.1:4000"),
        ("nodes-row-1", "9c1e", "10.0.0.2:4000"),
    ] {
        click(&mut cx, row);
        click(&mut cx, "nodes-pane-key");
        assert_eq!(copied(&cx).as_deref(), Some(key));
        assert!(cx.answers().iter().any(|(_, said)| *said == "Copied"));
        click(&mut cx, "nodes-pane-address");
        assert_eq!(copied(&cx).as_deref(), Some(address));
    }
}

#[test]
fn this_nodes_pane_says_the_chain_it_holds_as_of_its_newest_block() {
    let (mut cx, heads) = ready();
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    let founded = 1_791_504_000_000;
    let said = move |height, root| NodeStatus {
        time: founded,
        height,
        tip: [0xb2; 32],
        root: [root; 32],
        ..status()
    };
    click(&mut cx, "nodes-row-0");
    for (height, root) in [(4201, 0x3f), (4202, 0x40)] {
        cx.host()
            .handle::<ChainStatus>(move |()| Ok(said(height, root)));
        heads.send(head());
        cx.run_until_parked();
        let facts = [
            (say!(newest_block), design::grouped(height)),
            (say!(state_root), design::short_hex(&abi::hex(&[root; 32]))),
            (say!(contract_version), "7".into()),
            (say!(network_founded), design::day(founded)),
        ];
        for (label, value) in facts {
            assert!(cx.has_text(label) && cx.has_text(&value), "{label} {value}");
        }
        for (id, hash) in [
            ("nodes-pane-tip", [0xb2; 32]),
            ("nodes-pane-root", [root; 32]),
        ] {
            click(&mut cx, id);
            assert_eq!(copied(&cx), Some(abi::hex(&hash)), "{id}");
        }
    }
    click(&mut cx, "nodes-row-1");
    assert!(
        cx.find("nodes-pane-chain").is_none(),
        "another's is unheard"
    );
}

fn copied(cx: &TestAppContext) -> Option<String> {
    cx.host().requests::<ClipboardWrite>().last().cloned()
}

#[test]
fn a_live_bump_re_reads_and_a_snapshot_restores_the_screen() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let feed = cx.host().stand::<Validators>();
    respond(&mut cx);
    cx.open::<Nodes>();
    cx.run_until_parked();
    click(&mut cx, "nodes-row-0");
    let moved = computer(&THIS, Some("10.9.9.9:4000"), Role::Validator);
    serve_set(&cx, vec![moved]);
    feed.moved();
    cx.run_until_parked();
    assert!(shows(&cx, "10.9.9.9:4000") && !shows(&cx, "10.0.0.1:4000"));

    let restored = comes_back(&cx.snapshot().unwrap());
    assert!(shows(&restored, "10.9.9.9:4000") && restored.has_text("Workshop"));
    assert!(
        restored.find("nodes-this").is_some(),
        "the member picked stays picked"
    );
    assert_eq!(
        restored.host().requests::<Query<Validators>>().len(),
        1,
        "the computers are read again, over what the view remembers"
    );
}

#[test]
fn the_set_lands_though_a_valset_head_comes_in_every_block() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let feed = cx.host().stand::<Validators>();
    respond(&mut cx);
    cx.open::<Nodes>();
    cx.run_until_parked();
    feed.moved();
    cx.run_until_parked();
    let one_read = cx.reports().len();
    let moved = computer(&THIS, Some("10.9.9.9:4000"), Role::Validator);
    serve_set(&cx, vec![moved]);
    for _ in 0..2 * one_read {
        feed.moved();
        cx.tick(Vec::new());
    }
    assert!(shows(&cx, "10.9.9.9:4000"), "{:?}", cx.texts());
}

#[test]
fn the_set_stays_when_its_answer_turns_into_a_refusal() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let feed = cx.host().stand::<Validators>();
    respond(&mut cx);
    cx.open::<Nodes>();
    cx.run_until_parked();
    cx.host()
        .refuse::<Query<Validators>>("unavailable", "valset is not running here");
    feed.moved();
    cx.run_until_parked();
    assert!(shows(&cx, "10.0.0.1:4000"), "{:?}", cx.texts());
}
