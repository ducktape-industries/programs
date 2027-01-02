//! Where an answer is heard as it forms and by whom: at the node its call is named to, under the
//! turn it has there, by the accounts its ask names, until the call ends.
use ::program::within::Sealed;
use harness_provider_trait::{self as provider, Feed};
use model_wire::forming::{Forming, Hears, Lands};

use super::*;
use crate::feed::{self, Hearing, LiveFeed};

fn asks_heard_by(chain: &MockChain, hears: Hears) {
    let forming = Forming {
        lands: Lands::Whole,
        hears,
    };
    let op = Op::Request {
        provider: "anthropic".into(),
        prefer: Some("a".into()),
        head: Head {
            method: Method::Post,
            target: "/turn".into(),
            headers: vec![forming.header()],
        },
        body: Vec::new(),
        delivery: streamed(),
        wait: None,
    };
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), HARNESS, &Fake::Call(op))
        .unwrap();
}

fn heard_at(chain: &MockChain, asker: &str) -> Option<([u8; 32], Hearing)> {
    let delivery = streamed();
    let by_name = Query::LiveFeed {
        requester: asker.into(),
        delivery: delivery.clone(),
    };
    let Reply::LiveFeed(by_name) = chain.query(PROGRAM, &by_name).unwrap() else {
        panic!("LiveFeed answers LiveFeed");
    };
    let asked = Sealed::of::<provider::Op>(&provider::Query::Feed { delivery });
    let said = chain.query_as(Origin::Program(asker.into()), PROGRAM, &asked);
    let provider::Reply::Feed(feed) = said.unwrap() else {
        panic!("Feed says where an answer is heard");
    };
    let told = feed.map(|Feed { lane, node, ask }| LiveFeed { lane, node, ask });
    assert_eq!(
        by_name, told,
        "whoever asks by name hears what the asker is told"
    );
    let LiveFeed { lane, node, ask } = told?;
    assert_eq!(lane, feed::lane(PROGRAM));
    Some((node.try_into().unwrap(), abi::decode(&ask).unwrap()))
}

fn may_hear(chain: &MockChain, node: [u8; 32], hearing: Hearing, key: &[u8]) -> bool {
    let asked = Query::MayHear {
        call: hearing.call,
        turn: hearing.turn,
        node: node.to_vec(),
        key: key.to_vec(),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::MayHear(scheme) => scheme == Some(Scheme::Ed25519),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_answer_is_heard_at_the_node_and_turn_its_call_has_now_until_it_ends() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    asks_heard_by(&chain, Hears::Everyone);
    let (node, first) = heard_at(&chain, HARNESS).unwrap();
    assert_eq!((node, first.turn), (NODE, 1));
    assert!(may_hear(&chain, NODE, first, OWNER_KEY));
    assert!(!may_hear(&chain, OTHER, first, OWNER_KEY));
    assert_eq!(heard_at(&chain, STRANGER), None);

    chain.at(2, 0);
    node_says(&chain, NODE, &denied(&chain, first.call, None)).unwrap();
    let (node, second) = heard_at(&chain, HARNESS).unwrap();
    assert_eq!((node, second.call, second.turn), (OTHER, first.call, 2));
    assert!(second.since >= first.since);
    assert!(may_hear(&chain, OTHER, second, OWNER_KEY));
    assert!(!may_hear(&chain, NODE, first, OWNER_KEY));
    assert!(!may_hear(&chain, OTHER, first, OWNER_KEY));

    chain.at(3, 0);
    let end = Report::End {
        events: 0,
        end: End::Complete(answered_with(200)),
        evidence: evidence(Use::Completed),
    };
    node_says(&chain, OTHER, &on_attempt(&chain, second.call, end)).unwrap();
    assert_eq!(heard_at(&chain, HARNESS), None);
    assert!(!may_hear(&chain, OTHER, second, OWNER_KEY));
}

#[test]
fn only_the_accounts_an_ask_names_hear_its_answer() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    let owner = account_of(&chain, OWNER_KEY);
    asks_heard_by(&chain, Hears::Accounts(vec![owner]));
    let (node, hearing) = heard_at(&chain, HARNESS).unwrap();
    let hear =
        [OWNER_KEY, OTHER_KEY, b"no account's key"].map(|key| may_hear(&chain, node, hearing, key));
    assert_eq!(hear, [true, false, false]);
}

#[test]
fn everyone_is_every_account_and_an_ask_that_names_nobody_is_heard_nowhere() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    asks_heard_by(&chain, Hears::Nobody);
    assert_eq!(heard_at(&chain, HARNESS), None);
    let silent = Hearing {
        call: 1,
        turn: 1,
        since: 0,
    };
    assert!(!may_hear(&chain, NODE, silent, OWNER_KEY));
    asks_heard_by(&chain, Hears::Everyone);
    let (node, hearing) = heard_at(&chain, HARNESS).unwrap();
    let hear =
        [OWNER_KEY, OTHER_KEY, b"no account's key"].map(|key| may_hear(&chain, node, hearing, key));
    assert_eq!(hear, [true, true, false]);
}
