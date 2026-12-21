use ::program::{MockHost, Scheme};

use super::{ALICE, create, get, proof, run, signed};
use crate::{Admission, CONSENT_NAMESPACE, Consent, Op};

const MLDSA: &[u8] = &[7; 1952];
const SLHDSA: &[u8] = &[8; 48];
const THIRD: &[u8] = b"alice-third-key";

fn schemed() -> MockHost {
    let host = MockHost::default();
    host.borrow_mut().verifier = Some(Box::new(|scheme, key, namespace, message, signature| {
        let held = if key == MLDSA {
            Scheme::MlDsa65
        } else if key == SLHDSA {
            Scheme::SlhDsaSha2_192s
        } else {
            Scheme::Ed25519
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
fn a_post_quantum_key_joins_by_consent_and_consents_by_its_own_scheme() {
    for (key, scheme) in [(MLDSA, Scheme::MlDsa65), (SLHDSA, Scheme::SlhDsaSha2_192s)] {
        let store = schemed();
        create(&store, ALICE, "Alice");
        run(&store, &signed(&store, key), add(ALICE, key, scheme)).unwrap();
        assert_eq!(scheme_of(&store, key), Some(scheme));
        let consented = add(key, THIRD, Scheme::Ed25519);
        run(&store, &signed(&store, THIRD), consented).unwrap();
        assert_eq!(scheme_of(&store, THIRD), Some(Scheme::Ed25519));
    }
}
