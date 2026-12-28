//! The vault against a fake host: where a value is kept, what a run says of each value and ask,
//! and what it does again after a run that ended refused.
use std::collections::BTreeMap;

use abi::Refusal;
use abi::role::halo::{
    Bound, Class, Event, FOLLOW, FollowAsk, LAND, LANE as LANE_TARGET, Lane, LaneAsk, PLACEMENT,
    Placement, QUERY, QueryAsk, SECRETS, SUBMIT, SecretAsk, Seeding,
};
use program::awaiting::{Step, resume, start};
use program::{Called, Error, MockHost, Program, code};
use secrets::lane::{Frames, Handed, Hello, LANE};
use secrets::{
    AskRow, AskState, For, NodeValue, Op, PageResponse, Query, Reply, To, UNNUMBERED, Untaken,
    ValueRef, ValueStanding, WaitingValue, bound_to,
};

use crate::{
    ASKS_FOLLOWED, DELETING_FOLLOWED, NOT_FOR_IT, SLOTS_FOLLOWED, STORED_FOLLOWED, Vault,
    deliverable, file_of, written,
};

const ME: [u8; 32] = [1; 32];
const LET_OUT: u64 = 99;

fn value(name: &str, value: u64) -> ValueRef {
    ValueRef {
        owner: 15,
        name: name.into(),
        value,
    }
}

#[test]
fn each_value_of_a_secret_is_kept_in_a_plain_file_of_its_own() {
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
    let named = abi::encode(&(15u64, "github".to_owned()));
    let kept = abi::hex(&sha2::Sha256::digest(named));
    assert_eq!(file_of(&value("github", UNNUMBERED)), kept);
}

fn ask(name: &str, recipient: [u8; 32], state: AskState) -> AskRow {
    AskRow {
        owner: 15,
        name: name.into(),
        to: To::Device { recipient },
        why: For::Deliver,
        key: vec![5; 32],
        by: Some(15),
        state,
        at: 1,
        revision: 1,
    }
}

#[test]
fn only_an_admitted_delivery_goes_to_its_device() {
    let of = |state| deliverable(&ask("github", [8; 32], state));
    assert_eq!(of(AskState::Admitted), Some([8; 32]));
    assert_eq!(of(AskState::WaitingOwner), None);
    assert_eq!(of(AskState::WaitingValue), None);
    assert_eq!(of(AskState::Declined), None);
    assert_eq!(of(AskState::Answered { sealed: vec![1] }), None);
    assert_eq!(of(AskState::Failed { why: "no".into() }), None);
}

#[test]
fn a_run_that_ended_refused_hands_back_the_rows_it_wrote() {
    let writes = vec![(b"kept".to_vec(), Some(vec![])), (b"gone".to_vec(), None)];
    let changed = Event::Changed {
        id: 3,
        since: 1,
        height: 2,
        writes: writes.clone(),
    };
    let unanswered = Event::Unanswered {
        id: 3,
        since: 1,
        height: 2,
        why: "the node did not answer".into(),
        writes,
    };
    assert_eq!(written(&changed), vec![b"kept".to_vec()]);
    assert_eq!(written(&unanswered), vec![b"kept".to_vec()]);
}

#[derive(Default)]
struct World {
    vault: Option<Vec<u8>>,
    waiting: Vec<WaitingValue>,
    deleting: Vec<ValueRef>,
    asks: Vec<(u64, AskRow)>,
    held: Vec<ValueRef>,
    files: BTreeMap<String, Vec<u8>>,
    landed: Vec<Op>,
    followed: Vec<FollowAsk>,
    opened_to: Vec<Vec<u8>>,
    handed: Vec<u8>,
}

fn page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn refused(code: &str, why: &str) -> Error {
    Error::new(code, why)
}

impl World {
    fn queried(&self, query: Query) -> Reply {
        match query {
            Query::Sealed { .. } => Reply::Waiting(page(self.waiting.clone())),
            Query::Deleting { .. } => Reply::Values(page(self.deleting.clone())),
            Query::Ask { id } => {
                let ask = self.asks.iter().find(|(asked, _)| *asked == id);
                Reply::Ask(ask.map(|(_, row)| row.clone()))
            }
            Query::Vault => Reply::Vault(self.vault.clone()),
            Query::Values { .. } => Reply::Values(page(self.held.clone())),
            Query::MayRead { account, .. } => Reply::MayRead(account != LET_OUT),
            Query::Value { owner, name } => {
                let held = (self.held.iter())
                    .find(|held| (held.owner, &held.name) == (owner, &name))
                    .map(|held| NodeValue {
                        node: ME.to_vec(),
                        value: held.value,
                    });
                Reply::Value(ValueStanding {
                    held,
                    waiting: None,
                    untaken: None,
                })
            }
            other => panic!("{other:?}"),
        }
    }

    fn secret(&mut self, ask: SecretAsk) -> Result<Vec<u8>, Error> {
        match ask {
            SecretAsk::Get { name } => Ok(abi::encode(&self.files.get(&name).cloned())),
            SecretAsk::Put { name, value } => {
                self.files.insert(name, value);
                Ok(Vec::new())
            }
            SecretAsk::Remove { name } => {
                self.files.remove(&name);
                Ok(Vec::new())
            }
            SecretAsk::Open { sealed } if sealed == b"torn" => Err(refused(
                code::INVALID_INPUT,
                "the sealed value does not open",
            )),
            SecretAsk::Open { sealed } if sealed == b"unread" => {
                Err(refused(code::WRONG_STATE, "the disk did not answer"))
            }
            SecretAsk::Open { sealed } => Ok(abi::encode(&sealed)),
            SecretAsk::Seal { to, .. } if to == [0; 32] => {
                Err(refused(code::INVALID_INPUT, "the value does not seal"))
            }
            SecretAsk::Seal { plain, .. } => Ok(abi::encode(&plain)),
            other => panic!("{other:?}"),
        }
    }

    fn lane(&mut self, ask: LaneAsk) -> Vec<u8> {
        match ask {
            LaneAsk::Open { to, .. } => {
                self.opened_to.push(to);
                abi::encode(&7u64)
            }
            LaneAsk::Write { bytes, .. } => {
                self.handed.extend(bytes);
                Vec::new()
            }
            LaneAsk::Finish { .. } => Vec::new(),
            other => panic!("{other:?}"),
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
                if ask.program == abi::role::HALO {
                    return Ok(abi::encode(&halo_contract::Reply::Lane(Some(listed(LANE)))));
                }
                Ok(abi::encode(&self.queried(abi::decode(&ask.query).unwrap())))
            }
            SECRETS => self.secret(abi::decode(&call.payload).unwrap()),
            FOLLOW => {
                let ask: FollowAsk = abi::decode(&call.payload).unwrap();
                self.followed.push(ask);
                Ok(Vec::new())
            }
            LANE_TARGET => Ok(self.lane(abi::decode(&call.payload).unwrap())),
            LAND => {
                let (_, op): (String, Vec<u8>) = abi::decode(&call.payload).unwrap();
                self.landed.push(abi::decode(&op).unwrap());
                Ok(Vec::new())
            }
            other => panic!("the vault asked {other}"),
        }
    }

    fn run(&mut self, event: Event) -> Result<(), Error> {
        let host = MockHost::default();
        let env = || MockHost::env(Vault::NAME);
        let mut step = start::<Vault>(host.exec(env()), &abi::encode(&event));
        loop {
            let parked = match step {
                Step::Done(done) => return done,
                Step::Parked(parked) => parked,
            };
            let calls = host.take_calls();
            let [call] = calls.as_slice() else {
                panic!("{calls:?}");
            };
            let answer = self.answered(call);
            step = resume(parked, env(), call.ticket, answer);
        }
    }

    fn asks_written(&self) -> Event {
        let of_row = |(id, row): &(u64, AskRow)| {
            let key = [secrets::asks_of(&row.key), id.to_be_bytes().to_vec()].concat();
            assert_eq!(secrets::ask_written(&key), Some(*id));
            key
        };
        let keys = self.asks.iter().map(of_row);
        Event::Changed {
            id: ASKS_FOLLOWED,
            since: 1,
            height: 2,
            writes: keys.map(|key| (key, Some(Vec::new()))).collect(),
        }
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

fn sealed_for(owner: u64, name: &str, value: &[u8]) -> Vec<u8> {
    abi::encode(&Bound {
        to: bound_to(owner, name),
        value: value.to_vec(),
    })
}

fn waits(name: &str, number: u64, sealed: &[u8]) -> WaitingValue {
    WaitingValue {
        owner: 15,
        name: name.into(),
        value: number,
        sealed: sealed.to_vec(),
    }
}

#[test]
fn each_waiting_value_is_held_or_said_untaken_by_its_number() {
    let mut world = World {
        waiting: vec![
            waits("torn", 4, b"torn"),
            waits("github", 5, &sealed_for(15, "github", b"token")),
        ],
        ..World::default()
    };
    world.run(changed(STORED_FOLLOWED)).unwrap();
    let untaken = Untaken {
        value: value("torn", 4),
        why: "the sealed value does not open".into(),
    };
    assert_eq!(
        world.landed,
        [
            Op::HeldValues {
                values: vec![value("github", 5)],
                from: None,
            },
            Op::UntakenValues {
                values: vec![untaken],
            },
        ]
    );
    let kept = world.files.get(&file_of(&value("github", 5)));
    assert_eq!(kept, Some(&b"token".to_vec()));
}

#[test]
fn a_value_is_kept_for_the_secret_it_was_sealed_for_and_for_no_other() {
    let of_another_account = sealed_for(17, "github", b"token");
    let of_another_name = sealed_for(15, "npm", b"token");
    for sealed in [of_another_account, of_another_name, b"token".to_vec()] {
        let mut world = World {
            waiting: vec![waits("github", 5, &sealed)],
            ..World::default()
        };
        world.run(changed(STORED_FOLLOWED)).unwrap();
        let untaken = Untaken {
            value: value("github", 5),
            why: NOT_FOR_IT.into(),
        };
        let values = vec![untaken];
        assert_eq!(world.landed, [Op::UntakenValues { values }]);
        assert!(world.files.is_empty());
    }
}

#[test]
fn a_value_the_host_failed_to_read_stays_waiting_and_the_run_ends_refused() {
    let mut world = World {
        waiting: vec![
            waits("later", 4, b"unread"),
            waits("github", 5, &sealed_for(15, "github", b"token")),
        ],
        ..World::default()
    };
    let ended = world.run(changed(STORED_FOLLOWED)).unwrap_err();
    assert_eq!(ended.code, code::WRONG_STATE);
    let held = Op::HeldValues {
        values: vec![value("github", 5)],
        from: None,
    };
    assert_eq!(world.landed, [held]);
}

#[test]
fn an_ask_that_cannot_be_answered_fails_with_why_and_the_next_one_is_answered() {
    let held = value("github", 5);
    let mut world = World {
        asks: vec![
            (1, ask("github", [0; 32], AskState::Admitted)),
            (2, ask("github", [8; 32], AskState::Admitted)),
        ],
        files: BTreeMap::from([(file_of(&held), b"token".to_vec())]),
        held: vec![held],
        ..World::default()
    };
    world.run(world.asks_written()).unwrap();
    assert_eq!(
        world.landed,
        [
            Op::Unanswerable {
                id: 1,
                why: "the value does not seal".into(),
            },
            Op::Answer {
                id: 2,
                sealed: b"token".to_vec(),
            },
        ]
    );
}

#[test]
fn a_value_is_never_sealed_to_an_asker_who_may_no_longer_read_it() {
    let held = value("github", 5);
    let let_out = AskRow {
        by: Some(LET_OUT),
        ..ask("github", [8; 32], AskState::Admitted)
    };
    let mut world = World {
        asks: vec![(1, let_out)],
        files: BTreeMap::from([(file_of(&held), b"token".to_vec())]),
        held: vec![held],
        ..World::default()
    };
    world.run(world.asks_written()).unwrap();
    let why = "its asker may no longer read this secret".into();
    assert_eq!(world.landed, [Op::Unanswerable { id: 1, why }]);
}

#[test]
fn a_value_held_by_the_chain_but_not_in_the_folder_is_said_lost_by_its_number() {
    let mut world = World {
        asks: vec![(1, ask("github", [8; 32], AskState::Admitted))],
        held: vec![value("github", 5)],
        ..World::default()
    };
    world.run(world.asks_written()).unwrap();
    let values = vec![value("github", 5)];
    assert_eq!(world.landed, [Op::LostValues { values }]);
}

#[test]
fn a_vault_that_was_off_deletes_what_was_removed_meanwhile_once_it_loads() {
    let removed = value("github", 5);
    let mut world = World {
        files: BTreeMap::from([(file_of(&removed), b"token".to_vec())]),
        deleting: vec![removed.clone()],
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
        values: vec![removed],
    };
    assert_eq!(world.landed, [deleted]);
}

#[test]
fn a_first_run_that_ended_refused_is_followed_again() {
    let mut world = World::default();
    let unfinished = Event::Unfinished {
        since: 0,
        height: 2,
        why: "the node did not answer".into(),
    };
    world.run(unfinished).unwrap();
    let mut placed = World::default();
    placed.run(Event::Placed { id: 1 }).unwrap();
    assert_eq!(world.followed, placed.followed);
    assert_eq!(world.followed.len(), 5);
}

#[test]
fn a_vault_hears_a_slot_placed_or_taken_away_and_one_opened_to_everyone_or_narrowed() {
    let mut world = World::default();
    world.run(Event::Placed { id: 1 }).unwrap();
    let slots = (world.followed.iter())
        .find(|ask| ask.id == SLOTS_FOLLOWED)
        .unwrap();
    assert_eq!(slots.program, halo_contract::PROGRAM);
    let hears = |row: Vec<u8>| slots.prefixes.iter().any(|prefix| row.starts_with(prefix));
    let placed = (secrets::PROGRAM.to_owned(), vec![2; 32]);
    assert!(hears(halo_contract::PLACED_FOR.key(&placed)));
    let open = (secrets::PROGRAM.to_owned(), 9u64);
    assert!(hears(halo_contract::tables::OPEN_SLOTS.key(&open)));
}

fn an_ed25519_key() -> Vec<u8> {
    let of_one_byte = (2..=u8::MAX).map(|byte| [byte; 32]);
    let mut keys = of_one_byte.filter(|key| delivery::node_recipient(key).is_ok());
    keys.next().unwrap().to_vec()
}

#[test]
fn a_vault_that_is_none_any_more_keeps_its_values_until_there_is_another_and_hands_them_to_it() {
    let held = value("github", 5);
    let mut world = World {
        vault: None,
        files: BTreeMap::from([(file_of(&held), b"token".to_vec())]),
        held: vec![held.clone()],
        ..World::default()
    };
    world.run(changed(SLOTS_FOLLOWED)).unwrap();
    assert!(world.opened_to.is_empty());
    assert!(world.landed.is_empty());
    assert!(world.files.contains_key(&file_of(&held)));

    let next = an_ed25519_key();
    world.vault = Some(next.clone());
    world.run(changed(SLOTS_FOLLOWED)).unwrap();
    assert_eq!(world.opened_to, [next]);
    let mut frames = Frames::default();
    frames.push(&world.handed);
    assert_eq!(frames.frame::<Hello>().unwrap(), Some(Hello::Hand));
    let handed = Handed {
        owner: held.owner,
        name: held.name,
        value: held.value,
        sealed: abi::encode(&(secrets::PROGRAM, b"token".to_vec())),
    };
    let batch = frames.frame::<Vec<Handed>>().unwrap();
    assert_eq!(batch, Some(vec![handed]));
    assert!(world.landed.is_empty());
}

#[test]
fn a_refusal_reads_as_the_hosts_trouble_or_the_chains_verdict() {
    let trouble = Refusal::new(abi::reason::WRONG_STATE, "no head");
    let verdict = Refusal::new(abi::reason::INVALID_INPUT, "ask 1 is not admitted");
    assert!(crate::hosted::trouble(&program::kernel::error_from(
        trouble
    )));
    assert!(!crate::hosted::trouble(&program::kernel::error_from(
        verdict
    )));
}

fn listed(name: &str) -> Lane {
    Lane {
        name: name.into(),
        id: 3,
        cap: Class::Client,
        enabled: true,
        pinned: false,
        since: 1,
    }
}

fn placement() -> Placement {
    Placement {
        id: 4,
        node: vec![1; 32],
        program: secrets::PROGRAM.into(),
        code: abi::BlobId::Sha256([2; 32]),
        grants: Vec::new(),
        folder: None,
        by: 1,
        since: 1,
    }
}

fn sent_on_loading(lane: Option<Lane>) -> Vec<Vec<u8>> {
    let placed = Event::Placed { id: 4 };
    let (ran, calls) = MockHost::default().run_placed::<crate::Vault>(&placed, |call| {
        Ok(match call.target.as_str() {
            PLACEMENT => abi::encode(&placement()),
            QUERY => abi::encode(&halo_contract::Reply::Lane(lane.clone())),
            _ => Vec::new(),
        })
    });
    ran.unwrap();
    (calls.into_iter())
        .filter(|call| call.target == SUBMIT)
        .map(|call| call.payload)
        .collect()
}

#[test]
fn a_vault_that_loads_where_halo_lists_no_vault_lane_has_secrets_open_it() {
    let register = (
        secrets::PROGRAM.to_owned(),
        abi::encode(&secrets::Op::Register),
    );
    assert_eq!(sent_on_loading(None), [abi::encode(&register)]);
    assert!(sent_on_loading(Some(listed(LANE))).is_empty());
}
