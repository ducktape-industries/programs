//! Recorded model failures reach their manager without changing the stopped conversation.
use super::*;
use crate::state::THREADS;

fn reject(chain: &MockChain) {
    let (request, _) = open_request(chain);
    let error = json!({"type":"error","error":{"type":"invalid_request_error","message":"malformed request"}});
    answer(chain, request.id, Answer::Output(response(400, error)));
}

#[test]
fn a_human_manager_receives_a_direct_notice_naming_the_error_and_explicit_retry() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "held work", Some(WINDOW));
    chain.at(3, 0);
    reject(chain);
    chain.at(5, 0);
    let abi::role::identity::Reply::Account(Some(account)) = chain
        .query(
            identity::PROGRAM,
            &abi::role::identity::Query::OfProgram(PROGRAM.into()),
        )
        .unwrap()
    else {
        panic!()
    };
    let channel_id = chat::dm_channel_id(account, world.ada);
    let chat::Reply::Roots(page) = chain
        .query(
            chat::PROGRAM,
            &chat::Query::Roots {
                channel_id,
                viewer: vec![],
                page: PageRequest::default(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    let message = &page.items[0];
    let notice = message.notice().unwrap();
    assert_eq!(notice.concerns, vec![world.ada]);
    assert!(notice.detail.contains(&format!("thread {thread}")));
    assert!(notice.detail.contains("malformed request"));
    assert!(
        notice
            .detail
            .contains(&format!("Retry {{ thread: {thread} }}"))
    );
    assert!(assigned(chain, SERVICE).is_empty());
}

#[test]
fn an_agent_manager_hears_exhaustion_and_reporting_does_not_replenish_it() {
    let world = world();
    let chain = &world.chain;
    let create = identity::Op::CreateAgent {
        name: "Chief".into(),
    };
    let chief = number(identity_op(chain, ADA, create).unwrap());
    scripted(chain, chief, CONFIG);
    let thread = world.opened("m1", "keep this work", Some(WINDOW));
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    let managed = ThreadRow {
        manager: chief,
        ..thread_row(chain, thread)
    };
    THREADS.put(&ctx, &thread, &managed);
    let mut height = 3;
    for attempt in 1..=crate::resume::AUTOMATIC_RETRIES + 1 {
        chain.at(height, 0);
        let (request, _) = open_request(chain);
        let error =
            json!({"type":"error","error":{"type":"rate_limit_error","message":"pool rejected"}});
        answer(chain, request.id, Answer::Output(response(429, error)));
        height += (1u64 << (attempt - 1)) + 1;
    }
    chain.at(height, 0);
    let Reply::Threads(page) = chain
        .query(
            PROGRAM,
            &Query::Threads {
                agent: chief,
                page: PageRequest::default(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    let manager = &page.items[0];
    let heard = frames(chain, manager.id);
    let line = heard
        .iter()
        .find_map(|body| match body {
            Body::Post { text, .. } if text.contains("pool rejected") => Some(text),
            _ => None,
        })
        .expect("the manager hears the failure");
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
    let requests = assigned(chain, SERVICE);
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
fn refused_manager_delivery_is_rebooked_after_chat_recovers() {
    let mut world = world();
    let thread = world.opened("m1", "held work", Some(WINDOW));
    world.chain.seat::<RefusingChat>(chat::PROGRAM);
    let chain = &world.chain;
    chain.at(3, 0);
    reject(chain);
    chain.at(5, 0);
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    assert!(!crate::state::REPORTING.has(&ctx, &world.ada));
    assert!(
        crate::state::REPORTS
            .get(&ctx, &(world.ada, thread))
            .unwrap()
            .is_some()
    );
    world.chain.seat::<chat::Chat>(chat::PROGRAM);
    let chain = &world.chain;
    chain.at(80, 0);
    let abi::role::identity::Reply::Account(Some(account)) = chain
        .query(
            identity::PROGRAM,
            &abi::role::identity::Query::OfProgram(PROGRAM.into()),
        )
        .unwrap()
    else {
        panic!()
    };
    let chat::Reply::Roots(page) = chain
        .query(
            chat::PROGRAM,
            &chat::Query::Roots {
                channel_id: chat::dm_channel_id(account, world.ada),
                viewer: vec![],
                page: PageRequest::default(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(page.items.len(), 1);
    assert!(
        page.items[0]
            .notice()
            .unwrap()
            .detail
            .contains(&format!("Retry {{ thread: {thread} }}"))
    );
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    assert!(
        crate::state::REPORTS
            .get(&ctx, &(world.ada, thread))
            .unwrap()
            .is_none()
    );
    assert!(assigned(chain, SERVICE).is_empty());
}
