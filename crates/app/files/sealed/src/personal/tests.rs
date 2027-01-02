use super::*;
use rand_chacha::ChaCha20Rng;
use rand_core::SeedableRng;

#[test]
fn a_rotation_preserves_the_old_key_and_proves_control_of_both_epochs() {
    let mut random = ChaCha20Rng::from_seed([17; 32]);
    let device = Admission {
        signer: b"registered".to_vec(),
        generation: 5,
    };
    let network = b"net";
    let path = "/home/ada/private";
    let key = Key::generate(Folder { network, path }, &mut random);
    let first = key.establish(9, &device).unwrap();
    let statement = first.statement(network, path, 9, &device);
    assert!(mldsa::verify(
        &first.verifier,
        REKEY,
        &statement,
        &first.proof
    ));
    let previous = Personal {
        account: 9,
        epoch: 0,
        verifier: first.verifier,
    };
    let (next, rotation) = key.rotate(&previous, &device, &mut random).unwrap();
    let statement = rotation.statement(network, path, &previous, &device);
    let elsewhere = rotation.statement(b"other", path, &previous, &device);
    for (verifier, proof) in [
        (&previous.verifier, &rotation.proof),
        (&rotation.verifier, &rotation.next_proof),
    ] {
        assert!(mldsa::verify(verifier, REKEY, &statement, proof));
        assert!(!mldsa::verify(verifier, REKEY, &elsewhere, proof));
    }
    let folder = Folder { network, path };
    let old =
        crate::contents::Link::previous(&folder, next.secret(), previous.epoch, &rotation.chain);
    assert_eq!(old.as_ref(), Some(key.secret()));
    let link: crate::contents::Link = borsh::from_slice(&rotation.chain).unwrap();
    let files = folder.contents_key(next.secret()).unwrap();
    assert_eq!(
        folder.unchain(&files, 0, &link.contents),
        folder.contents_key(key.secret())
    );
    assert!(folder.unchain(&files, 0, &link.folder).is_none());
    assert!(folder.unchain(next.secret(), 0, &link.contents).is_none());
    assert!(crate::contents::Link::previous(&folder, key.secret(), 0, &rotation.chain).is_none());
    let state = State {
        folder: path.into(),
        personal: Personal {
            account: 9,
            epoch: 1,
            verifier: rotation.verifier,
        },
        rotation_needed: false,
    };
    assert!(Key::restore(network, &state, *key.secret()).is_err());
    assert!(Key::restore(network, &state, *next.secret()).is_ok());
    assert!(Key::restore(b"other", &state, *next.secret()).is_err());
}
