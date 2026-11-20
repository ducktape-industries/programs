use ::program::{Program as _, Scheme};

use super::{ALICE, create, get, memory, query, root};
use crate::{Control, Founder, Genesis, Identity, Query, Reply};

const FOUNDER_KEY: &[u8] = b"founder-key";

#[test]
fn a_founding_that_names_its_founder_gives_them_the_account_identity_answers_as_founder() {
    let store = memory();
    let founder = Founder {
        scheme: Scheme::Ed25519,
        key: FOUNDER_KEY.to_vec(),
    };
    let genesis = Genesis {
        founder: Some(founder),
    };
    Identity::init(&store.exec(root()), &abi::encode(&genesis)).unwrap();
    let Reply::Number(Some(founder)) = query(&store, Query::Founder) else {
        panic!("the founding named a founder");
    };
    let of_key = Query::OfKey {
        key: FOUNDER_KEY.to_vec(),
    };
    assert_eq!(query(&store, of_key), Reply::Number(Some(founder)));
    assert!(matches!(get(&store, founder).control, Control::User { .. }));
    assert_ne!(create(&store, ALICE, "Alice"), founder);
}

#[test]
fn a_founding_that_names_no_founder_has_none() {
    let store = memory();
    Identity::init(&store.exec(root()), &[]).unwrap();
    assert_eq!(query(&store, Query::Founder), Reply::Number(None));
}
