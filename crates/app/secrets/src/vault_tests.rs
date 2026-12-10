//! secrets' vault and asks over a MockHost, with halo and ownership seated as fakes that answer
//! from one world each test sets: the slots and their labels, and policies.
use std::cell::RefCell;

use ::program::{Env, Error, ExecCtx, MockHost, Program, QueryCtx, code};
use halo_contract::{Placement, Terms};

use crate::*;

const ORTHORY: u64 = 15;
const CHIEF: u64 = 17;
const STRANGER: u64 = 99;
const INJECTORS: u64 = 40;
const READERS: u64 = 41;
const VAULT: [u8; 32] = [1; 32];
const NEW_VAULT: [u8; 32] = [2; 32];
const EGRESS: [u8; 32] = [3; 32];
const OTHER: [u8; 32] = [4; 32];
const PHONE: [u8; 32] = [5; 32];
const TABLET: [u8; 32] = [6; 32];
const AT: &str = "egress/request/7";
const DEST: &str = "egress/service/github-api";
const PIN: [u8; 32] = [9; 32];

#[derive(Default)]
struct World {
    slots: Vec<(String, Vec<u8>, u64, Vec<String>)>,
    admitted: Vec<(u64, u64)>,
    renames: Vec<(String, String)>,
}

thread_local! {
    static WORLD: RefCell<World> = RefCell::new(World::default());
}

fn placement(program: &str, node: &[u8], id: u64) -> Placement {
    Placement {
        id,
        node: node.to_vec(),
        program: program.into(),
        code: abi::BlobId::Sha256([0; 32]),
        grants: Vec::new(),
        folder: None,
        by: 0,
        since: 0,
    }
}

struct FakeHalo;

impl Program for FakeHalo {
    const NAME: &'static str = halo_contract::PROGRAM;
    type Op = ();
    type Query = halo_contract::Query;
    type Reply = halo_contract::Reply;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, query: halo_contract::Query) -> Result<halo_contract::Reply, Error> {
        use halo_contract::{Query as Q, Reply as R};
        WORLD.with_borrow(|world| match query {
            Q::SlotsOf { program, .. } => {
                let mut placements: Vec<Placement> = world
                    .slots
                    .iter()
                    .filter(|slot| slot.0 == program)
                    .map(|slot| placement(&slot.0, &slot.1, slot.2))
                    .collect();
                placements.sort_by(|a, b| a.node.cmp(&b.node));
                Ok(R::SlotsOf {
                    height: 0,
                    placements,
                    next: None,
                })
            }
            Q::SlotOf { program, node } => Ok(R::SlotOf(
                world
                    .slots
                    .iter()
                    .find(|slot| (&slot.0, &slot.1) == (&program, &node))
                    .map(|slot| placement(&slot.0, &slot.1, slot.2)),
            )),
            Q::Terms { id } => Ok(R::Terms(world.slots.iter().find(|slot| slot.2 == id).map(
                |slot| Terms {
                    labels: slot.3.clone(),
                    ..Terms::default()
                },
            ))),
            other => panic!("{other:?}"),
        })
    }
}

struct FakePrograms;

impl Program for FakePrograms {
    const NAME: &'static str = programs_contract::PROGRAM;
    type Op = ();
    type Query = programs_contract::Query;
    type Reply = programs_contract::Reply;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(
        _: &QueryCtx,
        query: programs_contract::Query,
    ) -> Result<programs_contract::Reply, Error> {
        match query {
            programs_contract::Query::Program(name) => {
                let program = WORLD.with_borrow(|world| {
                    let moved = world.renames.iter().find(|(from, _)| *from == name);
                    moved.map_or(name.clone(), |(_, to)| to.clone())
                });
                let entry = programs_contract::Entry {
                    program,
                    code: abi::BlobId::Sha256([0; 32]),
                    params: Vec::new(),
                };
                Ok(programs_contract::Reply::Program {
                    height: 0,
                    entry: Some(entry),
                })
            }
            other => panic!("{other:?}"),
        }
    }
}

struct FakeOwnership;

impl Program for FakeOwnership {
    const NAME: &'static str = ownership_contract::PROGRAM;
    type Op = ();
    type Query = ownership_contract::Query;
    type Reply = ownership_contract::Reply;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(
        _: &QueryCtx,
        query: ownership_contract::Query,
    ) -> Result<ownership_contract::Reply, Error> {
        match query {
            ownership_contract::Query::Admits { policy, account } => {
                let admitted =
                    WORLD.with_borrow(|world| world.admitted.contains(&(policy, account)));
                Ok(ownership_contract::Reply::Admits(admitted))
            }
            other => panic!("{other:?}"),
        }
    }
}

fn slot(program: &str, node: [u8; 32], id: u64, labels: &[&str]) {
    let labels = labels.iter().map(|label| (*label).to_owned()).collect();
    WORLD.with_borrow_mut(|world| {
        world
            .slots
            .push((program.to_owned(), node.to_vec(), id, labels))
    });
}

fn world() -> MockHost {
    WORLD.with_borrow_mut(|world| *world = World::default());
    slot(PROGRAM, VAULT, 5, &[]);
    slot("egress", EGRESS, 6, &["trusted"]);
    slot("egress", OTHER, 7, &[]);
    WORLD.with_borrow_mut(|world| {
        world.admitted.push((INJECTORS, CHIEF));
        world.admitted.push((READERS, ORTHORY));
    });
    let host = MockHost::default();
    host.sibling::<FakeHalo>(halo_contract::PROGRAM, &MockHost::default());
    host.sibling::<FakeOwnership>(ownership_contract::PROGRAM, &MockHost::default());
    host.sibling::<FakePrograms>(programs_contract::PROGRAM, &MockHost::default());
    host
}

fn env() -> Env {
    Env {
        time: 1_800_000_000_000,
        ..MockHost::env(PROGRAM)
    }
}

fn signed(host: &MockHost, key: &[u8], account: Option<u64>, op: Op) -> Result<(), Error> {
    let env = env().signed(key.to_vec(), account);
    host.attempt(|| Secrets::execute(&host.exec(env), op))
}

fn by(host: &MockHost, account: u64, op: Op) -> Result<(), Error> {
    signed(host, format!("key-{account}").as_bytes(), Some(account), op)
}

fn by_node(host: &MockHost, node: [u8; 32], op: Op) -> Result<(), Error> {
    signed(host, &node, None, op)
}

fn asked(host: &MockHost, query: Query) -> Reply {
    Secrets::query(&host.query(env()), query).unwrap()
}

fn page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(10),
    }
}

fn github(host: &MockHost) {
    let create = Op::Create {
        name: "github".into(),
        kind: SecretKind::Value,
        label: "GitHub token".into(),
        access: Access {
            read: Some(READERS),
            sign: None,
            inject: Some(INJECTORS),
        },
    };
    by(host, ORTHORY, create).unwrap();
    let inject = Op::SetInject {
        name: "github".into(),
        uses: vec![Use {
            dest: DEST.into(),
            pin: Some(PIN),
        }],
        trusted: vec!["trusted".into()],
    };
    by(host, ORTHORY, inject).unwrap();
}

fn stored(host: &MockHost, node: [u8; 32]) -> Result<(), Error> {
    let store = Op::Store {
        name: "github".into(),
        node: node.to_vec(),
        sealed: b"sealed to the vault".to_vec(),
    };
    by(host, ORTHORY, store)
}

fn ours() -> Vec<SecretRef> {
    vec![SecretRef {
        owner: ORTHORY,
        name: "github".into(),
    }]
}

fn held(host: &MockHost, node: [u8; 32], from: Option<[u8; 32]>) -> Result<(), Error> {
    let op = Op::Held {
        secrets: ours(),
        from: from.map(|key| key.to_vec()),
    };
    by_node(host, node, op)
}

fn holder(host: &MockHost) -> Option<Vec<u8>> {
    let query = Query::Holder {
        owner: ORTHORY,
        name: "github".into(),
    };
    match asked(host, query) {
        Reply::Holder(node) => node,
        other => panic!("{other:?}"),
    }
}

fn held_by(host: &MockHost, node: [u8; 32]) -> Vec<SecretRef> {
    let query = Query::HeldBy {
        node: node.to_vec(),
        page: page(),
    };
    match asked(host, query) {
        Reply::HeldBy(page) => page.items,
        other => panic!("{other:?}"),
    }
}

fn unplaced(host: &MockHost) -> Vec<Vec<u8>> {
    match asked(host, Query::Unplaced { page: page() }) {
        Reply::Unplaced(page) => page.items,
        other => panic!("{other:?}"),
    }
}

fn inject(account: u64, pin: [u8; 32]) -> For {
    For::Inject {
        at: AT.into(),
        account,
        dest: DEST.into(),
        pin: Some(pin),
    }
}

fn judge(host: &MockHost, node: [u8; 32], from: &[u8], why: For) -> Verdict {
    let query = Query::Judge {
        owner: ORTHORY,
        name: "github".into(),
        to: To::Node { key: node.to_vec() },
        why,
        from: from.to_vec(),
    };
    match asked(host, query) {
        Reply::Judge(verdict) => verdict,
        other => panic!("{other:?}"),
    }
}

fn ask_inject(host: &MockHost, node: [u8; 32], account: u64) -> Result<(), Error> {
    let op = Op::Ask {
        owner: ORTHORY,
        name: "github".into(),
        to: To::Node { key: node.to_vec() },
        why: inject(account, PIN),
    };
    by_node(host, node, op)
}

fn asks(host: &MockHost) -> Vec<AskEntry> {
    let query = Query::Asks {
        owner: ORTHORY,
        page: page(),
    };
    match asked(host, query) {
        Reply::Asks(page) => page.items,
        other => panic!("{other:?}"),
    }
}

fn state(host: &MockHost, id: u64) -> AskState {
    match asked(host, Query::Ask { id }) {
        Reply::Ask(Some(row)) => row.state,
        other => panic!("{other:?}"),
    }
}

fn refused(verdict: Verdict) -> bool {
    matches!(verdict, Verdict::Refused { .. })
}

#[test]
fn a_value_sealed_to_the_vault_is_held_once_the_vault_takes_it() {
    let host = world();
    github(&host);
    assert_eq!(
        asked(&host, Query::Vault),
        Reply::Vault(Some(VAULT.to_vec()))
    );
    let elsewhere = stored(&host, OTHER).unwrap_err();
    assert_eq!(elsewhere.code, code::INVALID_INPUT);
    stored(&host, VAULT).unwrap();
    let waiting = Query::Stored {
        node: VAULT.to_vec(),
        page: page(),
    };
    let Reply::Stored(waiting) = asked(&host, waiting) else {
        panic!("no stored page");
    };
    assert_eq!(waiting.items.len(), 1);
    assert_eq!(waiting.items[0].sealed, b"sealed to the vault".to_vec());
    let not_the_vault = held(&host, OTHER, None).unwrap_err();
    assert_eq!(not_the_vault.code, code::UNAUTHORIZED);
    assert_eq!(holder(&host), None);
    held(&host, VAULT, None).unwrap();
    assert_eq!(holder(&host), Some(VAULT.to_vec()));
    assert_eq!(held_by(&host, VAULT), ours());
    let taken = Query::Stored {
        node: VAULT.to_vec(),
        page: page(),
    };
    let Reply::Stored(taken) = asked(&host, taken) else {
        panic!("no stored page");
    };
    assert!(taken.items.is_empty());
}

#[test]
fn an_inject_in_policy_is_admitted_and_each_wrong_part_is_refused() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    assert_eq!(
        judge(&host, EGRESS, &EGRESS, inject(CHIEF, PIN)),
        Verdict::Admitted
    );
    assert_eq!(
        judge(&host, EGRESS, &EGRESS, inject(STRANGER, PIN)),
        Verdict::WaitingOwner
    );
    assert!(refused(judge(&host, EGRESS, &[], inject(CHIEF, PIN))));
    assert!(refused(judge(&host, OTHER, &EGRESS, inject(CHIEF, PIN))));
    assert!(refused(judge(
        &host,
        EGRESS,
        &EGRESS,
        inject(CHIEF, [8; 32])
    )));
    assert!(refused(judge(&host, OTHER, &OTHER, inject(CHIEF, PIN))));
}

#[test]
fn an_inject_is_judged_by_the_program_its_paths_name_as_it_runs_now() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    let renamed = "ducktape-industries/egress";
    WORLD.with_borrow_mut(|world| {
        world
            .renames
            .push(("egress".to_owned(), renamed.to_owned()));
        for slot in world.slots.iter_mut().filter(|slot| slot.0 == "egress") {
            slot.0 = renamed.to_owned();
        }
    });
    assert_eq!(
        judge(&host, EGRESS, &EGRESS, inject(CHIEF, PIN)),
        Verdict::Admitted
    );
    let now = |tail: &[&str]| ducklink::path(renamed, tail).unwrap();
    let as_now = For::Inject {
        at: now(&["request", "7"]),
        account: CHIEF,
        dest: now(&["service", "github-api"]),
        pin: Some(PIN),
    };
    assert_eq!(judge(&host, EGRESS, &EGRESS, as_now), Verdict::Admitted);
    let elsewhere = For::Inject {
        at: now(&["request", "7"]),
        account: CHIEF,
        dest: now(&["service", "gitlab-api"]),
        pin: Some(PIN),
    };
    assert!(refused(judge(&host, EGRESS, &EGRESS, elsewhere)));
    assert!(refused(judge(&host, OTHER, &OTHER, inject(CHIEF, PIN))));
}

#[test]
fn an_off_policy_inject_waits_for_its_owner_and_is_admitted_once_approved() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    ask_inject(&host, EGRESS, STRANGER).unwrap();
    assert_eq!(state(&host, 0), AskState::WaitingOwner);
    let again = ask_inject(&host, EGRESS, STRANGER).unwrap_err();
    assert_eq!(again.code, code::ALREADY_EXISTS);
    let of_node = Query::AsksOf {
        key: EGRESS.to_vec(),
        page: page(),
    };
    let Reply::Asks(of_node) = asked(&host, of_node) else {
        panic!("no asks page");
    };
    assert_eq!(of_node.items.len(), 1);
    let not_owner = by(&host, CHIEF, Op::Approve { id: 0 }).unwrap_err();
    assert_eq!(not_owner.code, code::UNAUTHORIZED);
    by(&host, ORTHORY, Op::Approve { id: 0 }).unwrap();
    assert_eq!(
        judge(&host, EGRESS, &EGRESS, inject(STRANGER, PIN)),
        Verdict::Admitted
    );
    let not_asker = by_node(&host, OTHER, Op::Close { id: 0 }).unwrap_err();
    assert_eq!(not_asker.code, code::UNAUTHORIZED);
    by_node(&host, EGRESS, Op::Close { id: 0 }).unwrap();
    assert!(asks(&host).is_empty());
    assert_eq!(
        judge(&host, EGRESS, &EGRESS, inject(STRANGER, PIN)),
        Verdict::WaitingOwner
    );
}

#[test]
fn one_run_asks_once_for_each_secret_it_injects() {
    let host = world();
    github(&host);
    let create = Op::Create {
        name: "deploy".into(),
        kind: SecretKind::Value,
        label: "Deploy key".into(),
        access: Access {
            read: None,
            sign: None,
            inject: None,
        },
    };
    by(&host, ORTHORY, create).unwrap();
    let uses = Op::SetInject {
        name: "deploy".into(),
        uses: vec![Use {
            dest: DEST.into(),
            pin: Some(PIN),
        }],
        trusted: vec!["trusted".into()],
    };
    by(&host, ORTHORY, uses).unwrap();
    ask_inject(&host, EGRESS, STRANGER).unwrap();
    let deploy = Op::Ask {
        owner: ORTHORY,
        name: "deploy".into(),
        to: To::Node {
            key: EGRESS.to_vec(),
        },
        why: inject(STRANGER, PIN),
    };
    by_node(&host, EGRESS, deploy.clone()).unwrap();
    assert_eq!(asks(&host).len(), 2);
    let again = by_node(&host, EGRESS, deploy).unwrap_err();
    assert_eq!(again.code, code::ALREADY_EXISTS);
}

#[test]
fn a_declined_ask_stays_declined_until_its_asker_closes_it() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    ask_inject(&host, EGRESS, STRANGER).unwrap();
    by(&host, ORTHORY, Op::Decline { id: 0 }).unwrap();
    assert_eq!(state(&host, 0), AskState::Declined);
    let approved = by(&host, ORTHORY, Op::Approve { id: 0 }).unwrap_err();
    assert_eq!(approved.code, code::INVALID_INPUT);
    assert_eq!(
        judge(&host, EGRESS, &EGRESS, inject(STRANGER, PIN)),
        Verdict::WaitingOwner
    );
    by_node(&host, EGRESS, Op::Close { id: 0 }).unwrap();
    assert!(asks(&host).is_empty());
}

#[test]
fn a_secret_path_reads_back_and_a_foreign_one_reads_as_none() {
    let path = crate::secret_path(ORTHORY, "github").unwrap();
    assert_eq!(crate::secret_of(&path), Some((ORTHORY, "github".into())));
    assert_eq!(crate::secret_of("egress/service/github"), None);
}

#[test]
fn a_missing_value_waits_and_every_ask_of_it_moves_on_once_held() {
    let host = world();
    let nothing = Query::Judge {
        owner: ORTHORY,
        name: "nope".into(),
        to: To::Node {
            key: EGRESS.to_vec(),
        },
        why: inject(CHIEF, PIN),
        from: EGRESS.to_vec(),
    };
    assert_eq!(asked(&host, nothing), Reply::Judge(Verdict::WaitingValue));
    github(&host);
    assert_eq!(
        judge(&host, EGRESS, &EGRESS, inject(CHIEF, PIN)),
        Verdict::WaitingValue
    );
    ask_inject(&host, EGRESS, CHIEF).unwrap();
    let another_run = Op::Ask {
        owner: ORTHORY,
        name: "github".into(),
        to: To::Node {
            key: EGRESS.to_vec(),
        },
        why: For::Inject {
            at: "egress/request/8".into(),
            account: CHIEF,
            dest: DEST.into(),
            pin: Some(PIN),
        },
    };
    by_node(&host, EGRESS, another_run).unwrap();
    let waiting = (AskState::WaitingValue, AskState::WaitingValue);
    assert_eq!((state(&host, 0), state(&host, 1)), waiting);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    let admitted = (AskState::Admitted, AskState::Admitted);
    assert_eq!((state(&host, 0), state(&host, 1)), admitted);
    assert_eq!(
        judge(&host, EGRESS, &EGRESS, inject(CHIEF, PIN)),
        Verdict::Admitted
    );
}

#[test]
fn a_lost_value_puts_its_open_asks_back_to_waiting_and_a_value_put_again_moves_them_on() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    ask_inject(&host, EGRESS, CHIEF).unwrap();
    assert_eq!(state(&host, 0), AskState::Admitted);
    by_node(&host, VAULT, Op::Dropped { secrets: ours() }).unwrap();
    assert_eq!(state(&host, 0), AskState::WaitingValue);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    assert_eq!(state(&host, 0), AskState::Admitted);
}

#[test]
fn a_moved_vault_takes_the_value_from_its_holder_and_a_lost_one_waits_again() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    slot(PROGRAM, NEW_VAULT, 8, &[]);
    assert_eq!(
        asked(&host, Query::Vault),
        Reply::Vault(Some(NEW_VAULT.to_vec()))
    );
    let old_says = held(&host, VAULT, Some(VAULT)).unwrap_err();
    assert_eq!(old_says.code, code::UNAUTHORIZED);
    let wrong_from = held(&host, NEW_VAULT, Some(OTHER)).unwrap_err();
    assert_eq!(wrong_from.code, code::INVALID_INPUT);
    held(&host, NEW_VAULT, Some(VAULT)).unwrap();
    assert_eq!(holder(&host), Some(NEW_VAULT.to_vec()));
    assert!(held_by(&host, VAULT).is_empty());
    assert_eq!(held_by(&host, NEW_VAULT), ours());
    let not_holder = by_node(&host, VAULT, Op::Dropped { secrets: ours() }).unwrap_err();
    assert_eq!(not_holder.code, code::UNAUTHORIZED);
    by_node(&host, NEW_VAULT, Op::Dropped { secrets: ours() }).unwrap();
    assert_eq!(holder(&host), None);
    assert_eq!(
        judge(&host, EGRESS, &EGRESS, inject(CHIEF, PIN)),
        Verdict::WaitingValue
    );
}

#[test]
fn a_value_whose_holder_halo_unplaced_is_lost_and_its_open_asks_wait_for_it_again() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    ask_inject(&host, EGRESS, CHIEF).unwrap();
    assert_eq!(state(&host, 0), AskState::Admitted);
    assert!(unplaced(&host).is_empty());
    let unplace = Op::Unplaced {
        node: VAULT.to_vec(),
        secrets: ours(),
    };
    let still_placed = by(&host, STRANGER, unplace.clone()).unwrap_err();
    assert_eq!(still_placed.code, code::INVALID_INPUT);
    assert_eq!(state(&host, 0), AskState::Admitted);
    WORLD.with_borrow_mut(|world| world.slots.retain(|slot| slot.1 != VAULT.to_vec()));
    slot(PROGRAM, NEW_VAULT, 8, &[]);
    assert_eq!(unplaced(&host), vec![VAULT.to_vec()]);
    by(&host, STRANGER, unplace.clone()).unwrap();
    assert_eq!(state(&host, 0), AskState::WaitingValue);
    assert!(held_by(&host, VAULT).is_empty());
    assert!(unplaced(&host).is_empty());
    by(&host, STRANGER, unplace).unwrap();
    assert_eq!(state(&host, 0), AskState::WaitingValue);
    stored(&host, NEW_VAULT).unwrap();
    held(&host, NEW_VAULT, None).unwrap();
    assert_eq!(state(&host, 0), AskState::Admitted);
    assert!(unplaced(&host).is_empty());
}

#[test]
fn a_handed_value_leaves_no_holder_behind() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    slot(PROGRAM, NEW_VAULT, 8, &[]);
    held(&host, NEW_VAULT, Some(VAULT)).unwrap();
    WORLD.with_borrow_mut(|world| world.slots.retain(|slot| slot.1 != VAULT.to_vec()));
    assert!(unplaced(&host).is_empty());
}

#[test]
fn a_held_value_whose_slot_left_halo_is_no_longer_held() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    WORLD.with_borrow_mut(|world| world.slots.retain(|slot| slot.1 != VAULT.to_vec()));
    assert_eq!(holder(&host), None);
    assert_eq!(
        judge(&host, EGRESS, &EGRESS, inject(CHIEF, PIN)),
        Verdict::WaitingValue
    );
}

#[test]
fn a_device_asks_for_itself_and_the_holding_node_answers_once_approved() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    let deliver = Op::Ask {
        owner: ORTHORY,
        name: "github".into(),
        to: To::Device { recipient: [8; 32] },
        why: For::Deliver,
    };
    let for_another = signed(&host, &PHONE, Some(CHIEF), deliver.clone()).unwrap_err();
    assert_eq!(for_another.code, code::INVALID_INPUT);
    signed(&host, &PHONE, Some(ORTHORY), deliver).unwrap();
    assert_eq!(state(&host, 0), AskState::WaitingOwner);
    let answer = Op::Answer {
        id: 0,
        sealed: b"sealed to the phone".to_vec(),
    };
    let early = by_node(&host, VAULT, answer.clone()).unwrap_err();
    assert_eq!(early.code, code::INVALID_INPUT);
    by(&host, ORTHORY, Op::Approve { id: 0 }).unwrap();
    let not_holder = by_node(&host, OTHER, answer.clone()).unwrap_err();
    assert_eq!(not_holder.code, code::UNAUTHORIZED);
    by_node(&host, VAULT, answer).unwrap();
    let answered = AskState::Answered {
        sealed: b"sealed to the phone".to_vec(),
    };
    assert_eq!(state(&host, 0), answered);
    signed(&host, &PHONE, Some(ORTHORY), Op::Close { id: 0 }).unwrap();
    assert!(asks(&host).is_empty());
}

#[test]
fn a_delivery_is_asked_by_a_device_as_its_own_account() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    let deliver = Op::Ask {
        owner: ORTHORY,
        name: "github".into(),
        to: To::Device { recipient: [8; 32] },
        why: For::Deliver,
    };
    let refused = signed(&host, &TABLET, None, deliver).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(asks(&host).is_empty());
}

#[test]
fn removing_a_secret_takes_its_uses_its_value_and_its_asks_with_it() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    ask_inject(&host, EGRESS, STRANGER).unwrap();
    by(
        &host,
        ORTHORY,
        Op::Remove {
            name: "github".into(),
        },
    )
    .unwrap();
    assert!(asks(&host).is_empty());
    assert_eq!(holder(&host), None);
    assert!(held_by(&host, VAULT).is_empty());
    let uses = Query::Inject {
        owner: ORTHORY,
        name: "github".into(),
    };
    assert_eq!(asked(&host, uses), Reply::Inject(None));
    ask_inject(&host, EGRESS, STRANGER).unwrap();
    assert_eq!(state(&host, 1), AskState::WaitingValue);
}

fn attributed(host: &MockHost) -> Vec<attribution::Update> {
    let to = ::program::ProgramId::from(attribution::PROGRAM);
    host.take_emitted()
        .into_iter()
        .filter(|emitted| emitted.message.target == to)
        .filter_map(|emitted| match abi::decode(&emitted.message.payload) {
            Ok(attribution::Op::Attribute(update)) => Some(update),
            _ => None,
        })
        .collect()
}

#[test]
fn an_ask_is_its_owners_in_attribution_while_it_waits_for_them() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    attributed(&host);
    let deliver = Op::Ask {
        owner: ORTHORY,
        name: "github".into(),
        to: To::Device { recipient: [8; 32] },
        why: For::Deliver,
    };
    signed(&host, &PHONE, Some(ORTHORY), deliver).unwrap();
    let asked = attributed(&host);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].object.kind, noticed::ASK);
    assert_eq!(asked[0].object.id, "0");
    assert_eq!(asked[0].revision, 1);
    let owners: Vec<u64> = asked[0].relations.iter().map(|it| it.recipient).collect();
    assert_eq!(owners, [ORTHORY]);
    by(&host, ORTHORY, Op::Approve { id: 0 }).unwrap();
    let approved = attributed(&host);
    assert_eq!(approved.len(), 1);
    assert_eq!(approved[0].revision, 2);
    assert!(approved[0].relations.is_empty());
    assert_eq!(approved[0].actor, attribution::Actor::Account(ORTHORY));
    signed(&host, &PHONE, Some(ORTHORY), Op::Close { id: 0 }).unwrap();
    let closed = attributed(&host);
    assert_eq!(closed.len(), 1);
    assert_eq!(closed[0].revision, 3);
    assert!(closed[0].relations.is_empty());
}

#[test]
fn register_names_the_label_hook_an_asks_notice_reads() {
    let host = world();
    by(&host, STRANGER, Op::Register).unwrap();
    let to = ::program::ProgramId::from(conversations::PROGRAM);
    let registered: Vec<conversations::Hooks> = host
        .take_emitted()
        .into_iter()
        .filter(|emitted| emitted.message.target == to)
        .filter_map(|emitted| match abi::decode(&emitted.message.payload) {
            Ok(conversations::Op::Register { hooks }) => Some(hooks),
            _ => None,
        })
        .collect();
    assert_eq!(registered, [noticed::hooks()]);
    assert!(registered[0].label.is_some());
    let row = AskRow {
        owner: ORTHORY,
        name: "github".into(),
        to: To::Node {
            key: EGRESS.to_vec(),
        },
        why: inject(CHIEF, PIN),
        key: EGRESS.to_vec(),
        by: None,
        state: AskState::WaitingOwner,
        at: 1,
        revision: 1,
    };
    assert_eq!(noticed::asker(&row), Some(CHIEF));
    assert_eq!(
        noticed::title("chief", &row),
        format!("chief asks to use github at {DEST}")
    );
}
