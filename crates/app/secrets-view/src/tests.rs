//! The view's pure parts: the generator draws from its alphabet, and a value goes to the vault
//! as base64 and comes back as it went.
use crate::actions::{base64_decoded, base64_encoded, generated, listed_with};

#[test]
fn a_value_goes_as_base64_and_comes_back_whole() {
    for value in ["", "a", "ab", "abc", "hunter2", "p@ss w0rd ✓"] {
        let encoded = base64_encoded(value.as_bytes());
        assert_eq!(encoded.len() % 4, 0);
        assert_eq!(base64_decoded(&encoded).unwrap(), value.as_bytes());
    }
    assert_eq!(base64_encoded(b"hunter2"), "aHVudGVyMg==");
    assert_eq!(base64_decoded("not base64!"), None);
}

#[test]
fn a_generated_value_is_one_character_a_random_byte_from_its_alphabet() {
    let made = generated(&[0, 1, 255, 64, 200]);
    assert_eq!(made.chars().count(), 5);
    assert!(made.chars().all(|character| character.is_ascii_graphic()));
    assert_ne!(generated(&[0; 8]), generated(&[1; 8]));
}

#[test]
fn sharing_adds_the_account_to_a_listed_policy_and_never_narrows_an_open_one() {
    let bob = ownership::Party::Account(32);
    let carol = ownership::Party::Account(33);
    let policy = |write| ownership::Policy {
        id: 4,
        owner: ownership::Party::Account(31),
        name: "secret deploy read".into(),
        write,
        retired: false,
        switched_to: None,
    };
    assert_eq!(
        listed_with(None, 32),
        ownership::Writers::Listed(vec![bob.clone()])
    );
    assert_eq!(
        listed_with(
            Some(policy(ownership::Writers::Listed(vec![carol.clone()]))),
            32
        ),
        ownership::Writers::Listed(vec![carol, bob.clone()])
    );
    assert_eq!(
        listed_with(
            Some(policy(ownership::Writers::Listed(vec![bob.clone()]))),
            32
        ),
        ownership::Writers::Listed(vec![bob])
    );
    assert_eq!(
        listed_with(Some(policy(ownership::Writers::Anyone)), 32),
        ownership::Writers::Anyone
    );
}
