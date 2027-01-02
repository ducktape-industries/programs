use std::cell::{Cell, RefCell};

use futures::FutureExt;
use futures::executor::block_on;

use super::*;

const NAMES: mls_keys::Names = mls_keys::Names {
    device_secret: "seal/device",
    state_key: "mls/key",
    state: "mls/state",
};
const PLACE: &str = "devices/test/1/0";

fn leaf(device: u8, account: u64, key: u8) -> Option<Leaf> {
    Some(Leaf {
        device: vec![device],
        account,
        mls_signature_key: [key; 32],
        added: 0,
        rejoining: false,
    })
}

fn target(device: u8, key: u8) -> Target {
    Target {
        device: vec![device],
        mls_signature_key: [key; 32],
        agreement_key: [0; 32],
    }
}

#[derive(Default)]
struct Fake {
    secrets: RefCell<BTreeMap<String, [u8; 32]>>,
    kept: RefCell<BTreeMap<String, Vec<u8>>>,
    commits: RefCell<Vec<(u64, Vec<u8>)>>,
    group: RefCell<Option<Group>>,
    welcome: RefCell<Option<Vec<u8>>>,
    keeper_fails_to_hear: Cell<bool>,
    never_answers: bool,
    asked: Cell<usize>,
}

impl Store for Fake {
    type Turn = ();

    async fn random32(&self) -> Result<[u8; 32], Error> {
        Ok([9; 32])
    }

    async fn secret(&self, name: &str) -> Result<[u8; 32], Error> {
        let mut secrets = self.secrets.borrow_mut();
        let made = [secrets.len() as u8 + 1; 32];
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
        false
    }

    async fn turn(&self, _name: &str) -> Result<(), Error> {
        Ok(())
    }

    fn log(&self, _line: &str) {}
}

fn unasked() -> Error {
    Error::new("unsupported", "the fake device answers no network call")
}

impl Device for Fake {
    const KIND: identity::DeviceKind = identity::DeviceKind::Person;

    async fn chain_id(&self) -> Result<String, Error> {
        Err(unasked())
    }

    async fn submit(&self, _op: identity::Op) -> Result<(), Error> {
        Err(unasked())
    }

    async fn query<A: program::Ask + 'static>(&self, _ask: A) -> Result<A::Reply, Error> {
        self.asked.set(self.asked.get() + 1);
        match self.never_answers {
            true => futures::future::pending().await,
            false => Err(unasked()),
        }
    }
}

struct Keeper<'a> {
    kept: &'a mls_keys::Kept,
    store: &'a Fake,
}

struct Entered<'a> {
    kept: &'a mls_keys::Kept,
    store: &'a Fake,
}

impl Ending for Entered<'_> {
    async fn end(self) -> Result<(), Error> {
        self.kept.leave(self.store).await
    }
}

impl<'a> mls_keys::Transport for Keeper<'a> {
    type Turn = Entered<'a>;

    async fn ask(&self, call: Vec<u8>) -> Result<Vec<u8>, Error> {
        let call = mls_keys::read(&call)?;
        let hear = matches!(call, mls_keys::Call::Hear { .. });
        if hear && self.store.keeper_fails_to_hear.get() {
            return Err(Error::new("unavailable", "the keeper did not answer"));
        }
        mls_keys::answer(&self.kept.at(self.store), call).await
    }

    async fn turn(&self) -> Result<Entered<'a>, Error> {
        self.kept.enter(self.store).await?;
        Ok(Entered {
            kept: self.kept,
            store: self.store,
        })
    }
}

struct Devices;

impl Program for Devices {
    const PROGRAM: &str = "test";
    type Local = ();
    type Host = Fake;
    type Kept = mls_keys::Kept;
    type Keys<'a> = mls_keys::Asked<Keeper<'a>>;

    fn group_id(chain: &[u8], place: &str) -> Vec<u8> {
        [chain, place.as_bytes()].concat()
    }

    async fn open(host: &Fake, chain: Vec<u8>, account: u64) -> Result<mls_keys::Kept, Error> {
        mls_keys::Kept::open(host, NAMES, chain, account, Self::group_id).await
    }

    fn keys<'a>(host: &'a Fake, kept: &'a mls_keys::Kept) -> mls_keys::Asked<Keeper<'a>> {
        mls_keys::Asked(Keeper { kept, store: host })
    }

    async fn group(host: &Fake, _place: &str) -> Result<Option<Group>, Error> {
        Ok(host.group.borrow().clone())
    }

    async fn welcome(host: &Fake, _place: &str, _epoch: u64) -> Result<Option<Vec<u8>>, Error> {
        Ok(host.welcome.borrow().clone())
    }

    async fn commits(
        host: &Fake,
        _place: &str,
        from: u64,
        limit: u32,
    ) -> Result<Vec<(u64, Vec<u8>)>, Error> {
        let commits = host.commits.borrow();
        let from_here = commits.iter().filter(|(epoch, _)| *epoch >= from);
        Ok(from_here.take(limit as usize).cloned().collect())
    }

    async fn key_packages(_host: &Fake, _devices: Vec<Vec<u8>>) -> Result<Vec<Add>, Error> {
        Ok(Vec::new())
    }

    async fn recover(
        _host: &Fake,
        _held: &Held<Self>,
        _place: &str,
        _group: &Group,
    ) -> Result<bool, Error> {
        Ok(false)
    }

    async fn publish_key_packages(
        _host: &Fake,
        _key_packages: Vec<Vec<u8>>,
        _last_resort: Vec<u8>,
    ) -> Result<(), Error> {
        Ok(())
    }
}

fn founded_with_a_commit_after(host: &Fake) -> (Held<Devices>, Group) {
    let kept = block_on(Devices::open(host, b"net".to_vec(), 1)).unwrap();
    let held = Held::<Devices> {
        chain: b"net".to_vec(),
        account: 1,
        kept,
        local: (),
    };
    let key = {
        let keys = held.keys(host);
        block_on(async {
            let turn = keys.turn().await?;
            let founded = keys.found(PLACE.to_owned()).await;
            turn.end().await?;
            founded?;
            assert_eq!(keys.epoch(PLACE.to_owned()).await?, Some(0));
            assert_eq!(keys.leaf(PLACE.to_owned()).await?, Some(0));
            keys.signature_key().await
        })
        .unwrap()
    };
    let group = Group {
        group_id: Devices::group_id(b"net", PLACE),
        epoch: 1,
        leaves: vec![Some(Leaf {
            device: vec![1],
            account: 1,
            mls_signature_key: key,
            added: 0,
            rejoining: false,
        })],
        behind: false,
        seated: vec![],
    };
    *host.group.borrow_mut() = Some(group.clone());
    host.commits.borrow_mut().push((0, vec![0xde, 0xad]));
    (held, group)
}

#[test]
fn a_commit_removes_each_leaf_no_reader_holds_and_adds_each_readers_device_with_no_leaf() {
    let group = Group {
        group_id: vec![],
        epoch: 3,
        leaves: vec![
            leaf(1, 1, 1),
            None,
            leaf(2, 2, 2),
            leaf(3, 2, 3),
            leaf(4, 9, 4),
        ],
        behind: false,
        seated: vec![],
    };
    let targets = BTreeMap::from([
        (1, vec![target(1, 1), target(5, 5)]),
        (2, vec![target(2, 2), target(3, 7)]),
    ]);
    let (removes, leafless) = changes(&group, &targets);
    assert_eq!(
        removes,
        [3, 4],
        "a replaced MLS key and an account that reads no more"
    );
    assert_eq!(leafless, [vec![5], vec![3]]);
}

#[test]
fn the_devices_of_every_reader_are_asked_for_before_any_answers() {
    for readers in [2, 200] {
        let host = Fake {
            never_answers: true,
            ..Fake::default()
        };
        let accounts: Vec<u64> = (1..=readers).collect();
        let kinds = [identity::DeviceKind::Person];
        let reading = targets_of::<Devices>(&host, &accounts, &kinds);
        assert!(reading.now_or_never().is_none());
        assert_eq!(host.asked.get(), accounts.len());
    }
}

#[test]
fn this_device_keeps_the_leaf_its_mls_key_holds_once_its_signing_key_changed() {
    let host = Fake::default();
    let (held, mut group) = founded_with_a_commit_after(&host);
    group.leaves.push(leaf(2, 1, 2));
    let key = group.leaves[0].as_ref().map(|leaf| leaf.mls_signature_key);
    let moved = Target {
        mls_signature_key: key.unwrap(),
        ..target(7, 0)
    };
    let mut targets = BTreeMap::from([(1, vec![moved, target(8, 2)])]);
    assert_eq!(changes(&group, &targets).0, [0, 1]);
    block_on(keep_seat(&host, &held, PLACE, &group, &mut targets)).unwrap();
    assert_eq!(
        changes(&group, &targets),
        (vec![1], vec![vec![8]]),
        "another device's leaf is taken out and added again"
    );
}

#[test]
fn a_group_opens_while_a_device_of_a_leafs_account_publishes_the_leafs_mls_key() {
    let mut rejoining = leaf(3, 3, 3);
    rejoining.as_mut().unwrap().rejoining = true;
    let group = Group {
        group_id: vec![],
        epoch: 3,
        leaves: vec![leaf(1, 1, 1), None, rejoining],
        behind: false,
        seated: vec![],
    };
    let held = |targets| still_open(&group, &targets);
    assert!(held(BTreeMap::from([(1, vec![target(1, 1)])])));
    assert!(
        held(BTreeMap::from([(1, vec![target(7, 1)])])),
        "under another signing key"
    );
    assert!(!held(BTreeMap::from([(1, vec![target(1, 9)])])));
    assert!(!held(BTreeMap::from([(2, vec![target(1, 1)])])));
    assert!(
        !held(BTreeMap::from([(3, vec![target(3, 3)])])),
        "a leaf that asked to rejoin opens nothing"
    );
}

#[test]
fn a_reader_whose_two_devices_wait_counts_once_and_one_with_no_package_not_at_all() {
    let targets = BTreeMap::from([
        (1, vec![target(1, 1), target(5, 5)]),
        (2, vec![target(2, 2)]),
        (3, vec![target(6, 6)]),
    ]);
    let add = |device: u8| Add {
        device: vec![device],
        key_package: vec![device],
    };
    let plan = Plan {
        adds: vec![add(1), add(5), add(2)],
        removes: vec![],
    };
    assert_eq!(plan.accounts(&targets), 2);
}

#[test]
fn a_commit_this_device_cannot_hear_and_nothing_recovers_leaves_the_group_unfollowed() {
    let host = Fake::default();
    let (held, group) = founded_with_a_commit_after(&host);
    let followed = block_on(follow(&host, &held, PLACE, &group));
    assert_eq!(
        followed.ok(),
        Some(false),
        "a group this device cannot follow is unfollowed, so its keeper offers or founds"
    );
}

#[test]
fn a_keeper_that_fails_to_answer_a_commit_is_an_error_never_an_unfollowed_group() {
    let host = Fake::default();
    let (held, group) = founded_with_a_commit_after(&host);
    host.keeper_fails_to_hear.set(true);
    let fault = block_on(follow(&host, &held, PLACE, &group)).unwrap_err();
    assert_eq!(
        fault.code, "unavailable",
        "a failed call says nothing of the group, so nothing founds on it"
    );
}

fn beside_an_accounts_leaf_its_own_commit_added_and_no_welcome_opens(
    host: &Fake,
) -> (Held<Devices>, Group) {
    let (held, mut group) = founded_with_a_commit_after(host);
    let (commit, key) = {
        let keys = held.keys(host);
        block_on(async {
            let turn = keys.turn().await?;
            let (key, opened) = keys.account_key().await?;
            keys.hold_account_key(opened).await?;
            let made = keys.propose(PLACE.to_owned(), Vec::new(), Vec::new()).await;
            turn.end().await?;
            Ok::<_, Error>((made?.0, key))
        })
        .unwrap()
    };
    *host.commits.borrow_mut() = vec![(0, commit)];
    *host.welcome.borrow_mut() = Some(vec![0xde, 0xad]);
    group.leaves.push(Some(Leaf {
        device: vec![9],
        account: 1,
        mls_signature_key: key,
        added: 0,
        rejoining: false,
    }));
    (held, group)
}

fn seals_one_at(host: &Fake, held: &Held<Devices>) -> u32 {
    let keys = held.keys(host);
    block_on(async {
        let turn = keys.turn().await?;
        let unsent = keys.say_unconfirmed(PLACE.to_owned(), Vec::new()).await;
        turn.end().await?;
        unsent.map(|unsent| unsent.generation)
    })
    .unwrap()
}

#[test]
fn a_device_goes_on_by_the_leaf_it_holds_where_its_accounts_does_not_open() {
    let host = Fake::default();
    let (held, mut group) =
        beside_an_accounts_leaf_its_own_commit_added_and_no_welcome_opens(&host);
    let stands_at = |held: &Held<Devices>| {
        let keys = held.keys(&host);
        let epoch = block_on(keys.epoch(PLACE.to_owned())).unwrap();
        (epoch, block_on(keys.leaf(PLACE.to_owned())).unwrap())
    };
    let follows = |group: &Group| block_on(follow(&host, &held, PLACE, group)).unwrap();
    assert!(follows(&group), "its own commit made the epoch");
    assert_eq!(stands_at(&held), (Some(1), Some(0)));
    assert_eq!(seals_one_at(&host, &held), 0);
    assert!(follows(&group));
    assert_eq!(seals_one_at(&host, &held), 1, "no read begins it again");

    let account = group.leaves[1].as_mut().unwrap();
    account.rejoining = true;
    assert!(
        follows(&group),
        "the leaf it holds is not the one that asks"
    );
    assert_eq!(seals_one_at(&host, &held), 2);
}
