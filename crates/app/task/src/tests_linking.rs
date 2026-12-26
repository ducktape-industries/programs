//! task beside the real chat and conversations on one chain: a task opened for a message shows in the
//! conversation the message was said in, as conversations answers `Linking`, though nobody there
//! writes the task's link.
use ::program::{Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx};

use crate::tests::crosspond_answers;
use crate::*;

const ADA: &[u8] = b"ada";
const ROOM: &str = "general";
const ASKED: &str = "ada-asked";

struct Harness;

impl Program for Harness {
    const NAME: &'static str = harness_contract::PROGRAM;
    type Op = harness_contract::Op;
    type Query = ();
    type Reply = ();

    fn execute(_: &ExecCtx, _: harness_contract::Op) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, _: ()) -> Result<(), Error> {
        Err(::program::invalid("this harness takes ops alone"))
    }
}

fn ada() -> Origin {
    Origin::Signed(ADA.to_vec())
}

fn chain() -> MockChain {
    let crosspond = crosspond_contract::PROGRAM;
    let mut chain = MockChain::founded(MockHost::roles_with(abi::role::CROSSPOND, crosspond));
    identity_contract::mock::answer_identity(&chain);
    chain.seat::<access::Access>(access::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<Harness>(harness_contract::PROGRAM);
    chain.seat::<chat::Chat>(chat::PROGRAM);
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.seat::<Task>(PROGRAM);
    chain.register(access::PROGRAM, 903);
    chain.register(scheduler::PROGRAM, 904);
    chain.register(conversations::PROGRAM, 905);
    chain.register(chat::PROGRAM, 906);
    chain.register(PROGRAM, 907);
    chain.hold(ADA, 1);
    for asker in [conversations::PROGRAM, PROGRAM] {
        let answers = Box::new(crosspond_answers);
        let mut host = chain.host(asker).borrow_mut();
        host.siblings.insert(crosspond.into(), answers);
    }
    chain.init(chat::PROGRAM, &()).unwrap();
    chain.init(PROGRAM, &()).unwrap();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    crate::state::NEXT.put(&ctx, &1104);
    drop(ctx);
    chain
}

fn general() -> conversations::Address {
    conversations::Address::of(conversations::Resource::new(chat::PROGRAM, "room", ROOM))
}

fn asked_in_the_room(chain: &MockChain) -> u64 {
    let create = chat::Op::CreateChannel {
        channel_id: ROOM.into(),
        name: ROOM.into(),
        post_policy: chat::PostPolicy::Open,
    };
    chain.submit(ada(), chat::PROGRAM, &create).unwrap();
    let post = conversations::Op::PostText {
        at: general(),
        message_id: ASKED.into(),
        text: "show the work where it was asked for".into(),
    };
    chain.submit(ada(), conversations::PROGRAM, &post).unwrap();
    let asked = conversations::Query::MessageById {
        message_id: ASKED.into(),
    };
    match chain.query(conversations::PROGRAM, &asked).unwrap() {
        conversations::Reply::Message(Some(row)) => row.seq,
        other => panic!("the message ada posted is there: {other:?}"),
    }
}

fn linking(chain: &MockChain) -> Vec<conversations::Linking> {
    let every = conversations::Between {
        from: 0,
        before: None,
    };
    let asked = conversations::Query::Linking {
        at: general(),
        between: vec![every],
        page: PageRequest::every(),
    };
    match chain.query(conversations::PROGRAM, &asked).unwrap() {
        conversations::Reply::Linking(told) => {
            let read = |one: abi::open::Open<conversations::Linking>| one.read();
            told.items.into_iter().filter_map(read).collect()
        }
        other => panic!("Linking answers what links a room's messages: {other:?}"),
    }
}

#[test]
fn a_task_shows_in_the_room_it_was_asked_for_in_though_nobody_writes_its_link_there() {
    let chain = chain();
    let seq = asked_in_the_room(&chain);
    assert!(linking(&chain).is_empty());
    let open = Op::OpenUnder {
        title: "show tasks where they were asked for".into(),
        owner: Some(1),
        requester: Some(1),
        now: "opened".into(),
        links: Vec::new(),
        brief: "A task shows under the message it was asked for in.".into(),
        parent: format!("@ducktape-industries/chat/{ROOM}/{seq}"),
    };
    chain.submit(ada(), PROGRAM, &open).unwrap();
    let the_task = conversations::Linking {
        root: seq,
        seq,
        link: "duck://net-725bcad1/@ducktape-industries/task/1104".into(),
    };
    assert_eq!(linking(&chain), [the_task]);
}
