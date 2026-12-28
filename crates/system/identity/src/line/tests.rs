// The same text is read in core's `node_seal::reach`, whose test holds it too.
use ::program::code;
use abi::role::halo::{Coordinator, Coordinators};

use super::{Key, text};

const NODE: Key = [1; 32];
const OTHER: Key = [2; 32];
const RELAY: Key = [3; 32];
const SECRET: Key = [9; 32];

fn coordinators(list: Vec<Coordinator>) -> Coordinators {
    Coordinators { sequence: 7, list }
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
    let text = text("pond".into(), vec![NODE, OTHER], listed, SECRET).unwrap();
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
    let nowhere = text("pond".into(), vec![NODE], coordinators(Vec::new()), SECRET);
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
