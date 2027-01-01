//! A protocol role its program's code takes from every linked network: open with no port, and told to
//! that program as it comes to be so and as each link's other end is known.
use ::program::requires::{self, Stated, StatedEveryLink};

use super::carriage::{PROTOCOL, unlinked};
use super::*;
use crate::state::{EVERY_LINK, HEARING, UNSPOKEN};

fn runs(chain: &mut MockChain, every_link: Vec<StatedEveryLink>) {
    let stated = Stated {
        every_link,
        ..Stated::default()
    };
    every_program_carries(chain, requires::SECTION, &requires::write(&stated));
    let role = PROTOCOL.into();
    submit(chain, STRANGER, &Op::Spoken { role }).unwrap();
}

fn taken_from_every_link() -> Vec<StatedEveryLink> {
    let mut told = abi::encode(&Note::Linked(None));
    told.truncate(told.len() - abi::encode(&None::<LinkId>).len());
    vec![StatedEveryLink {
        role: PROTOCOL.into(),
        told,
    }]
}

fn takes(chain: &MockChain) -> Vec<LinkId> {
    let asked = Query::Takes {
        role: PROTOCOL.into(),
        after: None,
        limit: None,
    };
    ask(chain, &asked, |reply| match reply {
        Reply::Linked { links, .. } => Some(links),
        _ => None,
    })
}

fn opened_by(chain: &MockChain) -> Option<OpenedBy> {
    let asked = Query::OpenedBy {
        link: LINK,
        role: PROTOCOL.into(),
    };
    ask(chain, &asked, |reply| match reply {
        Reply::OpenedBy(opened_by) => Some(opened_by),
        _ => None,
    })
}

fn roles_of(chain: &MockChain) -> Vec<Vec<String>> {
    let asked = Query::Links {
        after: None,
        limit: None,
    };
    ask(chain, &asked, |reply| match reply {
        Reply::Links { links, .. } => Some(links.into_iter().map(|link| link.roles).collect()),
        _ => None,
    })
}

fn told(chain: &MockChain) -> Vec<String> {
    posts(chain).into_iter().map(|(_, text)| text).collect()
}

fn by_board(chain: &MockChain, op: &Op) {
    let board = Origin::Program(BOARD.into());
    chain.submit(board, PROGRAM, op).unwrap();
}

fn through_the_role(seq: u64) -> Packet {
    Packet {
        port: PROTOCOL.into(),
        ..post(seq)
    }
}

#[test]
fn a_change_of_what_the_role_speaks_reads_neither_declaration_out_of_the_code() {
    let mut chain = unlinked();
    let reads = |chain: &MockChain| {
        let work = chain.host(PROGRAM).borrow().work;
        (work.blob_stats, work.blob_gets, work.blob_reads)
    };
    let before = reads(&chain);
    runs(&mut chain, taken_from_every_link());
    assert_eq!(reads(&chain), before);
    assert!(EVERY_LINK.has(
        &chain.host(PROGRAM).query(chain.env(PROGRAM)),
        &PROTOCOL.to_owned()
    ));
}

#[test]
fn a_role_taken_from_every_link_opens_with_no_port_and_its_program_is_told_once() {
    let mut chain = unlinked();
    open(&chain, &[1, 2, 3, 4]);
    let built = there(vec![Epoch::seated(
        &[1, 2, 3, 4],
        vec![through_the_role(1), through_the_role(2)],
    )])
    .remove(0);
    header(&chain, &built).unwrap();
    deliver(&chain, 1, built.proven[..1].to_vec()).unwrap();
    assert_eq!(takes(&chain), Vec::<LinkId>::new());

    runs(&mut chain, taken_from_every_link());
    assert_eq!(takes(&chain), [LINK]);
    assert_eq!(opened_by(&chain), Some(OpenedBy::Program));
    assert_eq!(roles_of(&chain), [[PROTOCOL.to_owned()]]);
    assert_eq!(told(&chain), ["linked None"]);
    let role = PROTOCOL.into();
    submit(&chain, STRANGER, &Op::Spoken { role }).unwrap();
    assert_eq!(told(&chain), ["linked None"]);

    deliver(&chain, 1, built.proven[1..].to_vec()).unwrap();
    let receipts = receipts(&chain, LINK, 0);
    let refused = |at: usize| match &receipts[at].result {
        Some(Err(refusal)) => Some(refusal.reason.as_str()),
        _ => None,
    };
    assert_eq!(refused(0), Some(code::UNAUTHORIZED));
    assert_ne!(refused(1), Some(code::UNAUTHORIZED));
    assert!(receipts[1].result.is_some());
    let closed = Op::Close { link: LINK };
    vote(&chain, &closed).unwrap();
    assert_eq!(takes(&chain), Vec::<LinkId>::new());
    assert_eq!(roles_of(&chain), [Vec::<String>::new()]);
}

#[test]
fn each_link_is_told_to_the_program_once_its_other_end_is_known() {
    let mut chain = unlinked();
    runs(&mut chain, taken_from_every_link());
    vote(&chain, &opening(&[1, 2, 3, 4], None)).unwrap();
    assert_eq!(told(&chain), ["linked None"]);
    let opened = Epoch {
        opened: Some(opened_here(Some(LINK))),
        ..Epoch::seated(&[1, 2, 3, 4], Vec::new())
    };
    let built = there(vec![opened]).remove(0);
    let confirm = Op::Confirm {
        link: LINK,
        peer: THERE_LINK,
        header: built.header,
        opened: built.opened,
    };
    submit(&chain, STRANGER, &confirm).unwrap();
    assert_eq!(told(&chain), ["linked None", "linked Some(1)"]);
    vote(&chain, &opening(&[9], Some(THERE_LINK))).unwrap();
    assert_eq!(told(&chain)[2..], ["linked Some(2)"]);
    assert_eq!(takes(&chain), [LINK, LINK + 1]);
}

#[test]
fn a_port_shuts_no_link_out_of_a_role_taken_from_every_link() {
    let mut chain = unlinked();
    open(&chain, &[1, 2, 3, 4]);
    open_port(&chain, PROTOCOL, vec![LINK]);
    runs(&mut chain, taken_from_every_link());
    let port = |from: Vec<LinkId>| Op::Port {
        role: PROTOCOL.into(),
        from,
    };
    vote(&chain, &port(vec![LINK])).unwrap();
    assert_eq!(code_of(vote(&chain, &port(Vec::new()))), code::WRONG_STATE);
    assert_eq!(takes(&chain), [LINK]);
}

#[test]
fn a_role_closes_as_its_program_or_its_code_takes_it_from_every_link_no_more() {
    let mut chain = unlinked();
    open(&chain, &[1, 2, 3, 4]);
    runs(&mut chain, taken_from_every_link());
    let kept = EVERY_LINK.key(&PROTOCOL.to_owned());
    let another = EveryLink {
        program: PARKER.into(),
        told: Vec::new(),
    };
    let rows = chain.host(PROGRAM);
    (rows.borrow_mut().state).insert(kept.clone(), abi::encode(&another));
    assert_eq!(takes(&chain), Vec::<LinkId>::new());
    runs(&mut chain, taken_from_every_link());
    assert_eq!(takes(&chain), [LINK]);
    runs(&mut chain, Vec::new());
    assert_eq!(takes(&chain), Vec::<LinkId>::new());
    assert_eq!(raw(&chain, &kept), None);
}

#[test]
fn the_first_packet_sent_through_it_asks_what_the_other_end_speaks() {
    let mut chain = unlinked();
    open(&chain, &[1, 2, 3, 4]);
    let send = Op::SendFor {
        to: LINK,
        port: PROTOCOL.into(),
        op: vec![1],
        deadline: None,
        account: BOARD_ACCOUNT,
        told: None,
    };
    let key = (LINK, PROTOCOL.to_owned());
    let waits = |chain: &MockChain| {
        let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
        HEARING.has(&ctx, &key)
    };
    by_board(&chain, &send);
    assert!(!waits(&chain));
    runs(&mut chain, taken_from_every_link());
    by_board(&chain, &send);
    assert!(waits(&chain));
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    HEARING.remove(&ctx, &key);
    UNSPOKEN.insert(&ctx, &key);
    by_board(&chain, &send);
    assert!(!waits(&chain));
}
