use super::*;

#[test]
fn search_finds_heights_hashes_accounts_and_programs() {
    let (mut cx, _) = ready();
    let search = |cx: &mut TestAppContext, text: &str| {
        cx.simulate_input("explorer-search", text);
        cx.simulate_submit("explorer-search");
        cx.run_until_parked();
    };
    search(&mut cx, &abi::hex(&[0xb2; 32]));
    assert!(cx.has_text("In block 12"), "{:?}", cx.texts());
    search(&mut cx, "#3");
    assert!(cx.has_text("account 3 · User · 1 device"));
    search(&mut cx, "chat");
    assert!(
        cx.find("explorer-program").is_some() && cx.has_text("reads and writes the clipboard"),
        "a program name opens its page: {:?}",
        cx.texts()
    );
    assert!(!cx.has_text("mystery"), "{:?}", cx.texts());
    search(&mut cx, &abi::hex(&[105; 32]));
    assert!(cx.has_text(&abi::hex(&[105; 32])), "{:?}", cx.texts());
    search(&mut cx, &abi::hex(&[0xee; 32]));
    assert!(
        cx.has_text("No block or transaction has this hash."),
        "{:?}",
        cx.texts()
    );
    let by_hash: Vec<_> = cx
        .host()
        .requests::<ChainTx>()
        .into_iter()
        .filter(|ask| matches!(ask.tx, TxRef::Hash(_)))
        .collect();
    assert_eq!(
        by_hash,
        [TxAsk {
            tx: TxRef::Hash([0xee; 32]),
            most: 0
        }]
    );
    search(&mut cx, "1,000");
    assert!(cx.has_text("No block 1,000"), "{:?}", cx.texts());
    assert_eq!(
        cx.host().requests::<ChainBlock>(),
        [summary(BlockRef::Id([0xee; 32]))]
    );
    assert!(cx.host().requests::<ChainFacts>().contains(&FactsAsk {
        before: Some(1001),
        limit: 1,
    }));
    search(&mut cx, "nobody");
    assert!(cx.has_text("Nothing here is called “nobody”."));
}

#[test]
fn a_transaction_past_the_window_is_found_by_its_hash() {
    let mut cx = TestAppContext::new();
    let tip = WINDOW as u64 + 100;
    node(&mut cx, Rc::new(RefCell::new(tip)));
    serve(&cx, move || {
        let mut blocks = chain(tip);
        for block in &mut blocks {
            block.id[..8].copy_from_slice(&block.height.to_le_bytes());
        }
        blocks
    });
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Explorer>();
    cx.run_until_parked();
    cx.simulate_input("explorer-search", &abi::hex(&[0xa1; 32]));
    cx.simulate_submit("explorer-search");
    cx.run_until_parked();
    assert!(
        cx.has_text("In block 11") && cx.has_text("hello there"),
        "{:?}",
        cx.texts()
    );
    cx.simulate_click("explorer-tab-overview");
    cx.run_until_parked();
    routes.send(format!("tx/{}", abi::hex(&[0xb2; 32])));
    cx.run_until_parked();
    assert!(cx.has_text("In block 12"), "{:?}", cx.texts());
    assert_eq!(
        cx.host().requests::<ChainBlock>(),
        [BlockRef::Id([0xa1; 32]), BlockRef::Id([0xb2; 32])].map(summary)
    );
}

#[test]
fn a_node_that_lists_from_a_later_block_says_so() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(30)));
    cx.host().handle::<ChainFacts>(|ask| {
        let mut listed = rig::facts_page(&chain(30), &ask);
        listed.blocks.retain(|block| block.height >= 20);
        listed.listed_from = Some(20);
        Ok(listed)
    });
    cx.host().handle::<ChainBlock>(|_| Ok(None));
    cx.host().handle::<ChainTx>(|_| Ok(None));
    cx.open::<Explorer>();
    cx.run_until_parked();
    cx.simulate_click("explorer-tab-blocks");
    cx.run_until_parked();
    let unindexed = "This node keeps only its newest blocks, from block 20 on. What older blocks changed still stands.";
    assert!(cx.has_text(unindexed), "{:?}", cx.texts());
    let search = |cx: &mut TestAppContext, text: &str| {
        cx.simulate_input("explorer-search", text);
        cx.simulate_submit("explorer-search");
        cx.run_until_parked();
    };
    search(&mut cx, "12");
    assert!(cx.has_text("Block 12") && cx.has_text(unindexed));
    assert!(!cx.has_text("No block 12"), "the chain has it");
    search(&mut cx, &abi::hex(&[0xb2; 32]));
    assert!(
        cx.has_text(&format!(
            "No block or transaction since block 20 has this hash. {unindexed}"
        )),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn the_search_field_holds_only_what_is_being_typed() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    let explorer = cx.open::<Explorer>();
    cx.run_until_parked();
    let field = |_: &TestAppContext| explorer.read(|view| view.search.text());
    cx.simulate_input("explorer-search", "11");
    cx.simulate_submit("explorer-search");
    cx.run_until_parked();
    assert!(
        cx.find("explorer-block-txs-heading").is_some(),
        "block 11 opened"
    );
    assert_eq!(field(&cx), "", "a search that lands clears the field");
    cx.simulate_input("explorer-search", "half typed");
    cx.simulate_click("explorer-next");
    cx.run_until_parked();
    assert_eq!(field(&cx), "", "prev/next clears it");
    cx.simulate_input("explorer-search", "half typed");
    cx.simulate_click("explorer-tab-accounts");
    cx.run_until_parked();
    assert_eq!(field(&cx), "", "a tab clears it");
    cx.simulate_input("explorer-search", "nobody");
    cx.simulate_submit("explorer-search");
    cx.run_until_parked();
    assert_eq!(field(&cx), "nobody", "a search that finds nothing keeps it");
}

#[test]
fn typing_suggests_the_names_that_hold_the_text_closest_first() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    let explorer = cx.open::<Explorer>();
    cx.run_until_parked();
    let suggested = |cx: &mut TestAppContext, text: &str| {
        cx.simulate_input("explorer-search", text);
        cx.run_until_parked();
        explorer.read(|view| {
            view.suggestions()
                .into_iter()
                .map(|suggestion| suggestion.route)
                .collect::<Vec<_>>()
        })
    };
    let program = |name: &str| Route::Program(name.into());
    assert_eq!(
        suggested(&mut cx, "e"),
        [program("explorer"), program("identity")],
        "a name starting with it first, then programs and views holding it"
    );
    assert!(
        cx.find("explorer-suggestions").is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(
        cx.has_text("view"),
        "each row says what it is: {:?}",
        cx.texts()
    );
    assert_eq!(
        suggested(&mut cx, "ADA"),
        [Route::Account(3)],
        "in either case"
    );
    assert_eq!(
        name(&cx, "explorer-suggestion-account/3").as_deref(),
        Some("Ada")
    );
    assert_eq!(
        suggested(&mut cx, "#13").first(),
        Some(&Route::Account(13)),
        "a number names its account, listed or not"
    );
    assert!(
        suggested(&mut cx, "12").is_empty(),
        "a height is not suggested; Enter opens it"
    );
    assert!(
        cx.find("explorer-suggestions").is_none(),
        "{:?}",
        cx.texts()
    );
    assert!(suggested(&mut cx, "").is_empty());
}

#[test]
fn enter_opens_the_first_suggestion_and_a_press_opens_its_own() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    let explorer = cx.open::<Explorer>();
    cx.run_until_parked();
    let top = |_: &TestAppContext| explorer.read(|view| view.pages.top().clone());
    cx.simulate_input("explorer-search", "iden");
    cx.run_until_parked();
    cx.simulate_submit("explorer-search");
    cx.run_until_parked();
    assert_eq!(top(&cx), Route::Program("identity".into()));
    assert!(
        cx.find("explorer-suggestions").is_none(),
        "the field cleared and the list closed"
    );
    cx.simulate_input("explorer-search", "sc");
    cx.run_until_parked();
    cx.simulate_click("explorer-suggestion-account/5");
    cx.run_until_parked();
    assert_eq!(top(&cx), Route::Account(5));
    assert_eq!(explorer.read(|view| view.search.text()), "");
}

#[test]
fn enter_before_the_accounts_are_found_opens_the_one_it_names_once_they_are() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    let explorer = cx.open::<Explorer>();
    cx.run_until_parked();
    let top = |_: &TestAppContext| explorer.read(|view| view.pages.top().clone());
    for (text, number) in [("Scout", 5), ("#13", 13)] {
        cx.simulate_input("explorer-search", text);
        cx.simulate_submit("explorer-search");
        cx.run_until_parked();
        assert_eq!(top(&cx), Route::Account(number), "{text}");
    }
}

#[test]
fn the_field_arrows_walk_the_suggestions_and_enter_opens_the_row_they_are_on() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    let explorer = cx.open::<Explorer>();
    cx.simulate_command_keys(false);
    cx.run_until_parked();
    let top = |_: &TestAppContext| explorer.read(|view| view.pages.top().clone());
    let row = |_: &TestAppContext| explorer.read(|view| view.here.cursor);
    let claimed = |cx: &TestAppContext| match cx.node("explorer-search") {
        view::wire::Node::Field { claims, .. } => claims.len(),
        _ => panic!("the search is a field"),
    };
    assert_eq!(claimed(&cx), 0, "with no list the field keeps its arrows");
    cx.simulate_input("explorer-search", "e");
    cx.run_until_parked();
    assert_eq!(claimed(&cx), 2, "the list takes the up and down arrows");
    cx.simulate_focus("explorer-search");
    for key in ["down", "down", "up", "up", "down"] {
        cx.simulate_field_key("explorer-search", key);
        cx.run_until_parked();
    }
    assert_eq!(
        row(&cx),
        Some(("explorer-suggestions", 1)),
        "the walk stops at the last row and at the first"
    );
    cx.simulate_submit("explorer-search");
    cx.run_until_parked();
    assert_eq!(
        top(&cx),
        Route::Program("identity".into()),
        "Enter opens the row walked to"
    );
    cx.simulate_input("explorer-search", "e");
    cx.run_until_parked();
    cx.simulate_field_key("explorer-search", "down");
    cx.run_until_parked();
    cx.simulate_input("explorer-search", "ex");
    cx.run_until_parked();
    assert_eq!(row(&cx), None, "typing puts the walk back on the first row");
    cx.simulate_submit("explorer-search");
    cx.run_until_parked();
    assert_eq!(top(&cx), Route::Program("explorer".into()));
}

#[test]
fn a_link_opens_the_page_it_names() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<Explorer>();
    cx.run_until_parked();
    let open = |cx: &mut TestAppContext, route: &str| {
        routes.send(route.to_string());
        cx.run_until_parked();
    };
    open(&mut cx, &format!("tx/{}", abi::hex(&[0xa1; 32])));
    assert!(cx.has_text("In block 11") && cx.has_text("hello there"));
    open(&mut cx, "block/12");
    assert!(cx.has_text(&abi::hex(&[112; 32])), "{:?}", cx.texts());
    open(&mut cx, &format!("block/{}", abi::hex(&[105; 32])));
    assert!(cx.has_text(&abi::hex(&[105; 32])), "a block by its hash");
    open(&mut cx, "account/3");
    assert!(cx.has_text("account 3 · User · 1 device"));
    open(&mut cx, "txs/chat");
    assert!(cx.has_text("Transactions · chat"));
    open(&mut cx, "program/chat");
    assert!(
        cx.find("explorer-program").is_some() && cx.has_text("reads and writes the clipboard"),
        "{:?}",
        cx.texts()
    );
    open(&mut cx, "tx/12/0");
    assert!(cx.has_text("In block 12") && cx.has_text("not a member"));
    open(&mut cx, &format!("tx/{}", abi::hex(&[0xee; 32])));
    let unfound = "No block or transaction has this hash.";
    assert!(cx.has_text(unfound), "{:?}", cx.texts());
    cx.simulate_seconds(15);
    assert!(cx.has_text(unfound), "nothing else says it");
    open(&mut cx, "nowhere/1");
    let unlinked = "This link names nothing the Explorer shows: nowhere/1";
    assert!(cx.has_text(unlinked), "{:?}", cx.texts());
    cx.simulate_seconds(15);
    assert!(cx.has_text(unlinked), "nothing else says it");
    cx.simulate_click("explorer-note-dismiss");
    cx.run_until_parked();
    assert!(!cx.has_text(unlinked), "{:?}", cx.texts());
}

#[test]
fn a_link_opens_the_page_of_a_program_named_with_its_owner() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    let owned = "ducktape-industries/chat";
    programs_with(&cx, vec![entry(owned, 0xab)], Vec::new(), Vec::new());
    let routes = cx.host().stream::<HostRoute>();
    let explorer = cx.open::<Explorer>();
    cx.run_until_parked();
    routes.send(format!("program/{owned}"));
    cx.run_until_parked();
    assert!(
        cx.find("explorer-program").is_some() && cx.has_text("reads and writes the clipboard"),
        "{:?}",
        cx.texts()
    );
    routes.send(format!("txs/{owned}"));
    cx.run_until_parked();
    assert_eq!(
        explorer.read(|view| view.pages.top().clone()),
        Route::Transactions(Some(owned.into()))
    );
    assert!(cx.find("explorer-note").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_page_copies_its_link_once_the_session_names_a_chain() {
    let mut cx = TestAppContext::new();
    node(&mut cx, Rc::new(RefCell::new(12)));
    let props = cx.host().stream::<HostSession>();
    let copied = Rc::new(RefCell::new(String::new()));
    let seen = copied.clone();
    cx.host().handle::<ClipboardWrite>(move |text| {
        *seen.borrow_mut() = text;
        Ok(())
    });
    cx.open::<Explorer>();
    cx.run_until_parked();
    cx.simulate_click("explorer-block-11");
    cx.run_until_parked();
    assert!(cx.find("explorer-copy-link").is_none(), "no chain, no link");
    props.send(Session {
        chain_id: "testkit#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    cx.simulate_click("explorer-copy-link");
    cx.run_until_parked();
    assert_eq!(
        *copied.borrow(),
        "duck://testkit-0a1b2c3d/explorer/block/11"
    );
    assert_eq!(cx.answers(), [(1, "Link copied")]);
}

#[test]
fn every_route_reads_back_from_its_path() {
    for route in [
        Route::Overview,
        Route::Blocks,
        Route::Block(0),
        Route::Block(6230),
        Route::Transactions(None),
        Route::Transactions(Some("chat".into())),
        Route::Transactions(Some("ducktape-industries/chat".into())),
        Route::Tx {
            height: 11,
            position: 0,
            by: None,
        },
        Route::Tx {
            height: 0,
            position: u32::MAX,
            by: None,
        },
        Route::Tx {
            height: 11,
            position: 1,
            by: Some(3),
        },
        Route::Accounts,
        Route::Account(3),
        Route::Sent {
            account: 3,
            program: "chat".into(),
        },
        Route::Sent {
            account: 3,
            program: "ducktape-industries/chat".into(),
        },
        Route::Programs,
        Route::Program("chat".into()),
        Route::Program("ducktape-industries/chat".into()),
    ] {
        assert_eq!(
            Route::from_path(&route.path()),
            Some(route.clone()),
            "{route:?}"
        );
    }
    for nothing in [
        "block/07",
        "block/x",
        "tx/zz",
        "tx/11",
        "tx/11/01",
        "tx/11/4294967296",
        "program/",
        "txs/",
        "account/-1",
        "account/3/to/",
        "account/x/to/chat",
        "account/3/tx/11",
        "account/3/tx/11/01",
        "blocks/1",
    ] {
        assert_eq!(Route::from_path(nothing), None, "{nothing}");
    }
}

fn summary(by: BlockRef) -> BlockAsk {
    BlockAsk { by, most: 0 }
}
