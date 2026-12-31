use super::*;
use abi::Scheme;
use activity_trait::Sent;
use identity::Identity;
use identity::{Reference, Refusal, Which};
use validators_role::Role as Seat;
use view::methods::Query;
use view::methods::{
    Block, ChainBlock, ChainHeads, ChainTx, Head, Located, ProgramDescribe, Session, Tx, TxAsk,
    TxRef,
};
use view::testing::{FakeHost, TestAppContext};
use view::wire::{ContainerNode, Node};
use view::{Hsla, StyleRefinement, Styled, Theme};

mod approvals;
mod faces;
mod guarding;
mod heard;
mod invites;
mod lines;
mod linked;
mod meeting;
mod opening;
mod own;
mod owned;
mod phone;
mod screens;
mod status;
mod trust;
mod two_writers;

const ROOMS: &str = "acme/rooms";

fn runs_rooms_and_what_is_said(cx: &TestAppContext) {
    cx.host().fills(rooms_trait::NAME, Some(ROOMS));
    cx.host().fills(messaging_trait::NAME, Some("acme/talks"));
}

#[test]
fn the_root_tracks_the_shared_theme() {
    let (mut cx, _) = ready();
    let dark = Theme::dark();
    cx.set_global(dark);
    let style = cx.style("members");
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

fn account(number: u64, name: &str, control: identity::Control) -> identity::Account {
    identity::Account {
        number,
        card: identity::Card {
            name: name.into(),
            avatar: None,
            bio: Some(format!("{name}'s bio")),
            updated_at: 0,
        },
        control,
    }
}

fn key(key: &[u8], label: &str) -> identity::Key {
    identity::Key {
        scheme: Scheme::Ed25519,
        key: key.to_vec(),
        label: Some(label.into()),
        added_at: 0,
    }
}

fn person(number: u64, name: &str, keys: Vec<identity::Key>) -> identity::Account {
    account(number, name, identity::Control::User { keys })
}

fn program(number: u64, name: &str) -> identity::Account {
    account(
        number,
        name,
        identity::Control::System {
            program: name.into(),
        },
    )
}

fn agent(number: u64, name: &str, manager: u64, life: identity::Life) -> identity::Account {
    account(
        number,
        name,
        identity::Control::Program {
            script: None,
            manager,
            category: identity::Category::Agent,
            life,
        },
    )
}

fn page<T>(items: Vec<T>) -> store::PageResponse<T> {
    store::PageResponse {
        height: 1,
        items,
        next: None,
    }
}

const EDDY: &[u8] = b"\x01\x02";
const SCOUT: &[u8] = b"\x09\x09";

fn tx(signer: &[u8]) -> Tx {
    Tx {
        signer: signer.to_vec(),
        target: "chat".into(),
        size: 2,
        payload: Some(b"hi".to_vec()),
        ..Tx::default()
    }
}

fn block(height: u64, txs: Vec<Tx>) -> Block {
    Block {
        height,
        time: height * 60_000,
        txs,
        ..Block::default()
    }
}

fn account_of(signer: &[u8]) -> Option<u64> {
    match signer {
        EDDY => Some(7),
        SCOUT => Some(9),
        _ => None,
    }
}

fn chain(cx: &mut TestAppContext, blocks: Vec<Block>) {
    let txs = blocks.clone();
    cx.host().handle::<ChainTx>(move |ask: TxAsk| {
        let TxRef::At { height, position } = ask.tx else {
            panic!("a frame's transaction is read by its place")
        };
        let block = txs.iter().find(|block| block.height == height);
        Ok(block.and_then(|block| {
            Some(Located {
                height,
                position,
                time: block.time,
                tx: block.txs.get(position as usize)?.clone(),
            })
        }))
    });
    cx.host()
        .handle::<Query<activity_trait::Asked>>(move |query| {
            let activity_trait::Query::Sent { account, .. } = query;
            let sent = blocks
                .iter()
                .rev()
                .flat_map(|block| {
                    let txs = block.txs.iter().enumerate().rev();
                    txs.filter(move |(_, tx)| account_of(&tx.signer) == Some(account))
                        .map(move |(position, tx)| Sent {
                            height: block.height,
                            position: position as u32,
                            time: block.time,
                            program: tx.target.clone(),
                            applied: true,
                        })
                })
                .collect();
            Ok(sent_rows(sent))
        });
}

fn sent_rows(sent: Vec<Sent>) -> activity_trait::Reply {
    let items = sent.iter().map(abi::open::Open::of).collect();
    activity_trait::Reply::Sent(store::PageRows { items, next: None })
}

fn time_is(cx: &mut TestAppContext, time: u64) {
    cx.host().stream::<ChainHeads>().send(Head {
        time,
        ..Head::default()
    });
    cx.run_until_parked();
}

fn everyone() -> Vec<identity::Account> {
    vec![
        program(8, "chat"),
        person(7, "eddy", vec![key(EDDY, "laptop")]),
        agent(
            9,
            "scout",
            7,
            identity::Life::Active {
                keys: vec![key(SCOUT, "sandbox")],
            },
        ),
        agent(
            10,
            "relay",
            7,
            identity::Life::Suspended { keys: Vec::new() },
        ),
        agent(13, "gone", 7, identity::Life::Revoked),
        person(14, "j733-we", Vec::new()),
        person(11, "ada", vec![key(b"\x0b", "phone")]),
    ]
}

/// What the role is asked reaches identity at the role's own tags, so its mock answers that.
fn by_the_role(accounts: &[identity::Account], asked: &identity::Query) -> Option<identity::Reply> {
    use program::abi::{decode, encode};
    let asked = decode(&encode(asked)).ok()?;
    let reply = identity::mock::held(accounts, &asked)?;
    Some(decode(&encode(&reply)).expect("a reply of the role"))
}

fn knows(
    accounts: Vec<identity::Account>,
) -> impl Fn(identity::Query) -> Result<identity::Reply, Error> {
    move |query| {
        let answer = unmoderated(&query).or_else(|| by_the_role(&accounts, &query));
        Ok(answer.unwrap_or_else(|| panic!("a question about some accounts: {query:?}")))
    }
}

type Validators = validators_role::Contract;

fn seats(
    role: Option<Seat>,
) -> impl Fn(validators_role::Query) -> Result<validators_role::Reply, Error> {
    use validators_role::{Computer, Query, Reply, WhichComputers};
    move |query| {
        let keys = match query {
            Query::Computers {
                of: WhichComputers::These(keys),
                ..
            } => keys,
            Query::Voters => return Ok(Reply::Voters(Vec::new())),
            query => {
                panic!("neither the computers of some keys nor who approves with them: {query:?}")
            }
        };
        let is_eddys = keys.iter().any(|key| key == EDDY);
        let seated = role.filter(|_| is_eddys).map(|role| {
            abi::open::Open::of(&Computer {
                key: EDDY.into(),
                role: Some(role),
                address: Some("10.0.0.1:4000".into()),
                halo: "10.0.0.1:9100".into(),
                signs: true,
                speaks: Vec::new(),
                runs: None,
                seating: None,
            })
        });
        Ok(Reply::Computers(page(seated.into_iter().collect()).into()))
    }
}

/// Whether a question asks who `account` is.
fn asks_who(query: &identity::Query, account: u64) -> bool {
    let account = Reference::Account(account);
    matches!(query, identity::Query::Who { are } if are.contains(&account))
}

/// What identity answers where each account's status is what `status` says.
fn with_status(
    status: impl Fn(u64) -> Option<identity::Status>,
) -> impl Fn(identity::Query) -> Result<identity::Reply, Error> {
    told(knows(everyone()), move |known| {
        known.status = status(known.number);
    })
}

/// What `answers` says, each account in it as `tells` has it.
fn told(
    answers: impl Fn(identity::Query) -> Result<identity::Reply, Error>,
    tells: impl Fn(&mut identity::Known),
) -> impl Fn(identity::Query) -> Result<identity::Reply, Error> {
    let anew = move |known: &abi::open::Open<identity::Known>| {
        let mut known = known.read().expect("an account of this suite");
        tells(&mut known);
        abi::open::Open::of(&known)
    };
    move |query| {
        let mut reply = answers(query)?;
        match &mut reply {
            identity::Reply::Known(found) => {
                found
                    .iter_mut()
                    .flatten()
                    .for_each(|known| *known = anew(known));
            }
            identity::Reply::Listed(listed) => {
                let listed = listed.accounts.items.iter_mut();
                listed.for_each(|known| *known = anew(known));
            }
            _ => {}
        }
        Ok(reply)
    }
}

// What identity says of an account nobody blocked, none of whose keys another agreed to remove.
fn unmoderated(query: &identity::Query) -> Option<identity::Reply> {
    match query {
        identity::Query::UnusedInvites { .. } => {
            Some(identity::Reply::UnusedInvites(page(Vec::new()).into()))
        }
        identity::Query::Refuses {
            pairs,
            why: Refusal::Blocked,
        } => Some(identity::Reply::Refuses(vec![false; pairs.len()])),
        identity::Query::RemovalAgreements { .. } => {
            Some(identity::Reply::RemovalAgreements(Vec::new()))
        }
        _ => None,
    }
}

fn respond(cx: &mut TestAppContext) {
    cx.host().runs(&[]);
    cx.host().fills(rooms_trait::NAME, Some(ROOMS));
    cx.host().handle::<Query<Identity>>(knows(everyone()));
    cx.host()
        .handle::<Query<Validators>>(seats(Some(Seat::Validator)));
    owned::owned(cx);
    cx.host()
        .handle::<ProgramDescribe>(|(target, payload): (String, Vec<u8>)| {
            assert_eq!((target.as_str(), payload.as_slice()), ("chat", &b"hi"[..]));
            Ok(Some(view::methods::Description {
                title: "Post in #general".into(),
                fields: Vec::new(),
            }))
        });
    chain(
        cx,
        vec![
            block(11, vec![tx(EDDY)]),
            block(12, vec![tx(EDDY), tx(SCOUT)]),
        ],
    );
}

fn ready() -> (TestAppContext, Entity<Members>) {
    let mut cx = TestAppContext::new();
    respond(&mut cx);
    let view = cx.open::<Members>();
    cx.host().stream::<HostSession>().send(Session {
        account: Some(7),
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    (cx, view)
}

fn color_of(cx: &TestAppContext, key: &str, text: &str) -> Option<Hsla> {
    fn walk(
        cx: &TestAppContext,
        node: &Node,
        text: &str,
        color: Option<Hsla>,
    ) -> Option<Option<Hsla>> {
        let own = node.style().and_then(|style| cx.styles()[style].text.color);
        let color = own.or(color);
        if node.text() == Some(text) {
            return Some(color);
        }
        node.children()
            .iter()
            .find_map(|child| walk(cx, child, text, color))
    }
    walk(cx, cx.find(key)?, text, None).flatten()
}

#[test]
fn the_list_groups_people_then_agents_then_programs_and_chooses_no_one() {
    let (cx, _) = ready();
    let texts = cx.texts();
    let at = |text: &str| texts.iter().rposition(|t| t == text).unwrap();
    assert!(at("People") < at("eddy") && at("eddy") < at("ada"));
    assert!(at("ada") < at("Agents") && at("Agents") < at("scout"));
    assert!(at("relay") < at("Programs") && at("Programs") < at("chat"));
    for text in [
        "5 accounts",
        "you",
        "User",
        "Program",
        "Agent · external · managed by eddy",
        "Agent · external · managed by eddy · suspended",
        "Choose a member",
    ] {
        assert!(cx.has_text(text), "{text}: {texts:?}");
    }
    assert!(
        cx.host()
            .requests::<Query<activity_trait::Asked>>()
            .is_empty()
    );
    assert_ne!(cx.host().stand::<Identity>().standing(), 0);
}

#[test]
fn a_link_to_an_account_shows_that_member() {
    let (mut cx, _) = ready();
    cx.host()
        .stream::<view::methods::HostRoute>()
        .send("7".into());
    cx.run_until_parked();
    for text in ["account 7", "eddy's bio", "Devices", "laptop"] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(!cx.has_text("Choose a member"));
}

fn validator() -> identity::Account {
    let control = identity::Control::Program {
        script: None,
        manager: 7,
        category: identity::Category::Computer,
        life: identity::Life::Active { keys: Vec::new() },
    };
    account(35, "validator", control)
}

fn says(cx: &TestAppContext, key: &str, said: &str) -> bool {
    fn within(node: &Node, said: &str) -> bool {
        let is_said = node.text() == Some(said);
        is_said || node.children().iter().any(|child| within(child, said))
    }
    within(cx.node(key), said)
}

#[test]
fn a_computers_account_is_in_no_list_and_its_own_page_calls_it_a_computer() {
    for touch in [false, true] {
        let (mut cx, _) = ready();
        if touch {
            phone::on_a_phone(&mut cx);
        }
        let known = knows([everyone(), vec![validator()]].concat());
        cx.host().handle::<Query<Identity>>(known);
        cx.host().stand::<Identity>().moved();
        cx.run_until_parked();
        assert!(cx.find("members-row-9").is_some(), "{:?}", cx.texts());
        assert!(cx.find("members-row-35").is_none(), "{:?}", cx.texts());
        cx.simulate_click("members-row-7");
        cx.run_until_parked();
        assert!(cx.find("members-manages-9").is_some(), "{:?}", cx.texts());
        assert!(cx.find("members-manages-35").is_none(), "{:?}", cx.texts());
        assert!(says(&cx, "members-manages", "2"), "{:?}", cx.texts());
        cx.host()
            .stream::<view::methods::HostRoute>()
            .send("35".into());
        cx.run_until_parked();
        let is_said = |said: &String| said.starts_with("Computer · managed by");
        assert!(cx.texts().iter().any(is_said), "{:?}", cx.texts());
        assert!(cx.find("members-open-dm").is_none());
    }
}

#[test]
fn the_agents_an_account_manages_are_read_on_past_a_page_that_holds_none() {
    let (mut cx, _) = ready();
    let known = knows(everyone());
    let gone = agent(13, "gone", 7, identity::Life::Revoked);
    let of_one_each = [vec![validator()], vec![gone], vec![everyone()[2].clone()]];
    cx.host()
        .handle::<Query<Identity>>(move |query| match query {
            identity::Query::Find {
                which: Which::ManagedBy(_),
                page: asked,
            } => {
                let at = asked.after.map_or(0, |after| usize::from(after[0]));
                let found = of_one_each[at].iter().map(identity::Known::of);
                let found = found.map(|known| abi::open::Open::of(&known));
                Ok(identity::Reply::Listed(identity::KnownPage {
                    accounts: store::PageRows {
                        items: found.collect(),
                        next: Some(vec![at as u8 + 1]),
                    },
                    all: None,
                }))
            }
            query => known(query),
        });
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    assert!(cx.find("members-manages-9").is_some(), "{:?}", cx.texts());
    assert!(says(&cx, "members-manages", "1+"), "{:?}", cx.texts());
}

#[test]
fn choosing_a_person_shows_their_devices_the_agents_they_manage_and_their_activity() {
    let (mut cx, _) = ready();
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    time_is(&mut cx, 12 * 60_000);
    for text in [
        "account 7",
        "1 device",
        "Validator",
        "eddy's bio",
        "Devices",
        "laptop",
        "0102",
        "Manages",
        "account 9 · Agent",
        "Active",
        "Suspended",
        "Recent activity",
        "newest first",
        "Post in #general",
        "Explorer 12 · 0",
        "Explorer 11 · 0",
        "1m",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(!cx.has_text("Explorer 12 · 1"));
    assert!(cx.host().requests::<ChainBlock>().is_empty());
    assert!(cx.find("members-open-dm").is_none());
    cx.simulate_click("members-explorer");
    assert_eq!(
        cx.host().visited(view::methods::LinkPlace::Here),
        vec!["duck://explorer/account/7".to_owned()]
    );
    cx.simulate_click("members-tx-0");
    assert_eq!(
        cx.host()
            .visited(view::methods::LinkPlace::Here)
            .last()
            .map(String::as_str),
        Some("duck://explorer/account/7/tx/12/0")
    );
    cx.simulate_click("members-manages-9");
    cx.run_until_parked();
    assert!(cx.has_text("scout's bio"));
}

#[test]
fn an_agent_names_its_manager_its_standing_and_its_devices() {
    let (mut cx, _) = ready();
    cx.simulate_click("members-row-9");
    cx.run_until_parked();
    for text in [
        "account 9",
        "Agent · external · managed by",
        "eddy",
        "Active",
        "1 device",
        "sandbox",
        "Explorer 12 · 1",
        "Its manager can rename, suspend or revoke it in Agents.",
    ] {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
    assert!(!cx.has_text("Explorer 12 · 0") && !cx.has_text("Explorer 11 · 0"));
    cx.simulate_click("members-open-dm");
    assert_eq!(
        cx.host().visited(view::methods::LinkPlace::Here),
        vec![ducklink::mint("testnet#0a1b2c3d", ROOMS, &["dm-7-9"]).unwrap()]
    );
    cx.simulate_click("members-manager");
    cx.run_until_parked();
    assert!(cx.has_text("eddy's bio"));
}

/// It would go down as the activity over it is read.
#[test]
fn who_keeps_an_agent_is_said_once_what_stands_over_it_is_read() {
    let kept = "Its manager can rename, suspend or revoke it in Agents.";
    for touch in [false, true] {
        let (mut cx, view) = ready();
        if touch {
            phone::on_a_phone(&mut cx);
        }
        cx.host().never::<Query<activity_trait::Asked>>();
        cx.update(&view, |members, _, cx| members.open(9, cx));
        cx.run_until_parked();
        assert!(cx.has_text("Active"), "touch: {touch}, {:?}", cx.texts());
        assert!(!cx.has_text(kept), "touch: {touch}, {:?}", cx.texts());
        chain(&mut cx, vec![block(12, vec![tx(SCOUT)])]);
        cx.host().answer_held::<Query<activity_trait::Asked>>();
        cx.run_until_parked();
        assert!(cx.has_text(kept), "touch: {touch}, {:?}", cx.texts());
    }
}

// Every question of identity's answered but whose name #7 is, scout's page open.
fn unnamed(touch: bool) -> TestAppContext {
    let mut cx = TestAppContext::new();
    respond(&mut cx);
    let known = knows(everyone());
    cx.host().handle_or_hold::<Query<Identity>>(move |query| {
        (!asks_who(&query, 7)).then(|| known(query))
    });
    cx.host().handle::<ProgramDescribe>(|_| Ok(None));
    cx.open::<Members>();
    cx.host().stream::<HostSession>().send(Session {
        account: Some(7),
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    if touch {
        phone::on_a_phone(&mut cx);
    }
    cx.run_until_parked();
    cx.simulate_click("members-row-9");
    cx.run_until_parked();
    cx
}

const WHO_MANAGES: [(bool, &str); 2] = [(false, "members-caption"), (true, "members-account-line")];

#[test]
fn who_manages_an_agent_is_said_once_with_their_name() {
    for (touch, line) in WHO_MANAGES {
        let mut cx = unnamed(touch);
        assert_eq!(style(&cx, line).opacity, Some(0.), "{line}");
        cx.host().handle::<Query<Identity>>(knows(everyone()));
        cx.host().answer_held::<Query<Identity>>();
        cx.run_until_parked();
        assert_eq!(style(&cx, line).opacity, None, "{line}");
        assert!(cx.has_text("eddy"), "{:?}", cx.texts());
    }
}

#[test]
fn an_agent_whose_managers_name_could_not_be_read_still_says_the_rest() {
    for (touch, line) in WHO_MANAGES {
        let mut cx = unnamed(touch);
        cx.host()
            .refuse::<Query<Identity>>("unavailable", "identity is away");
        cx.host().answer_held::<Query<Identity>>();
        cx.run_until_parked();
        assert_eq!(style(&cx, line).opacity, None, "{line}");
    }
}

#[test]
fn a_program_has_no_devices_and_no_open_dm() {
    let (mut cx, _) = ready();
    cx.simulate_click("members-row-8");
    cx.run_until_parked();
    assert!(cx.has_text("Program") && !cx.has_text("Program · chat"));
    assert!(cx.has_text("No devices"));
    assert!(!cx.has_text("Recent activity") && !cx.has_text("1 device"));
    assert!(cx.find("members-open-dm").is_none());
    assert!(cx.find("members-explorer").is_some());
    assert!(
        cx.host()
            .requests::<Query<activity_trait::Asked>>()
            .is_empty()
    );
}

#[test]
fn open_dm_is_offered_only_where_a_program_keeps_rooms() {
    let (mut cx, _) = ready();
    cx.simulate_click("members-row-9");
    cx.run_until_parked();
    assert!(cx.find("members-open-dm").is_some());
    cx.host().fills(rooms_trait::NAME, None);
    cx.run_until_parked();
    assert!(cx.find("members-open-dm").is_none(), "{:?}", cx.texts());
    assert!(cx.has_text("scout's bio"));
}

#[test]
fn a_suspended_agent_stays_listed_dimmed_and_a_revoked_agent_or_user_is_not_listed() {
    let (cx, _) = ready();
    let theme = Theme::light();
    assert_eq!(color_of(&cx, "members-row-10", "relay"), Some(theme.muted));
    assert!(cx.find("members-row-13").is_none(), "{:?}", cx.texts());
    assert!(cx.find("members-row-14").is_none(), "{:?}", cx.texts());
    assert_ne!(color_of(&cx, "members-row-9", "scout"), Some(theme.muted));
}

#[test]
fn the_filter_and_the_chips_narrow_together_and_keep_the_choice() {
    let (mut cx, _) = ready();
    cx.simulate_click("members-row-9");
    cx.run_until_parked();
    cx.simulate_click("members-chip-3");
    assert!(cx.find("members-row-8").is_some() && cx.find("members-row-7").is_none());
    cx.simulate_input("members-filter", "ed");
    cx.run_until_parked();
    assert!(cx.has_text("Nothing matches"));
    cx.simulate_click("members-chip-1");
    assert!(cx.find("members-row-7").is_some() && cx.find("members-row-11").is_none());
    assert!(cx.has_text("scout's bio"));
    cx.simulate_click("members-chip-0");
    cx.simulate_input("members-filter", "");
    assert!(cx.find("members-row-11").is_some());
    assert!(cx.has_text("scout's bio"));
    cx.simulate_input("members-filter", "11");
    cx.run_until_parked();
    assert!(cx.find("members-row-11").is_some() && cx.find("members-row-7").is_none());
}

#[test]
fn loading_waits_for_the_host() {
    let mut cx = TestAppContext::new();
    cx.host().never::<Query<Identity>>();
    cx.host().runs(&[]);
    cx.open::<Members>();
    cx.run_until_parked();
    assert!(cx.is_reading("Reading the roster"));
}

#[test]
fn a_roster_with_nobody_in_it_says_so() {
    let mut cx = TestAppContext::new();
    cx.host().handle::<Query<Identity>>(knows(vec![]));
    cx.host().handle::<Query<Validators>>(seats(None));
    cx.host().runs(&[]);
    cx.open::<Members>();
    cx.run_until_parked();
    assert!(cx.has_text("No accounts"));
}

#[test]
fn a_refusal_shows_its_sentence_and_retry_asks_again() {
    let mut cx = TestAppContext::new();
    cx.host()
        .refuse::<Query<Identity>>("unavailable", "identity is not running here");
    cx.host().runs(&[]);
    cx.open::<Members>();
    cx.run_until_parked();
    assert!(cx.has_text("identity is not running here"));
    respond(&mut cx);
    cx.simulate_click("members-retry");
    cx.run_until_parked();
    assert!(cx.has_text("eddy"));
}

#[test]
fn a_search_that_was_refused_is_asked_again_by_a_press() {
    let (mut cx, _) = ready();
    cx.host()
        .refuse::<Query<Identity>>("unavailable", "identity is restarting");
    cx.simulate_input("members-filter", "ed");
    cx.run_until_parked();
    assert!(cx.has_text("identity is restarting"), "{:?}", cx.texts());
    respond(&mut cx);
    cx.simulate_click("members-retry");
    cx.run_until_parked();
    assert!(cx.has_text("eddy"), "{:?}", cx.texts());
    assert!(!cx.has_text("identity is restarting"));
}

#[test]
fn a_live_bump_re_reads_and_a_snapshot_restores_the_choice() {
    let (mut cx, _) = ready();
    let feed = cx.host().stand::<Identity>();
    cx.simulate_click("members-row-9");
    cx.run_until_parked();
    cx.host()
        .refuse::<Query<Identity>>("unavailable", "refresh temporarily unavailable");
    feed.moved();
    cx.run_until_parked();
    assert!(cx.has_text("scout's bio"));
    cx.host().handle::<Query<Identity>>(knows(vec![
        person(7, "eddy", vec![key(EDDY, "laptop")]),
        agent(
            9,
            "scout",
            7,
            identity::Life::Suspended {
                keys: vec![key(SCOUT, "sandbox")],
            },
        ),
    ]));
    feed.moved();
    cx.run_until_parked();
    assert!(cx.has_text("Suspended") && !cx.has_text("ada"));
    cx.simulate_input("members-filter", "sc");
    cx.simulate_click("members-chip-2");
    let bytes = cx.snapshot().unwrap();
    let mut restored = TestAppContext::new();
    restored.host().never::<Query<Identity>>();
    restored.host().never::<Query<Validators>>();
    restored.host().never::<Query<ownership_role::Contract>>();
    restored.host().never::<Query<activity_trait::Asked>>();
    restored.host().never::<ChainTx>();
    restored.host().never::<ProgramDescribe>();
    restored.host().fills(rooms_trait::NAME, Some(ROOMS));
    let sharing = Some(owned::SHARING);
    restored.host().fills(abi::role::OWNERSHIP, sharing);
    let view = restored.restore::<Members>(&bytes).unwrap();
    restored.run_until_parked();
    assert!(restored.has_text("scout's bio"));
    view.read(|view| {
        assert_eq!(view.filter.text(), "sc");
        assert_eq!(view.only, Some(Group::Agents));
        assert_eq!(view.selected(), Some(9));
    });
    let asked = restored.host().requests::<Query<activity_trait::Asked>>();
    assert_eq!(asked.len(), 1);
}

#[test]
fn a_live_bump_that_lands_the_same_roster_draws_nothing() {
    let (mut cx, _) = ready();
    let feed = cx.host().stand::<Identity>();
    cx.simulate_click("members-row-9");
    cx.run_until_parked();
    let (asked, renders) = (cx.host().requests::<Query<Identity>>().len(), cx.renders());
    feed.moved();
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Query<Identity>>().len(), asked);
    assert_eq!(cx.renders(), renders, "the same roster drew nothing");
    assert!(cx.has_text("scout's bio"));
}

#[test]
fn a_vote_that_moves_a_computers_seat_reaches_the_badge_of_whose_it_is() {
    let (mut cx, _) = ready();
    let standing = cx.host().stand::<Validators>();
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    assert!(cx.has_text("Validator"), "{:?}", cx.texts());
    cx.host()
        .handle::<Query<Validators>>(seats(Some(Seat::Resident)));
    standing.moved();
    cx.run_until_parked();
    assert!(
        cx.has_text("Resident") && !cx.has_text("Validator"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn an_activity_read_anew_that_lands_the_same_draws_nothing() {
    let (mut cx, view) = ready();
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    assert!(cx.has_text("Explorer 12 · 0"), "{:?}", cx.texts());
    let asked = cx.host().requests::<Query<activity_trait::Asked>>().len();
    let renders = cx.renders();
    let shown = view.read(|view| view.member().cloned().expect("a member is shown"));
    cx.update(&shown, |member, _, cx| member.read_activity(cx));
    cx.run_until_parked();
    let asked_since = cx.host().requests::<Query<activity_trait::Asked>>().len() - asked;
    assert_eq!(asked_since, 0, "the question stands");
    assert_eq!(cx.renders(), renders, "the same activity drew nothing");
}

#[test]
fn the_first_row_is_active_before_a_choice_and_end_selects_the_last() {
    let (mut cx, _) = ready();
    let list = cx.interactivity("members-list");
    assert!(list.focusable && list.tab_stop == Some(true));
    let rows: Vec<String> = cx
        .node("members-lines")
        .children()
        .iter()
        .filter_map(|node| node.key())
        .filter(|key| key.starts_with("members-row-"))
        .map(str::to_owned)
        .collect();
    let first = cx.interactivity(&rows[0]);
    assert!(first.aria.active_descendant);
    assert_eq!(first.aria.selected, Some(false));
    assert!(
        rows[1..]
            .iter()
            .all(|row| !cx.interactivity(row).aria.active_descendant)
    );
    cx.simulate_focus("members-list");
    cx.simulate_key_down("members-list", "enter");
    cx.run_until_parked();
    assert_eq!(cx.interactivity(&rows[0]).aria.selected, Some(true));
    cx.simulate_key_down("members-list", "end");
    cx.run_until_parked();
    let last = cx.interactivity(rows.last().expect("rows"));
    assert!(last.aria.active_descendant);
    assert_eq!(last.aria.selected, Some(true));
    assert!(!cx.interactivity(&rows[0]).aria.active_descendant);
    cx.simulate_key_down("members-list", "home");
    cx.run_until_parked();
    assert_eq!(cx.interactivity(&rows[0]).aria.selected, Some(true));
}

#[test]
fn the_arrows_walk_the_list_and_the_chosen_row_is_its_active_one() {
    let (mut cx, _) = ready();
    let of = |cx: &TestAppContext, key: &str| match cx.find(key) {
        Some(Node::Container(ContainerNode {
            interactivity: Some(interactivity),
            ..
        })) => interactivity.clone(),
        _ => panic!("{key} is a container"),
    };
    let list = of(&cx, "members-list");
    assert_eq!(list.role, Some(view::Role::ListBox));
    assert!(list.focusable);
    cx.simulate_focus("members-list");
    for (key, number, other) in [("down", 11, 7), ("up", 7, 11)] {
        cx.simulate_key_down("members-list", key);
        let (row, other) = (
            of(&cx, &format!("members-row-{number}")),
            of(&cx, &format!("members-row-{other}")),
        );
        assert_eq!(row.role, Some(view::Role::ListBoxOption));
        assert!(!row.focusable && row.aria.active_descendant);
        assert_eq!(row.aria.selected, Some(true));
        assert!(!other.aria.active_descendant);
        assert_eq!(other.aria.selected, Some(false));
    }
}

#[test]
fn an_account_chosen_again_shows_its_activity_at_once_and_reads_it_anew() {
    let (mut cx, _) = ready();
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    assert!(cx.has_text("Explorer 12 · 0"), "{:?}", cx.texts());
    chain(&mut cx, vec![block(13, vec![tx(EDDY)])]);
    cx.simulate_key_down("members-list", "down");
    cx.simulate_key_down("members-list", "up");
    cx.run_until_parked();
    assert!(cx.has_text("Explorer 13 · 0") && !cx.has_text("Explorer 12 · 0"));
    cx.host().never::<Query<activity_trait::Asked>>();
    cx.simulate_key_down("members-list", "down");
    cx.run_until_parked();
    assert!(cx.has_text("ada's bio"));
    cx.simulate_key_down("members-list", "up");
    cx.run_until_parked();
    assert!(cx.has_text("eddy's bio"));
    assert!(!cx.is_reading("Reading the activity"));
    assert!(
        cx.has_text("Explorer 13 · 0") && cx.find("members-tx-0").is_some(),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn what_a_chosen_member_does_and_how_long_ago_follow_the_chain() {
    for touch in [false, true] {
        let (mut cx, _) = ready();
        if touch {
            phone::on_a_phone(&mut cx);
        }
        let sent = cx.host().stand::<activity_trait::Asked>();
        cx.simulate_click("members-row-7");
        cx.run_until_parked();
        let age = |minutes: u64| match touch {
            true => format!(" · {minutes}m"),
            false => format!("{minutes}m"),
        };
        assert!(cx.has_text("Explorer 11 · 0"), "{:?}", cx.texts());
        assert!(!cx.has_text(&age(1)), "no age before a head is heard");
        time_is(&mut cx, 12 * 60_000);
        assert!(cx.has_text(&age(1)), "touch: {touch}, {:?}", cx.texts());

        let asked = cx.host().requests::<Query<activity_trait::Asked>>().len();
        time_is(&mut cx, 14 * 60_000);
        assert!(
            cx.has_text(&age(3)) && !cx.has_text(&age(1)),
            "touch: {touch}"
        );
        let asked_since = cx.host().requests::<Query<activity_trait::Asked>>().len() - asked;
        assert_eq!(asked_since, 0, "an age is counted, not read");

        let read = cx.host().requests::<ChainTx>().len();
        let blocks = vec![
            block(11, vec![tx(EDDY)]),
            block(12, vec![tx(EDDY), tx(SCOUT)]),
            block(13, vec![tx(EDDY)]),
        ];
        chain(&mut cx, blocks);
        sent.moved();
        cx.run_until_parked();
        assert!(cx.has_text("Explorer 13 · 0"), "{:?}", cx.texts());
        let read_since = cx.host().requests::<ChainTx>().len() - read;
        assert_eq!(read_since, 1, "only the new row's transaction");
        cx.simulate_click("members-tx-0");
        let visited = cx.host().visited(view::methods::LinkPlace::Here);
        assert_eq!(
            visited.last().map(String::as_str),
            Some("duck://explorer/account/7/tx/13/0")
        );

        cx.host()
            .refuse::<Query<activity_trait::Asked>>("internal", "the index is away");
        sent.moved();
        cx.run_until_parked();
        assert!(cx.has_text("Explorer 13 · 0"), "what was read stays");
        let logged = cx.host().requests::<view::methods::HostLog>();
        let refused = "Members: the recent activity refused";
        assert!(
            logged.iter().any(|line| line.starts_with(refused)),
            "{logged:?}"
        );

        match touch {
            true => cx.simulate_back(),
            false => cx.simulate_click("members-row-11"),
        }
        cx.run_until_parked();
        cx.host()
            .handle::<Query<activity_trait::Asked>>(|_| Ok(sent_rows(Vec::new())));
        let asked_of: Vec<u64> = sent
            .moved()
            .into_iter()
            .map(|activity_trait::Query::Sent { account, .. }| account)
            .collect();
        assert!(
            !asked_of.contains(&7),
            "nothing stands for one left: {asked_of:?}"
        );
    }
}

#[test]
fn recent_activity_says_what_each_transaction_did_and_opens_it() {
    let (mut cx, _) = ready();
    let sent = |height, position, program: &str, applied| Sent {
        height,
        position,
        time: height * 60_000,
        program: program.into(),
        applied,
    };
    let sent = vec![sent(12, 0, "chat", true), sent(11, 2, "forge", false)];
    cx.host()
        .handle::<Query<activity_trait::Asked>>(move |_| Ok(sent_rows(sent.clone())));
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    let label = |key: &str| {
        cx.interactivity(key)
            .aria
            .label
            .as_deref()
            .map(String::from)
    };
    assert_eq!(
        label("members-tx-0").as_deref(),
        Some("Open Post in #general, Accepted, Explorer 12 · 0")
    );
    assert_eq!(
        label("members-tx-1").as_deref(),
        Some("Open Used forge, Rejected, Explorer 11 · 2"),
        "the chain keeps that transaction no longer"
    );
    assert!(cx.has_text("Used forge") && cx.has_text("Explorer 11 · 2"));
    cx.simulate_click("members-tx-1");
    assert_eq!(
        cx.host()
            .visited(view::methods::LinkPlace::Here)
            .last()
            .map(String::as_str),
        Some("duck://explorer/account/7/tx/11/2")
    );
}

#[test]
fn a_long_post_is_said_by_what_it_did() {
    for touch in [false, true] {
        let (mut cx, _) = ready();
        let long = vec![b'a'; 5_302];
        cx.host().handle::<ChainTx>(move |ask: TxAsk| {
            let size = long.len() as u32;
            let payload = (size <= ask.most).then(|| long.clone());
            Ok(Some(Located {
                height: 12,
                position: 0,
                time: 0,
                tx: Tx {
                    size,
                    payload,
                    ..tx(EDDY)
                },
            }))
        });
        cx.host().handle::<ProgramDescribe>(|_| {
            Ok(Some(view::methods::Description {
                title: "Post in #general".into(),
                fields: Vec::new(),
            }))
        });
        if touch {
            phone::on_a_phone(&mut cx);
        }
        cx.simulate_click("members-row-7");
        cx.run_until_parked();
        let texts = cx.texts();
        assert!(cx.has_text("Post in #general"), "touch {touch}: {texts:?}");
        assert!(!texts.iter().any(|text| text.ends_with(" bytes")));
    }
}

#[test]
fn what_a_transaction_did_stands_after_the_node_let_go_of_it() {
    for touch in [false, true] {
        let (mut cx, _) = ready();
        if touch {
            phone::on_a_phone(&mut cx);
        }
        cx.simulate_click("members-row-7");
        cx.run_until_parked();
        assert!(cx.has_text("Post in #general"), "{:?}", cx.texts());
        let later = vec![block(12, vec![tx(EDDY)]), block(13, vec![tx(EDDY)])];
        chain(&mut cx, later);
        cx.host().handle::<ChainTx>(|_| Ok(None));
        if touch {
            cx.simulate_back();
        }
        cx.simulate_click("members-row-11");
        cx.run_until_parked();
        if touch {
            cx.simulate_back();
        }
        cx.simulate_click("members-row-7");
        cx.run_until_parked();
        for (at, said) in [(0, "chat"), (1, "Post in #general")] {
            let row = match touch {
                true => format!("{:?}", cx.node(&format!("members-signed-{at}"))),
                false => format!("{:?}", cx.interactivity(&format!("members-tx-{at}"))),
            };
            assert!(row.contains(said), "touch {touch}, {said}: {row}");
        }
    }
}

#[test]
fn a_profile_says_what_changes_sent_as_one_did() {
    for touch in [false, true] {
        let (mut cx, _) = ready();
        let post = || abi::bulk::Step {
            target: "chat".into(),
            payload: b"hi".to_vec(),
            fills: Vec::new(),
        };
        let payload = abi::encode(&abi::bulk::Bulk {
            steps: vec![post(), post(), post()],
        });
        let bulk = Tx {
            target: abi::bulk::PROGRAM.into(),
            size: payload.len() as u32,
            payload: Some(payload),
            ..tx(EDDY)
        };
        chain(&mut cx, vec![block(12, vec![bulk])]);
        if touch {
            phone::on_a_phone(&mut cx);
        }
        cx.simulate_click("members-row-7");
        cx.run_until_parked();
        let texts = cx.texts();
        assert!(
            cx.has_text("Post in #general and 2 more"),
            "touch {touch}: {texts:?}"
        );
        assert!(!texts.iter().any(|text| text.contains("bulk")), "{texts:?}");
    }
}

#[test]
fn a_row_is_named_by_the_member_not_the_avatar() {
    let (cx, _) = ready();
    let aria = |key: &str| match cx.find(key) {
        Some(Node::Container(ContainerNode {
            interactivity: Some(interactivity),
            ..
        })) => interactivity.aria.clone(),
        _ => panic!("{key} is a container"),
    };
    for (number, name, description) in [
        (7, "eddy", "you · User"),
        (11, "ada", "User"),
        (
            10,
            "relay",
            "Agent · external · managed by eddy · suspended",
        ),
        (8, "chat", "Program"),
    ] {
        let row = aria(&format!("members-row-{number}"));
        assert_eq!(row.label.as_deref(), Some(name));
        assert_eq!(row.description.as_deref(), Some(description));
    }
}

#[test]
fn a_managed_agent_is_named_by_the_agent_not_the_avatar() {
    let (mut cx, _) = ready();
    cx.simulate_click("members-row-7");
    cx.run_until_parked();
    for (number, name, description) in [
        (9, "scout", "account 9 · Agent · active"),
        (10, "relay", "account 10 · Agent · suspended"),
    ] {
        let Some(Node::Container(ContainerNode {
            interactivity: Some(interactivity),
            ..
        })) = cx.find(&format!("members-manages-{number}"))
        else {
            panic!("members-manages-{number} is a container")
        };
        assert_eq!(interactivity.aria.label.as_deref(), Some(name));
        assert_eq!(interactivity.aria.description.as_deref(), Some(description));
    }
}

#[test]
fn a_kind_with_no_one_in_it_says_so_apart_from_a_filter_that_leaves_no_one() {
    let mut cx = TestAppContext::new();
    let eddy = person(7, "eddy", vec![key(EDDY, "laptop")]);
    cx.host().handle::<Query<Identity>>(knows(vec![eddy]));
    cx.host().handle::<Query<Validators>>(seats(None));
    cx.host().runs(&[]);
    cx.open::<Members>();
    cx.run_until_parked();
    cx.simulate_click("members-chip-2");
    assert!(
        cx.has_text("No agents on this network yet."),
        "{:?}",
        cx.texts()
    );
    cx.simulate_input("members-filter", "zz");
    assert!(cx.has_text("No agents have this name or number."));
}

#[test]
fn a_narrow_pane_covers_the_whole_screen_with_the_detail_and_its_close() {
    let (mut cx, _) = ready();
    cx.simulate_resize(1000., 640.);
    cx.simulate_click("members-row-7");
    let is_over = |cx: &TestAppContext| {
        let over = cx.find("members-detail-over");
        matches!(over, Some(Node::Overlay { label: Some(label), .. }) if label == "Account")
    };
    assert!(!is_over(&cx));
    assert!(cx.find("members-detail-close").is_none());

    cx.simulate_resize(720., 640.);
    assert!(cx.find("members-list-resize").is_none(), "nothing to drag");
    assert!(is_over(&cx), "a dialog over the list");
    let whole = StyleRefinement::default().size_full();
    assert_eq!(style(&cx, "members-detail").size, whole.size);
    cx.simulate_click("members-detail-close");
    assert!(!is_over(&cx));
    assert!(cx.find("members-detail").is_none(), "the list alone");
    cx.simulate_click("members-row-7");
    assert!(is_over(&cx));
    let held = cx.focused().and_then(Node::key).map(str::to_owned);
    cx.simulate_key_down(&held.expect("the dialog has the keys"), "escape");
    assert!(!is_over(&cx), "Escape closes it as its close does");
}

#[test]
fn the_docked_list_drags_within_its_bounds_and_leaves_the_detail_its_narrowest() {
    let (mut cx, _) = ready();
    cx.simulate_resize(1000., 640.);
    assert!(matches!(
        cx.find("members-list-resize"),
        Some(Node::ResizeHandle {
            on_drag: Some(_),
            ..
        })
    ));
    assert!(list_is(&cx, 400.));
    cx.simulate_drag("members-list-resize", 60., 0.);
    assert!(list_is(&cx, 460.));
    cx.simulate_drag("members-list-resize", 400., 0.);
    assert!(list_is(&cx, 560.));
    cx.simulate_drag("members-list-resize", -900., 0.);
    assert!(list_is(&cx, 320.));
    cx.simulate_drag("members-list-resize", 200., 0.);
    let renders = cx.renders();
    cx.simulate_resize(800., 640.);
    let held = cx.hold("members-list-resize").expect("the list it holds");
    assert_eq!((held.size, held.min, held.max), (360., 320., 360.));
    assert_eq!(cx.renders(), renders, "the detail still stands beside it");
}

fn style(cx: &TestAppContext, key: &str) -> StyleRefinement {
    cx.style(key).clone()
}

fn list_is(cx: &TestAppContext, width: f32) -> bool {
    style(cx, "members-list-pane").size.width
        == StyleRefinement::default().w(view::px(width)).size.width
}

#[test]
fn no_count_is_said_before_it_is_read() {
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        respond(&mut cx);
        let known = knows(everyone());
        cx.host().handle_or_hold::<Query<Identity>>(move |query| {
            let counts = matches!(&query, identity::Query::Find { which: Which::Of(_), page } if page.limit == Some(1));
            (!counts).then(|| known(query))
        });
        cx.open::<Members>();
        cx.host().stream::<HostSession>().send(Session {
            account: Some(7),
            chain_id: "testnet#0a1b2c3d".into(),
            ..Session::default()
        });
        if touch {
            phone::on_a_phone(&mut cx);
        }
        cx.run_until_parked();
        let texts = cx.texts();
        let says_none = |text: &String| text.starts_with("0 ") || text.ends_with(" 0");
        assert!(!texts.iter().any(says_none), "{texts:?}");
        let is_a_number = |text: &String| text.parse::<u64>().is_ok();
        assert!(!texts.iter().any(is_a_number), "{texts:?}");
        cx.host().handle::<Query<Identity>>(knows(everyone()));
        cx.host().answer_held::<Query<Identity>>();
        cx.run_until_parked();
        let texts = cx.texts();
        let says_a_count = |text: &String| text.starts_with("All ") || text.ends_with("accounts");
        assert!(texts.iter().any(says_a_count), "{texts:?}");
    }
}
