//! The mover against a fake host: which value it seals to whom, what it says of one it cannot read,
//! what it does again after a run that ended refused, and that it ends with nothing left.
use std::collections::BTreeMap;

use abi::Refusal;
use abi::role::halo::{
    Bound, Event, FOLLOW, FollowAsk, LAND, PLACEMENT, Placement, QUERY, QueryAsk, SECRETS,
    SecretAsk, Seeding,
};
use program::{Called, Error, MockHost, Program, code};
use secret_copy::{At, Opening, RANDOM};
use secrets::{
    CopyState, CurrentValue, MovedCopy, Op, PageResponse, Query, ReaderStanding, Reply, SealingKey,
    Standing, UNNUMBERED, ValueRef, WaitingValue, bound_to,
};

use crate::{
    COPIES_IN_AN_OP, DELETING_FOLLOWED, HELD_FOLLOWED, KEYS_FOLLOWED, Mover, READERS_FOLLOWED,
    file_of,
};

const ME: [u8; 32] = [1; 32];
const OWNER: u64 = 15;
const READER: u64 = 17;

fn value(name: &str, value: u64) -> ValueRef {
    ValueRef {
        owner: OWNER,
        name: name.into(),
        value,
    }
}

#[test]
fn each_value_of_a_secret_was_kept_in_a_plain_file_of_its_own() {
    let kept = file_of(&value("github/token with spaces", 3));
    assert_eq!(kept.len(), 64);
    assert!(kept.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_eq!(kept, file_of(&value("github/token with spaces", 3)));
    assert_ne!(kept, file_of(&value("github/token with spaces", 4)));
    assert_ne!(kept, file_of(&value("github", 3)));
}

#[test]
fn a_value_kept_before_numbers_keeps_its_file() {
    use sha2::Digest as _;
    let named = abi::encode(&(OWNER, "github".to_owned()));
    let kept = abi::hex(&sha2::Sha256::digest(named));
    assert_eq!(file_of(&value("github", UNNUMBERED)), kept);
}

fn opening(account: u64) -> Opening {
    Opening::of_account_key(&[account as u8; 32])
}

fn account_key(account: u64) -> [u8; 32] {
    [account as u8 + 100; 32]
}

#[derive(Default)]
struct World {
    waiting: Vec<WaitingValue>,
    held: Vec<ValueRef>,
    deleting: Vec<ValueRef>,
    readers: Vec<u64>,
    keyed: Vec<u64>,
    /// Those who have a copy already.
    copied: Vec<u64>,
    files: BTreeMap<String, Vec<u8>>,
    refuses_moves: Option<&'static str>,
    landed: Vec<Op>,
    followed: Vec<FollowAsk>,
}

fn page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 1,
        items,
        next: None,
    }
}

impl World {
    fn with_a_file(plain: &[u8]) -> Self {
        let held = value("github", 5);
        World {
            files: BTreeMap::from([(file_of(&held), plain.to_vec())]),
            held: vec![held],
            keyed: vec![OWNER],
            ..World::default()
        }
    }

    fn key(&self, account: u64) -> Option<SealingKey> {
        self.keyed.contains(&account).then(|| SealingKey {
            account_key: account_key(account),
            public: opening(account).sealing_key(),
            signature: Vec::new(),
        })
    }

    fn stands(&self, account: u64) -> ReaderStanding {
        let has_key = self.keyed.contains(&account);
        let state = match self.copied.contains(&account) {
            true => CopyState::Opens,
            false if has_key => CopyState::NoCopy,
            false => CopyState::NoKey,
        };
        ReaderStanding {
            account,
            state,
            key_left: false,
        }
    }

    /// The newest value of each secret, as secrets answers it.
    fn standing(&self, name: &str) -> Standing {
        let waits = self.waiting.iter().find(|waits| waits.name == name);
        let held = self.held.iter().find(|held| held.name == name);
        let number = waits
            .map(|waits| waits.value)
            .or(held.map(|held| held.value));
        Standing {
            value: number.map(|number| CurrentValue {
                number,
                put: None,
                was_in_vault: true,
            }),
            plain_on: Some(ME.to_vec()),
            owner: self.stands(OWNER),
            readers: page(self.readers.iter().map(|it| self.stands(*it)).collect()),
        }
    }

    fn queried(&self, query: Query) -> Reply {
        match query {
            Query::Sealed { .. } => Reply::Waiting(page(self.waiting.clone())),
            Query::Values { .. } => Reply::Values(page(self.held.clone())),
            Query::Deleting { .. } => Reply::Values(page(self.deleting.clone())),
            Query::Standing { name, .. } => Reply::Standing(Some(self.standing(&name))),
            Query::KeptAs => Reply::KeptAs(secrets::PROGRAM.into()),
            Query::Keys { accounts } => {
                let keys = accounts.into_iter().map(|account| self.key(account));
                Reply::Keys(keys.collect())
            }
            other => panic!("{other:?}"),
        }
    }

    fn secret(&mut self, ask: SecretAsk) -> Result<Vec<u8>, Error> {
        match ask {
            SecretAsk::Get { name } => Ok(abi::encode(&self.files.get(&name).cloned())),
            SecretAsk::Remove { name } => {
                self.files.remove(&name);
                Ok(Vec::new())
            }
            SecretAsk::Open { sealed } if sealed == b"torn" => Err(Error::new(
                code::INVALID_INPUT,
                "the sealed value does not open",
            )),
            SecretAsk::Open { sealed } if sealed == b"unread" => {
                Err(Error::new(code::WRONG_STATE, "the disk did not answer"))
            }
            SecretAsk::Open { sealed } => Ok(abi::encode(&sealed)),
            SecretAsk::Random { len } => {
                assert_eq!(len as usize, RANDOM);
                Ok(abi::encode(&vec![3u8; RANDOM]))
            }
            other => panic!("{other:?}"),
        }
    }

    fn landing(&mut self, op: Op) -> Result<Vec<u8>, Error> {
        let is_a_move = matches!(op, Op::Moved { .. });
        self.landed.push(op);
        match self.refuses_moves.filter(|_| is_a_move) {
            Some(code) => Err(Error::new(code, "refused")),
            None => Ok(Vec::new()),
        }
    }

    fn answered(&mut self, call: &Called) -> Result<Vec<u8>, Error> {
        match call.target.as_str() {
            PLACEMENT => Ok(abi::encode(&Placement {
                id: 1,
                node: ME.to_vec(),
                program: secrets::PROGRAM.into(),
                code: abi::BlobId::Sha256([0; 32]),
                grants: Vec::new(),
                folder: None,
                by: 0,
                since: 0,
            })),
            QUERY => {
                let ask: QueryAsk = abi::decode(&call.payload).unwrap();
                Ok(abi::encode(&self.queried(abi::decode(&ask.query).unwrap())))
            }
            SECRETS => self.secret(abi::decode(&call.payload).unwrap()),
            FOLLOW => {
                self.followed.push(abi::decode(&call.payload).unwrap());
                Ok(Vec::new())
            }
            LAND => {
                let (_, op): (String, Vec<u8>) = abi::decode(&call.payload).unwrap();
                self.landing(abi::decode(&op).unwrap())
            }
            other => panic!("the mover asked {other}"),
        }
    }

    fn run(&mut self, event: Event) -> Result<(), Error> {
        let host = MockHost::default();
        let (ended, _) = host.run_placed::<Mover>(&event, |call| self.answered(call));
        ended
    }
}

fn changed(id: u32) -> Event {
    Event::Changed {
        id,
        since: 1,
        height: 2,
        writes: vec![(b"row".to_vec(), Some(Vec::new()))],
    }
}

fn waits(name: &str, number: u64, sealed: &[u8]) -> WaitingValue {
    WaitingValue {
        owner: OWNER,
        name: name.into(),
        value: number,
        sealed: sealed.to_vec(),
    }
}

fn sealed_for(owner: u64, name: &str, value: &[u8]) -> Vec<u8> {
    abi::encode(&Bound {
        to: bound_to(owner, name),
        value: value.to_vec(),
    })
}

/// What a reader's own devices open in the copy that was moved to them.
fn opens(name: &str, copy: &MovedCopy) -> Vec<u8> {
    let at = At {
        network: &MockHost::env(Mover::NAME).chain_id,
        program: secrets::PROGRAM,
        owner: OWNER,
        name,
        reader: copy.reader,
        account_key: account_key(copy.reader),
    };
    assert_eq!(copy.account_key, account_key(copy.reader));
    opening(copy.reader).open(&copy.sealed, &at).unwrap()
}

/// The one value that was moved, with what each reader opens.
fn moved(world: &World) -> (ValueRef, Vec<(u64, Vec<u8>)>) {
    let [
        Op::Moved {
            owner,
            name,
            value,
            copies,
        },
    ] = world.landed.as_slice()
    else {
        panic!("{:?}", world.landed);
    };
    let of = ValueRef {
        owner: *owner,
        name: name.clone(),
        value: *value,
    };
    let opened = copies.iter().map(|copy| (copy.reader, opens(name, copy)));
    (of, opened.collect())
}

#[test]
fn a_kept_value_is_sealed_to_each_reader_with_a_key_and_to_its_owner_last() {
    let mut world = World::with_a_file(b"token");
    world.readers = vec![READER, 39];
    world.keyed.push(READER);
    world.run(changed(HELD_FOLLOWED)).unwrap();
    let copies = vec![(READER, b"token".to_vec()), (OWNER, b"token".to_vec())];
    assert_eq!(moved(&world), (value("github", 5), copies));
}

#[test]
fn a_value_waits_for_a_key_and_comes_to_each_reader_as_they_keep_one() {
    let mut world = World::with_a_file(b"token");
    world.readers = vec![READER, 39];
    world.keyed.clear();
    world.run(changed(HELD_FOLLOWED)).unwrap();
    assert!(world.landed.is_empty());
    world.keyed = vec![READER];
    world.run(changed(KEYS_FOLLOWED)).unwrap();
    let of = value("github", 5);
    let to = |reader| (of.clone(), vec![(reader, b"token".to_vec())]);
    assert_eq!(moved(&world), to(READER));
    world.landed.clear();
    world.copied = vec![READER];
    world.keyed = vec![READER, 39];
    world.run(changed(READERS_FOLLOWED)).unwrap();
    assert_eq!(moved(&world), to(39));
}

#[test]
fn a_file_whose_secret_has_a_newer_value_is_not_read() {
    let mut world = World::with_a_file(b"token");
    world.waiting = vec![waits("github", 6, b"unread")];
    assert!(world.run(changed(HELD_FOLLOWED)).is_err());
    assert!(world.landed.is_empty());
}

#[test]
fn a_value_still_sealed_to_the_vault_moves_without_ever_being_a_file() {
    let mut world = World {
        waiting: vec![waits("github", 6, &sealed_for(OWNER, "github", b"token"))],
        keyed: vec![OWNER],
        ..World::default()
    };
    world.run(changed(KEYS_FOLLOWED)).unwrap();
    let copies = vec![(OWNER, b"token".to_vec())];
    assert_eq!(moved(&world), (value("github", 6), copies));
    assert!(world.files.is_empty());
}

#[test]
fn a_value_that_opens_to_nothing_for_its_secret_is_said_lost() {
    let of_another_account = sealed_for(READER, "github", b"token");
    let of_another_name = sealed_for(OWNER, "npm", b"token");
    for sealed in [of_another_account, of_another_name, b"torn".to_vec()] {
        let mut world = World {
            waiting: vec![waits("github", 5, &sealed)],
            keyed: vec![OWNER],
            ..World::default()
        };
        world.run(changed(KEYS_FOLLOWED)).unwrap();
        let values = vec![value("github", 5)];
        assert_eq!(world.landed, [Op::LostValues { values }]);
    }
}

#[test]
fn a_value_without_its_file_is_said_lost_by_its_number() {
    let mut world = World::with_a_file(b"token");
    world.files.clear();
    world.run(changed(HELD_FOLLOWED)).unwrap();
    let values = vec![value("github", 5)];
    assert_eq!(world.landed, [Op::LostValues { values }]);
}

#[test]
fn a_value_the_host_failed_to_read_stays_and_the_run_ends_refused_after_the_others() {
    let mut world = World::with_a_file(b"token");
    world.waiting = vec![waits("later", 4, b"unread")];
    let ended = world.run(changed(HELD_FOLLOWED)).unwrap_err();
    assert_eq!(ended.code, code::WRONG_STATE);
    assert_eq!(moved(&world).0, value("github", 5));
}

#[test]
fn a_move_refused_as_things_stand_is_tried_again_and_one_refused_for_good_is_not() {
    let mut world = World::with_a_file(b"token");
    world.refuses_moves = Some(code::WRONG_STATE);
    assert!(world.run(changed(HELD_FOLLOWED)).is_err());
    world.refuses_moves = Some(code::INVALID_INPUT);
    world.run(changed(HELD_FOLLOWED)).unwrap();
    assert!(world.files.contains_key(&file_of(&value("github", 5))));
}

#[test]
fn an_op_carries_as_many_copies_as_it_should_and_one_at_least() {
    let ops = |plain: Vec<u8>| {
        let mut world = World::with_a_file(&plain);
        world.readers = vec![READER, 39];
        world.keyed.extend([READER, 39]);
        world.run(changed(HELD_FOLLOWED)).unwrap();
        let readers = |op: &Op| match op {
            Op::Moved { copies, .. } => copies.iter().map(|copy| copy.reader).collect(),
            other => panic!("{other:?}"),
        };
        world.landed.iter().map(readers).collect::<Vec<Vec<u64>>>()
    };
    assert_eq!(ops(vec![7; 1000]), [vec![READER, 39, OWNER]]);
    let two_fit = vec![7; COPIES_IN_AN_OP / 2 - 2000];
    assert_eq!(ops(two_fit), [vec![READER, 39], vec![OWNER]]);
    let none_fits = vec![7; COPIES_IN_AN_OP];
    assert_eq!(ops(none_fits), [vec![READER], vec![39], vec![OWNER]]);
}

#[test]
fn a_node_that_was_off_deletes_what_was_moved_meanwhile_once_it_loads() {
    let gone = value("github", 5);
    let mut world = World {
        files: BTreeMap::from([(file_of(&gone), b"token".to_vec())]),
        deleting: vec![gone.clone()],
        ..World::default()
    };
    let seeded = Event::Seeded {
        id: DELETING_FOLLOWED,
        since: 0,
        height: 2,
        entries: vec![(b"row".to_vec(), Vec::new())],
        after: Seeding::Load,
    };
    world.run(seeded).unwrap();
    assert!(world.files.is_empty());
    let deleted = Op::Deleted {
        node: ME.to_vec(),
        values: vec![gone],
    };
    assert_eq!(world.landed, [deleted]);
}

#[test]
fn a_node_with_nothing_left_says_so_and_follows_nothing() {
    let mut world = World::default();
    world.run(Event::Placed { id: 1 }).unwrap();
    let nothing = Op::Deleted {
        node: ME.to_vec(),
        values: Vec::new(),
    };
    assert_eq!(world.landed, [nothing]);
    assert!(world.followed.is_empty());
}

#[test]
fn a_first_run_that_ended_refused_is_followed_again() {
    let mut world = World::with_a_file(b"token");
    let unfinished = Event::Unfinished {
        since: 0,
        height: 2,
        why: "the node did not answer".into(),
    };
    world.run(unfinished).unwrap();
    let mut placed = World::with_a_file(b"token");
    placed.run(Event::Placed { id: 1 }).unwrap();
    assert_eq!(world.followed, placed.followed);
    assert_eq!(world.followed.len(), 5);
}

#[test]
fn a_refusal_reads_as_how_things_stand_or_as_the_chains_verdict() {
    let now = Refusal::new(abi::reason::WRONG_STATE, "no head");
    let verdict = Refusal::new(abi::reason::INVALID_INPUT, "one is named twice");
    assert!(crate::hosted::passes(&program::kernel::error_from(now)));
    assert!(!crate::hosted::passes(&program::kernel::error_from(
        verdict
    )));
}
