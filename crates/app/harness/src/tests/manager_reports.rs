//! Recorded model failures reach a manager harness runs; a person who manages is sent nothing.
use super::*;
use crate::state::THREADS;

fn reject(chain: &MockChain) {
    let (request, _) = open_request(chain);
    let error = json!({"type":"error","error":{"type":"invalid_request_error","message":"messages.0.content: malformed request"}});
    answer(chain, &request, Answer::Output(response(400, error)));
}

fn harness_dm(world: &World) -> String {
    let asked = identity_contract::Query::OfProgram {
        program: PROGRAM.into(),
    };
    let identity_contract::Reply::Number(Some(account)) =
        world.chain.query(identity::PROGRAM, &asked).unwrap()
    else {
        panic!()
    };
    chat::dm_channel_id(account, world.ada)
}

#[test]
fn a_human_manager_is_sent_nothing_and_final_errors_keeps_the_failure() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "held work", Some(WINDOW));
    chain.at(3, 0);
    reject(chain);
    chain.at(5, 0);
    let asked = chat::Query::Channel {
        channel_id: harness_dm(&world),
    };
    let opened = matches!(
        chain.query(chat::PROGRAM, &asked),
        Ok(chat::Reply::Channel(Some(_)))
    );
    assert!(!opened, "harness opens no room with the person");
    let Reply::FinalErrors(page) = chain
        .query(
            PROGRAM,
            &Query::FinalErrors {
                agent: world.agent,
                page: PageRequest::default(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(page.items[0].thread, thread);
    assert!(page.items[0].text.contains("malformed request"));
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    assert!(crate::state::REPORTS.all(&ctx).unwrap().is_empty());
    assert!(called(chain).is_empty());
}

fn managed_by_an_agent(world: &World, thread: u64) -> ThreadRow {
    let chain = &world.chain;
    let create = identity::Op::CreateAgent {
        name: "Chief".into(),
    };
    let chief = number(identity_op(chain, ADA, create).unwrap());
    scripted(chain, chief, CONFIG);
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    let managed = ThreadRow {
        manager: chief,
        ..thread_row(chain, thread)
    };
    THREADS.put(&ctx, &thread, &managed);
    managed
}

fn heard_by(chain: &MockChain, manager: u64, words: &str) -> String {
    let asked = Query::Threads {
        agent: manager,
        page: PageRequest::default(),
    };
    let Reply::Threads(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    let heard = frames(chain, page.items[0].id).into_iter();
    let mut lines = heard.filter_map(|body| match body {
        Body::Post { text, .. } if text.contains(words) => Some(text),
        _ => None,
    });
    lines.next().expect("the manager hears it")
}

#[test]
fn an_agent_manager_hears_what_was_left_out_of_a_conversation_unsummarized() {
    let world = world();
    let chain = &world.chain;
    let config = Config {
        compact_at: Some(1000),
        ..scout()
    };
    commit(chain, ADA, CONFIG, &md(&config));
    let thread = world.opened("m1", "remember the plan", Some(WINDOW));
    chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "Noted." }]);
    model_says_after(chain, said, "end_turn", 1000);
    let row = managed_by_an_agent(&world, thread);
    world.agent_mention("m2", "and now?");
    chain.at(4, 0);
    reject(chain);
    chain.at(5, 0);
    world.mention("m3", "still there?");
    chain.at(7, 0);
    let line = heard_by(chain, row.manager, "could not be summarized");
    let asking = thread_row(chain, thread).asking;
    assert!(
        matches!(asking, Asking::Asked { .. }),
        "the manager hears it while the turn after it is still asked: {asking:?}"
    );
    assert!(line.contains(&format!("thread {thread}")), "{line}");
    assert!(line.contains("malformed request"), "{line}");
    assert!(line.contains("FramesFrom"), "{line}");
}

#[test]
fn an_agent_manager_hears_exhaustion_and_reporting_does_not_replenish_it() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "keep this work", Some(WINDOW));
    let managed = managed_by_an_agent(&world, thread);
    let mut height = 3;
    for attempt in 1..=crate::resume::AUTOMATIC_RETRIES + 1 {
        chain.at(height, 0);
        let (request, _) = open_request(chain);
        let error =
            json!({"type":"error","error":{"type":"rate_limit_error","message":"pool rejected"}});
        answer(chain, &request, Answer::Output(response(429, error)));
        height += (1u64 << (attempt - 1)) + 1;
    }
    chain.at(height, 0);
    let line = heard_by(chain, managed.manager, "pool rejected");
    assert!(line.contains(&format!("thread {thread}")));
    assert!(line.contains(&format!("Retry {{ thread: {thread} }}")));
    assert!(line.contains("3 automatic retries"));
    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    assert_eq!(thread_row(chain, thread).seen, managed.seen);
    let Reply::FinalErrors(page) = chain
        .query(
            PROGRAM,
            &Query::FinalErrors {
                agent: world.agent,
                page: PageRequest::default(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(page.items[0].thread, thread);
    let requests = called(chain);
    assert_eq!(
        requests.len(),
        1,
        "only the manager is asked, not the failed worker"
    );
}

struct RefusingChat;

impl ::program::Program for RefusingChat {
    const NAME: &'static str = chat::PROGRAM;
    type Op = chat::Op;
    type Query = chat::Query;
    type Reply = chat::Reply;

    fn execute(_: &::program::ExecCtx, _: Self::Op) -> Result<(), Error> {
        Err(::program::wrong_state("chat temporarily refuses delivery"))
    }

    fn query(ctx: &::program::QueryCtx, query: Self::Query) -> Result<Self::Reply, Error> {
        <chat::Chat as ::program::Program>::query(ctx, query)
    }
}

#[test]
fn a_report_chat_refused_goes_with_the_next_one_its_manager_is_owed() {
    let mut world = world();
    manager_only(&world);
    let open = chat::Op::CreateDmChannel {
        counterpart: world.agent,
        name: "direct".into(),
    };
    world
        .chain
        .submit(signed(BO), chat::PROGRAM, &open)
        .unwrap();
    let direct = chat::dm_channel_id(world.bo, world.agent);
    world.post(BO, &direct, "d1", "the key is in the drawer");
    world.chain.seat::<RefusingChat>(chat::PROGRAM);
    let chain = &world.chain;
    chain.at(3, 0);
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    assert!(!crate::state::REPORTING.has(&ctx, &world.ada));
    assert!(!crate::state::DROPPED.all(&ctx).unwrap().is_empty());
    world.chain.seat::<chat::Chat>(chat::PROGRAM);
    let chain = &world.chain;
    chain.submit(signed(BO), chat::PROGRAM, &open).unwrap();
    world.post(BO, &direct, "d2", "and the spare is under the mat");
    chain.at(5, 0);
    let ::conversations::Reply::Roots(page) = chain
        .query(
            ::conversations::PROGRAM,
            &::conversations::Query::Roots {
                at: ::conversations::Address::of(chat::room(&harness_dm(&world))),
                viewer: vec![],
                page: PageRequest::default(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(page.items.len(), 1);
    let detail = &page.items[0].notice().unwrap().detail;
    assert!(detail.contains("the key is in the drawer"), "{detail}");
    assert!(detail.contains("under the mat"), "{detail}");
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    assert!(crate::state::DROPPED.all(&ctx).unwrap().is_empty());
    assert!(called(chain).is_empty());
}
