use abi::role::halo::{BLOBS, HOLD, LAND, Placement, Port, Proto, QUERY, WORKDIR, WorkdirAsk};
use ed25519_dalek::{Signature, Verifier as _, VerifyingKey};
use program::awaiting::{Answer, Step};
use program::{Called, MockHost};

use super::*;

fn device(account: u64, secret: &[u8; 32]) -> Device {
    Device {
        account,
        agreement: exit::public(secret),
    }
}

fn listed(kind: identity_contract::DeviceKind, program: &str) -> identity_contract::Device {
    identity_contract::Device {
        account: 15,
        key: vec![7; 32],
        kind,
        entries: vec![identity_contract::DeviceEntry {
            program: program.into(),
            agreement_key: [5; 32],
            mls_signature_key: [6; 32],
            signature: Vec::new(),
            added_at: 1,
        }],
    }
}

#[test]
fn a_person_device_with_a_chat_entry_is_a_phone_and_nothing_else_is() {
    let person = listed(identity_contract::DeviceKind::Person, chat::PROGRAM);
    let phone = chat_device(&person).expect("a person's chat entry is a phone");
    assert_eq!(
        phone,
        Device {
            account: 15,
            agreement: [5; 32]
        }
    );
    assert_eq!(
        chat_device(&listed(identity_contract::DeviceKind::Node, chat::PROGRAM)),
        None
    );
    assert_eq!(
        chat_device(&listed(identity_contract::DeviceKind::Person, "files")),
        None
    );
}

fn handshake() -> Handshake {
    Handshake {
        server: "www.example.org".into(),
        port: 443,
    }
}

fn read_tlv(der: &[u8]) -> (u8, &[u8], &[u8]) {
    let tag = der[0];
    let (len, header) = match der[1] {
        len @ 0..=0x7f => (len as usize, 2),
        0x81 => (der[2] as usize, 3),
        0x82 => (((der[2] as usize) << 8) | der[3] as usize, 4),
        other => panic!("length form {other:#x}"),
    };
    (tag, &der[header..header + len], &der[header + len..])
}

#[test]
fn the_certificate_is_signed_by_its_own_key_and_made_alike_from_one_secret() {
    let secret = [7u8; 32];
    let made = certificate(&secret);
    assert_eq!(made, certificate(&secret));
    let (tag, body, rest) = read_tlv(&made.der);
    assert_eq!((tag, rest.len()), (0x30, 0));
    let (tbs_tag, tbs_body, after_tbs) = read_tlv(body);
    assert_eq!(tbs_tag, 0x30);
    let tbs_len = body.len() - after_tbs.len();
    let tbs = &body[..tbs_len];
    let (_, _, signature) = read_tlv(after_tbs);
    let (bits, signature, rest) = read_tlv(signature);
    assert_eq!(
        (bits, signature[0], signature.len(), rest.len()),
        (0x03, 0, 65, 0)
    );
    let key = ed25519_dalek::SigningKey::from_bytes(&secret).verifying_key();
    let public: VerifyingKey = key;
    let signature = Signature::from_slice(&signature[1..]).unwrap();
    assert!(public.verify(tbs, &signature).is_ok());
    assert!(tbs_body.windows(4).any(|window| window == b"exit"));
    let pkcs8_tail = &made.key_pkcs8[made.key_pkcs8.len() - 32..];
    assert_eq!(pkcs8_tail, secret);
}

#[test]
fn pem_wraps_at_64_between_its_labels() {
    let lines = pem("CERTIFICATE", &[1u8; 100]);
    assert_eq!(lines.first().unwrap(), "-----BEGIN CERTIFICATE-----");
    assert_eq!(lines.last().unwrap(), "-----END CERTIFICATE-----");
    assert_eq!(lines[1].len(), 64);
    assert!(
        lines[1..lines.len() - 1]
            .iter()
            .all(|line| line.len() <= 64)
    );
}

#[test]
fn a_phone_derives_the_credential_its_exit_admits() {
    let exit_secret = [3u8; 32];
    let phone_secret = [9u8; 32];
    let admitted = admitted(&exit_secret, &[device(15, &phone_secret)]);
    let shared = exit::shared(&phone_secret, &exit::public(&exit_secret)).unwrap();
    assert_eq!(admitted.len(), 1);
    assert_eq!(admitted[0].1.credential, exit::credential(&shared));
    assert!(admitted[0].1.name.starts_with("15-"));
}

#[test]
fn a_low_order_device_key_is_left_out_and_a_repeated_one_admitted_once() {
    let exit_secret = [3u8; 32];
    let mut low = device(18, &[1u8; 32]);
    low.agreement = [0u8; 32];
    let twice = device(15, &[9u8; 32]);
    let admitted = admitted(&exit_secret, &[twice.clone(), low, twice]);
    assert_eq!(admitted.len(), 1);
    assert_eq!(admitted[0].0.account, 15);
}

#[test]
fn the_config_serves_each_port_granted_and_refuses_smtp() {
    let exit_secret = [3u8; 32];
    let users: Vec<Admitted> = admitted(&exit_secret, &[device(15, &[9u8; 32])])
        .into_iter()
        .map(|(_, user)| user)
        .collect();
    let handshake = handshake();
    let lines = vec!["pem".to_owned()];
    let both = Server {
        reality_private: "key",
        handshake: &handshake,
        tcp: Some(443),
        udp: Some(8443),
        certificate: &lines,
        key: &lines,
        admitted: &users,
    };
    let made = config(&both);
    let inbounds = made["inbounds"].as_array().unwrap();
    assert_eq!(inbounds.len(), 2);
    assert_eq!(inbounds[0]["type"], "vless");
    assert_eq!(inbounds[0]["listen_port"], 443);
    assert_eq!(
        inbounds[0]["users"][0]["uuid"],
        users[0].credential.uuid.as_str()
    );
    let short_id = &inbounds[0]["tls"]["reality"]["short_id"][0];
    assert_eq!(short_id, users[0].credential.short_id.as_str());
    assert_eq!(
        inbounds[0]["tls"]["reality"]["handshake"]["server_port"],
        443
    );
    assert_eq!(inbounds[1]["type"], "hysteria2");
    assert_eq!(inbounds[1]["listen_port"], 8443);
    assert_eq!(
        inbounds[1]["users"][0]["password"],
        users[0].credential.password.as_str()
    );
    assert_eq!(made["route"]["rules"][0]["port"], serde_json::json!(SMTP));
    assert_eq!(made["route"]["rules"][0]["action"], "reject");
    let tcp_only = Server { udp: None, ..both };
    let made = config(&tcp_only);
    assert_eq!(made["inbounds"].as_array().unwrap().len(), 1);
}

#[test]
fn settings_name_a_group_a_region_and_a_handshake_site() {
    let written = "group = 7\nregion = \"Frankfurt\"\nhandshake = \"www.example.org:443\"\ndns = \"192.0.2.53\"\n";
    let parsed = settings::parsed(written).unwrap();
    assert_eq!(parsed.group, 7);
    assert_eq!(parsed.region, "Frankfurt");
    assert_eq!(parsed.handshake, handshake());
    assert_eq!(parsed.dns, "192.0.2.53");
    for refused in [
        "group = 7\nregion = \"x\"\nhandshake = \"www.example.org\"\ndns = \"d\"\n",
        "group = 7\nregion = \"x\"\nhandshake = \":443\"\ndns = \"d\"\n",
        "group = 7\nregion = \"x\"\nhandshake = \"a:99999\"\ndns = \"d\"\n",
        "group = 7\nregion = \"x\"\nhandshake = \"a:443\"\ndns = \"d\"\nport = 1\n",
        "region = \"x\"\nhandshake = \"a:443\"\ndns = \"d\"\n",
        "group = 7\nregion = \"x\"\nhandshake = \"a:443\"\n",
    ] {
        assert!(settings::parsed(refused).is_err(), "{refused}");
    }
}

#[test]
fn an_exit_is_named_by_its_folder_under_its_owners_home() {
    let mut placement = Placement {
        id: 4,
        node: vec![1],
        program: "exit".into(),
        code: abi::BlobId::Sha256([0; 32]),
        grants: Vec::new(),
        folder: Some("fra".into()),
        by: 18,
        since: 1,
    };
    let named = Named::of(&placement, "eddy".into());
    assert_eq!(named.settings(), "/home/eddy/exit/fra.toml");
    assert_eq!(named.published(), "/home/eddy/exit/fra.json");
    placement.folder = None;
    assert_eq!(Named::of(&placement, "eddy".into()).name, "exit");
}

#[test]
fn the_published_inputs_change_with_the_phones_and_the_reach() {
    let named = Named {
        owner: "eddy".into(),
        name: "fra".into(),
    };
    let written = "group = 7\nregion = \"F\"\nhandshake = \"a:443\"\ndns = \"192.0.2.53\"\n";
    let settings = settings::parsed(written).unwrap();
    let keys = Keys {
        reality: [1; 32],
        exit: [2; 32],
        hy2: [3; 32],
    };
    let one = [device(15, &[9; 32])];
    let two = [device(15, &[9; 32]), device(18, &[8; 32])];
    let reach = Reach {
        address: "203.0.113.7".into(),
        tcp: Some(443),
        udp: None,
    };
    let first = public(&named, &settings, &keys, Vec::new(), &one);
    let second = public(&named, &settings, &keys, Vec::new(), &two);
    assert_eq!(first.phones[0].device, exit::hex(&one[0].agreement));
    assert_eq!(first.dns, "192.0.2.53");
    let on_phone = exit::shared(&[9; 32], &exit::public(&keys.exit)).unwrap();
    let phone_opens = exit::public(&exit::sealing(&on_phone));
    assert_eq!(first.phones[0].sealed_to, phone_opens);
    assert_eq!(
        first.reality_public,
        published::base64_url(&exit::public(&[1; 32]))
    );
    let moved = Reach {
        address: "203.0.113.8".into(),
        ..reach.clone()
    };
    let inputs = |public: &Public, reach: &Reach| published::inputs(public, reach).unwrap();
    assert_ne!(inputs(&first, &reach), inputs(&second, &reach));
    assert_ne!(inputs(&first, &reach), inputs(&first, &moved));
    assert_eq!(inputs(&first, &reach), inputs(&first.clone(), &reach));
    let ports = [Port {
        port: 443,
        proto: Proto::Tcp,
    }];
    assert_eq!(port_of(&ports, Proto::Tcp), Some(443));
    assert_eq!(port_of(&ports, Proto::Udp), None);
}

#[test]
fn a_publish_is_current_only_while_the_file_on_chain_is_the_one_written() {
    let inputs = [1; 32];
    let written = [2; 32];
    let record = published::record(&inputs, &written);
    let current = |record: Option<&[u8]>, inputs: &[u8; 32], file: Option<&[u8; 32]>| {
        published::is_current(record, inputs, file)
    };
    assert!(current(Some(&record), &inputs, Some(&written)));
    assert!(!current(Some(&record), &inputs, None));
    assert!(!current(Some(&record), &inputs, Some(&[3; 32])));
    assert!(!current(Some(&record), &[4; 32], Some(&written)));
    assert!(!current(None, &inputs, Some(&written)));
}

#[test]
fn sing_box_is_asked_with_its_config_as_a_file_of_its_own_folder() {
    let resident = sing_box(b"{}".to_vec());
    assert_eq!(resident.name, RESIDENT);
    assert_eq!(resident.program, SING_BOX);
    assert_eq!(resident.args, ["run", "-c", CONFIG]);
    assert_eq!(resident.files.len(), 1);
    assert_eq!(resident.files[0].name, CONFIG);
    assert_eq!(resident.files[0].bytes, b"{}");
}

#[test]
fn settings_that_are_not_text_or_not_settings_do_not_read() {
    assert!(settings::read(vec![0xff, 0xfe]).is_err());
    assert!(settings::read(b"group = 7\n".to_vec()).is_err());
    let written = "group = 7\nregion = \"F\"\nhandshake = \"a:443\"\ndns = \"192.0.2.53\"\n";
    assert_eq!(
        settings::read(written.as_bytes().to_vec()).unwrap().group,
        7
    );
}

const WRITE: &str = "workdir write";

fn asked(call: &Called) -> String {
    let target = [HOLD, QUERY, BLOBS, LAND, WORKDIR]
        .into_iter()
        .find(|target| call.target == *target)
        .unwrap_or("another");
    match abi::decode::<WorkdirAsk>(&call.payload) {
        Ok(WorkdirAsk::Write { .. }) if target == WORKDIR => WRITE.into(),
        _ => target.into(),
    }
}

fn answered(call: &Called, landed: &Answer) -> Answer {
    match asked(call).as_str() {
        HOLD => Ok(abi::encode(&())),
        BLOBS => Ok(abi::encode(&vec![abi::BlobId::Sha256([0; 32])])),
        LAND => landed.clone(),
        WRITE => Ok(abi::encode(&String::from(PUBLISHED))),
        _ => Err(program::not_found("nothing here")),
    }
}

fn ran<A: Awaiting>(op: Vec<u8>, landed: Answer) -> (Result<(), Error>, Vec<String>) {
    let host = MockHost::default();
    let env = MockHost::env(A::NAME);
    let mut step = program::awaiting::start::<A>(host.exec(env.clone()), &op);
    loop {
        let suspended = match step {
            Step::Done(done) => return (done, host.borrow().calls.iter().map(asked).collect()),
            Step::Parked(suspended) => suspended,
        };
        let call = host
            .borrow()
            .calls
            .last()
            .cloned()
            .expect("a parked run awaits a call");
        let answer = answered(&call, &landed);
        step = program::awaiting::resume(suspended, env.clone(), call.ticket, answer);
    }
}

#[test]
fn a_run_holds_its_placement_before_it_asks_anything_else() {
    let head = abi::encode(&Event::Head {
        height: 2,
        since: 1,
    });
    let (_, asked) = ran::<ExitHalo>(head, Ok(Vec::new()));
    assert_eq!(asked.first().map(String::as_str), Some(HOLD));
    assert_eq!(asked.iter().filter(|asked| *asked == HOLD).count(), 1);
}

struct Publishing;

impl Program for Publishing {
    const NAME: &'static str = "exit";
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for Publishing {
    async fn execute(ctx: Ctx, (): ()) -> Result<(), Error> {
        let named = Named {
            owner: "eddy".into(),
            name: "fra".into(),
        };
        let written = "group = 7\nregion = \"F\"\nhandshake = \"a:443\"\ndns = \"192.0.2.53\"\n";
        let settings = settings::parsed(written).unwrap();
        let keys = Keys {
            reality: [1; 32],
            exit: [2; 32],
            hy2: [3; 32],
        };
        let reach = Reach {
            address: "203.0.113.7".into(),
            tcp: Some(443),
            udp: None,
        };
        let public = public(&named, &settings, &keys, Vec::new(), &[]);
        publish(&ctx, &named, public, reach).await
    }
}

#[test]
fn a_publish_is_recorded_only_once_files_applied_its_commit() {
    let refused = program::unauthorized("the node may not write /home/eddy/exit/");
    let (done, asked) = ran::<Publishing>(abi::encode(&()), Err(refused.clone()));
    assert_eq!(done.map_err(|error| error.code), Err(refused.code));
    assert_eq!(asked, [QUERY, WORKDIR, BLOBS, QUERY, LAND]);
    let (done, asked) = ran::<Publishing>(abi::encode(&()), Ok(Vec::new()));
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(asked, [QUERY, WORKDIR, BLOBS, QUERY, LAND, WRITE]);
}
