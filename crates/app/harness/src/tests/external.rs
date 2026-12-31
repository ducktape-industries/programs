use super::*;

pub(super) fn keeper(world: &World) -> AccountNumber {
    let create = identity::Op::CreateAgent {
        name: "Claude".into(),
    };
    number(identity_op(&world.chain, ADA, create).unwrap())
}

pub(super) fn opened_outside(world: &World, key: &[u8], agent: AccountNumber) -> u64 {
    let open = Op::OpenExternal {
        agent,
        place: "chat/general".into(),
        topic: "fix the flaky test".into(),
    };
    abi::decode(&world.chain.submit(signed(key), PROGRAM, &open).unwrap()).unwrap()
}

fn row(world: &World, thread: u64) -> ThreadRow {
    let Reply::Thread(row) = world
        .chain
        .query(PROGRAM, &Query::Thread { thread })
        .unwrap()
    else {
        panic!("a thread answers as one")
    };
    row.expect("the thread is there")
}

fn frames(world: &World, thread: u64) -> Vec<Body> {
    let asked = Query::Frames {
        thread,
        page: PageRequest::every(),
    };
    let Reply::Frames(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("frames answer as a page")
    };
    page.items.into_iter().map(|frame| frame.body).collect()
}

fn forming_now(world: &World, thread: u64) -> Option<Partial> {
    let Reply::Partial(partial) = world
        .chain
        .query(PROGRAM, &Query::Partial { thread })
        .unwrap()
    else {
        panic!("a partial answers as one")
    };
    partial
}

fn cards(world: &World) -> Vec<AgentCard> {
    let asked = Query::Cards {
        page: PageRequest::every(),
    };
    let Reply::Cards(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("cards answer as a page")
    };
    page.items
}

fn bash() -> Said {
    Said::ToolUse {
        id: "t1".into(),
        name: "Bash".into(),
        input: "{\"command\":\"cargo test\"}".into(),
    }
}

fn running_bash() -> Partial {
    Partial {
        said: vec![bash()],
        ..Partial::new(Wire::Harness)
    }
}

fn turn(said: Vec<Said>, stop: Stop) -> Body {
    Body::Turn {
        model: "claude-cloud".into(),
        config: BlobId::Sha256([0; 32]),
        said,
        stop,
        usage: Usage {
            input: 10,
            output: 4,
            cache_read: 0,
            cache_write: 0,
        },
    }
}

fn notice(text: &str) -> Body {
    Body::Notice { text: text.into() }
}

fn record(
    world: &World,
    key: &[u8],
    thread: u64,
    from: u64,
    bodies: Vec<Body>,
    forming: Option<Partial>,
) -> Result<Vec<u8>, ::program::Error> {
    let record = Op::Record {
        thread,
        from,
        bodies,
        forming,
    };
    world.chain.submit(signed(key), PROGRAM, &record)
}

fn tally(world: &World, thread: u64) -> Tally {
    let Reply::Tally(tally) = world
        .chain
        .query(PROGRAM, &Query::Tally { thread })
        .unwrap()
    else {
        panic!("a tally answers as one")
    };
    tally
}

#[test]
fn a_conversation_kept_outside_harness_last_moved_when_it_opened() {
    let world = world();
    let claude = keeper(&world);
    world.chain.at(7, 70);
    let thread = opened_outside(&world, ADA, claude);
    let opened = row(&world, thread);
    assert_eq!((opened.last_height, opened.last_time), (7, 70));
}

#[test]
fn an_agent_records_its_own_conversation_and_what_it_is_forming() {
    let world = world();
    let claude = keeper(&world);
    let thread = opened_outside(&world, ADA, claude);
    let work = || {
        let these = agents_trait::Which::These(vec![thread]);
        super::by_trait::works(&world.chain, these)
            .pop()
            .expect("open")
    };
    let opened = row(&world, thread);
    assert_eq!(
        (opened.agent, opened.manager, opened.place.as_str()),
        (claude, world.ada, "chat/general")
    );
    record(&world, ADA, thread, 0, Vec::new(), Some(running_bash())).unwrap();
    assert_eq!(forming_now(&world, thread), Some(running_bash()));
    assert_eq!(row(&world, thread).asking, Asking::Running);
    assert!(work().is_at_work);
    let bodies = vec![
        Body::Post {
            author: Principal::Account(world.bo),
            text: "fix it".into(),
        },
        turn(vec![bash()], Stop::ToolUse),
        Body::Result {
            call: "t1".into(),
            tool: "Bash".into(),
            text: "ok".into(),
            failed: false,
        },
        turn(vec![Said::Text("Fixed.".into())], Stop::EndTurn),
    ];
    record(&world, ADA, thread, 0, bodies.clone(), None).unwrap();
    assert_eq!(frames(&world, thread), bodies);
    assert_eq!(forming_now(&world, thread), None);
    assert_eq!(row(&world, thread).asking, Asking::Idle);
    assert!(!work().is_at_work);
    assert_eq!(work().waits_on, None);
    assert_eq!(tally(&world, thread).usage.input, 20);
    assert!(
        called(&world.chain).is_empty(),
        "harness asks no model for it"
    );
}

#[test]
fn a_record_sent_again_after_it_landed_is_refused_and_counts_nothing_twice() {
    let world = world();
    let thread = opened_outside(&world, ADA, keeper(&world));
    let bodies = vec![turn(vec![Said::Text("Fixed.".into())], Stop::EndTurn)];
    record(&world, ADA, thread, 0, bodies.clone(), None).unwrap();
    let again = record(&world, ADA, thread, 0, bodies, None).unwrap_err();
    assert!(
        format!("{again:?}").contains("holds 1 frames, not 0"),
        "{again:?}"
    );
    assert_eq!(frames(&world, thread).len(), 1);
    assert_eq!(tally(&world, thread).usage.input, 10);
}

#[test]
fn an_agent_keeping_conversations_is_listed_beside_the_ones_harness_runs() {
    let world = world();
    let claude = keeper(&world);
    assert!(!cards(&world).iter().any(|card| card.setup.agent == claude));
    let thread = opened_outside(&world, ADA, claude);
    let listed = cards(&world);
    let card = listed
        .iter()
        .find(|card| card.setup.agent == claude)
        .expect("it is listed once it keeps one");
    assert_eq!(card.setup.configured, Configured::External);
    let newest = card
        .newest
        .as_ref()
        .expect("its conversation is its newest");
    assert_eq!(
        (newest.thread.id, newest.topic.as_deref()),
        (thread, Some("fix the flaky test"))
    );
    assert!(listed.iter().any(|card| card.setup.agent == world.agent));
    let Reply::Agent(setup) = world
        .chain
        .query(PROGRAM, &Query::Agent { agent: claude })
        .unwrap()
    else {
        panic!("an agent answers as its setup")
    };
    assert_eq!(
        setup.map(|setup| setup.configured),
        Some(Configured::External)
    );
}

#[test]
fn any_account_keeps_one_for_itself() {
    let world = world();
    let thread = opened_outside(&world, BO, world.bo);
    let opened = row(&world, thread);
    assert_eq!((opened.agent, opened.manager), (world.bo, world.bo));
}

#[test]
fn a_list_leaves_opening_and_writing_it_to_the_agent_or_its_manager() {
    let world = world();
    let chain = &world.chain;
    let claude = keeper(&world);
    let open = Op::OpenExternal {
        agent: claude,
        place: String::new(),
        topic: String::new(),
    };
    let owner = ::program::Ownership::Owner;
    let key = crate::conversation_key(claude);
    set_list(chain, ADA, PROGRAM, key, owner);
    assert!(chain.submit(signed(BO), PROGRAM, &open).is_err());
    let thread = opened_outside(&world, ADA, claude);
    assert!(record(&world, BO, thread, 0, vec![notice("forged")], None).is_err());
    assert!(record(&world, BO, thread, 0, Vec::new(), Some(running_bash())).is_err());
    assert!(frames(&world, thread).is_empty());
    assert_eq!(forming_now(&world, thread), None);
}

#[test]
fn where_no_program_fills_the_access_role_only_the_agent_its_manager_and_its_policy_record_for_it()
{
    let mut world = world_without_access();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let chain = &world.chain;
    let agent = world.agent;
    let thread = opened_outside(&world, ADA, agent);
    let forged = |from| record(&world, BO, thread, from, vec![notice("forged")], None);
    assert_eq!(forged(0).unwrap_err().code, code::UNAUTHORIZED);
    let forming = record(&world, BO, thread, 0, Vec::new(), Some(running_bash()));
    assert_eq!(forming.unwrap_err().code, code::UNAUTHORIZED);
    assert!(frames(&world, thread).is_empty());
    assert_eq!(forming_now(&world, thread), None);
    record(&world, ADA, thread, 0, vec![notice("mine")], None).unwrap();

    let claim = Op::ClaimConversations { agent };
    chain.submit(signed(ADA), PROGRAM, &claim).unwrap();
    assert_eq!(forged(1).unwrap_err().code, code::UNAUTHORIZED);
    let listed = ownership::Op::Create {
        name: "bo too".into(),
        write: ownership::Writers::Listed(vec![ownership::Party::Account(world.bo)]),
    };
    let made = chain
        .submit(signed(ADA), ownership::PROGRAM, &listed)
        .unwrap();
    let relink = ownership::Op::Relink {
        program: PROGRAM.into(),
        key: crate::state::CONVERSATIONS.key(&agent),
        policy: abi::decode(&made).unwrap(),
    };
    chain
        .submit(signed(ADA), ownership::PROGRAM, &relink)
        .unwrap();
    record(&world, BO, thread, 1, vec![notice("for it")], None).unwrap();
    assert_eq!(frames(&world, thread).len(), 2);
}

#[test]
fn the_owners_group_speaks_for_no_agent() {
    let mut world = world_without_access();
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let thread = opened_outside(&world, ADA, keeper(&world));
    super::conversations::names_owners(&world, vec![world.bo]);
    let forged = record(&world, BO, thread, 0, vec![notice("forged")], None).unwrap_err();
    assert_eq!(forged.code, code::UNAUTHORIZED, "{}", forged.message);
    let named = forged.message.contains("owners group");
    assert!(!named, "{}", forged.message);
}

#[test]
fn the_owners_group_opens_none_a_user_keeps_and_is_not_told_it_may() {
    let mut world = world_without_access();
    a_stranger_is_refused_one_a_user_keeps(&world);
    world.chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    super::conversations::names_owners(&world, vec![world.bo]);
    a_stranger_is_refused_one_a_user_keeps(&world);
}

#[test]
fn a_stranger_opens_none_a_user_keeps() {
    for world in [world(), world_without_access()] {
        a_stranger_is_refused_one_a_user_keeps(&world);
    }
}

fn a_stranger_is_refused_one_a_user_keeps(world: &World) {
    let open = Op::OpenExternal {
        agent: world.ada,
        place: String::new(),
        topic: String::new(),
    };
    let refused = world.chain.submit(signed(BO), PROGRAM, &open).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
    let named = refused.message.contains("owners group");
    assert!(!named, "{}", refused.message);
    let thread = opened_outside(world, ADA, world.ada);
    assert_eq!(row(world, thread).agent, world.ada);
}

#[test]
fn a_conversation_harness_runs_takes_no_record() {
    let world = world();
    let thread = world.mention("m1", "hello");
    let from = row(&world, thread).frames;
    let refused = record(&world, ADA, thread, from, vec![notice("forged")], None).unwrap_err();
    assert!(
        format!("{refused:?}").contains("one harness runs"),
        "{refused:?}"
    );
}

#[test]
fn frames_naming_harness_calls_are_refused_whole() {
    let world = world();
    let thread = opened_outside(&world, ADA, keeper(&world));
    let bodies = vec![
        notice("first"),
        Body::Receipt {
            call: "t1".into(),
            tool: "Bash".into(),
        },
    ];
    assert!(record(&world, ADA, thread, 0, bodies, None).is_err());
    assert!(frames(&world, thread).is_empty());
}

#[test]
fn harness_never_runs_or_adopts_an_agents_external_conversation() {
    let world = world();
    let outside = opened_outside(&world, ADA, world.agent);
    let said = Body::Post {
        author: Principal::Account(world.ada),
        text: "hello".into(),
    };
    record(&world, ADA, outside, 0, vec![said], None).unwrap();
    let resume = Op::Resume { thread: outside };
    world.chain.submit(signed(ADA), PROGRAM, &resume).unwrap();
    assert!(
        called(&world.chain).is_empty(),
        "neither a recorded post nor Resume asks a model"
    );
    let reached = world.mention("m1", "hello");
    assert_ne!(
        reached, outside,
        "a mention reaches a conversation harness runs"
    );
    assert_eq!(frames(&world, outside).len(), 1);
}

#[test]
fn a_heard_input_is_not_recorded() {
    let world = world();
    let thread = opened_outside(&world, ADA, keeper(&world));
    let envelope = crate::Envelope {
        author: Principal::Account(world.ada),
        name: "Ada".into(),
        client: None,
        why: crate::HeardWhy::Mention,
        place: crate::Spot {
            resource: ::conversations::Resource::new(chat::PROGRAM, "room", "general"),
            post: None,
            label: None,
        },
        seq: Some(1),
        thread: None,
        threads: true,
        text: "claimed".into(),
        names: None,
    };
    let heard = Body::Heard {
        items: vec![crate::HeardInput {
            envelope,
            via: crate::Via::Heard,
        }],
    };
    let refused = record(&world, ADA, thread, 0, vec![heard], None).unwrap_err();
    assert!(
        format!("{refused:?}").contains("heard input"),
        "{refused:?}"
    );
    assert!(frames(&world, thread).is_empty());
}

#[test]
fn closing_one_ends_what_it_was_forming() {
    let world = world();
    let thread = opened_outside(&world, ADA, keeper(&world));
    record(&world, ADA, thread, 0, Vec::new(), Some(running_bash())).unwrap();
    let close = Op::Close { thread };
    world.chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    let closed = row(&world, thread);
    assert!(closed.closed);
    assert_eq!(closed.asking, Asking::Idle);
    assert_eq!(forming_now(&world, thread), None);
    let late = record(&world, ADA, thread, 0, vec![notice("late")], None).unwrap_err();
    assert!(format!("{late:?}").contains("is closed"), "{late:?}");
}

#[test]
fn a_light_input_is_not_recorded() {
    let world = world();
    let thread = opened_outside(&world, ADA, keeper(&world));
    #[allow(deprecated)]
    let light = Body::Light {
        author: Principal::Account(world.bo),
        text: "👍".into(),
    };
    assert!(record(&world, ADA, thread, 0, vec![light], None).is_err());
    assert!(frames(&world, thread).is_empty());
}

#[test]
fn a_recorded_draft_files_its_posts_place_and_a_new_draft_drops_it_unrun() {
    let world = world();
    let claude = keeper(&world);
    let thread = opened_outside(&world, ADA, claude);
    let post = Said::ToolUse {
        id: "p1".into(),
        name: "post".into(),
        input: r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":"Hel"#
            .into(),
    };
    let forming = Partial {
        said: vec![post],
        ..Partial::new(Wire::Harness)
    };
    record(&world, ADA, thread, 0, Vec::new(), Some(forming)).unwrap();
    let filed = |world: &World| {
        let host = world.chain.host(PROGRAM);
        let ctx = host.exec(world.chain.env(PROGRAM));
        (crate::state::POST_PLACES.get(&ctx, &(thread, "p1".to_owned()))).unwrap()
    };
    let general = ::conversations::Address::of(chat::room("general"));
    assert_eq!(filed(&world), Some(Some(Place::of(general, None))));
    record(&world, ADA, thread, 0, Vec::new(), Some(running_bash())).unwrap();
    assert_eq!(filed(&world), None);
}
