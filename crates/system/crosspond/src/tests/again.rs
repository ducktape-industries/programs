//! A link that waits on its other end is looked at again as each epoch opens, and one at rest is not.
use super::*;
use crate::state::{AGAIN, NEXT_LOOK};

const HALO: u8 = 0x0f;
const BEGAN: u64 = EPOCH_LENGTH + 1;

fn linked() -> MockChain {
    let chain = chain();
    chain.at(BEGAN, 0);
    open(&chain, &[1, 2, 3, 4]);
    spoken_for(&chain);
    relayed(&chain, LINK, vec![relay(0x2f, "")]);
    chain
}

fn relayed(chain: &MockChain, link: LinkId, relays: Vec<Relay>) {
    vote(chain, &Op::Relays { link, relays }).unwrap();
}

fn wrote(chain: &MockChain) {
    let op = Op::Wrote {
        link: LINK,
        letter: [7; 32],
        stood: None,
    };
    submit(chain, &[HALO; 32], &op).unwrap();
}

fn stuck(chain: &MockChain, link: LinkId, why: Option<&str>) -> Result<Vec<u8>, Error> {
    let op = Op::Stuck {
        link,
        way: Way::Writing,
        why: why.map(str::to_owned),
    };
    submit(chain, &[HALO; 32], &op)
}

fn looked_at(chain: &MockChain, link: LinkId) -> Option<u64> {
    raw(chain, &AGAIN.key(&link)).map(|row| abi::decode(&row).unwrap())
}

fn rests(chain: &MockChain) -> bool {
    looked_at(chain, LINK).is_none() && raw(chain, &NEXT_LOOK.key()).is_none()
}

fn opens(chain: &MockChain, epoch: u64) -> u64 {
    let opened = epoch * EPOCH_LENGTH;
    chain.at(opened + 1, 0);
    opened
}

#[test]
fn a_link_a_letter_went_over_is_looked_at_once_as_the_next_epoch_opens_and_no_sooner() {
    let chain = linked();
    assert!(rests(&chain));
    wrote(&chain);
    chain.at(2 * EPOCH_LENGTH - 1, 0);
    submit(&chain, STRANGER, &Op::CarryOn).unwrap();
    assert_eq!(looked_at(&chain, LINK), Some(BEGAN));
    opens(&chain, 2);
    assert!(rests(&chain));
}

#[test]
fn a_link_whose_letters_are_not_written_is_looked_at_each_epoch_until_one_is() {
    let chain = linked();
    stuck(&chain, LINK, Some("no relay was reached: gone")).unwrap();
    for epoch in 2..5 {
        let opened = opens(&chain, epoch);
        assert_eq!(looked_at(&chain, LINK), Some(opened));
    }
    stuck(&chain, LINK, None).unwrap();
    opens(&chain, 5);
    assert!(rests(&chain));
    wrote(&chain);
    assert!(!rests(&chain));
    opens(&chain, 6);
    assert!(rests(&chain));
}

#[test]
fn what_a_halo_that_speaks_no_more_could_not_write_holds_no_link() {
    let chain = linked();
    stuck(&chain, LINK, Some("no relay was reached: gone")).unwrap();
    rig::place(&chain, &[0x0e; 32]);
    name(&chain, &[0x0e]);
    opens(&chain, 2);
    assert!(rests(&chain));
}

#[test]
fn a_link_with_no_relay_named_to_write_to_is_let_go() {
    let chain = linked();
    stuck(&chain, LINK, Some("no relay was reached: gone")).unwrap();
    relayed(&chain, LINK, Vec::new());
    opens(&chain, 2);
    assert!(rests(&chain));
}

#[test]
fn a_look_that_never_came_is_booked_again_by_the_next_reason() {
    let chain = linked();
    stuck(&chain, LINK, Some("no relay was reached: gone")).unwrap();
    let lost = abi::encode(&crate::state::Look { at: 1, after: None });
    let crosspond = chain.host(PROGRAM);
    crosspond.borrow_mut().state.insert(NEXT_LOOK.key(), lost);
    chain.at(BEGAN + 1, 0);
    let looked_at_again = |chain: &MockChain| {
        let mut env = MockHost::env("relay");
        env.height = chain.env(PROGRAM).height;
        let relay = super::join::relay(chain).query(env);
        crate::placed::looked_at_again(&relay, PROGRAM, LINK).unwrap()
    };
    assert!(!looked_at_again(&chain));
    stuck(&chain, LINK, Some("no relay was reached: gone")).unwrap();
    assert!(looked_at_again(&chain));
    let opened = opens(&chain, 2);
    assert_eq!(looked_at(&chain, LINK), Some(opened));
}

#[test]
fn more_links_than_a_page_are_each_looked_at_a_page_a_block() {
    let chain = linked();
    let mut links = vec![LINK];
    for peer in 1..=u64::from(MAX_PAGE) {
        let validators = seat_keys(&[1]);
        let op = open_op(ELSEWHERE, "harbor", EPOCH_LENGTH, validators, Some(peer));
        let link = abi::decode(&vote(&chain, &op).unwrap()).unwrap();
        relayed(&chain, link, vec![relay(0x2f, "")]);
        links.push(link);
    }
    for link in &links {
        stuck(&chain, *link, Some("no relay was reached: gone")).unwrap();
    }
    for epoch in 2..4 {
        let opened = opens(&chain, epoch);
        chain.at(opened + 2, 0);
        let (last, first) = links.split_last().unwrap();
        for link in first {
            assert_eq!(looked_at(&chain, *link), Some(opened), "{link}");
        }
        assert_eq!(looked_at(&chain, *last), Some(opened + 1));
    }
}

#[test]
fn a_link_that_closed_and_has_no_other_end_to_tell_waits_for_nothing() {
    let chain = chain();
    chain.at(BEGAN, 0);
    vote(&chain, &opening(&[1, 2, 3, 4], None)).unwrap();
    spoken_for(&chain);
    let why = Some("no relay was reached: gone");
    stuck(&chain, LINK, why).unwrap();
    assert_eq!(looked_at(&chain, LINK), Some(BEGAN));
    vote(&chain, &Op::Close { link: LINK }).unwrap();
    assert_eq!(looked_at(&chain, LINK), None);
    stuck(&chain, LINK, why).unwrap_err();
    opens(&chain, 2);
    assert!(rests(&chain));
}
