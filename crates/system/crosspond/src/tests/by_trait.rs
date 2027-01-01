use ::program::implements::Called;
use ::program::within::Sealed;
use crosspond_trait::{
    CLOSED_KIND, Here, Known, LINKED_KIND, Links, Packet as Sent, Query as Ask, Reply as Said,
    Which, announced_at, closed, known,
};

use super::*;

const LISTENER: &str = "listener";

fn asked(chain: &MockChain, query: &Ask) -> Said {
    let sealed = Sealed::of::<crosspond_trait::Op>(query);
    chain.query(PROGRAM, &sealed).unwrap()
}

fn sends(chain: &MockChain, by: &str, text: &str) -> Result<Vec<u8>, Error> {
    let packet = Sent {
        to: LINK,
        role: PORT.into(),
        op: abi::encode(&Note::Post(text.into())),
        account: ALICE,
        told: None,
        about: Vec::new(),
    };
    let op = Sealed::of::<crosspond_trait::Op>(&crosspond_trait::Op::Send(packet));
    chain.submit(Origin::Program(by.into()), PROGRAM, &op)
}

fn announced(chain: &MockChain) -> Vec<subscriptions_trait::Announced> {
    let waiting = ::scheduler::Query::Waiting {
        after: None,
        limit: None,
    };
    let reply = chain.query(::scheduler::PROGRAM, &waiting).unwrap();
    let ::scheduler::Reply::Due { entries, .. } = reply else {
        panic!("the scheduler answered {reply:?}");
    };
    let told = entries.into_iter().filter(|entry| entry.target == LISTENER);
    let read =
        told.map(
            |entry| match Called::opened::<subscriptions_trait::Op, _>(&entry.payload) {
                Some(subscriptions_trait::Op::Announce { announced, .. }) => announced,
                other => panic!("{other:?}"),
            },
        );
    let of_links = |said: &subscriptions_trait::Announced| said.addresses[0].starts_with(PROGRAM);
    read.filter(of_links).collect()
}

#[test]
fn a_caller_reads_the_links_and_this_network_without_knowing_what_keeps_them() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    let link = link_of(&chain, LINK).unwrap();
    let ask = Ask::Link {
        link: LINK,
        role: None,
    };
    let Said::Link(Some(told)) = asked(&chain, &ask) else {
        panic!("the link is kept");
    };
    let called = told
        .called
        .clone()
        .expect("a linked network is called something here");
    assert!(link.refused.is_some(), "no computer carries it");
    let kept = Link {
        refused: None,
        ..link.clone()
    };
    assert_eq!(told.link, kept);
    for which in [Which::Called(called), Which::To(link.network)] {
        let ask = Ask::Links {
            which,
            after: None,
            limit: None,
        };
        let page = Links {
            links: vec![LINK],
            next: None,
        };
        assert_eq!(asked(&chain, &ask), Said::Links(page));
    }
    let Said::Here(Here { network, .. }) = asked(&chain, &Ask::Here) else {
        panic!("this network is told");
    };
    assert_eq!(network, HERE);
}

#[test]
fn only_the_program_that_fills_the_role_sends_in_it_and_is_told_the_packets_number() {
    let chain = chain();
    open(&chain, &[1, 2, 3, 4]);
    let refused = sends(&chain, PARKER, "not mine");
    assert_eq!(code_of(refused), code::UNAUTHORIZED);
    for expected in 1..=2u64 {
        let number = sends(&chain, BOARD, "hello").unwrap();
        assert_eq!(abi::decode::<u64>(&number).unwrap(), expected);
    }
    assert_eq!(outbound(&chain, LINK, 0).len(), 2);
}

fn listened_to() -> MockChain {
    let heard = (subscriptions_trait::NAME.to_owned(), LISTENER.to_owned());
    let filled = roles();
    let kept = filled
        .iter()
        .map(|(role, at)| (role.to_owned(), at.clone()));
    chain_with(kept.chain([heard]).collect())
}

#[test]
fn a_link_is_announced_once_as_its_other_end_is_known_and_once_as_it_closes() {
    let chain = listened_to();
    vote(&chain, &opening(&[1, 2, 3, 4], None)).unwrap();
    assert_eq!(announced(&chain), [], "nobody there has answered");
    let link = open(&chain, &[1, 2, 3, 4]);
    vote(&chain, &Op::Close { link }).unwrap();
    vote(&chain, &Op::Close { link }).unwrap();
    let [opened, shut] = announced(&chain).try_into().unwrap();
    let address = announced_at(&PROGRAM.to_owned(), link).unwrap();
    for said in [&opened, &shut] {
        assert_eq!(said.addresses, std::slice::from_ref(&address));
    }
    assert_eq!((&*opened.kind, &*shut.kind), (LINKED_KIND, CLOSED_KIND));
    let network = THERE;
    assert_eq!(known(&opened.event).unwrap(), Known { link, network });
    assert_eq!(closed(&shut.event).unwrap(), link);
}

fn of_packets(chain: &MockChain) -> Vec<(String, String, bool)> {
    let below_a_link = format!("{PROGRAM}/{}/", crosspond_trait::LINK);
    let read = announced(chain).into_iter().flat_map(|said| {
        let at = said.addresses.into_iter();
        at.map(move |address| (address, said.kind.clone(), said.closed))
    });
    read.filter(|(address, ..)| !address.starts_with(&below_a_link))
        .collect()
}

fn said(seq: u64, kind: &str, closed: bool) -> (String, String, bool) {
    let address = format!("{PROGRAM}/sent/{LINK}/{seq}");
    (address, kind.to_owned(), closed)
}

#[test]
fn a_packet_is_announced_as_it_is_sent_and_again_as_it_is_answered_or_its_link_closes() {
    let chain = listened_to();
    open(&chain, &[1, 2, 3, 4]);
    for text in ["one", "two", "three"] {
        sends(&chain, BOARD, text).unwrap();
    }
    let sent = [1, 2, 3].map(|seq| said(seq, "asked", false));
    assert_eq!(of_packets(&chain), sent);

    let owed = outbound(&chain, LINK, 0);
    let refusal = abi::Refusal::new(code::UNAUTHORIZED, "the room is account 38's");
    let answered = Epoch {
        acks: vec![
            settled_of(&owed[0], Ok(b"posted".to_vec())),
            settled_of(&owed[1], Err(refusal)),
        ],
        ..Epoch::seated(&[1, 2, 3, 4], Vec::new())
    };
    let built = there(vec![answered]).remove(0);
    ack(&chain, acked(1, Some(&built.header), built.acks)).unwrap();
    let after = of_packets(&chain).split_off(sent.len());
    let answers = [said(1, "ended", true), said(2, "ended", true)];
    assert_eq!(after, answers, "a refusal is an answer: the link works");
    let refused = announced(&chain).pop().unwrap().text;
    let whose = "(an account's number here is there's, not this network's)";
    let words = format!("there refused it {whose}: the room is account 38's");
    assert_eq!(
        refused,
        format!("packet 2 over link {LINK} was answered: {words}")
    );

    vote(&chain, &Op::Close { link: LINK }).unwrap();
    let last = of_packets(&chain).pop();
    let taken_back = said(3, "withdrawn", true);
    assert_eq!(
        last,
        Some(taken_back),
        "a network closed the link: that is no failure to carry"
    );
}

#[test]
fn a_packet_is_said_once_to_wait_while_every_halo_here_finds_the_other_network_away() {
    const HALOS: [u8; 2] = [0x0e, 0x0f];
    let chain = listened_to();
    let send = |text: &str| sends(&chain, BOARD, text).unwrap();
    open(&chain, &[1, 2, 3, 4]);
    for halo in HALOS {
        rig::place(&chain, &[halo; 32]);
    }
    name(&chain, &HALOS);
    let stuck = |halo: u8, way: Way, why: Option<&str>| {
        let why = why.map(str::to_owned);
        let op = Op::Stuck {
            link: LINK,
            way,
            why,
        };
        submit(&chain, &[halo; 32], &op).unwrap();
    };
    let mut told = 0;
    let mut hears = |new: &[(String, String, bool)], why: &str| {
        let heard = of_packets(&chain).split_off(told);
        assert_eq!(heard, new, "{why}");
        told += heard.len();
    };
    let [asked, away] = ["asked", "away"].map(|kind| move |seq: u64| said(seq, kind, false));

    send("one");
    send("two");
    hears(&[asked(1), asked(2)], "each is sent");
    stuck(HALOS[0], Way::Away, Some("each relay is away"));
    hears(&[], "the other halo has not said so");
    stuck(HALOS[1], Way::Writing, Some("the stream broke"));
    hears(&[], "the other halo found somebody there");
    stuck(HALOS[1], Way::Away, Some("each relay is away"));
    hears(&[away(1), away(2)], "every halo says so");
    send("three");
    hears(&[asked(3), away(3)], "one sent meanwhile waits too");
    stuck(HALOS[0], Way::Away, Some("its relay is away"));
    hears(&[], "each is said to wait once");
    stuck(HALOS[1], Way::Writing, None);
    send("four");
    hears(&[asked(4)], "a halo writes over the link again");
    stuck(HALOS[1], Way::Away, Some("each relay is away"));
    hears(&[away(4)], "only what was sent since is new");
    stuck(HALOS[1], Way::Writing, None);
    send("five");
    hears(&[asked(5)], "the other halo writes over the link");
    name(&chain, &HALOS[..1]);
    hears(&[away(5)], "the halo that had not said so speaks no more");
}
