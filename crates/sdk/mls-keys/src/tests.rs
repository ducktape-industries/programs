use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use futures::executor::block_on;

use super::*;
use crate::computers::Beside;

const NAMES: Names = Names {
    device_secret: "seal/device",
    state_key: "mls/key",
    state: "mls/state",
};
const ROOM: &str = "dm-1-2";

#[derive(Clone, Default)]
struct Memory {
    secrets: Rc<RefCell<BTreeMap<String, [u8; 32]>>>,
    kept: Rc<RefCell<BTreeMap<String, Vec<u8>>>>,
    lent: Rc<RefCell<BTreeMap<Vec<u8>, Vec<u8>>>>,
    lends_nothing: Rc<Cell<bool>>,
    shares: bool,
    seed: u8,
}

impl Store for Memory {
    type Turn = ();

    async fn random32(&self) -> Result<[u8; 32], Error> {
        Ok([9; 32])
    }

    async fn secret(&self, name: &str) -> Result<[u8; 32], Error> {
        let mut secrets = self.secrets.borrow_mut();
        let made = [self.seed.wrapping_add(secrets.len() as u8 + 1); 32];
        Ok(*secrets.entry(name.to_owned()).or_insert(made))
    }

    async fn kept(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        Ok(self.kept.borrow().get(name).cloned())
    }

    async fn keep(&self, name: &str, value: Vec<u8>) -> Result<(), Error> {
        self.kept.borrow_mut().insert(name.to_owned(), value);
        Ok(())
    }

    async fn remove(&self, name: &str) -> Result<(), Error> {
        self.kept.borrow_mut().remove(name);
        Ok(())
    }

    async fn shares_turns(&self) -> bool {
        self.shares
    }

    async fn turn(&self, _name: &str) -> Result<(), Error> {
        Ok(())
    }

    async fn lend(&self, group: Vec<u8>, reader: Option<Vec<u8>>) -> Result<(), Error> {
        if self.lends_nothing.get() {
            return Err(crate::kept::fault("the store is locked"));
        }
        let mut lent = self.lent.borrow_mut();
        lent.remove(&group);
        lent.extend(reader.map(|reader| (group, reader)));
        Ok(())
    }

    async fn lend_keys(&self, keys: Option<Vec<u8>>) -> Result<(), Error> {
        self.lend(crate::keys_of("mail"), keys).await
    }

    fn log(&self, _line: &str) {}
}

struct Here<'a, K>(&'a K);

impl<'a, K: Keys> Transport for Here<'a, K> {
    type Turn = K::Turn<'a>;

    async fn ask(&self, call: Vec<u8>) -> Result<Vec<u8>, Error> {
        answer(self.0, read(&call)?).await
    }

    async fn turn(&self) -> Result<K::Turn<'a>, Error> {
        self.0.turn().await
    }
}

fn kept(store: &Memory, account: u64) -> Kept {
    block_on(Kept::open(store, NAMES, b"net".to_vec(), account, group_id)).unwrap()
}

fn room() -> String {
    ROOM.to_owned()
}

#[test]
fn a_room_founded_and_joined_through_calls_carries_a_message_once() {
    let (ada_store, bo_store) = (
        Memory::default(),
        Memory {
            seed: 50,
            ..Memory::default()
        },
    );
    let (ada, bo) = (kept(&ada_store, 1), kept(&bo_store, 2));
    let (ada, bo) = (ada.at(&ada_store), bo.at(&bo_store));
    let (ada, bo) = (Asked(Here(&ada)), Asked(Here(&bo)));
    block_on(async {
        let ada_turn = ada.turn().await.unwrap();
        let bo_turn = bo.turn().await.unwrap();
        ada.found(room()).await.unwrap();
        let (packages, last_resort) = bo.key_packages(1).await.unwrap();
        assert_eq!(bo.last_resort(last_resort).await.unwrap(), Some(true));
        let (commit, welcome) = ada.propose(room(), packages, vec![]).await.unwrap();
        assert_eq!(ada.pending(room()).await.unwrap(), Some(commit));
        ada.settle(room(), true).await.unwrap();
        bo.join(room(), welcome.expect("an add carries a Welcome"))
            .await
            .unwrap();
        assert_eq!(bo.epoch(room()).await.unwrap(), Some(1));
        assert_eq!(bo.leaf(room()).await.unwrap(), Some(1));
        let hello = ada.say(room(), b"hello".to_vec()).await.unwrap();
        let heard = bo.hear(room(), hello.clone()).await.unwrap();
        assert!(matches!(heard, Heard::Said { plain, .. } if plain == b"hello"));
        assert_eq!(
            bo.hear(room(), hello).await.unwrap(),
            Heard::Unheard,
            "a message key opens once"
        );
        ada_turn.end().await.unwrap();
        bo_turn.end().await.unwrap();
    });
}

#[test]
fn a_commit_the_member_refuses_is_unheard_and_a_hear_outside_a_turn_is_a_fault() {
    let store = Memory::default();
    let ada = kept(&store, 1);
    let ada = ada.at(&store);
    block_on(async {
        let turn = ada.turn().await.unwrap();
        ada.found(room()).await.unwrap();
        let heard = ada.hear(room(), vec![0xde, 0xad]).await.unwrap();
        assert_eq!(heard, Heard::Unheard);
        turn.end().await.unwrap();
        let fault = ada.hear(room(), vec![0xde, 0xad]).await.unwrap_err();
        assert_eq!(fault.code, "wrong_state");
    });
}

#[test]
fn a_change_outside_a_turn_is_refused_and_changes_nothing() {
    let store = Memory::default();
    let ada = kept(&store, 1);
    let ada = ada.at(&store);
    block_on(async {
        let refused = ada.found(room()).await.unwrap_err();
        assert_eq!(refused.code, "wrong_state");
        assert_eq!(ada.epoch(room()).await.unwrap(), None);
    });
}

#[test]
fn a_turn_ended_saves_what_it_changed_and_the_member_opens_again_with_it() {
    let store = Memory::default();
    let first = kept(&store, 1);
    let agreement = first.agreement.public;
    let first = first.at(&store);
    let key = block_on(async {
        let turn = first.turn().await.unwrap();
        first.found(room()).await.unwrap();
        turn.end().await.unwrap();
        first.signature_key().await.unwrap()
    });
    let again = kept(&store, 1);
    let again = again.at(&store);
    block_on(async {
        assert_eq!(again.signature_key().await.unwrap(), key);
        assert_eq!(again.epoch(room()).await.unwrap(), Some(0));
        assert_eq!(again.agreement().await.unwrap(), agreement);
    });
}

#[test]
fn a_turn_reloads_the_state_another_instance_kept() {
    let store = Memory {
        shares: true,
        ..Memory::default()
    };
    let (one, two) = (kept(&store, 1), kept(&store, 1));
    let (one, two) = (one.at(&store), two.at(&store));
    block_on(async {
        let turn = one.turn().await.unwrap();
        one.found(room()).await.unwrap();
        turn.end().await.unwrap();
        assert_eq!(two.epoch(room()).await.unwrap(), None);
        let _turn = two.turn().await.unwrap();
        assert_eq!(two.epoch(room()).await.unwrap(), Some(0));
    });
}

#[test]
fn a_label_opens_only_what_was_sealed_under_it() {
    let store = Memory::default();
    let ada = kept(&store, 1);
    let ada = ada.at(&store);
    let asked = Asked(Here(&ada));
    block_on(async {
        let sealed = asked
            .seal("mls/post/a/1".into(), b"hi".to_vec())
            .await
            .unwrap();
        let opened = asked.open("mls/post/a/1".into(), sealed.clone()).await;
        assert_eq!(opened.unwrap(), Some(b"hi".to_vec()));
        assert_eq!(
            asked.open("mls/post/a/2".into(), sealed).await.unwrap(),
            None
        );
    });
}

#[test]
fn a_reader_is_lent_to_the_store_by_its_group_until_the_place_is_forgotten() {
    let store = Memory::default();
    let ada = kept(&store, 1);
    let ada = ada.at(&store);
    let asked = Asked(Here(&ada));
    block_on(async {
        let refused = asked.lend(room()).await.unwrap_err();
        assert_eq!(refused.code, "wrong_state", "it holds no such group");
        let turn = ada.turn().await.unwrap();
        ada.found(room()).await.unwrap();
        turn.end().await.unwrap();
        asked.lend(room()).await.unwrap();
    });
    let group = group_id(b"net", &room());
    let lent = store.lent.borrow().get(&group).cloned().unwrap();
    assert_eq!(mls_member::Past::open(&lent).unwrap().epoch(), 0);
    block_on(async {
        let turn = ada.turn().await.unwrap();
        store.lends_nothing.set(true);
        assert!(asked.lend(room()).await.is_err(), "the store took nothing");
        assert!(ada.forget(room()).await.is_err(), "its reader is still out");
        assert_eq!(ada.epoch(room()).await.unwrap(), Some(0));
        store.lends_nothing.set(false);
        ada.forget(room()).await.unwrap();
        turn.end().await.unwrap();
    });
    assert!(store.lent.borrow().is_empty());
}

#[test]
fn the_keys_a_program_lends_are_whole_each_time_and_no_group_decides_about_them() {
    let store = Memory::default();
    let ada = kept(&store, 1);
    let ada = ada.at(&store);
    let lent = || store.lent.borrow().get(&crate::keys_of("mail")).cloned();
    block_on(async {
        let turn = ada.turn().await.unwrap();
        ada.found(room()).await.unwrap();
        let asked = Asked(Here(&ada));
        asked.lend(room()).await.unwrap();
        for keys in [vec![1, 2], vec![2]] {
            asked.lend_keys(Some(keys)).await.unwrap();
        }
        ada.forget(room()).await.unwrap();
        assert_eq!(lent(), Some(vec![2]), "the last ones alone");
        asked.lend_keys(None).await.unwrap();
        turn.end().await.unwrap();
    });
    assert!(store.lent.borrow().is_empty());
}

#[test]
fn a_call_the_keeper_does_not_know_is_refused_as_unknown() {
    assert_eq!(read(&[255]).unwrap_err().code, "unknown_request");
}

#[test]
fn an_upload_of_a_later_form_is_refused_as_one_and_one_that_does_not_read_is_not() {
    let store = Memory::default();
    let ada = kept(&store, 1);
    let ada = ada.at(&store);
    let ada = Asked(Here(&ada));
    block_on(async {
        let turn = ada.turn().await.unwrap();
        let later = ada.retain(room(), b"\xffmls\x02held".to_vec()).await;
        let later = later.unwrap_err();
        assert!(is_of_a_later_form(&later), "{later:?}");
        assert!(later.message.contains("form 2"), "{later:?}");
        for unread in [&b"\0"[..], b"\xffmls\x01\0", b"\xffmls"] {
            let refusal = ada.retain(room(), unread.to_vec()).await.unwrap_err();
            assert!(!is_of_a_later_form(&refusal), "{refusal:?}");
        }
        turn.end().await.unwrap();
    });
}

#[test]
fn only_the_calls_that_change_the_member_are_marked_so() {
    assert!(Call::Found { place: room() }.changes());
    assert!(
        Call::ReadTo {
            place: room(),
            seq: 1
        }
        .changes()
    );
    assert!(!Call::Epoch { place: room() }.changes());
    assert!(
        !Call::Seal {
            label: room(),
            plain: vec![]
        }
        .changes()
    );
}

#[test]
fn a_retired_call_keeps_its_number_and_is_unknown_with_or_without_what_it_once_carried() {
    let lend = Call::Lend { place: room() };
    let last = borsh::to_vec(&Call::Emulations {}).unwrap()[0];
    let retired = [(Call::Enter, last + 1), (Call::Door, last + 2)];
    assert_eq!(borsh::to_vec(&lend).unwrap()[0], last + 3, "after them");
    let place = borsh::to_vec("room").unwrap();
    for (call, number) in retired {
        assert_eq!(borsh::to_vec(&call).unwrap(), [number]);
        for carried in [&[][..], &place] {
            let refusal = read(&[&[number], carried].concat()).unwrap_err();
            assert_eq!(refusal.code, "unknown_request");
            assert!(is_unknown(&refusal));
        }
    }
}

#[test]
fn the_calls_made_after_lend_are_numbered_past_it() {
    let place = room();
    let lend = Call::Lend {
        place: place.clone(),
    };
    let lend = borsh::to_vec(&lend).unwrap()[0];
    let made = [
        Call::NameGroup {
            place: place.clone(),
            group_id: vec![1],
        },
        Call::JoinAdded {
            place,
            welcome: vec![2],
            commit: vec![3],
        },
        Call::AccountPackages {
            key: [4; 32],
            emulation: vec![5],
            count: 6,
        },
        Call::HoldPackage { opened_by: vec![7] },
    ];
    for (call, number) in made.into_iter().zip(lend + 1..) {
        let sent = borsh::to_vec(&call).unwrap();
        assert_eq!(sent[0], number);
        assert!(call.changes());
        assert_eq!(read(&sent).unwrap(), call);
    }
    let lends = Call::LendKeys {
        keys: Some(vec![8]),
    };
    assert_eq!(borsh::to_vec(&lends).unwrap()[0], lend + 5);
    assert!(!lends.changes());
}

#[test]
fn what_stands_beside_a_seal_opens_only_where_it_was_left_and_with_the_key_the_seal_holds() {
    let archive = recovery::Opened {
        generation: 1,
        epoch: 4,
        key: [9; 32],
    };
    let left = Beside {
        chain: b"pond",
        account: 7,
        program: "chat",
        archive: &archive,
    };
    let computers = vec![vec![1; 32], vec![2; 32]];
    let sealed = left.seal(computers.clone(), [3; computers::NONCE]).unwrap();
    assert_eq!(left.open(&sealed), Some(computers));
    let others = [
        recovery::Opened {
            epoch: 5,
            ..archive
        },
        recovery::Opened {
            generation: 2,
            ..archive
        },
        recovery::Opened {
            key: [8; 32],
            ..archive
        },
    ];
    let elsewhere = Beside {
        chain: b"home",
        ..left
    };
    let of_mail = Beside {
        program: "email",
        ..left
    };
    let of_another = Beside { account: 8, ..left };
    let of_others = others.iter().map(|archive| Beside { archive, ..left });
    for beside in of_others.chain([elsewhere, of_mail, of_another]) {
        assert_eq!(beside.open(&sealed), None, "{beside:?}");
    }
}
