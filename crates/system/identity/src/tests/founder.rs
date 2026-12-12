use ::program::{Program as _, Scheme};

use super::{ALICE, create, get, memory, query, root};
use crate::{Control, Founder, Founding, Genesis, Identity, Query, Reply};

const FOUNDER_KEY: &[u8] = b"founder-key";

fn founder_key() -> Founder {
    Founder {
        scheme: Scheme::Ed25519,
        key: FOUNDER_KEY.to_vec(),
    }
}

#[test]
fn a_founding_that_names_its_founder_gives_them_the_account_named_as_they_asked() {
    let store = memory();
    let genesis = Genesis {
        founder: Founding::Named {
            founder: founder_key(),
            name: "Eddy".to_owned(),
        },
    };
    Identity::init(&store.exec(root()), &abi::encode(&genesis)).unwrap();
    let Reply::Number(Some(founder)) = query(&store, Query::Founder) else {
        panic!("the founding named a founder");
    };
    let of_key = Query::OfKey {
        key: FOUNDER_KEY.to_vec(),
    };
    assert_eq!(query(&store, of_key), Reply::Number(Some(founder)));
    let account = get(&store, founder);
    assert_eq!(account.card.name, "Eddy");
    assert!(matches!(account.control, Control::User { .. }));
    assert_ne!(create(&store, ALICE, "Alice"), founder);
}

#[test]
fn a_founding_written_before_founders_had_names_still_reads_and_names_them_founder() {
    let keyed = Genesis {
        founder: Founding::Key(founder_key()),
    };
    assert_eq!(abi::encode(&keyed), abi::encode(&Some(founder_key())));
    let nobody = Genesis::default();
    assert_eq!(abi::encode(&nobody), abi::encode(&None::<Founder>));
    let store = memory();
    Identity::init(&store.exec(root()), &abi::encode(&Some(founder_key()))).unwrap();
    let Reply::Number(Some(founder)) = query(&store, Query::Founder) else {
        panic!("the founding named a founder");
    };
    assert_eq!(get(&store, founder).card.name, "founder");
}

#[test]
fn a_founding_that_names_no_founder_has_none() {
    let store = memory();
    Identity::init(&store.exec(root()), &[]).unwrap();
    assert_eq!(query(&store, Query::Founder), Reply::Number(None));
}
