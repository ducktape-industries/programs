//! That the second program answers the role, and that it is one: a thing's openers alone move its key.
use program::{MockChain, MockHost, Origin, code};

use super::*;

const ALICE: u64 = 31;
const BOB: u64 = 32;
const SHELF: &str = "shelf";

fn signed(account: u64) -> Origin {
    Origin::Signed(account.to_be_bytes().to_vec())
}

fn named() -> (String, String) {
    ("box".to_owned(), "mail".to_owned())
}

fn mail() -> Resource {
    Resource::new(SHELF, "box", "mail")
}

fn founded() -> MockChain {
    let mut chain = MockChain::founded(MockHost::roles_with(ROLE, Circle::NAME));
    chain.seat::<Circle>(Circle::NAME);
    chain.register(Circle::NAME, 900);
    chain.register(SHELF, 901);
    identity_role::mock::answer_identity(&chain);
    for account in [ALICE, BOB] {
        chain.hold(account.to_be_bytes(), account);
    }
    chain
}

fn of_the_shelf(chain: &MockChain, op: Op) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Program(SHELF.into()), Circle::NAME, &op)
}

fn agree(chain: &MockChain, by: u64) -> Result<Vec<u8>, Error> {
    let agreed = Op::Agreed {
        thing: mail(),
        public: vec![1; 32],
    };
    chain.submit(signed(by), Circle::NAME, &agreed)
}

fn stands(chain: &MockChain) -> (u32, bool) {
    match chain.query(Circle::NAME, &Query::Key { thing: mail() }) {
        Ok(Reply::Key(Some(key))) => (key.version, key.is_current),
        other => panic!("{other:?}"),
    }
}

fn openers(chain: &MockChain, by: Origin) -> Result<Vec<(u64, CopyState)>, Error> {
    let asked = Query::Openers {
        thing: mail(),
        page: PageRequest::first(10),
    };
    match chain.query_as(by, Circle::NAME, &asked)? {
        Reply::Openers(Some(page)) => Ok((page.items.into_iter())
            .map(|opener| (opener.account, opener.state))
            .collect()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn answers_what_the_encryption_role_is_asked() {
    conformance::answers::<encryption_role::Contract, Circle>();
}

#[test]
fn a_key_is_current_from_what_its_openers_agree_on_until_one_of_them_goes() {
    let chain = founded();
    let (kind, id) = named();
    let create = Op::Create {
        kind,
        id,
        openers: vec![ALICE],
    };
    of_the_shelf(&chain, create).unwrap();
    assert_eq!(stands(&chain), (0, false));
    assert_eq!(
        agree(&chain, BOB).unwrap_err().code,
        code::UNAUTHORIZED,
        "a stranger agrees on nothing"
    );
    agree(&chain, ALICE).unwrap();
    assert_eq!(stands(&chain), (1, true));
    let change = |joined: &[u64], left: &[u64]| {
        let (kind, id) = named();
        let change = Op::Openers {
            kind,
            id,
            joined: joined.to_vec(),
            left: left.to_vec(),
        };
        of_the_shelf(&chain, change).unwrap();
    };
    change(&[BOB], &[]);
    assert_eq!(stands(&chain), (1, true));
    let its_program = Origin::Program(SHELF.into());
    let two = [(ALICE, CopyState::Opens), (BOB, CopyState::NoCopy)];
    assert_eq!(openers(&chain, its_program).unwrap(), two);
    assert_eq!(openers(&chain, signed(BOB)).unwrap(), two);
    change(&[], &[ALICE]);
    assert_eq!(stands(&chain), (1, false));
    let refused = openers(&chain, signed(ALICE)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    agree(&chain, BOB).unwrap();
    assert_eq!(stands(&chain), (2, true));
}
