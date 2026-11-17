use delivery::age;
use exit::published::{Phone, Public, Reach};

use super::{At, opened};

const NODE: [u8; 32] = [7; 32];
const PHONE: [u8; 32] = [9; 32];
const OTHER: [u8; 32] = [11; 32];

fn sealed_for(phone: &[u8; 32], reach: &Reach) -> String {
    use base64::Engine as _;
    let shared = exit::shared(&NODE, &exit::public(phone)).unwrap();
    let recipient = age::Recipient {
        key: exit::sealed_to(&shared),
        ephemeral_secret: [5; 32],
    };
    let plain = serde_json::to_vec(reach).unwrap();
    let file = age::seal(&[recipient], &[6; 16], &[8; 16], &plain).unwrap();
    base64::engine::general_purpose::STANDARD.encode(file)
}

fn published(sealed: String) -> Public {
    Public {
        name: "fra".into(),
        group: 7,
        region: "Frankfurt".into(),
        server_name: "www.example.org".into(),
        dns: "192.0.2.53".into(),
        reality_public: "reality".into(),
        exit_public: exit::hex(&exit::public(&NODE)),
        certificate: Vec::new(),
        phones: vec![Phone {
            sealed_to: [0; 32],
            account: 15,
            device: exit::hex(&exit::public(&PHONE)),
            sealed,
        }],
    }
}

#[test]
fn an_exit_route_names_its_owner_and_name_and_nothing_else_is_one() {
    let at = At::of_route("exit/eddy/fra").unwrap();
    assert_eq!(at.path(), "/home/eddy/exit/fra.json");
    for other in [
        "exit",
        "exit/eddy",
        "exit/eddy/fra/1",
        "exit//fra",
        "general/4",
        "exits/a/b",
    ] {
        assert_eq!(At::of_route(other), None, "{other}");
    }
}

#[test]
fn the_admitted_phone_opens_its_reach_and_derives_the_credential_the_exit_admits() {
    let reach = Reach {
        address: "203.0.113.7".into(),
        tcp: Some(443),
        udp: Some(8443),
    };
    let public = published(sealed_for(&PHONE, &reach));
    let phone = public.phone(&exit::public(&PHONE)).unwrap();
    let (opened_reach, credential) = opened(&public, &PHONE, &phone.sealed).unwrap();
    assert_eq!(opened_reach, reach);
    let on_node = exit::shared(&NODE, &exit::public(&PHONE)).unwrap();
    assert_eq!(credential, exit::credential(&on_node));
    assert!(opened(&public, &OTHER, &phone.sealed).is_err());
}
