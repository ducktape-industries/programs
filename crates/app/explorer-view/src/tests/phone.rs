//! The phone's screens (`ui/phone`): under a finger the view draws the
//! Expo app's Explorer. Each screen's states (reading, refused, empty,
//! full) and presses, by screen; then the sweep, every screen held to
//! `assert_fits` at 360, 390 and 430.
use super::access::{reader, waiting};
use super::*;
use view::methods::Submit;
use view::testing::{self, StreamSender};

const CHAIN: &str = "testkit#0a1b2c3d";

pub(super) fn phone(cx: &mut TestAppContext) {
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
}

fn on_phone() -> TestAppContext {
    let (mut cx, _) = ready();
    phone(&mut cx);
    cx
}

fn linked(tip: u64) -> (TestAppContext, StreamSender<HostRoute>) {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(tip)));
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Explorer>();
    cx.run_until_parked();
    phone(&mut cx);
    (cx, routes)
}

fn opened(path: &str) -> TestAppContext {
    opened_over(path, |_| ())
}

pub(super) fn opened_over(path: &str, prepare: impl FnOnce(&TestAppContext)) -> TestAppContext {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    prepare(&cx);
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Explorer>();
    cx.run_until_parked();
    phone(&mut cx);
    routes.send(path.to_owned());
    cx.run_until_parked();
    cx
}

fn on_named_chain(cx: &TestAppContext, account: u64, signer: [u8; 32]) {
    cx.host().stream::<HostSession>().send(Session {
        connected: true,
        chain_id: CHAIN.into(),
        signer: abi::hex(&signer),
        account: Some(account),
        endpoint: String::new(),
        ..Default::default()
    });
}

fn keeps_rooms(cx: &mut TestAppContext, program: Option<&str>) {
    programs_hooking(cx, Vec::new(), Vec::new(), Vec::new(), Vec::new(), program);
    cx.host().stand::<Programs>().moved();
    cx.run_until_parked();
}

fn clipboard(cx: &TestAppContext) -> Rc<RefCell<Vec<String>>> {
    let copied = Rc::new(RefCell::new(Vec::new()));
    let written = copied.clone();
    cx.host().handle::<ClipboardWrite>(move |text| {
        written.borrow_mut().push(text);
        Ok(())
    });
    copied
}

pub(super) fn click(cx: &mut TestAppContext, name: &str) {
    cx.simulate_click(name);
    cx.run_until_parked();
}

pub(super) fn back(cx: &mut TestAppContext) {
    cx.simulate_back();
    cx.run_until_parked();
}

pub(super) fn shows(cx: &TestAppContext, text: &str) {
    let is_shown = cx.has_text(text) | cx.is_reading(text);
    assert!(
        is_shown,
        "no {text:?} in {:?}, {:?}",
        cx.texts(),
        cx.reading()
    );
}

#[test]
fn the_root_has_no_back_and_a_page_over_it_has_one() {
    let mut cx = on_phone();
    assert!(cx.back_handler().is_none(), "Back leaves the program");
    click(&mut cx, "explorer-block-11");
    assert!(cx.back_handler().is_some());
    back(&mut cx);
    assert!(cx.find("explorer-tabs").is_some() && cx.back_handler().is_none());
}

#[test]
fn back_returns_to_the_page_a_page_was_opened_from() {
    let mut cx = on_phone();
    click(&mut cx, "explorer-tab-blocks");
    click(&mut cx, "explorer-block-12");
    click(&mut cx, "explorer-tx-12-0");
    back(&mut cx);
    assert!(
        cx.find("explorer-block-title").is_some() && cx.find("explorer-tx-title").is_none(),
        "{:?}",
        cx.texts()
    );
    back(&mut cx);
    assert!(
        cx.find("explorer-blocks-list").is_some(),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_link_that_names_nothing_is_a_page_back_leaves() {
    let mut cx = opened("nowhere/at/all");
    assert!(cx.find("explorer-unlinked").is_some(), "{:?}", cx.texts());
    shows(&cx, "Nothing to show");
    shows(&cx, "This link opens nothing here: nowhere/at/all");
    back(&mut cx);
    assert!(cx.find("explorer-unlinked").is_none() && cx.back_handler().is_none());
}

#[test]
fn a_block_link_whose_hash_nothing_has_is_a_page_saying_so() {
    let cx = opened(&format!("block/{}", abi::hex(&[0xee; 32])));
    assert!(
        cx.find("explorer-block-unfound").is_some(),
        "{:?}",
        cx.texts()
    );
    shows(&cx, "Not found");
    shows(&cx, "No block or transaction has this hash.");
}

#[test]
fn the_desktop_draws_its_own_pages_under_a_pointer() {
    let (mut cx, _) = ready();
    cx.simulate_resize(640., 844.);
    cx.run_until_parked();
    assert!(
        cx.find("explorer-search").is_some() && cx.find("explorer-search-open").is_none(),
        "the desktop's bar holds the field; the phone's title row opens it"
    );
}

#[test]
fn copy_link_copies_the_pages_link_and_says_so_in_the_button() {
    let mut cx = reader(Some(3), ADA, false, waiting());
    on_named_chain(&cx, 3, ADA);
    let copied = clipboard(&cx);
    phone(&mut cx);
    click(&mut cx, "explorer-tab-overview");
    click(&mut cx, "explorer-block-11");
    click(&mut cx, "explorer-copy-link");
    assert_eq!(
        *copied.borrow(),
        [ducklink::mint(CHAIN, "explorer", &["block", "11"]).unwrap()]
    );
    assert_eq!(cx.answers(), [(1, "Link copied")]);
    let named = cx.interactivity("explorer-copy-link").aria.label.clone();
    assert_eq!(named.as_deref(), Some("Copy link"));
    assert!(cx.find("explorer-note").is_none(), "no line beside it");
}

#[test]
fn the_root_names_the_network_and_the_reader() {
    let mut cx = reader(Some(3), ADA, false, waiting());
    phone(&mut cx);
    shows(&cx, "Explorer");
    shows(&cx, "test · Ada");
    assert!(cx.find("explorer-root-account").is_some());
    click(&mut cx, "explorer-tab-accounts");
    click(&mut cx, "explorer-account-5");
    assert!(cx.find("explorer-root-account").is_none(), "only the root");
}

#[test]
fn search_turns_the_title_row_into_the_field_and_close_puts_it_back() {
    let mut cx = on_phone();
    click(&mut cx, "explorer-search-open");
    assert!(cx.find("explorer-search").is_some() && !cx.has_text("Explorer"));
    click(&mut cx, "explorer-search-close");
    assert!(cx.find("explorer-search").is_none());
    shows(&cx, "Explorer");
}

#[test]
fn a_search_that_lands_opens_its_page_and_closes_the_field() {
    let mut cx = on_phone();
    click(&mut cx, "explorer-search-open");
    cx.simulate_input("explorer-search", "11");
    cx.simulate_submit("explorer-search");
    cx.run_until_parked();
    shows(&cx, "Block 11");
    back(&mut cx);
    assert!(cx.find("explorer-search").is_none(), "the field closed");
}

#[test]
fn a_search_that_finds_nothing_says_so_under_the_field() {
    let mut cx = on_phone();
    click(&mut cx, "explorer-search-open");
    cx.simulate_input("explorer-search", "nothing-here");
    let focused = |cx: &TestAppContext| cx.focused().and_then(|node| node.key()).map(str::to_owned);
    assert_eq!(focused(&cx).as_deref(), Some("explorer-search"));
    cx.simulate_submit("explorer-search");
    cx.run_until_parked();
    shows(&cx, "Nothing here is called “nothing-here”.");
    assert!(cx.find("explorer-search").is_some(), "the field stays open");
    assert_eq!(focused(&cx).as_deref(), Some("explorer-root"));
}

#[test]
fn typing_in_the_field_lists_suggestions_in_place_of_the_pages() {
    let mut cx = on_phone();
    click(&mut cx, "explorer-search-open");
    cx.simulate_input("explorer-search", "sc");
    cx.run_until_parked();
    assert!(
        cx.find("explorer-suggestions").is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(
        cx.find("explorer-tab-accounts").is_none(),
        "the list takes the strip's place"
    );
    shows(&cx, "account");
    click(&mut cx, "explorer-suggestion-account/5");
    assert!(
        cx.find("explorer-suggestions").is_none(),
        "opening it closed the list"
    );
    assert!(cx.find("explorer-search").is_none(), "and the field");
}

#[test]
fn the_strip_opens_each_page_as_the_root() {
    let mut cx = on_phone();
    for (tab, list) in [
        ("blocks", "explorer-blocks-list"),
        ("transactions", "explorer-transactions-list"),
        ("accounts", "explorer-accounts-list"),
        ("programs", "explorer-programs-list"),
        ("overview", "explorer-stats"),
    ] {
        click(&mut cx, &format!("explorer-tab-{tab}"));
        assert!(cx.find(list).is_some(), "{tab}: {:?}", cx.texts());
        assert!(cx.back_handler().is_none(), "{tab} is a root");
    }
}

#[test]
fn a_page_of_the_window_says_reading_the_chain_until_it_lands() {
    let mut cx = TestAppContext::new();
    quiet_host(&cx);
    cx.open::<Explorer>();
    phone(&mut cx);
    shows(&cx, "Reading the chain");
}

#[test]
fn a_refused_window_says_why_and_offers_retry() {
    let mut cx = TestAppContext::new();
    quiet_host(&cx);
    cx.host()
        .refuse::<ChainFacts>("unavailable", "the node is catching up");
    cx.open::<Explorer>();
    phone(&mut cx);
    shows(&cx, "the node is catching up");
    assert!(cx.find("explorer-retry").is_some());
}

#[test]
fn the_overview_shows_the_figures_and_the_latest_blocks_and_transactions() {
    let cx = on_phone();
    for text in [
        "Height",
        "12",
        "Block every 1.0 s",
        "Epoch",
        "Validators",
        "Accounts",
    ] {
        shows(&cx, text);
    }
    shows(&cx, "Latest activity");
    shows(&cx, "0–10 · 11 empty blocks");
    shows(&cx, "Latest transactions");
    assert!(cx.find("explorer-tx-11-0").is_some() && cx.find("explorer-tx-12-0").is_some());
}

fn has_a_dash(cx: &TestAppContext) -> bool {
    cx.has_text(crate::words::NO_VALUE)
}

fn overview_over(is_phone: bool, prepare: impl FnOnce(&TestAppContext)) -> TestAppContext {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    prepare(&cx);
    cx.open::<Explorer>();
    cx.run_until_parked();
    if is_phone {
        phone(&mut cx);
    }
    cx
}

#[test]
fn a_figure_of_the_overview_is_reading_until_it_lands_and_a_dash_once_refused() {
    for is_phone in [false, true] {
        let held = overview_over(is_phone, |cx| {
            cx.host().never::<ChainStatus>();
            cx.host().never::<Query<Valset>>();
        });
        assert!(held.find("explorer-tx-11-0").is_some(), "the blocks stand");
        for said in [
            "Height, Reading the chain, Block time",
            "Epoch, Reading the chain, Next epoch",
            "Validators, Reading the chain",
        ] {
            assert!(held.is_reading(said), "{said:?} in {:?}", held.reading());
        }
        assert!(!has_a_dash(&held), "{:?}", held.texts());
        let refused = overview_over(is_phone, |cx| {
            cx.host()
                .refuse::<ChainStatus>("unavailable", "the node is catching up");
            cx.host()
                .refuse::<Query<Valset>>("unavailable", "the node is catching up");
        });
        let reads = |said: &String| said.contains("Reading the chain");
        assert!(!refused.reading().iter().any(reads), "{is_phone}");
        assert!(has_a_dash(&refused), "{:?}", refused.texts());
    }
}

#[test]
fn a_window_without_transactions_says_so() {
    let (cx, _) = linked(10);
    shows(&cx, "No transactions in the last 11 blocks.");
}

#[test]
fn the_overviews_links_open_all_blocks_and_all_transactions() {
    let mut cx = on_phone();
    click(&mut cx, "explorer-all-blocks");
    assert!(cx.find("explorer-blocks-list").is_some());
    click(&mut cx, "explorer-tab-overview");
    click(&mut cx, "explorer-all-txs");
    assert!(cx.find("explorer-transactions-list").is_some());
}

#[test]
fn the_transactions_page_counts_the_window_and_lists_it_newest_first() {
    let mut cx = on_phone();
    click(&mut cx, "explorer-tab-transactions");
    shows(&cx, "3 transactions in the last 13 blocks");
    assert!(cx.find("explorer-transactions-count").is_some());
    let rows: Vec<&str> = ["explorer-tx-12-0", "explorer-tx-11-0", "explorer-tx-11-1"]
        .into_iter()
        .filter(|row| cx.find(row).is_some())
        .collect();
    assert_eq!(rows.len(), 3, "{:?}", cx.texts());
}

#[test]
fn the_accounts_page_says_reading_until_identity_answers() {
    let mut cx = TestAppContext::new();
    quiet_host(&cx);
    cx.open::<Explorer>();
    phone(&mut cx);
    click(&mut cx, "explorer-tab-accounts");
    shows(&cx, "Reading accounts");
}

#[test]
fn the_accounts_page_lists_each_account_and_what_it_is() {
    let mut cx = on_phone();
    click(&mut cx, "explorer-tab-accounts");
    shows(&cx, "3 accounts");
    shows(&cx, "Ada");
    assert!(cx.find("explorer-account-5").is_some() && cx.find("explorer-account-6").is_some());
}

#[test]
fn the_blocks_page_says_where_the_nodes_archive_stops() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(30)));
    cx.host().handle::<ChainFacts>(|ask| {
        let mut listed = rig::facts_page(&chain(30), &ask);
        listed.blocks.retain(|block| block.height >= 20);
        listed.listed_from = Some(20);
        Ok(listed)
    });
    cx.open::<Explorer>();
    cx.run_until_parked();
    phone(&mut cx);
    click(&mut cx, "explorer-tab-blocks");
    shows(
        &cx,
        "This node keeps only its newest blocks, from block 20 on. What older blocks changed still stands.",
    );
}

#[test]
fn a_block_page_shows_its_facts_and_its_transactions() {
    let mut cx = on_phone();
    click(&mut cx, "explorer-block-11");
    shows(&cx, "Block 11");
    shows(&cx, &abi::hex(&[111; 32]));
    shows(&cx, "validator 1");
    assert!(cx.find("explorer-parent").is_some());
    assert!(cx.find("explorer-tx-11-0").is_some() && cx.find("explorer-tx-11-1").is_some());
}

#[test]
fn the_steps_walk_the_blocks_and_stop_at_the_head() {
    let mut cx = on_phone();
    click(&mut cx, "explorer-block-12");
    assert!(
        cx.interactivity("explorer-next").on_click.is_none(),
        "no block past the head"
    );
    click(&mut cx, "explorer-previous");
    shows(&cx, "Block 11");
    click(&mut cx, "explorer-next");
    shows(&cx, "Block 12");
    back(&mut cx);
    assert!(
        cx.find("explorer-tabs").is_some(),
        "a step replaces the page"
    );
}

#[test]
fn a_block_with_no_transactions_says_so() {
    let cx = opened("block/5");
    shows(&cx, "No transactions in this block.");
}

#[test]
fn a_block_the_node_does_not_keep_says_so() {
    let cx = opened("block/99");
    shows(&cx, "No block 99");
    shows(&cx, "This node keeps no finalized block at this height.");
}

#[test]
fn a_block_from_before_the_nodes_history_is_not_said_to_be_missing() {
    let cx = opened_over("block/5", |cx| {
        cx.host().handle::<ChainFacts>(|ask| {
            let mut listed = rig::facts_page(&chain(12), &ask);
            listed.blocks.retain(|block| block.height >= 8);
            listed.listed_from = Some(8);
            Ok(listed)
        });
        cx.host().handle::<ChainBlock>(|_| Ok(None));
    });
    shows(
        &cx,
        "This node keeps only its newest blocks, from block 8 on. What older blocks changed still stands.",
    );
    assert!(!cx.has_text("No block 5"), "{:?}", cx.texts());
}

#[test]
fn a_transaction_page_shows_where_it_sits_how_it_ran_and_its_op() {
    let mut cx = on_phone();
    click(&mut cx, "explorer-tx-11-0");
    shows(&cx, "Transaction");
    shows(&cx, "In block 11");
    shows(&cx, "Accepted");
    assert!(cx.find("tx-hash").is_some(), "Expo's testID on the hash");
    shows(&cx, "Ada");
    shows(&cx, "Operation");
    shows(&cx, "Messages");
    shows(&cx, "the inbox is full");
}

#[test]
fn a_refused_transaction_shows_the_refusal_and_its_reason() {
    let mut cx = on_phone();
    click(&mut cx, "explorer-tx-12-0");
    shows(&cx, "Rejected");
    shows(&cx, "not a member");
    shows(&cx, "unauthorized");
}

#[test]
fn a_transaction_link_opens_by_its_place_or_by_its_hash() {
    for path in [
        "tx/11/0".to_owned(),
        format!("tx/{}", abi::hex(&[0xa1; 32])),
    ] {
        let cx = opened(&path);
        assert!(cx.find("tx-hash").is_some(), "{path}: {:?}", cx.texts());
        shows(&cx, "In block 11");
        shows(&cx, &abi::hex(&[0xa1; 32]));
    }
}

#[test]
fn a_transaction_the_node_does_not_keep_says_so() {
    let cx = opened("tx/11/7");
    shows(&cx, "Transaction not found");
}

#[test]
fn a_page_read_past_the_window_says_reading_then_refused_and_retry_asks_again() {
    for (path, reading, asked_again) in [
        ("block/99", "Reading the block", "No block 99"),
        (
            "tx/11/7",
            "Reading the transaction",
            "Transaction not found",
        ),
    ] {
        let cx = opened_over(path, |cx| {
            cx.host().never::<ChainFacts>();
            cx.host().never::<ChainTx>();
        });
        shows(&cx, reading);
        let mut cx = opened_over(path, |cx| {
            cx.host()
                .refuse::<ChainFacts>("unavailable", "the archive is offline");
            cx.host()
                .refuse::<ChainTx>("unavailable", "the archive is offline");
        });
        shows(&cx, "the archive is offline");
        serve(&cx, || chain(12));
        click(&mut cx, "explorer-retry");
        shows(&cx, asked_again);
    }
}

#[test]
fn an_account_page_shows_its_devices_the_programs_it_used_and_its_activity() {
    let mut cx = on_phone();
    click(&mut cx, "explorer-tab-accounts");
    click(&mut cx, "explorer-account-3");
    shows(&cx, "User · 1 device");
    shows(&cx, "laptop");
    shows(&cx, "Programs used");
    shows(&cx, "Activity");
    click(&mut cx, "explorer-used-chat");
    shows(&cx, "Ada · 2 transactions recorded");
}

#[test]
fn an_account_page_says_the_name_and_the_number_once() {
    let mut cx = on_phone();
    click(&mut cx, "explorer-tab-accounts");
    click(&mut cx, "explorer-account-3");
    for once in ["Ada", "account 3"] {
        let said = cx.texts().iter().filter(|text| *text == once).count();
        assert_eq!(said, 1, "{once}: {:?}", cx.texts());
    }
}

#[test]
fn open_dm_opens_the_readers_room_with_a_person_or_an_agent() {
    let mut cx = reader(Some(3), ADA, false, waiting());
    let keys = vec![device(STRANGER, "phone")];
    let person = account(4, "Robin", identity::Control::User { keys });
    accounts(&cx, vec![ada(), person, scout(), forge()]);
    on_named_chain(&cx, 3, ADA);
    keeps_rooms(&mut cx, Some(chat::PROGRAM));
    click(&mut cx, "explorer-tab-accounts");
    click(&mut cx, "explorer-account-5");
    click(&mut cx, "explorer-open-dm");
    phone(&mut cx);
    back(&mut cx);
    for other in [5, 4] {
        click(&mut cx, &format!("explorer-account-{other}"));
        click(&mut cx, "explorer-open-dm");
        back(&mut cx);
    }
    let room = |other: u64| {
        let room = rooms_trait::direct::between(3, other);
        ducklink::mint(CHAIN, chat::PROGRAM, &[&room]).unwrap()
    };
    assert_eq!(
        cx.host().visited(view::methods::LinkPlace::Here),
        [room(5), room(5), room(4)]
    );
    click(&mut cx, "explorer-account-3");
    assert!(cx.find("explorer-open-dm").is_none(), "the reader");
}

#[test]
fn a_computer_or_program_has_a_page_but_no_open_dm() {
    for number in [6, 9] {
        let mut cx = reader(Some(3), ADA, false, waiting());
        let computer = identity::Control::Program {
            script: None,
            manager: 3,
            category: identity::Category::Computer,
            life: identity::Life::Active { keys: Vec::new() },
        };
        let machine = account(9, "machine-22b30b9c", computer);
        accounts(&cx, vec![ada(), forge(), machine]);
        on_named_chain(&cx, 3, ADA);
        keeps_rooms(&mut cx, Some(chat::PROGRAM));
        click(&mut cx, "explorer-tab-accounts");
        click(&mut cx, &format!("explorer-account-{number}"));
        assert!(cx.find("explorer-copy-link").is_some());
        assert!(cx.find("explorer-open-dm").is_none());
        phone(&mut cx);
        shows(&cx, &format!("account {number}"));
        assert!(cx.find("explorer-open-dm").is_none());
    }
}

#[test]
fn open_dm_with_someone_of_a_linked_network_opens_the_room_shared_with_it() {
    let afar = identity::FOREIGN | 5;
    let there = identity::Control::Foreign {
        link: 2,
        account: 20,
    };
    let mut cx = opened_over(&format!("account/{afar}"), |cx| {
        accounts(cx, vec![ada(), account(afar, "robin", there)])
    });
    on_named_chain(&cx, 3, ADA);
    keeps_rooms(&mut cx, Some(chat::PROGRAM));
    click(&mut cx, "explorer-open-dm");
    let room = rooms_trait::direct::across(3, 20, 2);
    assert_eq!(
        cx.host().visited(view::methods::LinkPlace::Here),
        [ducklink::mint(CHAIN, chat::PROGRAM, &[&room]).unwrap()]
    );
}

#[test]
fn a_dm_is_offered_with_an_account_that_stands_only_where_a_program_keeps_rooms() {
    for (number, offered) in [(13, false), (5, true)] {
        let mut cx = opened(&format!("account/{number}"));
        on_named_chain(&cx, 3, ADA);
        keeps_rooms(&mut cx, Some(chat::PROGRAM));
        shows(&cx, &format!("account {number}"));
        let dm = cx.find("explorer-open-dm").is_some();
        assert_eq!(dm, offered, "account {number}: {:?}", cx.texts());
        keeps_rooms(&mut cx, None);
        assert!(cx.find("explorer-open-dm").is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn an_account_the_reader_blocks_says_so_and_is_offered_no_dm() {
    for blocks in [false, true] {
        let mut cx = opened_over("account/5", |cx| {
            cx.host().handle::<Query<Identity>>(move |query| {
                if matches!(query, identity_role::Query::Refuses { .. }) {
                    return Ok(identity_role::Reply::Refuses(vec![blocks]));
                }
                let answer = identity_role::mock::held(&[ada(), scout()], &query);
                Ok(answer.unwrap_or_else(|| panic!("unexpected identity query: {query:?}")))
            });
        });
        on_named_chain(&cx, 3, ADA);
        keeps_rooms(&mut cx, Some(chat::PROGRAM));
        assert_eq!(cx.find("explorer-open-dm").is_none(), blocks);
        assert_eq!(cx.find("explorer-blocked").is_some(), blocks);
    }
}

#[test]
fn an_account_with_no_activity_says_so() {
    let cx = opened("account/5");
    shows(&cx, "No activity recorded.");
}

#[test]
fn an_account_identity_does_not_hold_says_so() {
    let cx = opened("account/99");
    shows(&cx, "No account #99");
    shows(&cx, "No account has this number.");
}

#[test]
fn an_account_page_says_reading_then_why_identity_refused() {
    let cx = opened_over("account/3", |cx| cx.host().never::<Query<Identity>>());
    shows(&cx, "Reading the account");
    let cx = opened_over("account/3", |cx| {
        cx.host()
            .refuse::<Query<Identity>>("unavailable", "identity is upgrading")
    });
    shows(&cx, "identity is upgrading");
}

#[test]
fn an_accounts_activity_says_reading_then_why_it_was_refused() {
    let mut cx = opened_over("account/3", |cx| cx.host().never::<Query<Activity>>());
    shows(&cx, "Reading the activity");
    shows(&cx, "Transactions, Reading the activity, recorded");
    assert!(!has_a_dash(&cx), "{:?}", cx.texts());
    for touch in [true, false] {
        cx.simulate_touch(touch);
        cx.run_until_parked();
        shows(&cx, "laptop");
        assert!(!cx.has_text(say!(not_used_lately)), "{:?}", cx.texts());
    }
    let cx = opened_over("account/3", |cx| {
        cx.host()
            .refuse::<Query<Activity>>("unknown_program", "activity")
    });
    shows(&cx, "This network runs no program called activity.");
    assert!(has_a_dash(&cx), "{:?}", cx.texts());
    assert!(!cx.has_text(say!(not_used_lately)), "{:?}", cx.texts());
}

#[test]
fn the_programs_an_account_used_have_their_place_before_they_are_read() {
    let has_place = |cx: &TestAppContext| cx.find("explorer-used").is_some();
    let cx = opened_over("account/3", |cx| cx.host().never::<Query<Activity>>());
    assert!(has_place(&cx), "{:?}", cx.texts());
    assert!(has_place(&opened("account/3")));
    let cx = opened_over("account/3", |cx| index(cx, Vec::new));
    assert!(!has_place(&cx), "{:?}", cx.texts());
}

#[test]
fn an_accounts_activity_rows_say_what_each_transaction_did() {
    let cx = opened("account/3");
    let op: chat::Op = borsh::from_slice(&renamed("design", "hello there")).unwrap();
    shows(&cx, &crate::decode::clip(&chat::describe(&op).title));
    shows(&cx, " · block 11");
    assert!(cx.find("explorer-tx-11-0").is_some() && cx.find("explorer-tx-11-1").is_some());
}

#[test]
fn an_accounts_activity_lists_what_the_node_no_longer_holds() {
    for held in [None, Some(0)] {
        let mut cx = opened_over("account/3", |cx| {
            cx.host().handle::<ChainTx>(move |ask| {
                let is_held = |at: &Located| Some(at.position) == held;
                Ok(located(&chain(12), ask).filter(is_held))
            });
        });
        let says = format!("{held:?} held: {:?}", cx.texts());
        assert!(cx.find("explorer-no-activity").is_none(), "{says}");
        assert!(cx.find("explorer-tx-11-0").is_some(), "{says}");
        shows(&cx, "Block 11");
        click(&mut cx, "explorer-tx-11-1");
        shows(&cx, say!(older_transaction_is_kept_as));
    }
}

#[test]
fn a_transactions_line_names_its_program_without_the_programs_owner() {
    for (target, name) in [
        ("ducktape-industries/chat", "chat"),
        ("$programs", "programs"),
    ] {
        let sent = move || {
            let mut blocks = chain(12);
            for tx in blocks.iter_mut().flat_map(|block| &mut block.txs) {
                tx.target = target.to_owned();
            }
            blocks
        };
        for (is_held, says) in [(true, format!("{name} ")), (false, format!("Used {name}"))] {
            let cx = opened_over("account/3", |cx| {
                serve(cx, sent);
                index(cx, sent);
                if !is_held {
                    cx.host().handle::<ChainTx>(|_| Ok(None));
                }
            });
            assert!(cx.texts().contains(&says), "{target}: {:?}", cx.texts());
        }
    }
}

#[test]
fn the_programs_page_says_reading_until_the_role_answers() {
    let mut cx = TestAppContext::new();
    quiet_host(&cx);
    cx.open::<Explorer>();
    phone(&mut cx);
    click(&mut cx, "explorer-tab-programs");
    shows(&cx, "Reading the programs role");
}

#[test]
fn the_programs_page_lists_what_is_scheduled_runs_and_is_listed() {
    let mut cx = on_phone();
    click(&mut cx, "explorer-tab-programs");
    shows(&cx, "Remove forge at block 120");
    shows(&cx, "by the network");
    shows(&cx, "sha256:abababab…abab · Ada");
    shows(&cx, "view only · sha256:efefefef…efef · Builders");
    shows(
        &cx,
        "Whoever a program's row names changes its code. A program that fills a role is taken out only once whoever approves changes here agrees.",
    );
}

#[test]
fn a_running_program_opens_its_sheet_and_the_sheet_its_page() {
    let mut cx = on_phone();
    click(&mut cx, "explorer-tab-programs");
    click(&mut cx, "explorer-program-chat");
    cx.assert_steady_sheet("explorer-program-sheet");
    shows(&cx, "capabilities, code, scheduled");
    shows(&cx, "to chat");
    click(&mut cx, "explorer-program-about");
    assert!(
        cx.find("explorer-program-sheet").is_none(),
        "the sheet left"
    );
    shows(&cx, "reads and writes the clipboard");
    shows(&cx, "Changed by");
}

#[test]
fn a_program_page_copies_its_code_id() {
    let mut cx = opened("program/chat");
    let copied = clipboard(&cx);
    click(&mut cx, "explorer-copy-code");
    assert_eq!(cx.answers(), [(1, "Copied")]);
    assert_eq!(*copied.borrow(), [CHAT_CODE.to_owned()]);
}

#[test]
fn a_program_whose_view_asks_nothing_counts_none_and_says_so() {
    let (mut cx, routes) = linked(12);
    cx.host().handle::<BlobManifest>(|_| {
        Ok(Some(Manifested {
            size: 2_400_000,
            view: Some(CarriedView {
                size: 1_900_000,
                manifest: Some(view::wire::manifest::Manifest {
                    wire_id: "0123abcd".into(),
                    name: "Chat".into(),
                    description: String::new(),
                    capabilities: Vec::new(),
                    min_width: 480,
                    targets: Vec::new(),
                    icon: "icons/chat.svg".into(),
                    tint: Tint::Blue,
                    width: None,
                }),
            }),
        }))
    });
    routes.send("program/chat".into());
    cx.run_until_parked();
    shows(&cx, "0 capabilities");
    shows(&cx, "Its view asks nothing of the host.");
}

#[test]
fn a_program_whose_view_names_a_capability_twice_opens_with_one_row_for_it() {
    let cx = opened_over("program/chat", every_view_names_link_twice);
    shows(&cx, "2 capabilities");
    assert!(cx.find("explorer-capability-link").is_some());
}

#[test]
fn a_program_page_opens_the_programs_transactions() {
    let mut cx = opened("program/chat");
    shows(&cx, "Transactions");
    click(&mut cx, "explorer-program-txs");
    shows(&cx, "Transactions · chat");
    assert!(
        cx.find("explorer-tx-12-0").is_none(),
        "mystery's is not chat's"
    );
}

#[test]
fn a_view_only_entry_has_no_way_to_transactions() {
    let cx = opened("program/explorer");
    shows(&cx, "View only");
    assert!(cx.find("explorer-program-txs").is_none());
}

#[test]
fn a_name_the_programs_role_does_not_hold_says_so() {
    let cx = opened("program/nothing");
    shows(&cx, "Nothing called nothing");
}

#[test]
fn add_offers_a_program_to_any_account() {
    let mut cx = reader(Some(6), STRANGER, false, waiting());
    phone(&mut cx);
    click(&mut cx, "explorer-add-menu");
    let view::wire::Node::Sheet { label, detents, .. } = cx.node("explorer-add-menu-sheet") else {
        panic!("the Add sheet");
    };
    assert_eq!(label.as_deref(), Some("Add"));
    assert!(detents.is_empty(), "only as tall as its one action");
    shows(&cx, "Add a program");
    shows(&cx, "by your account");
}

#[test]
fn add_is_a_plus_not_the_phones_more() {
    let mut cx = reader(Some(5), STRANGER, true, waiting());
    phone(&mut cx);
    let row = format!("{:?}", cx.node("explorer-root-title"));
    assert!(!row.contains("icons/ellipsis.svg"), "{row}");
    let add = format!("{:?}", cx.node("explorer-add-menu"));
    assert!(add.contains("icons/plus.svg"), "{add}");
    let name = &cx.interactivity("explorer-add-menu").aria.label;
    assert_eq!(name.as_deref(), Some("Add"));
}

#[test]
fn a_reader_with_no_account_has_no_add() {
    for (signer, votes) in [(STRANGER, false), (VALIDATOR, true)] {
        let mut cx = reader(None, signer, votes, waiting());
        phone(&mut cx);
        assert!(cx.find("explorer-add-menu").is_none());
    }
}

#[test]
fn the_names_holder_cancels_a_change_an_account_made() {
    let mut cx = reader(Some(3), ADA, false, waiting());
    phone(&mut cx);
    click(&mut cx, "explorer-cancel-700-chat");
    assert_eq!(cx.host().requests::<Submit<Programs>>().len(), 1);
}

#[test]
fn a_network_whose_programs_role_runs_nothing_says_so() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    programs_with(&cx, Vec::new(), Vec::new(), Vec::new());
    cx.open::<Explorer>();
    cx.run_until_parked();
    phone(&mut cx);
    click(&mut cx, "explorer-tab-programs");
    shows(&cx, "The programs role of this network runs nothing yet.");
}

#[test]
fn a_program_page_says_reading_then_why_the_programs_role_refused() {
    let cx = opened_over("program/chat", |cx| cx.host().never::<Query<Programs>>());
    shows(&cx, "Reading the programs role");
    let cx = opened_over("program/chat", |cx| {
        cx.host()
            .refuse::<Query<Programs>>("unavailable", "the programs role is busy")
    });
    shows(&cx, "the programs role is busy");
}

#[test]
fn a_program_page_says_why_it_lists_no_capability() {
    type Prepare = Box<dyn Fn(&TestAppContext)>;
    let cases: [(&str, Prepare, &str); 6] = [
        (
            "chat",
            Box::new(|cx: &TestAppContext| cx.host().never::<BlobManifest>()),
            "Reading the code",
        ),
        (
            "chat",
            Box::new(|cx: &TestAppContext| {
                cx.host()
                    .refuse::<BlobManifest>("unavailable", "the blob store is down")
            }),
            "the blob store is down",
        ),
        (
            "chat",
            Box::new(|cx: &TestAppContext| cx.host().handle::<BlobManifest>(|_| Ok(None))),
            "The node does not hold this code yet.",
        ),
        (
            "chat",
            Box::new(|cx: &TestAppContext| {
                cx.host().handle::<BlobManifest>(|_| {
                    let view = CarriedView {
                        size: 1_000,
                        manifest: None,
                    };
                    Ok(Some(Manifested {
                        size: 1_000,
                        view: Some(view),
                    }))
                })
            }),
            "Its view carries a manifest this app cannot read: built for another wire, or asking a capability this app does not have.",
        ),
        (
            "identity",
            Box::new(|_: &TestAppContext| ()),
            "This program draws nothing: no view, so nothing is asked of the host.",
        ),
        (
            "explorer",
            Box::new(|cx: &TestAppContext| {
                cx.host().handle::<BlobManifest>(|_| {
                    Ok(Some(Manifested {
                        size: 1_000,
                        view: None,
                    }))
                })
            }),
            "This app cannot read this view's manifest.",
        ),
    ];
    for (name, prepare, says) in cases {
        let cx = opened_over(&format!("program/{name}"), |cx| prepare(cx));
        shows(&cx, says);
    }
}

#[test]
fn a_reader_with_voices_proposes_a_cancel_of_the_votes_change_to_the_vote() {
    let mut cx = reader(Some(6), STRANGER, true, waiting());
    phone(&mut cx);
    shows(&cx, "Propose cancellation");
    click(&mut cx, "explorer-cancel-120-forge");
    let cancel = programs_role::Op::Cancel {
        height: 120,
        program: "forge".into(),
    };
    let motion = validators_role::Op::Vote(valset::Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: abi::encode(&cancel),
    });
    assert_eq!(cx.host().requests::<Submit<Valset>>(), [motion]);
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());
    shows(&cx, "Approved, 1 of 2 so far: Cancel · forge.");
}

#[test]
fn every_press_that_writes_is_off_while_a_write_is_out() {
    let mut cx = reader(Some(3), ADA, false, waiting());
    cx.host().never::<Submit<Programs>>();
    phone(&mut cx);
    click(&mut cx, "explorer-cancel-700-chat");
    assert!(
        cx.interactivity("explorer-cancel-700-chat")
            .on_click
            .is_none()
    );
}

fn add_form() -> TestAppContext {
    let mut cx = reader(Some(3), ADA, false, waiting());
    phone(&mut cx);
    click(&mut cx, "explorer-add-menu");
    click(&mut cx, "explorer-add");
    cx
}

#[test]
fn a_form_that_builds_nothing_says_why_and_sends_nothing() {
    let mut cx = add_form();
    click(&mut cx, "explorer-form-submit");
    shows(&cx, "Name the program.");
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());
}

fn wrong<'a>(cx: &TestAppContext, ids: &[&'a str]) -> Vec<(&'a str, String)> {
    ids.iter()
        .filter_map(|&id| match cx.node(id) {
            view::wire::Node::Field { options, .. } => options
                .invalid
                .map(|_| (id, options.description.clone().unwrap_or_default())),
            other => panic!("{id} is no field: {other:?}"),
        })
        .collect()
}

#[test]
fn the_field_a_problem_is_about_tells_assistive_tech_it_is_wrong_and_why() {
    let mut cx = add_form();
    click(&mut cx, "explorer-form-submit");
    assert_eq!(
        wrong(&cx, &["explorer-form-name", "explorer-form-code"]),
        [("explorer-form-name", "Name the program.".to_owned())]
    );
}

#[test]
fn a_problem_moves_to_the_field_it_is_about_and_a_refusal_marks_none() {
    let fields = ["explorer-form-code", "explorer-form-height"];
    let mut cx = reader(Some(3), ADA, false, waiting());
    cx.host()
        .refuse::<Submit<Programs>>("unauthorized", "chat already changes at 5000");
    phone(&mut cx);
    click(&mut cx, "explorer-program-chat");
    click(&mut cx, "explorer-upgrade-chat");
    click(&mut cx, "explorer-form-submit");
    assert_eq!(
        wrong(&cx, &fields),
        [(
            "explorer-form-code",
            "A code id is sha256: and 64 hex digits.".to_owned()
        )]
    );
    cx.simulate_input("explorer-form-code", CHAT_CODE);
    cx.simulate_input("explorer-form-height", "12");
    click(&mut cx, "explorer-form-submit");
    assert_eq!(
        wrong(&cx, &fields),
        [(
            "explorer-form-height",
            "Block 12 has passed: pick a later one.".to_owned()
        )]
    );
    cx.simulate_input("explorer-form-height", "5000");
    click(&mut cx, "explorer-form-submit");
    shows(&cx, "That didn’t go through: chat already changes at 5000");
    assert_eq!(wrong(&cx, &fields), [], "the refusal is the whole form's");
}

#[test]
fn a_write_the_program_refuses_says_it_did_not_go_through() {
    let mut cx = reader(Some(3), ADA, false, waiting());
    cx.host().handle::<Submit<Programs>>(|_| {
        Ok(view::methods::Submitted::Refused {
            frame: [0; 32],
            until: 0,
            refusal: Error {
                code: "unauthorized".into(),
                message: "chat already changes at 5000".into(),
            },
        })
    });
    phone(&mut cx);
    click(&mut cx, "explorer-program-chat");
    click(&mut cx, "explorer-remove-chat");
    click(&mut cx, "explorer-form-submit");
    shows(&cx, "That didn’t go through: chat already changes at 5000");
}

#[test]
fn back_closes_a_sheet_before_it_leaves_the_page() {
    let mut cx = add_form();
    assert!(cx.find("explorer-form-sheet").is_some());
    back(&mut cx);
    assert!(cx.find("explorer-form-sheet").is_none());
    assert!(cx.back_handler().is_none(), "the root again");
}

#[test]
fn the_add_form_asks_what_it_adds_and_lands_its_schedule() {
    let mut cx = reader(Some(6), STRANGER, false, waiting());
    phone(&mut cx);
    click(&mut cx, "explorer-add-menu");
    click(&mut cx, "explorer-add");
    assert!(
        cx.find("explorer-form-params").is_some(),
        "a program's params"
    );
    cx.assert_steady_sheet("explorer-form-sheet");
    click(&mut cx, "explorer-form-view");
    cx.assert_steady_sheet("explorer-form-sheet");
    shows(&cx, "A view has none.");
    assert!(
        matches!(
            cx.node("explorer-form-params"),
            view::wire::Node::Field { options, .. } if options.disabled
        ),
        "it keeps its place, so nothing under the finger moves"
    );
    click(&mut cx, "explorer-form-program");
    click(&mut cx, "explorer-form-submit");
    cx.assert_steady_sheet("explorer-form-sheet");
    assert_eq!(
        wrong(&cx, &["explorer-form-name"]),
        [("explorer-form-name", "Name the program.".to_owned())]
    );
    cx.simulate_input("explorer-form-name", "trade");
    cx.simulate_input("explorer-form-code", CHAT_CODE);
    cx.simulate_input("explorer-form-params", "0x0102");
    click(&mut cx, "explorer-form-submit");
    let added = programs_role::Op::ScheduleOver {
        scheduled: programs::Scheduled {
            height: 12 + programs::NOTICE + 30,
            change: programs::Change::Set(programs::Entry {
                program: "trade".into(),
                code: BlobId::Sha256([0xab; 32]),
                params: vec![1, 2],
            }),
        },
        expected: None,
    };
    assert_eq!(cx.host().requests::<Submit<Programs>>(), [added]);
    assert!(cx.find("explorer-form-sheet").is_none(), "the form closes");
    shows(&cx, "Sent to the programs role: Schedule · trade.");
}

#[test]
fn every_screen_fits_a_phone() {
    let mut cx = reader(Some(5), STRANGER, true, waiting());
    testing::sweep(&mut cx, |cx| {
        let strip = Some(view::design::TOUCH.strip.into());
        let bar = cx.style("explorer-tabs");
        assert_eq!(bar.size.height, strip);
        assert_eq!(format!("{:?}", bar.overflow.x), "Some(Scroll)");
        for tab in ["overview", "blocks", "transactions", "accounts"] {
            let id = format!("explorer-tab-{tab}");
            assert_eq!(cx.style(&id).size.height, strip);
            click(cx, &id);
        }
        click(cx, "explorer-account-3");
        back(cx);
        click(cx, "explorer-tab-overview");
        click(cx, "explorer-block-11");
        click(cx, "explorer-tx-11-0");
        back(cx);
        back(cx);
        click(cx, "explorer-tab-programs");
        click(cx, "explorer-add-menu");
        click(cx, "explorer-add");
        back(cx);
        click(cx, "explorer-program-chat");
        click(cx, "explorer-program-about");
        click(cx, "explorer-program-txs");
        back(cx);
        back(cx);
        let search = |cx: &mut TestAppContext, text: &str| {
            click(cx, "explorer-search-open");
            cx.simulate_input("explorer-search", text);
            cx.simulate_submit("explorer-search");
            cx.run_until_parked();
        };
        search(cx, "99");
        back(cx);
        search(cx, "nothing-here");
        click(cx, "explorer-search-close");
    });
}

#[test]
fn a_block_picked_on_the_page_the_view_opened_on_is_a_visit_over_it() {
    use view::methods::{HostNavigate, Navigation};
    let mut cx = on_phone();
    click(&mut cx, "explorer-block-11");
    let steps = cx.host().requests::<HostNavigate>();
    assert_eq!(steps, [Navigation::Visit(b"block/11".to_vec())]);
}

#[test]
fn a_linked_page_is_the_windows_to_leave_and_a_page_over_it_the_views() {
    use view::methods::{HostNavigate, HostReturn, Navigation};
    let mut cx = opened("block/12");
    let last = |cx: &TestAppContext| cx.host().requests::<HostNavigate>().pop();
    assert_eq!(last(&cx), Some(Navigation::Visit(b"block/12".to_vec())));
    assert!(cx.back_handler().is_none(), "the window's Back leaves it");
    click(&mut cx, "explorer-tx-12-0");
    assert_eq!(last(&cx), Some(Navigation::Visit(b"tx/12/0".to_vec())));
    back(&mut cx);
    assert_eq!(last(&cx), Some(Navigation::Replace(b"block/12".to_vec())));
    assert!(cx.find("explorer-block-title").is_some() && cx.back_handler().is_none());
    click(&mut cx, "explorer-block-list");
    let blocks = Route::Blocks.path().into_bytes();
    assert_eq!(last(&cx), Some(Navigation::Visit(blocks)));
    assert!(cx.find("explorer-root").is_some(), "{:?}", cx.texts());
    cx.host().stream::<HostReturn>().send(b"account/3".to_vec());
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Replace(b"account/3".to_vec())));
    shows(&cx, "User · 1 device");
    assert!(
        cx.back_handler().is_none(),
        "a place returned to is left the same way"
    );
}

#[test]
fn an_account_that_did_much_opens_as_soon_as_one_that_did_little() {
    let waited = |did: u64| {
        let mut cx = TestAppContext::new();
        node(&mut cx, Rc::new(RefCell::new(did)));
        let blocks = move || {
            let blocks = (0..=did).map(|height| Block {
                txs: vec![tx(height as u8, ADA, "chat", renamed("design", "hello"))],
                ..chain(height).pop().expect("a chain has its tip")
            });
            blocks.collect::<Vec<_>>()
        };
        index(&cx, blocks);
        serve(&cx, blocks);
        let routes = cx.host().stream::<HostRoute>();
        cx.open::<Explorer>();
        cx.run_until_parked();
        phone(&mut cx);
        let before = cx.host().requests::<ChainTx>().len() as u64;
        routes.send("account/3".into());
        cx.run_until_parked();
        let asked = cx.host().requests::<ChainTx>().len() as u64 - before;
        assert_eq!(asked, did + 1, "a transaction for each row");
        cx.reports().len()
    };
    assert_eq!(
        waited(0),
        waited(8),
        "each row is asked while the others answer"
    );
}
