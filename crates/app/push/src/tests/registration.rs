mod cards;
mod seen;

use super::*;
use crate::devices::{Device, Sealed, enroll, unregister};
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

fn register(ctx: &ExecCtx, sender: Key, sealed: Vec<u8>) -> Result<(), Error> {
    enroll(ctx, sender, Sealed::new(sealed))
}

fn world() -> MockHost {
    MEMBERSHIP.set(Some(1));
    let host = setup();
    host.sibling::<Identity>(Identity::NAME, &MockHost::default());
    ROUTED.put(
        &host.exec(env()),
        &Routed {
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
    ROUTED.put(
        &signer,
        &Routed {
            link: None,
            key: [3; 32],
            relay: relay(),
        },
    );
    assert!(page(&host, None).items.is_empty());
    signer.delete(ROUTED.key());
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
fn a_registered_devices_letters_are_sealed_for_the_row_it_holds() {
    let host = world();
    let signer = host.exec(env().signed(vec![9; 32], Some(OWNER)));
    register(&signer, KEY, vec![2]).unwrap();
    let holder = page(&host, None).items.remove(0).holder(b"test", OWNER);
    assert_eq!(
        holder,
        devices::Holder {
            network: b"test".to_vec(),
            account: OWNER,
            key: vec![9; 32],
            generation: 1,
        }
    );
}

#[test]
fn a_device_that_does_not_read_goes_by_its_senders_word_alone_unless_it_enrolled_again() {
    use crate::devices::dropped;
    let host = world();
    let device = host.exec(env().signed(vec![9; 32], Some(OWNER)));
    let sender = host.exec(env().signed(KEY.to_vec(), None));
    register(&device, KEY, vec![1]).unwrap();
    let old = [page(&host, None).items[0].retired(&device, OWNER)];
    assert!(dropped(&device, &old).is_err());
    register(&device, KEY, vec![2]).unwrap();
    dropped(&sender, &old).unwrap();
    let now = page(&host, None).items[0].retired(&device, OWNER);
    dropped(&sender, &[now]).unwrap();
    assert!(page(&host, None).items.is_empty());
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
        let query = host.query(env());
        let bare = Query::Registration {
            account,
            key: key.clone(),
        };
        let Reply::Registration(bare) = Push::query(&query, bare).unwrap() else {
            panic!("an app built before Registered reads its own answer");
        };
        let Reply::Registered(row) =
            Push::query(&query, Query::Registered { account, key }).unwrap()
        else {
            panic!("Registered answers its own reply");
        };
        let row = row.map(|row| row.read().unwrap());
        assert_eq!(bare, row, "both say the row that stands");
        row
    };
    assert_eq!(asked(vec![9; 32]), None);
    register(&device, KEY, vec![1]).unwrap();
    let kept = asked(vec![9; 32]).unwrap();
    assert_eq!((kept.sender, kept.sealed), (KEY, vec![1]));
    assert_eq!(asked(vec![1; 32]), None);
    unregister(&device).unwrap();
    assert_eq!(asked(vec![9; 32]), None);
}
