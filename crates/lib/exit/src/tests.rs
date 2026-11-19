use crate::phone::{Unopened, opened, profile_of};
use crate::profile::profile;
use crate::published::{Phone, Public, Reach};
use crate::{Refused, credential, hex, public, sealed_to, sealing, shared, unhex};

const NODE: [u8; 32] = [7; 32];
const PHONE: [u8; 32] = [9; 32];
const OTHER: [u8; 32] = [11; 32];

fn hex_only(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

#[test]
fn a_phone_and_its_node_derive_one_credential_from_either_side() {
    let on_node = shared(&NODE, &public(&PHONE)).unwrap();
    let on_phone = shared(&PHONE, &public(&NODE)).unwrap();
    assert_eq!(on_node, on_phone);
    assert_eq!(credential(&on_node), credential(&on_phone));
    let other = shared(&NODE, &public(&OTHER)).unwrap();
    assert_ne!(credential(&on_node), credential(&other));
}

#[test]
fn a_credential_is_a_v4_uuid_an_eight_byte_short_id_and_a_32_byte_password_each_its_own() {
    let made = credential(&shared(&NODE, &public(&PHONE)).unwrap());
    let parts: Vec<&str> = made.uuid.split('-').collect();
    let lengths: Vec<usize> = parts.iter().map(|part| part.len()).collect();
    assert_eq!(lengths, [8, 4, 4, 4, 12]);
    assert!(parts.iter().all(|part| hex_only(part)));
    assert!(parts[2].starts_with('4'));
    assert!(matches!(
        parts[3].chars().next(),
        Some('8' | '9' | 'a' | 'b')
    ));
    assert_eq!(made.short_id.len(), 16);
    assert_eq!(made.password.len(), 64);
    assert!(hex_only(&made.short_id) && hex_only(&made.password));
    assert!(!made.password.starts_with(&made.short_id));
}

#[test]
fn a_low_order_key_is_refused() {
    assert_eq!(shared(&NODE, &[0; 32]), Err(Refused::LowOrderKey));
}

#[test]
fn a_phone_holds_the_secret_of_the_key_its_node_seals_to_and_no_other_phone_does() {
    let on_node = shared(&NODE, &public(&PHONE)).unwrap();
    let on_phone = shared(&PHONE, &public(&NODE)).unwrap();
    assert_eq!(sealed_to(&on_node), public(&sealing(&on_phone)));
    assert_ne!(sealing(&on_phone), on_phone);
    let other = shared(&OTHER, &public(&NODE)).unwrap();
    assert_ne!(sealed_to(&on_node), public(&sealing(&other)));
}

fn published() -> Public {
    Public {
        name: "fra".into(),
        group: 7,
        region: "Frankfurt".into(),
        server_name: "www.example.org".into(),
        dns: "192.0.2.53".into(),
        reality_public: "reality".into(),
        exit_public: hex(&public(&NODE)),
        certificate: vec!["pem".into()],
        phones: vec![Phone {
            sealed_to: [0; 32],
            account: 15,
            device: hex(&public(&PHONE)),
            sealed: "sealed".into(),
        }],
    }
}

#[test]
fn a_phone_finds_its_own_entry_and_the_exit_key_in_the_published_file() {
    let text = serde_json::to_string(&published()).unwrap();
    let read: Public = serde_json::from_str(&text).unwrap();
    assert_eq!(read.exit_key(), Some(public(&NODE)));
    assert_eq!(read.phone(&public(&PHONE)).unwrap().account, 15);
    assert!(read.phone(&public(&OTHER)).is_none());
    assert_eq!(unhex("0aff"), Some(vec![0x0a, 0xff]));
    assert_eq!(unhex("0af"), None);
    assert_eq!(unhex("zz"), None);
}

#[test]
fn a_profile_goes_out_by_each_port_reached_and_resolves_through_the_exit() {
    let made = credential(&shared(&PHONE, &public(&NODE)).unwrap());
    let both = Reach {
        address: "203.0.113.7".into(),
        tcp: Some(443),
        udp: Some(8443),
    };
    let profiled = profile(&published(), &both, &made);
    let outbounds = profiled["outbounds"].as_array().unwrap();
    let tags: Vec<&str> = outbounds
        .iter()
        .map(|out| out["tag"].as_str().unwrap())
        .collect();
    assert_eq!(tags, ["reality", "hysteria2", "exit"]);
    assert_eq!(outbounds[0]["uuid"], made.uuid.as_str());
    assert_eq!(
        outbounds[0]["tls"]["reality"]["short_id"],
        made.short_id.as_str()
    );
    assert_eq!(outbounds[0]["tls"]["server_name"], "www.example.org");
    assert_eq!(outbounds[1]["password"], made.password.as_str());
    assert_eq!(outbounds[1]["server_port"], 8443);
    assert_eq!(
        outbounds[2]["outbounds"],
        serde_json::json!(["reality", "hysteria2"])
    );
    assert_eq!(profiled["dns"]["servers"][0]["server"], "192.0.2.53");
    assert_eq!(profiled["dns"]["servers"][0]["detour"], "exit");
    assert_eq!(profiled["route"]["final"], "exit");
    let udp_only = Reach { tcp: None, ..both };
    let profiled = profile(&published(), &udp_only, &made);
    assert_eq!(profiled["outbounds"].as_array().unwrap().len(), 2);
}

fn sealed_for(phone: &[u8; 32], reach: &Reach) -> String {
    use base64::Engine as _;
    let on_node = shared(&NODE, &public(phone)).unwrap();
    let recipient = delivery::age::Recipient {
        key: sealed_to(&on_node),
        ephemeral_secret: [5; 32],
    };
    let plain = serde_json::to_vec(reach).unwrap();
    let file = delivery::age::seal(&[recipient], &[6; 16], &[8; 16], &plain).unwrap();
    base64::engine::general_purpose::STANDARD.encode(file)
}

fn listing(phone: &[u8; 32], reach: &Reach) -> Public {
    Public {
        name: "fra".into(),
        group: 7,
        region: "Frankfurt".into(),
        server_name: "www.example.org".into(),
        dns: "192.0.2.53".into(),
        reality_public: "reality".into(),
        exit_public: hex(&public(&NODE)),
        certificate: Vec::new(),
        phones: vec![Phone {
            sealed_to: [0; 32],
            account: 15,
            device: hex(&public(phone)),
            sealed: sealed_for(phone, reach),
        }],
    }
}

fn reach() -> Reach {
    Reach {
        address: "203.0.113.7".into(),
        tcp: Some(443),
        udp: Some(8443),
    }
}

#[test]
fn the_admitted_phone_opens_its_reach_and_derives_the_credential_the_exit_admits() {
    let published = listing(&PHONE, &reach());
    let phone = published.phone(&public(&PHONE)).unwrap();
    let (opened_reach, phone_credential) = opened(&published, &PHONE, &phone.sealed).unwrap();
    assert_eq!(opened_reach, reach());
    let on_node = shared(&NODE, &public(&PHONE)).unwrap();
    assert_eq!(phone_credential, credential(&on_node));
    assert_eq!(
        opened(&published, &OTHER, &phone.sealed),
        Err(Unopened::Sealed)
    );
}

#[test]
fn a_listed_phone_gets_the_profile_of_its_reach_and_an_unlisted_one_none() {
    let published = listing(&PHONE, &reach());
    let made = profile_of(&published, &PHONE).unwrap();
    let on_node = shared(&NODE, &public(&PHONE)).unwrap();
    assert_eq!(made, profile(&published, &reach(), &credential(&on_node)));
    assert_eq!(profile_of(&published, &OTHER), Err(Unopened::NotListed));
}
