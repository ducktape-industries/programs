//! task beside the real chat and conversations on one chain: a task opened for a message shows in the
//! conversation the message was said in, as conversations answers `Linking`, though nobody there
//! writes the task's link, and a task's link with a message's number after it is called by what was
//! said, whichever program keeps the conversations.
use std::collections::BTreeMap;

use ::program::within::Sealed;
use ::program::{MockChain, MockHost, Origin};
use messaging_trait::{Address, Post, Said};

use crate::tests::{CROSSPOND, TALKS, crosspond_answers};
use crate::*;

const ADA: &[u8] = b"ada";
const ROOM: &str = "general";
const ASKED: &str = "ada-asked";

pub(crate) fn ada() -> Origin {
    Origin::Signed(ADA.to_vec())
}

/// Which program keeps the conversations.
pub(crate) enum Talks {
    Conversations,
    Another,
}

pub(crate) fn chain(talks: Talks) -> MockChain {
    let roles = MockHost::roles_with(abi::role::CROSSPOND, CROSSPOND);
    let roles = MockHost::roles_and(roles, outside_trait::NAME, feeds::PROGRAM);
    let mut chain = MockChain::founded(roles);
    identity_role::mock::answer_identity(&chain);
    chain.seat::<access::Access>(access::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<chat::Chat>(chat::PROGRAM);
    let is_conversations = matches!(talks, Talks::Conversations);
    match talks {
        Talks::Conversations => chain.seat::<conversations::Conversations>(TALKS),
        Talks::Another => chain.seat::<other_messaging::Board>(TALKS),
    };
    chain.seat_awaiting::<feeds::Feeds>(feeds::PROGRAM);
    chain.seat::<Task>(PROGRAM);
    chain.register(access::PROGRAM, 903);
    chain.register(scheduler::PROGRAM, 904);
    chain.register(TALKS, 905);
    chain.register(chat::PROGRAM, 906);
    chain.register(PROGRAM, 907);
    chain.register(feeds::PROGRAM, 908);
    chain.hold(ADA, 1);
    for asker in [TALKS, PROGRAM, feeds::PROGRAM] {
        let answers = Box::new(crosspond_answers);
        let mut host = chain.host(asker).borrow_mut();
        host.siblings.insert(CROSSPOND.into(), answers);
    }
    // chat keeps its rooms' words with conversations by name, and tells no other program its rooms
    if is_conversations {
        chain.init(chat::PROGRAM, &()).unwrap();
    }
    chain.init(PROGRAM, &()).unwrap();
    // a program some of whose roles nobody fills does what init owes in the next block
    chain.at(3, 0);
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    crate::state::NEXT.put(&ctx, &1104);
    drop(ctx);
    chain
}

fn general() -> messaging_trait::Address {
    messaging_trait::Address::of(messaging_trait::Resource::new(chat::PROGRAM, "room", ROOM))
}

fn asked_in_the_room(chain: &MockChain) -> u64 {
    let create = chat::Op::CreateChannel {
        channel_id: ROOM.into(),
        name: ROOM.into(),
        post_policy: chat::PostPolicy::Open,
    };
    chain.submit(ada(), chat::PROGRAM, &create).unwrap();
    said(
        chain,
        general(),
        ASKED,
        "show the work where it was asked for",
    )
}

/// Ada says it there; the number it got.
fn said(chain: &MockChain, at: Address, message_id: &str, text: &str) -> u64 {
    posted(chain, ada(), at, message_id, Said::typed(text))
}

/// A task's news, told in its conversation by whoever sends it; the number it got.
fn noticed(chain: &MockChain, by: Origin, message_id: &str) -> u64 {
    let notice = messaging_trait::Notice {
        kind: "task".into(),
        group: "task-1104".into(),
        subject: "ship the feed".into(),
        link: None,
        status: messaging_trait::Status::Note,
        detail: "opened".into(),
        concerns: Vec::new(),
    };
    let said = Said::Notice {
        notice,
        text: None,
        by: None,
    };
    posted(chain, by, Address::of(resource(1104)), message_id, said)
}

fn posted(chain: &MockChain, by: Origin, at: Address, message_id: &str, said: Said) -> u64 {
    let post = messaging_trait::Op::Post(Post {
        at,
        message_id: message_id.into(),
        said,
        author: None,
    });
    let post = Sealed::of::<messaging_trait::Op>(&post);
    chain.submit(by, TALKS, &post).unwrap();
    let asked = messaging_trait::Query::Message {
        message_id: message_id.into(),
        reader: None,
    };
    let asked = Sealed::of::<messaging_trait::Op>(&asked);
    match chain.query(TALKS, &asked).unwrap() {
        messaging_trait::Reply::Message(Some(message)) => message.seq,
        other => panic!("the message ada posted is there: {other:?}"),
    }
}

fn linking(chain: &MockChain) -> Vec<resource_trait::Linking> {
    let every = resource_trait::Between {
        from: 0,
        before: None,
    };
    let asked = conversations::Query::Linking {
        at: general(),
        between: vec![every],
        page: PageRequest::every(),
    };
    match chain.query(TALKS, &asked).unwrap() {
        conversations::Reply::Linking(told) => {
            let read = |one: abi::open::Open<resource_trait::Linking>| one.read();
            told.items.into_iter().filter_map(read).collect()
        }
        other => panic!("Linking answers what links a room's messages: {other:?}"),
    }
}

#[test]
fn a_task_shows_in_the_room_it_was_asked_for_in_though_nobody_writes_its_link_there() {
    let chain = chain(Talks::Conversations);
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
    let the_task = resource_trait::Linking {
        root: seq,
        seq,
        link: "duck://net-725bcad1/@ducktape-industries/task/1104".into(),
    };
    assert_eq!(linking(&chain), [the_task]);
}

fn labels(chain: &MockChain, paths: Vec<Vec<String>>) -> BTreeMap<Vec<String>, Option<String>> {
    let asked = Query::LinkPreviews(::store::labels::LinkPreviews {
        paths,
        page: PageRequest::every(),
    });
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::LinkPreviews(page) => page.items.into_iter().collect(),
        other => panic!("link_previews answers a page of labels: {other:?}"),
    }
}

#[test]
fn a_task_link_with_a_number_after_it_is_called_by_what_was_said_in_the_tasks_conversation() {
    for talks in [Talks::Conversations, Talks::Another] {
        a_link_is_called_by_what_was_said(&chain(talks));
    }
}

fn a_link_is_called_by_what_was_said(chain: &MockChain) {
    for title in ["ship the feed", "nobody spoke here"] {
        let open = Op::Open {
            title: title.into(),
            owner: Some(1),
            requester: Some(1),
            now: "opened".into(),
            links: Vec::new(),
            brief: String::new(),
        };
        chain.submit(ada(), PROGRAM, &open).unwrap();
    }
    let its_talk = Address::of(resource(1104));
    let said = said(chain, its_talk, "which", "which **colour**?\n\nred or blue");
    let [told, claimed] = [
        ("told", Origin::Program(PROGRAM.into())),
        ("claimed", ada()),
    ]
    .map(|(message_id, by)| noticed(chain, by, message_id));
    let link = |task: u32, seq: u64| vec![task.to_string(), seq.to_string()];
    let paths = vec![
        link(1104, said),
        link(1104, told),
        link(1104, claimed),
        link(1104, said + 9),
        link(1105, 1),
        link(9, 1),
    ];
    let labelled = labels(chain, paths);
    let words = "ship the feed · account 1: which colour?";
    assert_eq!(labelled[&link(1104, said)].as_deref(), Some(words));
    let words = "ship the feed · opened";
    assert_eq!(labelled[&link(1104, told)].as_deref(), Some(words));
    let words = "ship the feed · account 1: opened";
    assert_eq!(labelled[&link(1104, claimed)].as_deref(), Some(words));
    assert_eq!(labelled[&link(1104, said + 9)], None, "no such message");
    assert_eq!(labelled[&link(1105, 1)], None, "nothing was said there");
    assert_eq!(labelled[&link(9, 1)], None, "no such task");
}
