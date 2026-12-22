use super::*;
use crate::devices::Device;
use crate::devices::{Contact, Enrollment, register, unregister};
use identity_contract as identity;
use store::{PageRequest, PageResponse};

thread_local! {
    static MEMBERSHIP: Cell<Option<u64>> = const { Cell::new(Some(1)) };
}

struct Identity;

impl Program for Identity {
    const NAME: &'static str = "identity";
    type Op = ();
    type Query = identity::Query;
    type Reply = identity::Reply;

    fn query(_: &QueryCtx, query: Self::Query) -> Result<Self::Reply, Error> {
        let generation = MEMBERSHIP.get();
        match query {
            identity::Query::OfKey { .. } => Ok(identity::Reply::Number(generation.map(|_| OWNER))),
            identity::Query::Generation { .. } => {
                Ok(identity::Reply::Generation(generation.unwrap()))
            }
            identity::Query::Get { number } => {
                let keys = generation
                    .into_iter()
                    .map(|_| identity::Key {
                        scheme: program::Scheme::Ed25519,
                        key: vec![9; 32],
                        label: None,
                        added_at: 0,
                    })
                    .collect();
                Ok(identity::Reply::Account(Some(identity::Account {
                    number,
                    card: identity::Card {
                        name: "test".into(),
                        avatar: None,
                        bio: None,
                        updated_at: 0,
                    },
                    control: identity::Control::User { keys },
                })))
            }
            _ => panic!(),
        }
    }
}

fn world() -> MockHost {
    MEMBERSHIP.set(Some(1));
    let host = setup();
    host.sibling::<Identity>(Identity::NAME, &MockHost::default());
    ROUTE.put(
        &host.exec(env()),
        &Route {
            link: Some(LINK),
            key: KEY,
            relay: relay(),
        },
    );
    host
}

fn page(host: &MockHost, after: Option<Vec<u8>>) -> PageResponse<Device> {
    devices::devices(
        &host.query(env()),
        OWNER,
        PageRequest {
            after,
            limit: Some(1),
        },
    )
    .unwrap()
}

#[test]
fn only_the_signing_device_registers_or_withdraws_its_ciphertext() {
    let host = world();
    let key = vec![9; 32];
    let signer = host.exec(env().signed(key.clone(), Some(OWNER)));
    let swapped = host.exec(env().signed(key, Some(GUEST)));
    let program = host.exec(env().from_program("caller", Some(OWNER)));
    assert!(register(&program, KEY, vec![1]).is_err());
    assert!(register(&swapped, KEY, vec![1]).is_err());
    assert!(register(&signer, [7; 32], vec![1]).is_err());
    assert!(register(&signer, KEY, vec![]).is_err());
    register(&signer, KEY, vec![1]).unwrap();
    register(&signer, KEY, vec![2]).unwrap();
    assert!(unregister(&swapped).is_err());
    assert_eq!(page(&host, None).items[0].registration.sealed, vec![2]);
    ROUTE.put(
        &signer,
        &Route {
            link: None,
            key: [3; 32],
            relay: relay(),
        },
    );
    assert!(page(&host, None).items.is_empty());
    signer.delete(ROUTE.key());
    unregister(&signer).unwrap();
    assert!(!DEVICES.has(&signer, &(OWNER, vec![9; 32])));
}

#[test]
fn a_removed_and_reissued_key_does_not_revive_an_old_registration() {
    let host = world();
    let signer = host.exec(env().signed(vec![9; 32], Some(OWNER)));
    register(&signer, KEY, vec![1]).unwrap();
    assert_eq!(page(&host, None).items.len(), 1);
    MEMBERSHIP.set(None);
    assert!(page(&host, None).items.is_empty());
    MEMBERSHIP.set(Some(2));
    assert!(page(&host, None).items.is_empty());
    register(&signer, KEY, vec![2]).unwrap();
    let older = host.exec(env().signed(vec![1; 32], Some(OWNER)));
    register(&older, KEY, vec![3]).unwrap();
    let first = page(&host, None);
    assert!(first.items.is_empty());
    assert!(first.next.is_some());
    let current = page(&host, first.next);
    assert_eq!(current.items[0].registration.generation, 2);
}

#[test]
fn the_opened_contact_is_bound_to_this_enrollment() {
    let host = world();
    let signer = host.exec(env().signed(vec![9; 32], Some(OWNER)));
    register(&signer, KEY, vec![2]).unwrap();
    let device = page(&host, None).items.remove(0);
    let mut body = Enrollment {
        network: b"test".to_vec(),
        account: OWNER,
        key: device.key.clone(),
        generation: 1,
        sender: KEY,
        contact: Contact {
            recipient: [5; 32],
            token: vec![7; 16],
            same_address: [6; 32],
        },
    };
    let opened = abi::encode(&body);
    assert_eq!(
        device.contact(b"test", OWNER, &opened),
        Some(body.contact.clone())
    );
    assert_eq!(device.contact(b"elsewhere", OWNER, &opened), None);
    assert_eq!(device.contact(b"test", GUEST, &opened), None);
    body.generation += 1;
    assert_eq!(device.contact(b"test", OWNER, &abi::encode(&body)), None);
    body.generation -= 1;
    body.sender = [2; 32];
    assert_eq!(device.contact(b"test", OWNER, &abi::encode(&body)), None);
    body.sender = KEY;
    body.key.clear();
    assert_eq!(device.contact(b"test", OWNER, &abi::encode(&body)), None);
}

fn seeds(byte: u8) -> delivery::Seeds {
    delivery::Seeds {
        ephemeral: [byte; delivery::KEY],
        file_key: [byte; delivery::FILE_KEY],
        nonce: [byte; delivery::PAYLOAD_NONCE],
    }
}

#[test]
fn only_the_sender_opens_registration_and_only_the_registered_device_opens_the_locator() {
    use crate::devices::Locator;
    let node_seed = [8; 32];
    let sender = ed25519_dalek::SigningKey::from_bytes(&node_seed)
        .verifying_key()
        .to_bytes();
    let phone = || delivery::Pending::from_seed([19; 32]);
    let enrollment = Enrollment {
        network: b"network".to_vec(),
        account: OWNER,
        key: vec![3; 32],
        generation: 7,
        sender,
        contact: Contact {
            recipient: phone().recipient(),
            token: vec![7; 16],
            same_address: [6; 32],
        },
    };
    let sealed = enrollment.seal("renamed", &seeds(22)).unwrap();
    assert_ne!(sealed, enrollment.seal("renamed", &seeds(23)).unwrap());
    assert!(delivery::open_as_node(&[9; 32], &sealed).is_err());
    let plain = delivery::open_as_node(&node_seed, &sealed).unwrap();
    let (program, opened): (String, Vec<u8>) = abi::decode(&plain).unwrap();
    assert_eq!(program, "renamed");
    let device = Device {
        key: enrollment.key.clone(),
        registration: devices::Registration {
            generation: 7,
            sender,
            order: 1,
            sealed,
        },
    };
    let contact = device.contact(b"network", OWNER, &opened).unwrap();
    let locator = device.locator(b"network", OWNER, 43);
    let wake = delivery::seal(contact.recipient, &seeds(24), &locator).unwrap();
    assert!(delivery::open_as_node(&node_seed, &wake).is_err());
    let read = |recipient, network: &[u8], account, key: &[u8], generation| {
        Locator::open(recipient, &wake, network, account, key, generation)
    };
    assert_eq!(read(phone(), b"network", OWNER, &device.key, 7), Some(43));
    assert_eq!(read(phone(), b"other", OWNER, &device.key, 7), None);
    assert_eq!(read(phone(), b"network", GUEST, &device.key, 7), None);
    assert_eq!(read(phone(), b"network", OWNER, &[1], 7), None);
    assert_eq!(read(phone(), b"network", OWNER, &device.key, 8), None);
    assert_eq!(
        read(
            delivery::Pending::from_seed([29; 32]),
            b"network",
            OWNER,
            &device.key,
            7
        ),
        None
    );
}

#[test]
fn only_the_sender_hands_a_batch_and_a_gone_wake_never_retires_a_newer_registration() {
    use crate::devices::retire_gone;
    let host = world();
    let device = host.exec(env().signed(vec![9; 32], Some(OWNER)));
    register(&device, KEY, vec![1]).unwrap();
    let old = page(&host, None).items[0].retired(&device, OWNER);
    register(&device, KEY, vec![2]).unwrap();
    let new = page(&host, None).items[0].retired(&device, OWNER);
    let sender = host.exec(env().signed(KEY.to_vec(), None));
    assert!(crate::send::sending(&device).is_err());
    assert_eq!(crate::send::sending(&sender).unwrap().key, KEY);
    let wakes = [old, new];
    retire_gone(&sender, &wakes, &[0, 7]).unwrap();
    assert_eq!(page(&host, None).items.len(), 1);
    retire_gone(&sender, &wakes, &[1]).unwrap();
    assert!(page(&host, None).items.is_empty());
}

#[test]
fn a_device_holds_one_place_in_enrollment_order() {
    let host = world();
    let device = host.exec(env().signed(vec![9; 32], Some(OWNER)));
    register(&device, KEY, vec![1]).unwrap();
    register(&device, KEY, vec![2]).unwrap();
    assert_eq!(ORDER.get(&device).unwrap(), Some(2));
    assert_eq!(page(&host, None).items.len(), 1);
    assert_eq!(page(&host, None).items[0].registration.order, 2);
    unregister(&device).unwrap();
    assert!(page(&host, None).items.is_empty());
    assert_eq!(ORDER.get(&device).unwrap(), Some(2));
}

#[test]
fn a_device_reads_its_own_registration_as_it_is_kept() {
    let host = world();
    let device = host.exec(env().signed(vec![9; 32], Some(OWNER)));
    let asked = |key: Vec<u8>| {
        let account = OWNER;
        Push::query(&host.query(env()), Query::Registration { account, key }).unwrap()
    };
    assert_eq!(asked(vec![9; 32]), Reply::Registration(None));
    register(&device, KEY, vec![1]).unwrap();
    let Reply::Registration(Some(kept)) = asked(vec![9; 32]) else {
        panic!("the registered device has a row");
    };
    assert_eq!((kept.sender, kept.sealed), (KEY, vec![1]));
    assert_eq!(asked(vec![1; 32]), Reply::Registration(None));
    unregister(&device).unwrap();
    assert_eq!(asked(vec![9; 32]), Reply::Registration(None));
}
