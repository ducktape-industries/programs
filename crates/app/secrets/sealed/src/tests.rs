//! A value sealed by a client that opens none, over a network whose answers the test gives: a page of
//! readers an op, to keys their own accounts signed alone.
use std::cell::RefCell;
use std::collections::BTreeMap;

use identity_contract::{Account, Card, Category, Control, Life};
use mls_member::account::AccountKey;
use mls_member::{Member, random};
use program::Interface;
use program::abi::{decode, encode};
use secret_copy::Opening;
use secrets_contract::{
    BlobId, CopyState, CurrentValue, KeptCopy, Query, ReaderStanding, Reply, SealingKey,
};

use super::*;
use crate::keys::{is_signed, signed_words};

const NETWORK: &[u8] = b"net";
const KEPT_AS: &str = "secrets";
/// Its number comes after its readers', as it may.
const MAKER: AccountNumber = 900;
const VALUE: &[u8] = b"ghp_4f1d2c";

/// The network: the key each account keeps, the copies put there and the ops sent.
#[derive(Default)]
struct Pond {
    keys: BTreeMap<AccountNumber, SealingKey>,
    copies: RefCell<Vec<Vec<u8>>>,
    landed: RefCell<Vec<Vec<Op>>>,
    /// Whether the maker is an agent on no signing key.
    maker_signs_nothing: bool,
}

fn here() -> Here {
    Here {
        network: NETWORK.to_vec(),
        kept_as: KEPT_AS.to_owned(),
    }
}

fn account_key(account: AccountNumber) -> AccountKey {
    if !random::seeded() {
        random::seed([7; 32]);
    }
    let member = Member::new(NETWORK, account, mls_keys::group_id).unwrap();
    let (_, held) = member.account_key().unwrap();
    AccountKey::read(&held).unwrap()
}

/// The sealing key of `opens`, said to be the account's by `signs`.
fn sealing_key(account: AccountNumber, opens: &AccountKey, signs: &AccountKey) -> SealingKey {
    let public = Opening::of_account_key(opens.seed()).sealing_key();
    let signature = signs.sign(&signed_words(&here(), account, &public));
    SealingKey {
        account_key: opens.public(),
        signature: signature.unwrap().to_vec(),
        public,
    }
}

fn digest(at: usize) -> BlobId {
    let mut digest = [0; 32];
    digest[..8].copy_from_slice(&(at as u64).to_le_bytes());
    BlobId::Sha256(digest)
}

impl Pond {
    fn keeps_keys_of(&mut self, accounts: impl Iterator<Item = AccountNumber>) {
        for account in accounts {
            let key = account_key(account);
            let sealing = sealing_key(account, &key, &key);
            self.keys.insert(account, sealing);
        }
    }

    /// The copies each op names, by their reader.
    fn sealed_to(&self) -> Vec<Vec<AccountNumber>> {
        let landed = self.landed.borrow();
        let ops = landed.iter().flatten().filter_map(|op| match op {
            Op::Put { copies, .. } | Op::Hand { copies, .. } => Some(copies),
            _ => None,
        });
        ops.map(|copies| copies.iter().map(|copy| copy.reader).collect())
            .collect()
    }

    fn maker(&self) -> Account {
        let control = match self.maker_signs_nothing {
            false => Control::User { keys: Vec::new() },
            true => Control::Program {
                manager: 2,
                category: Category::Agent,
                life: Life::Active { keys: Vec::new() },
                script: None,
            },
        };
        Account {
            number: MAKER,
            card: Card {
                name: "maker".into(),
                avatar: None,
                bio: None,
                updated_at: 0,
            },
            control,
        }
    }

    fn says(&self, asked: Query) -> Reply {
        match asked {
            Query::KeptAs => Reply::KeptAs(KEPT_AS.into()),
            Query::Keys { accounts } => {
                let keys = accounts.iter().map(|account| self.keys.get(account));
                Reply::Keys(keys.map(|key| key.cloned()).collect())
            }
            Query::Copy { reader, .. } => Reply::Copy(self.copy_of(reader)),
            other => panic!("sealing a value does not ask {other:?}"),
        }
    }

    fn copy_of(&self, reader: AccountNumber) -> Option<KeptCopy> {
        let landed = self.landed.borrow();
        let copies = landed.iter().flatten().filter_map(|op| match op {
            Op::Put { copies, .. } => Some(copies),
            _ => None,
        });
        let mut copies = copies.flatten();
        let copy = copies.find(|copy| copy.reader == reader)?;
        Some(KeptCopy {
            value: 7,
            account_key: copy.account_key,
            blob: copy.blob,
            len: 0,
        })
    }
}

impl Client for Pond {
    async fn network(&self) -> Result<Vec<u8>, Error> {
        Ok(NETWORK.to_vec())
    }

    async fn answer<A: Ask + 'static>(&self, ask: A) -> Result<A::Reply, Error> {
        let asked: <A::Program as Interface>::Query = ask.into();
        let reply = match <A::Program as Interface>::NAME {
            identity_contract::PROGRAM => {
                encode(&identity_contract::Reply::Account(Some(self.maker())))
            }
            _ => encode(&self.says(decode(&encode(&asked)).unwrap())),
        };
        A::answer(decode(&reply).unwrap()).ok_or_else(|| fault("another reply"))
    }

    async fn put(&self, copies: Vec<Vec<u8>>) -> Result<Vec<BlobId>, Error> {
        let mut kept = self.copies.borrow_mut();
        let from = kept.len();
        kept.extend(copies);
        Ok((from..kept.len()).map(digest).collect())
    }

    async fn land(&self, ops: Vec<Op>) -> Result<(), Unlanded> {
        self.landed.borrow_mut().push(ops);
        Ok(())
    }

    async fn blob(&self, _: &BlobId) -> Result<Vec<u8>, Error> {
        panic!("sealing a value opens none")
    }
}

fn deploy() -> SecretRef {
    SecretRef {
        owner: MAKER,
        name: "deploy".into(),
    }
}

fn new(readers: &[AccountNumber]) -> New<'_> {
    New {
        over: None,
        label: None,
        readers,
        value: VALUE,
    }
}

#[test]
fn a_value_goes_to_its_readers_a_page_an_op_and_each_copy_opens_as_its_readers_alone() {
    let mut pond = Pond::default();
    pond.keeps_keys_of((2..61).chain([MAKER]));
    let (two, three) = (account_key(2), account_key(3));
    pond.keys.insert(2, sealing_key(2, &two, &two));
    let readers: Vec<AccountNumber> = (2..63).collect();
    let of = deploy();
    let put = put(&pond, &of, new(&readers));
    let waiting = futures::executor::block_on(put).unwrap();
    assert_eq!(waiting, [61, 62], "they keep no key");
    let sealed_to = pond.sealed_to();
    let pages: Vec<usize> = sealed_to.iter().map(Vec::len).collect();
    assert_eq!(pages, [50, 10]);
    assert_eq!(sealed_to[0][..2], [MAKER, 2], "its maker's comes first");

    let copy = pond.copies.borrow()[1].clone();
    let here = here();
    let at = here.at(&of, 2, two.public());
    let opened = Opening::of_account_key(two.seed()).open(&copy, &at);
    assert_eq!(opened.unwrap(), VALUE);
    assert!(
        Opening::of_account_key(three.seed())
            .open(&copy, &at)
            .is_err()
    );
}

#[test]
fn nothing_is_sealed_to_a_key_that_the_account_did_not_sign() {
    let mut pond = Pond::default();
    pond.keeps_keys_of([MAKER].into_iter());
    let (theirs, somebodys) = (account_key(2), account_key(2));
    let mut key = sealing_key(2, &somebodys, &somebodys);
    key.account_key = theirs.public();
    pond.keys.insert(2, key);
    let of = deploy();
    let put = put(&pond, &of, new(&[2]));
    assert!(futures::executor::block_on(put).is_err());
    assert!(pond.copies.borrow().is_empty());
    assert!(pond.landed.borrow().is_empty());
}

#[test]
fn a_key_signed_as_the_guide_says_is_taken_for_its_account_alone() {
    let bytes = |hex: &str| -> Vec<u8> {
        let byte = |at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
        (0..hex.len()).step_by(2).map(byte).collect()
    };
    let account_key = bytes("ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c");
    let signature = "368b00a669f59938a6ae4c4ae4df0f0078e8dadb9d092133600ee16bfe813712\
                     575bce6543a1ce4d8b066551fd3b0858ddf8cffef326e6c6beecdfeb4b98cc03";
    let key = SealingKey {
        account_key: account_key.try_into().unwrap(),
        signature: bytes(signature),
        public: Opening::of_account_key(&[7; 32]).sealing_key(),
    };
    let here = Here {
        network: b"pond".to_vec(),
        kept_as: "ducktape-industries/secrets".to_owned(),
    };
    assert!(is_signed(&here, 18, &key));
    assert!(!is_signed(&here, 15, &key));
}

#[test]
fn a_value_that_its_maker_could_open_and_has_no_key_for_is_not_put() {
    let mut pond = Pond::default();
    pond.keeps_keys_of([2].into_iter());
    let unput = |pond: &Pond| {
        let of = deploy();
        let put = put(pond, &of, new(&[2]));
        futures::executor::block_on(put)
    };
    assert_eq!(unput(&pond).unwrap_err(), Unput::OwnerHasNoKey);
    assert!(pond.landed.borrow().is_empty());
    pond.maker_signs_nothing = true;
    assert_eq!(unput(&pond).unwrap(), [MAKER], "it never opens one");
    assert_eq!(pond.sealed_to(), [[2]]);
}

#[test]
fn a_value_that_nobody_could_open_is_not_put() {
    let pond = Pond {
        maker_signs_nothing: true,
        ..Pond::default()
    };
    let of = deploy();
    let put = put(&pond, &of, new(&[2]));
    let unput = futures::executor::block_on(put);
    assert_eq!(unput.unwrap_err(), Unput::NobodyHasAKey);
    assert!(pond.landed.borrow().is_empty());
}

#[test]
fn a_value_is_to_be_changed_where_somebody_who_may_not_read_it_may_have_it() {
    let reader = |account, state, key_left| ReaderStanding {
        account,
        state,
        key_left,
    };
    let mut stands = Stands {
        value: None,
        plain_on: None,
        owner: reader(MAKER, CopyState::Opens, false),
        readers: vec![
            reader(2, CopyState::Opens, true),
            reader(3, CopyState::TakenOff, false),
            reader(4, CopyState::NoKey, false),
        ],
    };
    assert!(stands.to_change().is_nothing(), "there is no value");
    stands.value = Some(CurrentValue {
        number: 7,
        put: Some(1),
        was_in_vault: false,
    });
    let to_change = ToChange {
        was_in_vault: false,
        key_left: vec![2],
        taken_off: vec![3],
    };
    assert_eq!(stands.to_change(), to_change);
    assert_eq!(stands.let_in().collect::<Vec<_>>(), [2, 4]);
}
