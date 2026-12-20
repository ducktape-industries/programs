use std::cell::{Cell, RefCell};

use futures::executor::block_on;
use mls_groups::Leaf;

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
    keeper_fails_to_hear: Cell<bool>,
    door: RefCell<Option<Vec<u8>>>,
    entered: RefCell<Vec<Vec<u8>>>,
    keeper_knows_no_doors: Cell<bool>,
}

impl Store for Fake {
    type Turn = ();

    async fn time(&self) -> Result<u64, Error> {
        Ok(1_800_000_000_000)
    }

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

    async fn status(&self) -> Result<Status, Error> {
        Err(unasked())
    }

    async fn sign(&self, _purpose: &str, _message: Vec<u8>) -> Result<Vec<u8>, Error> {
        Err(unasked())
    }

    async fn submit(&self, _op: identity::Op) -> Result<(), Error> {
        Err(unasked())
    }

    async fn query<A: program::Ask + 'static>(&self, _ask: A) -> Result<A::Reply, Error> {
        Err(unasked())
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
        let doors = matches!(
            call,
            mls_keys::Call::Enter { .. } | mls_keys::Call::Door { .. }
        );
        if doors && self.store.keeper_knows_no_doors.get() {
            return Err(Error::new(
                mls_keys::UNKNOWN_CALL,
                "an earlier app's keeper",
            ));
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

    async fn welcome(_host: &Fake, _place: &str, _epoch: u64) -> Result<Option<Vec<u8>>, Error> {
        Ok(None)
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

struct Doors;

impl Program for Doors {
    const PROGRAM: &str = "test";
    type Local = ();
    type Host = Fake;
    type Kept = mls_keys::Kept;
    type Keys<'a> = mls_keys::Asked<Keeper<'a>>;

    fn group_id(chain: &[u8], place: &str) -> Vec<u8> {
        Devices::group_id(chain, place)
    }

    async fn open(host: &Fake, chain: Vec<u8>, account: u64) -> Result<mls_keys::Kept, Error> {
        Devices::open(host, chain, account).await
    }

    fn keys<'a>(host: &'a Fake, kept: &'a mls_keys::Kept) -> mls_keys::Asked<Keeper<'a>> {
        Devices::keys(host, kept)
    }

    async fn group(host: &Fake, place: &str) -> Result<Option<Group>, Error> {
        Devices::group(host, place).await
    }

    async fn welcome(host: &Fake, place: &str, epoch: u64) -> Result<Option<Vec<u8>>, Error> {
        Devices::welcome(host, place, epoch).await
    }

    async fn commits(
        host: &Fake,
        place: &str,
        from: u64,
        limit: u32,
    ) -> Result<Vec<(u64, Vec<u8>)>, Error> {
        Devices::commits(host, place, from, limit).await
    }

    async fn key_packages(host: &Fake, devices: Vec<Vec<u8>>) -> Result<Vec<Add>, Error> {
        Devices::key_packages(host, devices).await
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

    async fn door(host: &Fake, _place: &str) -> Result<Option<Vec<u8>>, Error> {
        Ok(host.door.borrow().clone())
    }

    async fn enter(host: &Fake, _place: &str, commit: Vec<u8>) -> Result<Entry, Error> {
        host.entered.borrow_mut().push(commit);
        Ok(Entry::Taken)
    }
}

fn held_at(host: &Fake, account: u64) -> Held<Doors> {
    let kept = block_on(Doors::open(host, b"net".to_vec(), account)).unwrap();
    Held::<Doors> {
        chain: b"net".to_vec(),
        account,
        kept,
        local: (),
    }
}

fn outside(group_id: Vec<u8>) -> Group {
    Group {
        group_id,
        epoch: 0,
        leaves: vec![leaf(1, 1, 1)],
        behind: false,
        seated: vec![],
    }
}

fn joined(host: &Fake, held: &Held<Doors>, group: &Group) -> bool {
    let keys = held.keys(host);
    block_on(async {
        let turn = keys.turn().await?;
        let joined = join::<Doors>(host, held, PLACE, group).await;
        turn.end().await?;
        joined
    })
    .unwrap()
}

#[test]
fn a_device_with_no_leaf_enters_through_the_door_and_no_member_acts_for_it() {
    let (founder, joiner) = (Fake::default(), Fake::default());
    let ada = held_at(&founder, 1);
    let bo = held_at(&joiner, 2);
    let door = block_on(async {
        let keys = ada.keys(&founder);
        let turn = keys.turn().await?;
        let founded = keys.found(PLACE.to_owned()).await;
        turn.end().await?;
        founded?;
        keys.door(PLACE.to_owned()).await
    })
    .unwrap();
    *joiner.door.borrow_mut() = Some(door);

    assert!(joined(
        &joiner,
        &bo,
        &outside(Doors::group_id(b"net", PLACE))
    ));
    assert_eq!(
        block_on(bo.keys(&joiner).epoch(PLACE.to_owned())).unwrap(),
        Some(1)
    );
    let entered = joiner.entered.borrow().clone();
    assert_eq!(
        entered.len(),
        1,
        "one external commit, sent by the device itself"
    );
    let heard = block_on(async {
        let keys = ada.keys(&founder);
        let turn = keys.turn().await?;
        let heard = keys.hear(PLACE.to_owned(), entered[0].clone()).await;
        turn.end().await?;
        heard
    })
    .unwrap();
    assert_eq!(heard, mls_keys::Heard::Moved);
    assert_eq!(
        block_on(ada.keys(&founder).epoch(PLACE.to_owned())).unwrap(),
        Some(1)
    );
}

fn founded_door(host: &Fake, held: &Held<Doors>) -> Vec<u8> {
    let keys = held.keys(host);
    block_on(async {
        let turn = keys.turn().await?;
        let founded = keys.found(PLACE.to_owned()).await;
        turn.end().await?;
        founded?;
        keys.door(PLACE.to_owned()).await
    })
    .unwrap()
}

#[test]
fn a_commit_this_device_cannot_hear_and_nothing_recovers_enters_the_group_again_by_its_door() {
    let stuck = Fake::default();
    let ada = held_at(&stuck, 1);
    let door = founded_door(&stuck, &ada);
    let key = block_on(ada.keys(&stuck).signature_key()).unwrap();
    *stuck.group.borrow_mut() = Some(Group {
        group_id: Doors::group_id(b"net", PLACE),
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
    });
    stuck.commits.borrow_mut().push((0, vec![0xde, 0xad]));
    *stuck.door.borrow_mut() = Some(door);
    let reached = block_on(async {
        let keys = ada.keys(&stuck);
        let turn = keys.turn().await?;
        let reached = apply::<Doors>(&stuck, &ada, PLACE, 0, 1).await;
        turn.end().await?;
        reached
    })
    .unwrap();
    assert!(reached, "the device reads on from where it entered");
    assert_eq!(
        stuck.entered.borrow().len(),
        1,
        "one external commit, sent by the device itself, where it once asked another to rejoin it"
    );
    assert_eq!(
        block_on(ada.keys(&stuck).epoch(PLACE.to_owned())).unwrap(),
        Some(1)
    );
}

#[test]
fn on_an_earlier_app_that_knows_no_doors_a_device_stays_out_and_nothing_fails() {
    let (founder, joiner) = (Fake::default(), Fake::default());
    let ada = held_at(&founder, 1);
    let bo = held_at(&joiner, 2);
    *joiner.door.borrow_mut() = Some(founded_door(&founder, &ada));
    joiner.keeper_knows_no_doors.set(true);
    assert!(!joined(
        &joiner,
        &bo,
        &outside(Doors::group_id(b"net", PLACE))
    ));
    assert!(joiner.entered.borrow().is_empty());
    founder.keeper_knows_no_doors.set(true);
    let group = Group {
        epoch: 0,
        ..outside(Doors::group_id(b"net", PLACE))
    };
    let kept = block_on(keep_door::<Doors>(&founder, &ada, PLACE, &group));
    assert_eq!(kept.ok(), Some(()), "a member on an earlier app reads on");
}

#[test]
fn a_device_with_no_leaf_and_no_door_yet_stays_out_and_sends_nothing() {
    let joiner = Fake::default();
    let bo = held_at(&joiner, 2);
    assert!(!joined(
        &joiner,
        &bo,
        &outside(Doors::group_id(b"net", PLACE))
    ));
    assert!(joiner.entered.borrow().is_empty());
}
