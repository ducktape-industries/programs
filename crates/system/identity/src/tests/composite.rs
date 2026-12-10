use ::program::{MockHost, Scheme};

use super::{ALICE, create, get, proof, run, signed};
use crate::{Admission, CONSENT_NAMESPACE, Consent, Op};

const COMPOSITE: &[u8] = &[7; 1344];
const THIRD: &[u8] = b"alice-third-key";

fn schemed() -> MockHost {
    let host = MockHost::default();
    host.borrow_mut().verifier = Some(Box::new(|scheme, key, namespace, message, signature| {
        let held = match key == COMPOSITE {
            true => Scheme::MlDsa44Ed25519,
            false => Scheme::Ed25519,
        };
        scheme == held && signature == proof(namespace, message)
    }));
    host
}

fn add(consenting: &[u8], key: &[u8], scheme: Scheme) -> Op {
    let admission = Admission {
        network: b"net".to_vec(),
        scheme,
        key: key.to_vec(),
        generation: 0,
        account: 1,
        expires_at: 200,
    };
    Op::AddKey {
        scheme,
        label: Some("phone".into()),
        consent: Consent {
            key: consenting.to_vec(),
            account: 1,
            expires_at: 200,
            proof: proof(CONSENT_NAMESPACE, &admission.preimage()),
        },
    }
}

fn scheme_of(store: &MockHost, key: &[u8]) -> Option<Scheme> {
    get(store, 1)
        .keys()
        .iter()
        .find(|held| held.key == key)
        .map(|held| held.scheme)
}

#[test]
fn a_composite_key_joins_by_consent_and_consents_by_its_own_scheme() {
    let store = schemed();
    create(&store, ALICE, "Alice");
    let joined = add(ALICE, COMPOSITE, Scheme::MlDsa44Ed25519);
    run(&store, &signed(&store, COMPOSITE), joined).unwrap();
    assert_eq!(scheme_of(&store, COMPOSITE), Some(Scheme::MlDsa44Ed25519));
    let consented = add(COMPOSITE, THIRD, Scheme::Ed25519);
    run(&store, &signed(&store, THIRD), consented).unwrap();
    assert_eq!(scheme_of(&store, THIRD), Some(Scheme::Ed25519));
}
