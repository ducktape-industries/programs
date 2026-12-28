// The same text is read in core's `node_seal::reach`, whose test holds it too.
use ::program::code;
use abi::role::halo::{Coordinator, Coordinators};

use super::{JOIN, Key, Seated, command, is_at_the_web, text};

const NODE: Key = [1; 32];
const OTHER: Key = [2; 32];
const RELAY: Key = [3; 32];
const SECRET: Key = [9; 32];

fn coordinators(list: Vec<Coordinator>) -> Coordinators {
    Coordinators { sequence: 7, list }
}

fn seated(key: Key) -> Seated {
    Seated { key, web: None }
}

fn at(key: Key, web: &str) -> Seated {
    Seated {
        key,
        web: Some(web.into()),
    }
}

fn relay() -> Coordinator {
    Coordinator {
        key: RELAY.to_vec(),
        at: "relay.example:9100".into(),
    }
}

#[test]
fn a_line_names_every_validator_every_coordinator_and_the_secret() {
    let listed = coordinators(vec![relay()]);
    let validators = vec![seated(NODE), at(OTHER, "wss://member.example")];
    let text = text("pond".into(), validators, listed, SECRET).unwrap();
    assert_eq!(
        text,
        concat!(
            "duck://#TMAAAAABAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAECAAAAA",
            "OBXW4ZABAAAAAPYAAAAAGAYDAMBQGAYDAMBQGAYDAMBQGAYDAMBQGAYDAMBQGAYDAMBQGAYB",
            "AAAAAFYAAAAAAEQAAAAHEZLMMF4S4ZLYMFWXA3DFHI4TCMBQA4AAAAAAAAAAAAIAAAAAEAQC",
            "AIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQAAAAAAAIJBEEQSCIJBEEQSCIJ",
            "BEEQSCIJBEEQSCIJBEEQSCIJBEEQSCIJBE",
        )
    );
}

#[test]
fn a_network_no_line_leads_to_says_what_it_lacks() {
    let validators = vec![at(NODE, "wss://member.example")];
    let nowhere = text("pond".into(), validators, coordinators(Vec::new()), SECRET);
    let refusal = nowhere.unwrap_err();
    assert_eq!(refusal.code, code::WRONG_STATE);
    assert!(refusal.message.contains("no coordinator"), "{refusal:?}");
    let nobody = text(
        "pond".into(),
        Vec::new(),
        coordinators(vec![relay()]),
        SECRET,
    );
    assert_eq!(nobody.unwrap_err().code, code::WRONG_STATE);
}

#[test]
fn the_command_names_each_validator_at_a_web_address_by_its_key_and_that_address() {
    assert_eq!(command(&[seated(NODE)]), JOIN);
    let validators = [
        at(NODE, "wss://member.example:443"),
        seated(RELAY),
        at(OTHER, "ws://[2001:db8::1]:8080"),
    ];
    let named = format!(
        "{}@wss://member.example:443,{}@ws://[2001:db8::1]:8080",
        "01".repeat(32),
        "02".repeat(32)
    );
    assert_eq!(command(&validators), format!("{JOIN} '--through={named}'"));
}

#[test]
fn an_address_that_a_shell_or_the_list_could_read_otherwise_is_no_web_address() {
    for address in [
        "wss://member.example",
        "wss://member.example:443",
        "ws://10.0.0.7:80",
    ] {
        assert!(is_at_the_web(address), "{address}");
    }
    for address in [
        "",
        "wss://",
        "tcp://member.example:9000",
        "member.example:443",
        "wss://member.example'; ls; '",
        "wss://member.example,wss://other.example",
        "wss://member.example\n",
        "wss://member.example/$(ls)",
        "wss://\u{430}.example",
    ] {
        assert!(!is_at_the_web(address), "{address}");
    }
}
