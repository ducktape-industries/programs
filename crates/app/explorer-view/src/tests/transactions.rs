use super::*;

fn far_past_the_window() -> TestAppContext {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(WINDOW as u64 + 100)));
    cx.open::<Explorer>();
    cx.run_until_parked();
    cx.simulate_click("explorer-tab-transactions");
    cx.run_until_parked();
    cx
}

#[test]
fn the_transactions_page_lists_the_windows_transactions_and_reads_none_of_them_whole() {
    let (mut cx, _) = ready();
    cx.simulate_click("explorer-tab-transactions");
    cx.run_until_parked();
    assert!(
        cx.has_text("3 transactions in the last 13 blocks"),
        "{:?}",
        cx.texts()
    );
    assert_eq!(
        name(&cx, "explorer-tx-12-0").as_deref(),
        Some("mystery, Rejected, block 12 · 0")
    );
    assert!(cx.find("explorer-tx-11-1").is_some() && cx.find("explorer-tx-11-0").is_some());
    assert!(
        !cx.has_text(say!(older_transactions_open_block_or)),
        "the window reaches the chain's start"
    );
    assert!(
        cx.host().requests::<ChainTx>().is_empty(),
        "no transaction is read to list it"
    );
    assert!(cx.host().requests::<ChainBlock>().is_empty());
}

#[test]
fn a_signer_is_not_called_by_its_key_while_its_account_is_read() {
    let key = crate::decode::short(&ADA);
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        node(&mut cx, Rc::new(RefCell::new(12)));
        cx.host()
            .handle_or_hold::<Query<Identity>>(|query| match query {
                identity_role::Query::Who { are }
                    if are.iter().any(|who| matches!(who, Reference::Key(_))) =>
                {
                    None
                }
                query => identity_role::mock::held(&[ada()], &query).map(Ok),
            });
        cx.open::<Explorer>();
        cx.run_until_parked();
        if touch {
            super::phone::phone(&mut cx);
        }
        cx.simulate_click("explorer-tab-transactions");
        cx.run_until_parked();
        let shows = |cx: &TestAppContext, words: &str| {
            let texts = cx.texts();
            texts.iter().any(|text| text.contains(words))
        };
        assert!(cx.find("explorer-tx-11-0").is_some(), "touch {touch}");
        assert!(!shows(&cx, &key), "touch {touch}: {:?}", cx.texts());
        accounts(&cx, vec![ada()]);
        cx.host().answer_held::<Query<Identity>>();
        cx.run_until_parked();
        assert!(shows(&cx, "Ada"), "touch {touch}: {:?}", cx.texts());
    }
}

#[test]
fn a_transaction_older_than_the_window_is_not_listed_and_the_page_says_where_it_is() {
    let cx = far_past_the_window();
    assert!(
        cx.has_text("No transactions in the last 1,000 blocks."),
        "{:?}",
        cx.texts()
    );
    assert!(
        cx.has_text(say!(older_transactions_open_block_or)),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("explorer-tx-11-0").is_none());
}

#[test]
fn a_transaction_past_the_window_opens_by_its_place_and_reads_its_payload_alone() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(WINDOW as u64 + 100)));
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Explorer>();
    cx.run_until_parked();
    routes.send("tx/11/0".into());
    cx.run_until_parked();
    assert!(
        cx.has_text("In block 11") && cx.has_text("hello there"),
        "{:?}",
        cx.texts()
    );
    assert_eq!(
        cx.host().requests::<ChainTx>(),
        [TxAsk {
            tx: TxRef::At {
                height: 11,
                position: 0
            },
            most: u32::MAX
        }]
    );
    assert!(cx.host().requests::<ChainBlock>().is_empty());
}

#[test]
fn a_transaction_in_the_window_opens_from_the_window_and_reads_only_its_payload() {
    let (mut cx, _) = ready();
    cx.simulate_click("explorer-tab-transactions");
    cx.run_until_parked();
    cx.simulate_click("explorer-tx-11-1");
    cx.run_until_parked();
    assert!(cx.has_text("Rename channel · DM"), "{:?}", cx.texts());
    assert_eq!(
        cx.host().requests::<ChainTx>(),
        [TxAsk {
            tx: TxRef::At {
                height: 11,
                position: 1
            },
            most: u32::MAX
        }]
    );
    assert!(cx.host().requests::<ChainBlock>().is_empty());
}

#[test]
fn a_place_that_holds_no_transaction_says_so() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Explorer>();
    cx.run_until_parked();
    routes.send("tx/12/5".into());
    cx.run_until_parked();
    assert!(
        cx.has_text("Transaction not found")
            && cx.has_text("This node keeps no transaction at position 5 of block 12."),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn without_the_activity_program_the_transactions_still_list() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    cx.host()
        .refuse::<Query<Activity>>("not_found", "no program is called activity");
    cx.open::<Explorer>();
    cx.run_until_parked();
    assert!(
        cx.has_text("Latest transactions") && cx.find("explorer-tx-12-0").is_some(),
        "{:?}",
        cx.texts()
    );
    cx.simulate_click("explorer-tab-transactions");
    cx.run_until_parked();
    assert!(
        cx.has_text("3 transactions in the last 13 blocks"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_programs_transactions_are_the_windows_sent_to_it() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Explorer>();
    cx.run_until_parked();
    routes.send("txs/chat".into());
    cx.run_until_parked();
    assert!(
        cx.has_text("Transactions · chat") && cx.has_text("2 transactions in the last 13 blocks"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("explorer-tx-11-0").is_some() && cx.find("explorer-tx-12-0").is_none());
}

fn three_to_chat(apart: u64) -> Vec<Block> {
    let tip = WINDOW as u64 - 1;
    let mut blocks = chain(tip);
    for block in &mut blocks {
        block.txs.clear();
    }
    for nth in 0..3 {
        let sent = tx(nth as u8, ADA, "chat", renamed("design", "now and then"));
        blocks[(tip - nth * apart) as usize].txs = vec![sent];
    }
    blocks
}

fn asks_to_list(program: Option<&str>, apart: u64) -> usize {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(WINDOW as u64 - 1)));
    let blocks = three_to_chat(apart);
    serve(&cx, move || blocks.clone());
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Explorer>();
    cx.run_until_parked();
    let route = program.map_or("txs".into(), |program| format!("txs/{program}"));
    routes.send(route);
    cx.run_until_parked();
    for nth in 0..3 {
        let row = format!("explorer-tx-{}-0", WINDOW as u64 - 1 - nth * apart);
        assert!(cx.find(&row).is_some(), "{row}: {:?}", cx.texts());
    }
    let asked = cx.host().requests::<ChainTxs>();
    let of_the_list = asked
        .iter()
        .filter(|range| range.target.as_deref() == program);
    of_the_list.count()
}

#[test]
fn transactions_far_apart_list_in_as_many_asks_as_those_side_by_side() {
    assert_eq!(asks_to_list(None, 300), asks_to_list(None, 1));
}

#[test]
fn a_program_nobody_calls_much_lists_without_an_ask_for_every_few_blocks() {
    let asks = asks_to_list(Some("chat"), 300);
    let doubled = WINDOW.ilog2() as usize + 1;
    assert!(
        asks <= doubled,
        "{asks} asks for {WINDOW} blocks, where each reaches twice as far as the last"
    );
}

fn below(cursor: Vec<u8>) -> u64 {
    u64::MAX - u64::from_be_bytes(cursor[..8].try_into().expect("a key"))
}

fn recorded(height: u64, to: &str) -> Block {
    Block {
        height,
        id: [0; 32],
        parent: [0; 32],
        time: T0 + height * 1000,
        epoch: 0,
        proposer: None,
        txs: vec![tx(height as u8, ADA, to, Vec::new())],
    }
}

fn long_activity(
    frames: u64,
    to: fn(u64) -> &'static str,
) -> (TestAppContext, Rc<RefCell<Vec<Block>>>) {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    let blocks = (1..=frames).map(|height| recorded(height, to(height)));
    let blocks = Rc::new(RefCell::new(blocks.collect::<Vec<_>>()));
    let held = blocks.clone();
    index(&cx, move || held.borrow().clone());
    (cx, blocks)
}

fn writes(cx: &TestAppContext) -> impl Fn(&mut TestAppContext) + use<> {
    let node = cx.host().stand::<Activity>();
    move |cx: &mut TestAppContext| {
        node.moved();
        cx.run_until_parked();
    }
}

fn frame(height: u64) -> String {
    format!("explorer-tx-{height}-0")
}

/// An account's page asks activity for its newest page alone; Show older
/// reads the one past it, and a transaction of its landing above them
/// moves none of them until Show 1 new brings it in.
#[test]
fn an_account_page_asks_for_its_newest_page() {
    let (mut cx, blocks) = long_activity(5_000, |_| "chat");
    let write = writes(&cx);
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Explorer>();
    cx.run_until_parked();
    routes.send("account/3".into());
    cx.run_until_parked();
    let acted = |cx: &TestAppContext| {
        cx.host()
            .requests::<Query<Activity>>()
            .into_iter()
            .filter_map(|query| match query {
                activity::Query::Acted { account, page } => {
                    assert_eq!((account, page.limit), (3, Some(crate::queries::PAGE)));
                    Some(page.after.map(below))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(acted(&cx), [None]);
    assert!(
        cx.has_text("5,000 transactions recorded"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find(&frame(4_951)).is_some() && cx.find(&frame(4_950)).is_none());
    cx.simulate_click("explorer-activity-older");
    cx.run_until_parked();
    assert_eq!(acted(&cx), [None, Some(4_951)]);
    assert!(cx.find(&frame(4_901)).is_some(), "{:?}", cx.texts());
    blocks.borrow_mut().push(recorded(5_001, "chat"));
    write(&mut cx);
    assert!(cx.has_text("Show 1 new"), "{:?}", cx.texts());
    assert!(cx.find(&frame(5_001)).is_none());
    cx.simulate_enter("explorer-newer");
    cx.run_until_parked();
    let focused = cx.focused().and_then(view::wire::Node::key);
    assert_eq!(focused, Some("explorer-activity-list"));
    assert!(cx.find(&frame(5_001)).is_some() && cx.find("explorer-newer").is_none());
    assert!(
        cx.find(&frame(4_902)).is_some(),
        "as many rows as were read"
    );
}

fn transaction_pages(prepare: fn(&TestAppContext)) -> [TestAppContext; 2] {
    let (mut cx, _) = ready();
    prepare(&cx);
    cx.simulate_click("explorer-tx-12-0");
    cx.run_until_parked();
    [cx, super::phone::opened_over("tx/12/0", prepare)]
}

#[test]
fn an_operation_that_carries_nothing_has_no_part_of_its_own() {
    let pages = transaction_pages(|cx| {
        cx.host().handle::<ProgramDescribe>(|_| {
            Ok(Some(Description {
                title: "Ring the bell".into(),
                fields: Vec::new(),
            }))
        });
    });
    for cx in pages {
        let texts = cx.texts();
        let titled = texts.iter().any(|text| text.ends_with("Ring the bell"));
        assert!(titled, "{texts:?}");
        assert!(cx.find("explorer-operation-heading").is_none(), "{texts:?}");
        assert!(cx.find("explorer-operation").is_none(), "{texts:?}");
    }
}

#[test]
fn an_operation_not_described_yet_says_it_is_being_read() {
    for cx in transaction_pages(|cx| cx.host().never::<ProgramDescribe>()) {
        let texts = cx.texts();
        assert!(cx.is_reading("Reading the operation"), "{texts:?}");
        let heading = cx.interactivity("explorer-operation-heading");
        let waits = heading
            .motion
            .as_ref()
            .and_then(|motion| motion.enter.as_ref());
        assert!(waits.is_some(), "it waits with what is read under it");
        assert!(cx.find("explorer-operation").is_none(), "{texts:?}");
    }
}

#[test]
fn a_programs_list_still_read_says_so_and_draws_no_empty_rows() {
    let never = |cx: &TestAppContext| cx.host().never::<ChainTxs>();
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    never(&cx);
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Explorer>();
    cx.run_until_parked();
    routes.send("txs/chat".into());
    cx.run_until_parked();
    for cx in [cx, super::phone::opened_over("txs/chat", never)] {
        assert!(cx.is_reading("Reading transactions"), "{:?}", cx.texts());
        for early in ["explorer-tx-reading-0", "explorer-no-txs"] {
            assert!(cx.find(early).is_none(), "{early}: {:?}", cx.texts());
        }
    }
}

#[test]
fn a_list_still_read_says_neither_that_it_is_empty_nor_where_older_ones_are() {
    for touch in [false, true] {
        let tip = WINDOW as u64 + 100;
        let mut blocks = chain(tip);
        let sent = tx(0, ADA, "chat", renamed("design", "now and then"));
        blocks[tip as usize].txs = vec![sent];
        let mut cx = TestAppContext::new();
        node(&mut cx, Rc::new(RefCell::new(tip)));
        let held = blocks.clone();
        serve(&cx, move || held.clone());
        cx.host().never::<ChainTxs>();
        let routes = cx.host().stream::<HostRoute>();
        cx.open::<Explorer>();
        cx.simulate_touch(touch);
        cx.run_until_parked();
        routes.send("txs/chat".into());
        cx.run_until_parked();
        for early in ["explorer-no-txs", "explorer-older-txs"] {
            assert!(cx.find(early).is_none(), "{early}: {:?}", cx.texts());
        }
        serve(&cx, move || blocks.clone());
        cx.host().answer_held::<ChainTxs>();
        cx.run_until_parked();
        let row = format!("explorer-tx-{tip}-0");
        assert!(cx.find(&row).is_some(), "{:?}", cx.texts());
        let older = cx.find("explorer-older-txs").is_some();
        assert_eq!(older, !touch, "a phone has no such line: {:?}", cx.texts());
    }
}

#[test]
fn where_the_nodes_blocks_begin_is_said_once_the_list_over_it_is_read() {
    const TIP: u64 = 12;
    const FROM: u64 = 8;
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(TIP)));
    cx.host().handle::<ChainFacts>(|ask| {
        let mut listed = rig::facts_page(&chain(TIP), &ask);
        listed.blocks.retain(|block| block.height >= FROM);
        listed.listed_from = Some(FROM);
        Ok(listed)
    });
    cx.host().never::<ChainTxs>();
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Explorer>();
    cx.run_until_parked();
    routes.send("txs/chat".into());
    cx.run_until_parked();
    let said = crate::words::unindexed(FROM);
    assert!(cx.is_reading("Reading transactions"), "{:?}", cx.texts());
    assert!(!cx.has_text(&said), "{:?}", cx.texts());
    cx.host()
        .handle::<ChainTxs>(|range| Ok(rig::tx_page(&chain(TIP), &range)));
    cx.host().answer_held::<ChainTxs>();
    cx.run_until_parked();
    assert!(cx.has_text(&said), "{:?}", cx.texts());
}

#[test]
fn a_device_that_signed_while_the_list_stands_is_said_to_have_been_used() {
    let (mut cx, blocks) = long_activity(5, |_| "chat");
    accounts(&cx, vec![ada_with_a_phone()]);
    let write = writes(&cx);
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Explorer>();
    cx.run_until_parked();
    routes.send("account/3".into());
    cx.run_until_parked();
    assert!(cx.has_text(say!(not_used_lately)), "{:?}", cx.texts());
    let mut from_the_phone = recorded(6, "chat");
    from_the_phone.txs = vec![tx(6, ADAS_PHONE, "chat", Vec::new())];
    let from_the_laptop = recorded(7, "chat");
    let both = [from_the_phone, from_the_laptop];
    blocks.borrow_mut().extend(both);
    write(&mut cx);
    assert!(cx.has_text("Show 2 new"), "{:?}", cx.texts());
    assert!(!cx.has_text(say!(not_used_lately)), "{:?}", cx.texts());
}
