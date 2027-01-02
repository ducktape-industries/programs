use super::*;
use files::delivery::Admission;
use rand_chacha::ChaCha20Rng;
use rand_core::SeedableRng;

fn request(recipient: Recipient) -> Request {
    Request {
        account: 7,
        folder: "/home/ada/private".into(),
        epoch: 1,
        device: Admission {
            signer: b"phone".to_vec(),
            generation: 1,
        },
        recipient,
    }
}

#[test]
fn only_the_pending_recipient_opens_the_folder_key() {
    let mut random = ChaCha20Rng::from_seed([1; 32]);
    let secret = [7; 32];
    for kind in [Kem::MlKem768, Kem::MlKem1024] {
        let key = ReceivingKey::generate(kind, &mut random);
        let asked = request(key.recipient());
        let sealed = deliver(b"network", &asked, &secret, &mut random).unwrap();
        let saved = ReceivingKey::restore(kind, key.secret()).unwrap();
        assert_eq!(saved.receive(b"network", &asked, &sealed).unwrap(), secret);
        let other = ReceivingKey::generate(kind, &mut random);
        assert!(other.receive(b"network", &asked, &sealed).is_err());
        assert!(saved.receive(b"another", &asked, &sealed).is_err());
        let substitutions: &[fn(&mut Request)] = &[
            |r| r.account += 1,
            |r| r.folder.push('x'),
            |r| r.epoch += 1,
            |r| r.device.signer.push(0),
            |r| r.device.generation += 1,
            |r| r.recipient.public_key[0] ^= 1,
            |r| r.recipient.kind.push('x'),
        ];
        for change in substitutions {
            let mut changed = asked.clone();
            change(&mut changed);
            assert!(saved.receive(b"network", &changed, &sealed).is_err());
        }
        let mut changed = sealed.clone();
        changed.wrapped[0] ^= 1;
        assert!(saved.receive(b"network", &asked, &changed).is_err());
        let mut changed = sealed;
        changed.encapsulation[0] ^= 1;
        assert!(saved.receive(b"network", &asked, &changed).is_err());
        changed.encapsulation.pop();
        assert!(saved.receive(b"network", &asked, &changed).is_err());
    }
}

#[test]
fn mismatched_and_unknown_recipient_kinds_are_not_inferred_from_length() {
    let mut random = ChaCha20Rng::from_seed([2; 32]);
    let key = ReceivingKey::generate(Kem::MlKem768, &mut random);
    let mut asked = request(key.recipient());
    for kind in [Kem::MlKem1024.name(), "X25519", "unknown"] {
        asked.recipient.kind = kind.to_owned();
        assert!(deliver(b"network", &asked, &[8; 32], &mut random).is_err());
    }
    let mut invalid = request(key.recipient());
    invalid.recipient.public_key.fill(0xff);
    assert!(deliver(b"network", &invalid, &[8; 32], &mut random).is_err());
}
