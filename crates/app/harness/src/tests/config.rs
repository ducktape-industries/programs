use super::*;

fn head(chain: &MockChain) -> BlobId {
    let files::Reply::Head(Some(row)) = chain.query(files::PROGRAM, &files::Query::Head).unwrap()
    else {
        panic!()
    };
    row.id
}

fn turn_configs(chain: &MockChain, thread: u64) -> Vec<BlobId> {
    frames(chain, thread)
        .into_iter()
        .filter_map(|body| match body {
            Body::Turn { config, .. } => Some(config),
            _ => None,
        })
        .collect()
}

fn setup(chain: &MockChain, agent: AccountNumber) -> Option<AgentSetup> {
    let Reply::Agent(setup) = chain.query(PROGRAM, &Query::Agent { agent }).unwrap() else {
        panic!()
    };
    setup
}

#[test]
fn each_model_call_reads_the_configuration_at_the_head_and_its_turn_names_that_snapshot() {
    let world = world();
    let chain = &world.chain;
    let first = head(chain);
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request);
    assert_eq!(sent["max_tokens"], 1024);
    assert_eq!(sent["system"][0]["text"], "Keep notes in /shared.");

    let french = Config {
        system: "Answer in French.".into(),
        ..scout()
    };
    let second = commit(chain, ADA, CONFIG, &md(&french));
    chain.at(3, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Hi." }]),
        "end_turn",
    );
    assert_eq!(
        turn_configs(chain, thread),
        [first],
        "the turn names the snapshot its call read, not the edit made while it ran"
    );

    world.mention("m2", "again");
    let (request, _) = open_request(chain);
    let sent = provider_body(chain, &request);
    assert_eq!(
        sent["system"][0]["text"], "Keep notes in /shared.",
        "the conversation keeps the system prompt its cache holds"
    );
    let told = sent["messages"].to_string();
    assert!(
        told.contains("it now says:\\nAnswer in French."),
        "the edit holds from the next call, told as a change: {told}"
    );
    chain.at(4, 0);
    model_says(
        chain,
        json!([{ "type": "text", "text": "Salut." }]),
        "end_turn",
    );
    assert_eq!(turn_configs(chain, thread), [first, second]);
}

#[test]
fn a_missing_or_malformed_configuration_or_an_unknown_model_is_noticed_once_and_the_agent_waits() {
    let world = world();
    let chain = &world.chain;
    let path = "/home/Ada/agents/later.md";
    scripted(chain, world.agent, path);
    let thread = world.mention("m1", "hello");
    let unread = notices(chain, thread);
    assert_eq!(unread.len(), 1);
    assert!(
        unread[0].contains(path) && unread[0].contains("could not be read"),
        "{}",
        unread[0]
    );
    assert!(called(chain).is_empty(), "no model is asked");
    assert_eq!(thread_row(chain, thread).asking, Asking::Idle);
    assert!(matches!(
        setup(chain, world.agent).unwrap().configured,
        Configured::Unreadable { .. }
    ));

    commit(chain, ADA, path, "+++\nmodel = 1\n+++\nhi\n");
    world.mention("m2", "hello again");
    let told = notices(chain, thread);
    assert_eq!(told.len(), 2, "one notice for each attempt");
    assert!(
        told[1].contains(path) && told[1].contains("is malformed"),
        "{}",
        told[1]
    );
    assert!(called(chain).is_empty());

    commit(
        chain,
        ADA,
        path,
        &one_conversation(&scout(), Pin::default()),
    );
    world.mention("m3", "and again");
    let told = notices(chain, thread);
    assert_eq!(told.len(), 3);
    assert!(
        told[2].contains(path) && told[2].contains("names no provider"),
        "{}",
        told[2]
    );
    assert!(called(chain).is_empty());
    assert!(matches!(
        setup(chain, world.agent).unwrap().configured,
        Configured::Unprovided { config, .. } if config == scout()
    ));

    commit(chain, ADA, path, &md(&scout()));
    world.mention("m4", "now?");
    let (_, asked) = open_request(chain);
    assert_eq!(super::path(&asked), model_wire::model_path(MODEL));
    assert_eq!(notices(chain, thread).len(), 3);
}

#[test]
fn the_agent_query_resolves_what_harness_runs_an_account_with() {
    let world = world();
    let chain = &world.chain;
    let snapshot = head(chain);
    let Some(AgentSetup {
        agent,
        manager,
        standing,
        path,
        configured:
            Configured::Provided {
                snapshot: read,
                config,
                provider,
                window: Window::Unasked,
            },
        current: None,
    }) = setup(chain, world.agent)
    else {
        panic!("{:?}", setup(chain, world.agent));
    };
    assert_eq!(
        (agent, manager, standing, path.as_str(), read),
        (world.agent, world.ada, Standing::Active, CONFIG, snapshot)
    );
    assert_eq!(config, scout());
    assert_eq!(provider, PROVIDER);
    assert_eq!(setup(chain, world.bo), None, "a user is no agent");
    let suspend = identity::Op::Suspend {
        account: world.agent,
    };
    identity_op(chain, ADA, suspend).unwrap();
    assert_eq!(
        setup(chain, world.agent).map(|setup| setup.standing),
        Some(Standing::Suspended)
    );
}

#[test]
fn harness_hears_what_concerns_its_agents_at_the_notifications_role_from_its_init() {
    let world = world();
    let below = notifications_trait::hears_at(&attribution::PROGRAM.into()).unwrap();
    let asked = subscriptions_trait::Query::IsHeard {
        address: below,
        by: Some(harness()),
    };
    let answer = world.chain.query(
        ::subscriptions::PROGRAM,
        &::program::within::Sealed::of::<subscriptions_trait::Op>(&asked),
    );
    let said: subscriptions_trait::Reply = answer.unwrap();
    assert_eq!(said, subscriptions_trait::Reply::IsHeard(true));
}

#[test]
fn the_settings_query_answers_every_key_the_agents_file_sets_at_the_head() {
    let world = world();
    let chain = &world.chain;
    let settings = |agent| {
        let asked = Query::Settings { agent };
        let Reply::Settings(settings) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!()
        };
        settings
    };
    let plain = settings(world.agent).expect("the agent's file reads as settings");
    assert_eq!((plain.model.as_str(), plain.max_tokens), (MODEL, 1024));
    assert_eq!(plain.provider.as_deref(), Some(PROVIDER));
    assert_eq!(
        plain.tool_continuation,
        crate::config::ToolContinuation::Async
    );
    let sync = md(&scout()).replacen("+++\n", "+++\ntool_continuation = \"sync\"\n", 1);
    commit(chain, ADA, CONFIG, &sync);
    assert_eq!(
        settings(world.agent).map(|read| read.tool_continuation),
        Some(crate::config::ToolContinuation::Sync)
    );
    commit(chain, ADA, CONFIG, "+++\nmodel = 1\n+++\nhi\n");
    assert_eq!(settings(world.agent), None, "a malformed file answers none");
    assert_eq!(settings(world.bo), None, "a user is no agent");
}

#[test]
fn a_card_is_the_setup_without_its_system_prompt() {
    let world = world();
    let chain = &world.chain;
    let whole = setup(chain, world.agent).unwrap();
    let asked = Query::Card { agent: world.agent };
    let Reply::Agent(Some(card)) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    let mut expected = whole.clone();
    if let Configured::Provided { config, .. } = &mut expected.configured {
        assert_eq!(config.system, "Keep notes in /shared.");
        config.system = String::new();
    }
    assert_ne!(expected, whole, "the agent's setup has a prompt");
    assert_eq!(card, expected);
}

#[test]
fn an_agent_card_is_the_card_cards_lists_for_it() {
    let world = world();
    let chain = &world.chain;
    world.opened("m1", "hello", Some(WINDOW));
    let asked = Query::Cards {
        page: PageRequest::every(),
    };
    let Reply::Cards(cards) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    let listed = (cards.items.into_iter())
        .find(|listed| listed.setup.agent == world.agent)
        .expect("the agent is listed");
    let asked = Query::AgentCard { agent: world.agent };
    let Reply::AgentCard(one) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    assert_eq!(one.map(|card| *card), Some(listed));
    let asked = Query::AgentCard { agent: 999_999 };
    let Reply::AgentCard(none) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    assert_eq!(none, None, "no agent, no card");
}

// `Cards` is what a list of agents draws, in one read: each agent's card, its conversations
// counted, its newest and each open one asking, and the nodes serving its model's service
#[test]
fn cards_hold_each_agents_card_and_its_conversations() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "hello", Some(WINDOW));
    let asked = Query::Cards {
        page: PageRequest::every(),
    };
    let Reply::Cards(cards) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    let asked = Query::Card { agent: world.agent };
    let Reply::Agent(Some(card)) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    let listed = cards
        .items
        .iter()
        .find(|listed| listed.setup.agent == world.agent)
        .expect("the agent is listed");
    assert_eq!(listed.setup, card);
    assert_eq!((listed.open, listed.closed), (1, 0));
    let newest = listed.newest.as_ref().expect("its conversation");
    assert_eq!(newest.thread.id, thread);
    assert_eq!(listed.last_time, newest.thread.last_time);
    let asking: Vec<u64> = listed
        .asking
        .iter()
        .map(|spoken| spoken.thread.id)
        .collect();
    assert_eq!(asking, [thread]);
    assert!(listed.serving.is_some_and(|nodes| nodes > 0), "{listed:?}");
}

#[test]
fn agents_page_those_harness_runs_and_then_those_it_only_keeps_conversations_for() {
    let world = world();
    let chain = &world.chain;
    let create = identity::Op::CreateAgent {
        name: "Second".into(),
    };
    let second = number(identity_op(chain, ADA, create).unwrap());
    scripted(chain, second, CONFIG);
    for (signer, agent) in [(BO, world.bo), (ADA, second)] {
        let open = Op::OpenExternal {
            agent,
            place: String::new(),
            topic: String::new(),
        };
        chain.submit(signed(signer), PROGRAM, &open).unwrap();
    }
    let mut pages = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest::resume(after, 1);
        let Reply::Agents(listed) = chain.query(PROGRAM, &Query::Agents { page }).unwrap() else {
            panic!("the agents answer as a page")
        };
        pages.push(listed.items);
        after = listed.next;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(pages.concat(), [world.agent, second, world.bo]);
    assert!(pages.iter().all(|page| page.len() <= 1), "{pages:?}");
}

#[test]
fn a_changed_system_prompt_is_told_as_the_lines_that_changed() {
    let sent = vec!["One.\nTwo.".to_owned(), "Three.".to_owned()];
    let fresh = vec![
        "One.\nTwo, edited.".to_owned(),
        "Three.".to_owned(),
        "Four.".to_owned(),
    ];
    let told = crate::kept_system::changes(&sent, &fresh).expect("two lines changed");
    let lines =
        |lines: &[&str]| -> Vec<String> { lines.iter().map(|line| (*line).to_owned()).collect() };
    let hunks = vec![
        crate::PromptHunk {
            gone: lines(&["Two."]),
            added: lines(&["Two, edited."]),
            after: None,
        },
        crate::PromptHunk {
            gone: Vec::new(),
            added: lines(&["Four."]),
            after: Some("Three.".to_owned()),
        },
    ];
    assert_eq!(told, crate::HarnessNotice::SystemChanged { hunks });
    let expected = format!(
        "harness system-changed\n{}\n\nWhere it said:\nTwo.\nit now says:\nTwo, edited.\n\nAfter the line:\nThree.\nit now also says:\nFour.",
        crate::wire::notice::SYSTEM_CHANGED
    );
    assert_eq!(crate::wire::notice::notice_words(&told), expected);
    assert_eq!(crate::kept_system::changes(&sent, &sent), None);
}

#[test]
fn a_long_line_that_changed_in_a_word_is_told_by_that_word_and_a_little_around_it() {
    let line = |asked: &str| {
        format!(
            "{} Queries: held, {asked}. {}",
            "é".repeat(400),
            "z".repeat(400)
        )
    };
    let told = crate::kept_system::changes(&[line("said")], &[line("says")]);
    let Some(crate::HarnessNotice::SystemChanged { hunks }) = told else {
        panic!("{told:?}")
    };
    let [hunk] = &hunks[..] else {
        panic!("{hunks:?}")
    };
    for (told, asked) in [(&hunk.gone[0], "said"), (&hunk.added[0], "says")] {
        assert!(
            told.contains(&format!("Queries: held, {asked}. zzz")),
            "{told}"
        );
        assert!(
            told.starts_with("(the line begins as before) … é"),
            "{told}"
        );
        assert!(told.ends_with("z … (and ends as before)"), "{told}");
        assert!(told.chars().count() < 320, "{told}");
    }
}

fn askable(
    chain: &MockChain,
    account: AccountNumber,
    page: PageRequest,
) -> crate::PageResponse<crate::AskableAgent> {
    let asked = Query::Askable { account, page };
    let Reply::Askable(listed) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    listed
}

fn numbers(listed: &crate::PageResponse<crate::AskableAgent>) -> Vec<AccountNumber> {
    listed.items.iter().map(|listed| listed.agent).collect()
}

fn created(chain: &MockChain, name: &str) -> AccountNumber {
    let create = identity::Op::CreateAgent { name: name.into() };
    number(identity_op(chain, ADA, create).unwrap())
}

// `Askable` is the agents harness runs that hear an account: a program account whose script
// calls another program, or none, is no such agent, and one that stops hearing the account, that
// the account blocks or that is suspended leaves the list
#[test]
fn askable_lists_the_agents_harness_runs_that_hear_the_account() {
    let world = world();
    let chain = &world.chain;
    let create = |name: &str| created(chain, name);
    let unscripted = create("Machine");
    let routed = create("Route");
    let script = identity::Op::SetScript {
        account: routed,
        script: Some(identity::Script {
            calls: files::PROGRAM.into(),
            config: CONFIG.into(),
        }),
    };
    identity_op(chain, ADA, script).unwrap();
    let second = create("Second");
    scripted(chain, second, CONFIG);
    let every = askable(chain, world.bo, PageRequest::every());
    let named = |agent, name: &str| crate::AskableAgent {
        agent,
        name: name.into(),
    };
    assert_eq!(
        every.items,
        [named(world.agent, "Scout"), named(second, "Second")]
    );
    assert!(!numbers(&every).contains(&unscripted));
    assert!(!numbers(&every).contains(&routed));
    let first = askable(chain, world.bo, PageRequest::first(1));
    assert_eq!(numbers(&first), [world.agent]);
    let rest = askable(chain, world.bo, PageRequest::resume(first.next, 1));
    assert_eq!((numbers(&rest), rest.next), (vec![second], None));
    let block = |blocked| {
        let account = second;
        identity_op(chain, BO, identity::Op::Block { account, blocked }).unwrap();
    };
    block(true);
    let for_bo = askable(chain, world.bo, PageRequest::every());
    assert_eq!(
        numbers(&for_bo),
        [world.agent],
        "Bo reads none of its answers"
    );
    assert_eq!(askable_of(chain, world.bo, &[second]), Vec::<u64>::new());
    let for_ada = askable(chain, world.ada, PageRequest::every());
    assert_eq!(
        numbers(&for_ada),
        [world.agent, second],
        "Bo's block is Bo's"
    );
    block(false);
    manager_only(&world);
    let for_bo = askable(chain, world.bo, PageRequest::every());
    assert_eq!(numbers(&for_bo), [second], "Scout now answers Ada alone");
    let for_ada = askable(chain, world.ada, PageRequest::every());
    assert_eq!(numbers(&for_ada), [world.agent, second]);
    let suspend = identity::Op::Suspend { account: second };
    identity_op(chain, ADA, suspend).unwrap();
    let for_ada = askable(chain, world.ada, PageRequest::every());
    assert_eq!(numbers(&for_ada), [world.agent]);
}

fn askable_named(
    chain: &MockChain,
    account: AccountNumber,
    starts: &str,
    page: PageRequest,
) -> crate::PageResponse<crate::AskableAgent> {
    let starts = starts.to_owned();
    let asked = Query::AskableNamed {
        account,
        starts,
        page,
    };
    let Reply::Askable(found) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    found
}

fn askable_of(chain: &MockChain, account: AccountNumber, agents: &[AccountNumber]) -> Vec<u64> {
    let agents = agents.to_vec();
    let asked = Query::AskableOf { account, agents };
    let Reply::Askable(found) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    assert_eq!(found.next, None);
    numbers(&found)
}

#[test]
fn askable_of_answers_the_accounts_named_that_may_be_asked_and_no_other() {
    let world = world();
    let chain = &world.chain;
    let unscripted = created(chain, "Scrap");
    let scribe = created(chain, "Night Scribe");
    scripted(chain, scribe, CONFIG);
    let everyone = [scribe, world.bo, unscripted, world.agent, 9_999];
    assert_eq!(
        askable_of(chain, world.bo, &everyone),
        [scribe, world.agent]
    );
    assert_eq!(askable_of(chain, world.bo, &[scribe]), [scribe]);
    assert!(askable_of(chain, world.bo, &[]).is_empty());
    manager_only(&world);
    assert_eq!(askable_of(chain, world.bo, &everyone), [scribe]);
    let suspend = identity::Op::Suspend { account: scribe };
    identity_op(chain, ADA, suspend).unwrap();
    assert!(askable_of(chain, world.bo, &everyone).is_empty());
}

#[test]
fn askable_named_finds_an_agent_that_may_be_asked_by_the_start_of_a_word_of_its_name() {
    let world = world();
    let chain = &world.chain;
    let _unscripted = created(chain, "Scrap");
    let scribe = created(chain, "Night Scribe");
    scripted(chain, scribe, CONFIG);
    let found = |account: AccountNumber, starts: &str| {
        numbers(&askable_named(chain, account, starts, PageRequest::every()))
    };
    assert_eq!(found(world.bo, "sc"), [world.agent, scribe]);
    assert_eq!(found(world.bo, "NIGHT"), [scribe]);
    assert!(found(world.bo, "bo").is_empty(), "a person is no agent");
    let first = askable_named(chain, world.bo, "sc", PageRequest::first(1));
    assert_eq!(numbers(&first), [world.agent]);
    let rest = PageRequest::resume(first.next, 1);
    assert_eq!(
        numbers(&askable_named(chain, world.bo, "sc", rest)),
        [scribe]
    );
    manager_only(&world);
    assert_eq!(
        found(world.bo, "sc"),
        [scribe],
        "Scout now answers Ada alone"
    );
    assert_eq!(found(world.ada, "sc"), [world.agent, scribe]);
    let suspend = identity::Op::Suspend { account: scribe };
    identity_op(chain, ADA, suspend).unwrap();
    assert_eq!(found(world.ada, "sc"), [world.agent]);
}

#[test]
fn a_commit_elsewhere_in_files_moves_no_agents_setup_and_a_save_names_the_snapshot_it_answers() {
    let world = world();
    let chain = &world.chain;
    let write = |path: &str, text: &[u8], base: Option<BlobId>| {
        let commit = files::Op::Commit {
            base,
            message: String::new(),
            changes: vec![files::Change::Put {
                path: path.into(),
                content: files::Content::Chunks {
                    size: text.len() as u64,
                    chunks: vec![chain.put_blob(files::CHUNK, text.to_vec()).unwrap()],
                },
                exec: false,
                meta: Default::default(),
            }],
        };
        chain.submit(signed(ADA), files::PROGRAM, &commit).unwrap();
    };
    let before = setup(chain, world.agent).unwrap();
    write("/shared/notes/other.md", b"nothing of it", None);
    assert_eq!(setup(chain, world.agent).unwrap(), before);
    let (snapshot, _) = before.configured.config().unwrap();
    let read = files::Query::Read {
        path: before.path.clone(),
        at: Some(snapshot),
        offset: 0,
        len: u64::MAX,
    };
    let files::Reply::Contents(held) = chain.query(files::PROGRAM, &read).unwrap() else {
        panic!("a read answers contents")
    };
    let edited = [&held.bytes[..], b"\nAnd reread them."].concat();
    write(&before.path, &edited, Some(snapshot));
    let after = setup(chain, world.agent).unwrap();
    let (moved, config) = after.configured.config().unwrap();
    assert_ne!(moved, snapshot, "the file itself changed");
    assert!(config.system.ends_with("And reread them."));
}
