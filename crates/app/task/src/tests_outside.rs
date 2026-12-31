//! task beside the real feeds on one chain: an address of the web is linked as the thing it is here, which is
//! there for as long as a task that everyone reads links it.
use ::program::MockChain;

use crate::tests_linking::{Talks, ada, chain};
use crate::*;

const FILE: &str = "https://www.figma.com/design/AbC/Landing-page?node-id=0-1";
const THE_FILE_AT_ANOTHER_SPOT: &str = "https://figma.com/file/AbC?node-id=9-9";
const PAGE: &str = "duck://example-0a1b2c3d/@ducktape-industries/pages/1795920001";

fn send(chain: &MockChain, op: Op) {
    chain.submit(ada(), PROGRAM, &op).unwrap();
}

fn open(chain: &MockChain, links: &[&str]) {
    send(
        chain,
        Op::Open {
            title: "Draw the landing page".into(),
            owner: Some(1),
            requester: Some(1),
            now: String::new(),
            links: links.iter().map(|link| (*link).to_owned()).collect(),
            brief: String::new(),
        },
    );
}

fn links(chain: &MockChain, task: TaskId) -> Vec<String> {
    let page = PageRequest::first(50);
    match chain.query(PROGRAM, &Query::KindedLinks { task, page }) {
        Ok(Reply::KindedLinks(links)) => links.items.into_iter().map(|(link, _)| link).collect(),
        other => panic!("KindedLinks answers what a task links: {other:?}"),
    }
}

fn thing(chain: &MockChain) -> Option<feeds::Thing> {
    let address = FILE.to_owned();
    match chain.query(feeds::PROGRAM, &feeds::Query::Thing { address }) {
        Ok(feeds::Reply::Thing(thing)) => thing.map(|thing| thing.read().unwrap()),
        other => panic!("Thing answers a thing: {other:?}"),
    }
}

#[test]
fn an_address_is_linked_as_its_thing_which_is_there_while_a_task_links_it() {
    let chain = chain(Talks::Conversations);
    open(&chain, &[FILE, PAGE]);
    let file = thing(&chain).unwrap();
    assert_eq!((file.title.as_str(), file.by), ("Landing page", 1));
    assert_eq!(file.opens, FILE);
    let its_link = format!("duck://net-725bcad1/{}", file.link);
    assert!(links(&chain, 1104).contains(&its_link), "{its_link}");
    assert_eq!(links(&chain, 1104).len(), 2);

    open(&chain, &[&its_link]);
    let again = Op::Link {
        task: 1104,
        link: THE_FILE_AT_ANOTHER_SPOT.into(),
    };
    send(&chain, again);
    assert_eq!(links(&chain, 1104).len(), 2);
    assert_eq!(thing(&chain).unwrap().opens, THE_FILE_AT_ANOTHER_SPOT);

    let finished = Op::SetStatus {
        task: 1105,
        status: Status::Done,
    };
    send(&chain, finished);
    let unlinked = |task: TaskId, link: &str| Op::Unlink {
        task,
        link: link.into(),
    };
    send(&chain, unlinked(1104, FILE));
    assert_eq!(links(&chain, 1104), [PAGE]);
    assert!(thing(&chain).is_some(), "the finished task links it");
    send(&chain, unlinked(1105, &its_link));
    assert_eq!(thing(&chain), None);
}

#[test]
fn a_task_that_links_a_thing_first_hears_what_is_said_there() {
    let chain = chain(Talks::Conversations);
    open(&chain, &[FILE]);
    let talk = thing(&chain).unwrap().talk;
    let there = messaging_trait::Address::of(feeds::web(feeds::PROGRAM, &talk));
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let taken = crate::heard::taken_in(&ctx, std::slice::from_ref(&there)).unwrap();
    assert_eq!(taken, [(there, resource(1104))]);
}
