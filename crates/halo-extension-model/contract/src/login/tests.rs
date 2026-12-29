use super::*;

fn account(number: u64) -> Registered {
    Registered {
        provider: "anthropic".to_owned(),
        name: "claude-18-1".to_owned(),
        number: Some(number),
    }
}

fn drawn() -> Drawn {
    Drawn {
        key: [1; 32],
        nonce: [2; 24],
        ephemeral: [3; 32],
    }
}

#[test]
fn a_login_name_sealed_to_a_one_time_key_opens_for_its_registration_and_asker_alone() {
    let secret = [9u8; 32];
    let to = seal::device_public(&secret);
    let sealed = sealed(&to, &account(7), 18, "person@example.com", &drawn()).unwrap();
    assert_eq!(
        opened(&secret, &account(7), 18, &sealed),
        Ok("person@example.com".to_owned())
    );
    assert!(opened(&secret, &account(8), 18, &sealed).is_err());
    assert!(opened(&secret, &account(7), 16, &sealed).is_err());
    assert!(opened(&[8; 32], &account(7), 18, &sealed).is_err());
}

#[test]
fn what_an_ask_signs_names_its_node_registration_and_reply_key() {
    let signs = signed(b"node", &account(7), &[5; 32]);
    assert_ne!(signs, signed(b"edon", &account(7), &[5; 32]));
    assert_ne!(signs, signed(b"node", &account(8), &[5; 32]));
    assert_ne!(signs, signed(b"node", &account(7), &[6; 32]));
}

#[test]
fn the_lane_is_named_under_whatever_name_model_runs_as() {
    assert_eq!(lane("model"), "model/login");
    assert_eq!(lane("owner/model"), "owner/model/login");
}
