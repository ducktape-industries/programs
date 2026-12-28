//! What crosspond announces at the subscriptions role: each link once, as its other end is known.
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
