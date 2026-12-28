//! What crosspond announces at the subscriptions role: each link once, as its other end is known, and
//! each packet as it is sent and as it is over.
use subscriptions_contract::{Announced, ROLE};

use super::*;

const LISTENER: &str = "listener";
const HEARD: Item<Vec<Announced>> = Item::new("heard-of-links");

struct Listener;

impl Program for Listener {
    const NAME: &'static str = LISTENER;
    type Op = subscriptions_contract::Op;
    type Query = ();
    type Reply = Vec<Announced>;

    fn execute(ctx: &ExecCtx, op: Self::Op) -> Result<(), Error> {
        let subscriptions_contract::Op::Announce(announced) = op else {
            panic!("crosspond announces what anyone may read: {op:?}");
        };
        ctx.sent_by(PROGRAM)?;
        let mut heard = HEARD.get(ctx)?.unwrap_or_default();
        heard.push(announced);
        HEARD.put(ctx, &heard);
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Self::Reply, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

fn heard(chain: &MockChain) -> Vec<(String, Linked)> {
    chain.at(chain.env(PROGRAM).height + 2, 0);
    let told: Vec<Announced> = chain.query(LISTENER, &()).unwrap();
    let read = told.into_iter().map(|mut said| {
        assert_eq!(said.kind, LINKED_KIND);
        (said.addresses.remove(0), abi::decode(&said.event).unwrap())
    });
    read.collect()
}

#[test]
fn a_link_is_announced_at_its_own_address_once_its_other_end_is_known() {
    let mut chain = chain_with(MockHost::roles_and(roles(), ROLE, LISTENER));
    chain.seat::<Listener>(LISTENER);
    vote(&chain, &opening(&[1, 2, 3, 4], None)).unwrap();
    assert_eq!(heard(&chain), []);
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
    let linked = Linked {
        link: LINK,
        network: THERE,
    };
    let address = format!("{PROGRAM}/link/{LINK}");
    assert_eq!(heard(&chain), [(address, linked)]);
}

fn heard_of_packets(chain: &MockChain) -> Vec<(String, String, bool)> {
    chain.at(chain.env(PROGRAM).height + 2, 0);
    let told: Vec<Announced> = chain.query(LISTENER, &()).unwrap();
    let of_packets = told.into_iter().filter(|said| said.kind != LINKED_KIND);
    of_packets
        .map(|mut said| (said.addresses.remove(0), said.kind, said.closed))
        .collect()
}

#[test]
fn a_packet_is_announced_as_it_is_sent_and_again_as_it_is_answered_or_its_link_closes() {
    let mut chain = chain_with(MockHost::roles_and(roles(), ROLE, LISTENER));
    chain.seat::<Listener>(LISTENER);
    open(&chain, &[1, 2, 3, 4]);
    for text in ["one", "two", "three"] {
        let send = Op::Send {
            to: LINK,
            port: PORT.into(),
            op: abi::encode(&Note::Post(text.into())),
            deadline: None,
        };
        submit(&chain, USER, &send).unwrap();
    }
    let said = |seq: u64, kind: &str, closed: bool| {
        let address = format!("{PROGRAM}/sent/{LINK}/{seq}");
        (address, kind.to_owned(), closed)
    };
    let sent = [1, 2, 3].map(|seq| said(seq, "asked", false));
    assert_eq!(heard_of_packets(&chain), sent);

    let owed = outbound(&chain, LINK, 0);
    let refusal = abi::Refusal::new(code::UNAUTHORIZED, "the room is archived");
    let answered = Epoch {
        acks: vec![
            settled_of(&owed[0], Ok(b"posted".to_vec())),
            settled_of(&owed[1], Err(refusal)),
        ],
        ..Epoch::seated(&[1, 2, 3, 4], Vec::new())
    };
    let built = there(vec![answered]).remove(0);
    ack(&chain, acked(1, Some(&built.header), built.acks)).unwrap();
    let after = heard_of_packets(&chain).split_off(sent.len());
    let answers = [said(1, "ended", true), said(2, "ended", true)];
    assert_eq!(after, answers, "a refusal is an answer: the link works");

    vote(&chain, &Op::Close { link: LINK }).unwrap();
    let last = heard_of_packets(&chain).pop();
    assert_eq!(last, Some(said(3, "errored", true)));
}
