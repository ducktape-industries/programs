//! The crosspond role's read half: a node asks it which links reach a network, and what each one
//! is, to know whose people it lets into a live room. How a link is opened, proved and carried is
//! between the two networks' own programs. [`run`] checks every rule below.

use abi::carrier::crosspond::{Answer, Link, LinkId, Read};
use abi::{NetworkId, carrier};
use program::{MockChain, Program};

use crate::carried;

pub trait Fixture {
    type Program: Program;

    // the program seated under the crosspond role, with no link
    fn chain(&self) -> MockChain;

    // this network comes to hold a link to `network`, by `name`
    fn link(&self, chain: &MockChain, network: NetworkId, name: &str) -> LinkId;
}

pub fn run(fixture: &impl Fixture) {
    a_link_no_one_made_is_none(fixture);
    a_link_names_the_network_it_reaches(fixture);
    to_answers_each_link_to_one_network_and_no_other(fixture);
    to_answers_the_same_links_whatever_the_page(fixture);
}

const NEAR: NetworkId = [0x22; 32];
const FAR: NetworkId = [0x33; 32];

fn read<F: Fixture>(chain: &MockChain, read: Read) -> Answer {
    let role = chain
        .env("reader")
        .roles
        .bound(abi::role::CROSSPOND)
        .unwrap()
        .clone();
    let asked = carrier::Read::Crosspond(read.clone());
    let host = chain.host(&role);
    match carried::<F::Program>(host, chain.env(role.clone()), asked) {
        Ok(carrier::Answer::Crosspond(answer)) => answer,
        other => panic!("crosspond: {read:?} is answered by crosspond's answer, not {other:?}"),
    }
}

fn link<F: Fixture>(chain: &MockChain, link: LinkId) -> Option<Link> {
    match read::<F>(chain, Read::Link { link }) {
        Answer::Link(link) => link,
        other => panic!("crosspond: Link is answered by Link, not {other:?}"),
    }
}

fn to<F: Fixture>(chain: &MockChain, network: NetworkId, limit: Option<u32>) -> Vec<LinkId> {
    let (mut found, mut after) = (Vec::new(), None);
    loop {
        let asked = Read::To {
            network,
            after,
            limit,
        };
        let Answer::Linked { links, next } = read::<F>(chain, asked) else {
            panic!("crosspond: To is answered by Linked");
        };
        if let Some(limit) = limit {
            assert!(
                links.len() <= limit as usize,
                "crosspond: a page of To holds at most `limit`"
            );
        }
        found.extend(links);
        let Some(next) = next else { return found };
        assert!(
            Some(next) > after,
            "crosspond: `next` moves on, or a node pages for ever"
        );
        after = Some(next);
    }
}

pub fn a_link_no_one_made_is_none<F: Fixture>(fixture: &F) {
    let chain = fixture.chain();
    assert_eq!(link::<F>(&chain, 1), None);
    assert!(to::<F>(&chain, NEAR, None).is_empty());
}

pub fn a_link_names_the_network_it_reaches<F: Fixture>(fixture: &F) {
    let chain = fixture.chain();
    for (network, name) in [(NEAR, "near"), (FAR, "far")] {
        let made = fixture.link(&chain, network, name);
        let row = link::<F>(&chain, made).expect("crosspond: a link it holds is answered");
        assert_eq!(
            (row.network, row.name.as_str(), row.closed),
            (network, name, false),
            "crosspond: a new link's network, name and that it is open"
        );
    }
}

pub fn to_answers_each_link_to_one_network_and_no_other<F: Fixture>(fixture: &F) {
    let chain = fixture.chain();
    let near = fixture.link(&chain, NEAR, "near");
    let far = fixture.link(&chain, FAR, "far");
    let again = fixture.link(&chain, NEAR, "near again");
    let mut both = to::<F>(&chain, NEAR, None);
    both.sort_unstable();
    let mut made = [near, again];
    made.sort_unstable();
    assert_eq!(both, made, "crosspond: every link to the network");
    assert_eq!(to::<F>(&chain, FAR, None), [far]);
}

pub fn to_answers_the_same_links_whatever_the_page<F: Fixture>(fixture: &F) {
    let chain = fixture.chain();
    for name in ["one", "two", "three"] {
        fixture.link(&chain, NEAR, name);
        fixture.link(&chain, FAR, name);
    }
    let whole = to::<F>(&chain, NEAR, None);
    assert_eq!(whole.len(), 3);
    for limit in 1..=4 {
        assert_eq!(
            to::<F>(&chain, NEAR, Some(limit)),
            whole,
            "crosspond: To by {limit} a page"
        );
    }
}
