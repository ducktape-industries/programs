//! secrets' vault and asks over a MockHost, with halo and ownership seated as fakes that answer
//! from one world each test sets: the secrets slots, and policies.
use std::cell::RefCell;
use std::collections::BTreeSet;

use ::program::{Cause, Env, Error, ExecCtx, MockHost, Program, QueryCtx, code};
use halo_contract::Slot;

use crate::state::{
    ASK_KEY, ASKS, ASKS_OF_SECRET, HELD_VALUE, HOLDERS, NEXT_ASK, OPEN_NOTED, STORED_VALUE,
};
use crate::*;

mod readers;
mod two_writers;

const ORTHORY: u64 = 15;
const CHIEF: u64 = 17;
const STRANGER: u64 = 99;
const READERS: u64 = 41;
const VAULT: [u8; 32] = [1; 32];
const NEW_VAULT: [u8; 32] = [2; 32];
const OTHER: [u8; 32] = [4; 32];
const PHONE: [u8; 32] = [5; 32];
const TABLET: [u8; 32] = [6; 32];

#[derive(Default)]
struct World {
    slots: Vec<(String, Vec<u8>, u64)>,
    not_open: BTreeSet<u64>,
    admitted: Vec<(u64, u64)>,
}

thread_local! {
    static WORLD: RefCell<World> = RefCell::new(World::default());
}

fn standing_slot((program, node, id): &(String, Vec<u8>, u64)) -> Slot {
    Slot {
        id: *id,
        node: node.clone(),
        program: program.clone(),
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
            Q::OpenSlot { program } => {
                let open = (world.slots.iter())
                    .filter(|slot| slot.0 == program && !world.not_open.contains(&slot.2));
                Ok(R::OpenSlot(
                    open.max_by_key(|slot| slot.2).map(standing_slot),
                ))
            }
            Q::PlacedSlot { program, node } => {
                let mut on_the_node =
                    (world.slots.iter()).filter(|slot| (&slot.0, &slot.1) == (&program, &node));
                Ok(R::PlacedSlot(on_the_node.next().map(standing_slot)))
            }
            Q::Lane { .. } => Ok(R::Lane(None)),
            Q::Node { key } => Ok(R::Node((key != TABLET).then_some(halo_contract::Node {
                key,
                owner: Some(ORTHORY),
                asks: None,
                since: 0,
            }))),
            other => panic!("{other:?}"),
        })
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

struct FakeIdentity;

impl Program for FakeIdentity {
    const NAME: &'static str = identity_contract::PROGRAM;
    type Op = ();
    type Query = identity_contract::Query;
    type Reply = identity_contract::Reply;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(
        _: &QueryCtx,
        query: identity_contract::Query,
    ) -> Result<identity_contract::Reply, Error> {
        match query {
            identity_contract::Query::Profile { number } => {
                let user = identity_contract::Profile {
                    number,
                    name: format!("account {number}"),
                    kind: identity_contract::Kind::User,
                };
                Ok(identity_contract::Reply::Profile(Some(user)))
            }
            asked => {
                let name = |number| format!("account {number}");
                let faces = identity_contract::mock::people(name, &asked);
                Ok(faces.unwrap_or_else(|| panic!("{asked:?}")))
            }
        }
    }
}

fn slot(node: [u8; 32], id: u64) {
    let placed = (PROGRAM.to_owned(), node.to_vec(), id);
    WORLD.with_borrow_mut(|world| world.slots.push(placed));
}

fn narrowed(id: u64) {
    WORLD.with_borrow_mut(|world| world.not_open.insert(id));
}

fn opened_to_everyone(id: u64) {
    WORLD.with_borrow_mut(|world| world.not_open.remove(&id));
}

fn the_vault(host: &MockHost) -> Option<Vec<u8>> {
    match asked(host, Query::Vault) {
        Reply::Vault(vault) => vault,
        other => panic!("{other:?}"),
    }
}

fn world() -> MockHost {
    WORLD.with_borrow_mut(|world| *world = World::default());
    slot(VAULT, 5);
    WORLD.with_borrow_mut(|world| world.admitted.push((READERS, ORTHORY)));
    let host = MockHost::default();
    host.sibling::<FakeHalo>(halo_contract::PROGRAM, &MockHost::default());
    host.sibling::<FakeOwnership>(ownership_contract::PROGRAM, &MockHost::default());
    host.sibling::<FakeIdentity>(identity_contract::PROGRAM, &MockHost::default());
    host.sibling::<attribution::Attribution>(attribution::PROGRAM, &MockHost::default());
    host
}

fn env() -> Env {
    Env {
        time: 1_800_000_000_000,
        roles: MockHost::roles_and(
            MockHost::roles_with(notifications_contract::ROLE, attribution::PROGRAM),
            abi::role::APPROVALS,
            approvals::PROGRAM,
        ),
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

fn sealed(host: &MockHost) -> Vec<WaitingValue> {
    let asking = Query::Sealed {
        node: VAULT.to_vec(),
        page: page(),
    };
    match asked(host, asking) {
        Reply::Waiting(waiting) => waiting.items,
        other => panic!("{other:?}"),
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
            inject: None,
        },
    };
    by(host, ORTHORY, create).unwrap();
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

fn standing(host: &MockHost) -> ValueStanding {
    let query = Query::Value {
        owner: ORTHORY,
        name: "github".into(),
    };
    match asked(host, query) {
        Reply::Value(standing) => standing,
        other => panic!("{other:?}"),
    }
}

fn numbered(value: u64) -> Vec<ValueRef> {
    vec![ValueRef {
        owner: ORTHORY,
        name: "github".into(),
        value,
    }]
}

fn held_value(
    host: &MockHost,
    node: [u8; 32],
    value: u64,
    from: Option<[u8; 32]>,
) -> Result<(), Error> {
    let op = Op::HeldValues {
        values: numbered(value),
        from: from.map(|key| key.to_vec()),
    };
    by_node(host, node, op)
}

fn held(host: &MockHost, node: [u8; 32], from: Option<[u8; 32]>) -> Result<(), Error> {
    let standing = standing(host);
    let value = match from {
        Some(_) => standing.held,
        None => standing.waiting,
    };
    held_value(host, node, value.map_or(0, |at| at.value), from)
}

fn lost(host: &MockHost, node: [u8; 32]) -> Result<(), Error> {
    let value = standing(host).held.map_or(0, |at| at.value);
    let values = numbered(value);
    by_node(host, node, Op::LostValues { values })
}

fn deleting(host: &MockHost, node: [u8; 32]) -> Vec<ValueRef> {
    let query = Query::Deleting {
        node: node.to_vec(),
        page: page(),
    };
    match asked(host, query) {
        Reply::Values(page) => page.items,
        other => panic!("{other:?}"),
    }
}

fn deleted(host: &MockHost, node: [u8; 32]) {
    let gone = Op::Deleted {
        node: node.to_vec(),
        values: deleting(host, node),
    };
    by_node(host, node, gone).unwrap();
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

fn delivery(name: &str) -> Op {
    Op::Ask {
        owner: ORTHORY,
        name: name.into(),
        to: To::Device { recipient: [8; 32] },
        why: For::Deliver,
    }
}

fn deliver(host: &MockHost, device: [u8; 32]) -> Result<(), Error> {
    signed(host, &device, Some(ORTHORY), delivery("github"))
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
    let waiting = sealed(&host);
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].sealed, b"sealed to the vault".to_vec());
    let not_the_vault = held(&host, OTHER, None).unwrap_err();
    assert_eq!(not_the_vault.code, code::UNAUTHORIZED);
    assert_eq!(holder(&host), None);
    held(&host, VAULT, None).unwrap();
    assert_eq!(holder(&host), Some(VAULT.to_vec()));
    assert_eq!(held_by(&host, VAULT), ours());
    assert!(sealed(&host).is_empty());
}

#[test]
#[allow(deprecated)]
fn a_vault_that_does_not_read_the_name_in_the_seal_is_answered_no_value() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    for earlier in [
        Query::Stored {
            node: VAULT.to_vec(),
            page: page(),
        },
        Query::Waiting {
            node: VAULT.to_vec(),
            page: page(),
        },
    ] {
        let refused = Secrets::query(&host.query(env()), earlier).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
    assert_eq!(sealed(&host).len(), 1);
}

#[test]
fn a_value_stored_while_the_vault_takes_the_one_before_it_still_waits_for_the_vault() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    stored(&host, VAULT).unwrap();
    held_value(&host, VAULT, 1, None).unwrap();
    assert_eq!(holder(&host), None);
    let waits = standing(&host).waiting.unwrap();
    assert_eq!((waits.node, waits.value), (VAULT.to_vec(), 2));
    assert_eq!(deleting(&host, VAULT), numbered(1));
    held_value(&host, VAULT, 2, None).unwrap();
    held_value(&host, VAULT, 2, None).unwrap();
    assert_eq!(standing(&host).held.unwrap().value, 2);
    assert_eq!(deleting(&host, VAULT), numbered(1));
    deleted(&host, VAULT);
    assert!(deleting(&host, VAULT).is_empty());
}

#[test]
fn an_older_value_handed_or_lost_late_never_moves_the_newer_one() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    slot(NEW_VAULT, 8);
    stored(&host, NEW_VAULT).unwrap();
    held_value(&host, NEW_VAULT, 2, None).unwrap();
    held_value(&host, NEW_VAULT, 1, Some(VAULT)).unwrap();
    let late = Op::LostValues {
        values: numbered(1),
    };
    by_node(&host, NEW_VAULT, late).unwrap();
    let held = standing(&host).held.unwrap();
    assert_eq!((held.node, held.value), (NEW_VAULT.to_vec(), 2));
    assert_eq!(deleting(&host, NEW_VAULT), numbered(1));
    assert_eq!(deleting(&host, VAULT), numbered(1));
}

#[test]
fn a_vault_replaced_before_it_took_a_value_takes_it_and_the_newer_vault_gets_it() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    slot(NEW_VAULT, 8);
    held(&host, VAULT, None).unwrap();
    assert_eq!(holder(&host), Some(VAULT.to_vec()));
    held(&host, NEW_VAULT, Some(VAULT)).unwrap();
    assert_eq!(holder(&host), Some(NEW_VAULT.to_vec()));
}

#[test]
fn a_value_its_node_cannot_take_says_why_until_the_owner_puts_one_in_again() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    let untaken = |value| Op::UntakenValues {
        values: vec![Untaken {
            value: numbered(value).remove(0),
            why: "it does not open".into(),
        }],
    };
    by_node(&host, OTHER, untaken(1)).unwrap();
    by_node(&host, VAULT, untaken(9)).unwrap();
    assert_eq!(standing(&host).untaken, None);
    by_node(&host, VAULT, untaken(1)).unwrap();
    let stands = standing(&host);
    assert_eq!(stands.waiting, None);
    assert_eq!(stands.untaken.as_deref(), Some("it does not open"));
    stored(&host, VAULT).unwrap();
    assert_eq!(standing(&host).untaken, None);
}

#[test]
fn a_value_sealed_to_a_vault_halo_unplaced_reads_as_untaken() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    WORLD.with_borrow_mut(|world| world.slots.clear());
    slot(NEW_VAULT, 8);
    assert_eq!(unplaced(&host), vec![VAULT.to_vec()]);
    let unplace = Op::Unplaced {
        node: VAULT.to_vec(),
        secrets: ours(),
    };
    by(&host, STRANGER, unplace).unwrap();
    let stands = standing(&host);
    assert_eq!(stands.waiting, None);
    assert_eq!(stands.untaken.as_deref(), Some(vault::VAULT_LEFT));
}

#[test]
fn a_lost_value_is_told_from_one_never_put_in() {
    let host = world();
    github(&host);
    let never = ValueStanding {
        held: None,
        waiting: None,
        untaken: None,
    };
    assert_eq!(standing(&host), never);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    lost(&host, VAULT).unwrap();
    let gone = |why: &str| ValueStanding {
        untaken: Some(why.to_owned()),
        ..never.clone()
    };
    assert_eq!(standing(&host), gone(vault::NODE_LOST));
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    assert_eq!(standing(&host).untaken, None);
    WORLD.with_borrow_mut(|world| world.slots.clear());
    slot(NEW_VAULT, 8);
    assert_eq!(standing(&host), gone(vault::VAULT_LEFT), "before Unplaced");
    let unplace = Op::Unplaced {
        node: VAULT.to_vec(),
        secrets: ours(),
    };
    by(&host, STRANGER, unplace).unwrap();
    assert_eq!(standing(&host), gone(vault::VAULT_LEFT), "after it");
}

#[test]
fn a_value_lost_while_a_newer_one_waits_says_nothing_of_the_newer_one() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    stored(&host, VAULT).unwrap();
    lost(&host, VAULT).unwrap();
    let stands = standing(&host);
    assert_eq!(stands.waiting.map(|at| at.value), Some(2));
    assert_eq!(stands.untaken, None);
}

#[test]
fn a_value_lost_after_a_newer_one_was_not_taken_leaves_why_that_one_was_not() {
    for is_unplaced in [false, true] {
        let host = world();
        github(&host);
        stored(&host, VAULT).unwrap();
        held(&host, VAULT, None).unwrap();
        stored(&host, VAULT).unwrap();
        let why = "it does not open";
        let refused = Op::UntakenValues {
            values: vec![Untaken {
                value: numbered(2).remove(0),
                why: why.into(),
            }],
        };
        by_node(&host, VAULT, refused).unwrap();
        match is_unplaced {
            false => lost(&host, VAULT).unwrap(),
            true => {
                WORLD.with_borrow_mut(|world| world.slots.clear());
                let unplace = Op::Unplaced {
                    node: VAULT.to_vec(),
                    secrets: ours(),
                };
                by(&host, STRANGER, unplace).unwrap();
            }
        }
        let stands = standing(&host);
        assert_eq!(stands.held, None);
        assert_eq!(stands.untaken.as_deref(), Some(why));
    }
}

#[test]
fn a_removed_value_stays_listed_for_its_node_until_that_node_deleted_it() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    let remove = Op::Remove {
        name: "github".into(),
    };
    by(&host, ORTHORY, remove).unwrap();
    assert_eq!(deleting(&host, VAULT), numbered(1));
    let claimed = Op::Deleted {
        node: VAULT.to_vec(),
        values: numbered(1),
    };
    let stranger = by(&host, STRANGER, claimed).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    deleted(&host, VAULT);
    assert!(deleting(&host, VAULT).is_empty());
}

#[test]
fn a_page_with_one_stale_value_still_holds_the_others() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    let mut values = numbered(1);
    values.insert(
        0,
        ValueRef {
            owner: ORTHORY,
            name: "removed".into(),
            value: 7,
        },
    );
    by_node(&host, VAULT, Op::HeldValues { values, from: None }).unwrap();
    assert_eq!(holder(&host), Some(VAULT.to_vec()));
}

#[test]
fn a_value_kept_before_numbers_is_held_handed_and_deleted_as_number_zero() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    STORED_VALUE.remove(&host.exec(env()), &(ORTHORY, "github".to_owned()));
    let old = Op::Held {
        secrets: ours(),
        from: None,
    };
    by_node(&host, VAULT, old.clone()).unwrap();
    HELD_VALUE.remove(&host.exec(env()), &(ORTHORY, "github".to_owned()));
    assert_eq!(standing(&host).held.unwrap().value, UNNUMBERED);
    stored(&host, VAULT).unwrap();
    by_node(&host, VAULT, old).unwrap();
    assert_eq!(standing(&host).held.unwrap().value, UNNUMBERED);
    assert!(standing(&host).waiting.is_some());
    held(&host, VAULT, None).unwrap();
    assert_eq!(deleting(&host, VAULT), numbered(UNNUMBERED));
}

#[test]
fn an_ask_its_node_cannot_answer_ends_as_failed_with_why() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    deliver(&host, PHONE).unwrap();
    let cannot = Op::Unanswerable {
        id: 0,
        why: "no such key".into(),
    };
    let early = by_node(&host, VAULT, cannot.clone()).unwrap_err();
    assert_eq!(early.code, code::INVALID_INPUT);
    by(&host, ORTHORY, Op::Approve { id: 0 }).unwrap();
    let not_holder = by_node(&host, OTHER, cannot.clone()).unwrap_err();
    assert_eq!(not_holder.code, code::UNAUTHORIZED);
    by_node(&host, VAULT, cannot).unwrap();
    let failed = AskState::Failed {
        why: "no such key".into(),
    };
    assert_eq!(state(&host, 0), failed);
    lost(&host, VAULT).unwrap();
    assert_eq!(state(&host, 0), failed);
    signed(&host, &PHONE, Some(ORTHORY), Op::Close { id: 0 }).unwrap();
    assert!(asks(&host).is_empty());
}

#[test]
fn a_declined_ask_stays_declined_until_its_asker_closes_it() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    deliver(&host, PHONE).unwrap();
    let of_device = Query::AsksOf {
        key: PHONE.to_vec(),
        page: page(),
    };
    let Reply::Asks(of_device) = asked(&host, of_device) else {
        panic!("no asks page");
    };
    assert_eq!(of_device.items.len(), 1);
    let not_owner = by(&host, CHIEF, Op::Decline { id: 0 }).unwrap_err();
    assert_eq!(not_owner.code, code::UNAUTHORIZED);
    by(&host, ORTHORY, Op::Decline { id: 0 }).unwrap();
    assert_eq!(state(&host, 0), AskState::Declined);
    let approved = by(&host, ORTHORY, Op::Approve { id: 0 }).unwrap_err();
    assert_eq!(approved.code, code::INVALID_INPUT);
    let not_asker = by_node(&host, OTHER, Op::Close { id: 0 }).unwrap_err();
    assert_eq!(not_asker.code, code::UNAUTHORIZED);
    signed(&host, &PHONE, Some(ORTHORY), Op::Close { id: 0 }).unwrap();
    assert!(asks(&host).is_empty());
}

#[test]
fn a_secret_not_made_is_refused_and_every_ask_of_a_missing_value_waits_for_its_owner_once_held() {
    let host = world();
    let unmade = signed(&host, &PHONE, Some(ORTHORY), delivery("nope")).unwrap_err();
    assert_eq!(unmade.code, code::NOT_FOUND);
    assert!(asks(&host).is_empty());
    github(&host);
    deliver(&host, PHONE).unwrap();
    deliver(&host, TABLET).unwrap();
    let waiting = (AskState::WaitingValue, AskState::WaitingValue);
    assert_eq!((state(&host, 0), state(&host, 1)), waiting);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    let owners = (AskState::WaitingOwner, AskState::WaitingOwner);
    assert_eq!((state(&host, 0), state(&host, 1)), owners);
}

#[test]
fn a_lost_value_puts_its_open_asks_back_to_waiting_and_an_approval_does_not_outlive_it() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    deliver(&host, PHONE).unwrap();
    by(&host, ORTHORY, Op::Approve { id: 0 }).unwrap();
    assert_eq!(state(&host, 0), AskState::Admitted);
    lost(&host, VAULT).unwrap();
    assert_eq!(state(&host, 0), AskState::WaitingValue);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    assert_eq!(state(&host, 0), AskState::WaitingOwner);
}

#[test]
fn a_moved_vault_takes_the_value_from_its_holder_and_a_lost_one_waits_again() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    slot(NEW_VAULT, 8);
    assert_eq!(
        asked(&host, Query::Vault),
        Reply::Vault(Some(NEW_VAULT.to_vec()))
    );
    held(&host, VAULT, Some(VAULT)).unwrap();
    held(&host, NEW_VAULT, Some(OTHER)).unwrap();
    assert_eq!(holder(&host), Some(VAULT.to_vec()));
    held(&host, NEW_VAULT, Some(VAULT)).unwrap();
    assert_eq!(holder(&host), Some(NEW_VAULT.to_vec()));
    assert!(held_by(&host, VAULT).is_empty());
    assert_eq!(held_by(&host, NEW_VAULT), ours());
    lost(&host, VAULT).unwrap();
    assert_eq!(holder(&host), Some(NEW_VAULT.to_vec()));
    lost(&host, NEW_VAULT).unwrap();
    assert_eq!(holder(&host), None);
    deliver(&host, PHONE).unwrap();
    assert_eq!(state(&host, 0), AskState::WaitingValue);
}

#[test]
fn a_slot_not_open_to_everyone_is_no_vault_and_no_value_goes_to_it() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    slot(NEW_VAULT, 8);
    narrowed(8);
    assert_eq!(the_vault(&host), Some(VAULT.to_vec()));
    let sealed_to_it = stored(&host, NEW_VAULT).unwrap_err();
    assert_eq!(sealed_to_it.code, code::INVALID_INPUT);
    held(&host, NEW_VAULT, Some(VAULT)).unwrap();
    assert_eq!(holder(&host), Some(VAULT.to_vec()));
    assert_eq!(deleting(&host, NEW_VAULT), numbered(1));
    opened_to_everyone(8);
    assert_eq!(the_vault(&host), Some(NEW_VAULT.to_vec()));
    held(&host, NEW_VAULT, Some(VAULT)).unwrap();
    assert_eq!(holder(&host), Some(NEW_VAULT.to_vec()));
}

#[test]
fn where_no_slot_is_open_to_everyone_there_is_no_vault_and_a_value_is_refused_saying_so() {
    let host = world();
    github(&host);
    narrowed(5);
    assert_eq!(the_vault(&host), None);
    let refused = stored(&host, VAULT).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
    assert!(refused.message.contains("everyone's calls"), "{refused:?}");
    opened_to_everyone(5);
    stored(&host, VAULT).unwrap();
}

#[test]
fn a_vault_narrowed_later_answers_with_what_it_holds_until_a_newer_one_takes_it() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    stored(&host, VAULT).unwrap();
    deliver(&host, PHONE).unwrap();
    narrowed(5);
    assert_eq!(the_vault(&host), None);
    assert_eq!(stored(&host, VAULT).unwrap_err().code, code::NOT_FOUND);
    held(&host, VAULT, None).unwrap();
    assert_eq!(standing(&host).held.unwrap().value, 2);
    assert!(unplaced(&host).is_empty());
    by(&host, ORTHORY, Op::Approve { id: 0 }).unwrap();
    let answer = Op::Answer {
        id: 0,
        sealed: b"sealed to the phone".to_vec(),
    };
    by_node(&host, VAULT, answer).unwrap();
    slot(NEW_VAULT, 8);
    held(&host, NEW_VAULT, Some(VAULT)).unwrap();
    assert_eq!(holder(&host), Some(NEW_VAULT.to_vec()));
    assert_eq!(deleting(&host, VAULT), [numbered(1), numbered(2)].concat());
}

#[test]
fn a_value_whose_holder_halo_unplaced_is_lost_and_its_open_asks_wait_for_it_again() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    deliver(&host, PHONE).unwrap();
    by(&host, ORTHORY, Op::Approve { id: 0 }).unwrap();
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
    slot(NEW_VAULT, 8);
    assert_eq!(unplaced(&host), vec![VAULT.to_vec()]);
    by(&host, STRANGER, unplace.clone()).unwrap();
    assert_eq!(state(&host, 0), AskState::WaitingValue);
    assert!(held_by(&host, VAULT).is_empty());
    assert_eq!(unplaced(&host), vec![VAULT.to_vec()]);
    let forgotten = Op::Deleted {
        node: VAULT.to_vec(),
        values: deleting(&host, VAULT),
    };
    by(&host, STRANGER, forgotten).unwrap();
    assert!(unplaced(&host).is_empty());
    by(&host, STRANGER, unplace).unwrap();
    assert_eq!(state(&host, 0), AskState::WaitingValue);
    stored(&host, NEW_VAULT).unwrap();
    held(&host, NEW_VAULT, None).unwrap();
    assert_eq!(state(&host, 0), AskState::WaitingOwner);
    assert!(unplaced(&host).is_empty());
}

/// The scheduler runs what halo has it say of the node; answers whether secrets booked a next page.
fn halo_tells_of(host: &MockHost, node: [u8; 32]) -> bool {
    host.take_emissions();
    let lost = Op::Lost {
        node: node.to_vec(),
        limit: following::PAGE,
    };
    let next = scheduler_contract::Op::Schedule {
        height: env().height + 1,
        target: PROGRAM.into(),
        payload: abi::encode(&lost),
    };
    let scheduled = Env {
        cause: Cause::Scheduled { entry: 1 },
        ..env()
    };
    host.attempt(|| Secrets::execute(&host.exec(scheduled), lost))
        .unwrap();
    let sent = host.take_emissions();
    sent.iter().any(|sent| sent.payload == abi::encode(&next))
}

fn is_listed(host: &MockHost, node: [u8; 32]) -> bool {
    HOLDERS.has(&host.query(env()), &node.to_vec())
}

#[test]
fn what_the_only_vault_held_goes_with_it_though_no_other_vault_is_there_to_say_so() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    deliver(&host, PHONE).unwrap();
    by(&host, ORTHORY, Op::Approve { id: 0 }).unwrap();
    stored(&host, VAULT).unwrap();
    let before = standing(&host);
    assert!(!halo_tells_of(&host, VAULT));
    assert_eq!(standing(&host), before, "halo still places its slot");
    assert_eq!(state(&host, 0), AskState::Admitted);
    WORLD.with_borrow_mut(|world| world.slots.clear());
    assert!(!halo_tells_of(&host, VAULT));
    let gone = ValueStanding {
        held: None,
        waiting: None,
        untaken: Some(vault::VAULT_LEFT.to_owned()),
    };
    assert_eq!(standing(&host), gone);
    assert_eq!(state(&host, 0), AskState::WaitingValue);
    assert_eq!(deleting(&host, VAULT), []);
    assert!(!is_listed(&host, VAULT));
    assert!(!halo_tells_of(&host, VAULT), "said again, it finds nothing");
}

#[test]
fn more_values_than_a_page_go_with_their_vault_a_page_a_block() {
    let host = world();
    let store = |name: String| {
        let create = Op::Create {
            name: name.clone(),
            kind: SecretKind::Value,
            label: String::new(),
            access: Access::default(),
        };
        by(&host, ORTHORY, create).unwrap();
        let sealed = Op::Store {
            name,
            node: VAULT.to_vec(),
            sealed: b"sealed to the vault".to_vec(),
        };
        by(&host, ORTHORY, sealed).unwrap();
    };
    (0..=following::PAGE).for_each(|n| store(format!("key {n}")));
    WORLD.with_borrow_mut(|world| world.slots.clear());
    assert!(halo_tells_of(&host, VAULT));
    assert!(is_listed(&host, VAULT));
    assert!(!halo_tells_of(&host, VAULT));
    assert!(!is_listed(&host, VAULT));
}

#[test]
fn an_upgrade_looks_once_more_at_each_node_an_earlier_build_kept_values_of() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    host.take_emissions();
    moves::walked(|| host.exec(env()), crate::upgrade::MOVES);
    let lost = Op::Lost {
        node: VAULT.to_vec(),
        limit: following::PAGE,
    };
    let looks = scheduler_contract::Op::Schedule {
        height: env().height + 1,
        target: PROGRAM.into(),
        payload: abi::encode(&lost),
    };
    let sent = host.take_emissions();
    assert!(sent.iter().any(|sent| sent.payload == abi::encode(&looks)));
}

#[test]
fn a_handed_value_leaves_no_holder_behind() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    slot(NEW_VAULT, 8);
    held(&host, NEW_VAULT, Some(VAULT)).unwrap();
    deleted(&host, VAULT);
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
    deliver(&host, PHONE).unwrap();
    assert_eq!(state(&host, 0), AskState::WaitingValue);
}

#[test]
fn a_device_asks_for_itself_and_the_holding_node_answers_once_approved() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    let for_another = signed(&host, &PHONE, Some(CHIEF), delivery("github")).unwrap_err();
    assert_eq!(for_another.code, code::INVALID_INPUT);
    deliver(&host, PHONE).unwrap();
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
    let refused = signed(&host, &TABLET, None, delivery("github")).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(asks(&host).is_empty());
}

#[test]
fn removing_a_secret_takes_its_value_and_its_asks_with_it() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    deliver(&host, PHONE).unwrap();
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
    let gone = deliver(&host, PHONE).unwrap_err();
    assert_eq!(gone.code, code::NOT_FOUND);
}

fn told(host: &MockHost) -> (Vec<approvals::Op>, Vec<notifications_contract::Report>) {
    let to_approvals = ::program::ProgramId::from(approvals::PROGRAM);
    let to_attribution = ::program::ProgramId::from(attribution::PROGRAM);
    let mut choices = Vec::new();
    let mut reports = Vec::new();
    for emitted in host.take_emitted() {
        let payload = &emitted.message.payload;
        if emitted.message.target == to_approvals {
            let choice: Result<approvals::Op, _> = abi::decode(payload);
            choices.push(choice.unwrap());
        }
        if emitted.message.target == to_attribution {
            let report: Result<notifications_contract::Op, _> = abi::decode(payload);
            if let Ok(notifications_contract::Op::Report(report)) = report {
                reports.push(report);
            }
        }
    }
    (choices, reports)
}

fn choices_alone(host: &MockHost) -> Vec<approvals::Op> {
    let (choices, reports) = told(host);
    assert_eq!(reports.len(), 0);
    choices
}

fn cleared(reports: &[notifications_contract::Report]) -> Vec<(String, u64)> {
    reports
        .iter()
        .map(|report| {
            assert!(report.relations.is_empty());
            (report.object.id().to_owned(), report.revision)
        })
        .collect()
}

fn asked_of(id: u64) -> approvals::Op {
    approvals::Op::Ask {
        target: approvals::Target::Choice {
            program: PROGRAM.into(),
            key: id.to_string(),
            approve: abi::encode(&Op::Approve { id }),
            decline: abi::encode(&Op::Decline { id }),
        },
        why: "account 15 asks for github on a device".into(),
        signers: vec![ORTHORY],
    }
}

fn settled(id: u64, approved: bool) -> approvals::Op {
    approvals::Op::Settle {
        key: id.to_string(),
        by: ORTHORY,
        approved,
    }
}

fn asked_before_choices(host: &MockHost, name: &str, state: AskState) -> u64 {
    let ctx = host.exec(env());
    let id = NEXT_ASK.get(&ctx).unwrap().unwrap_or_default();
    NEXT_ASK.put(&ctx, &(id + 1));
    ASKS_OF_SECRET.insert(&ctx, &(ORTHORY, name.to_owned(), id));
    ASK_KEY.put(&ctx, &id, &PHONE.to_vec());
    let row = AskRow {
        owner: ORTHORY,
        name: name.into(),
        to: To::Device { recipient: [8; 32] },
        why: For::Deliver,
        key: PHONE.to_vec(),
        by: Some(ORTHORY),
        state,
        at: 1,
        revision: 1,
    };
    ASKS.put(&ctx, &(PHONE.to_vec(), id), &row);
    id
}

#[test]
fn an_ask_waits_on_one_choice_its_owner_settles_by_approving_or_declining() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    told(&host);
    deliver(&host, PHONE).unwrap();
    assert_eq!(choices_alone(&host), [asked_of(0)]);
    by(&host, ORTHORY, Op::Approve { id: 0 }).unwrap();
    assert_eq!(choices_alone(&host), [settled(0, true)]);
    by(&host, ORTHORY, Op::Approve { id: 0 }).unwrap();
    assert!(choices_alone(&host).is_empty());
    lost(&host, VAULT).unwrap();
    assert_eq!(choices_alone(&host), [asked_of(0)]);
    by(&host, ORTHORY, Op::Decline { id: 0 }).unwrap();
    assert_eq!(choices_alone(&host), [settled(0, false)]);
    signed(&host, &PHONE, Some(ORTHORY), Op::Close { id: 0 }).unwrap();
    assert!(choices_alone(&host).is_empty());
}

#[test]
fn an_ask_closed_while_it_waits_takes_its_choice_back() {
    let host = world();
    github(&host);
    told(&host);
    deliver(&host, PHONE).unwrap();
    assert_eq!(choices_alone(&host), [asked_of(0)]);
    signed(&host, &PHONE, Some(ORTHORY), Op::Close { id: 0 }).unwrap();
    let withdrawn = approvals::Op::WithdrawChoice { key: "0".into() };
    assert_eq!(choices_alone(&host), [withdrawn]);
}

#[test]
fn an_ask_is_refused_where_no_program_fills_the_approvals_role() {
    let host = world();
    github(&host);
    let unseated = Env {
        roles: MockHost::roles_with(notifications_contract::ROLE, attribution::PROGRAM),
        ..env()
    }
    .signed(PHONE.to_vec(), Some(ORTHORY));
    let refused = host
        .attempt(|| Secrets::execute(&host.exec(unseated), delivery("github")))
        .unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(asks(&host).is_empty());
}

#[test]
fn asks_that_waited_before_choices_are_each_asked_once_and_their_old_notice_withdrawn() {
    let host = world();
    github(&host);
    let waited = asked_before_choices(&host, "github", AskState::WaitingOwner);
    let unmade = asked_before_choices(&host, "nope", AskState::WaitingValue);
    let answered = asked_before_choices(&host, "github", AskState::WaitingOwner);
    told(&host);
    by(&host, ORTHORY, Op::Approve { id: answered }).unwrap();
    let (choices, reports) = told(&host);
    assert!(choices.is_empty());
    assert_eq!(cleared(&reports), [(answered.to_string(), 2)]);
    let walk = || {
        let run = &host.exec(env());
        assert_eq!(crate::asks::index_choices_page(run, &page()).unwrap(), None);
    };
    walk();
    let (choices, reports) = told(&host);
    assert_eq!(choices, [asked_of(waited)]);
    let withdrawn = [(waited.to_string(), 2), (unmade.to_string(), 2)];
    assert_eq!(cleared(&reports), withdrawn);
    assert_eq!(asks(&host).len(), 2);
    walk();
    let (choices, reports) = told(&host);
    assert!(choices.is_empty());
    assert!(reports.is_empty());
}

#[test]
fn new_code_opens_the_vault_lane_and_so_does_a_node_that_finds_none() {
    let host = world();
    let open = halo_contract::Op::Open {
        name: lane::LANE.into(),
        cap: halo_contract::Class::Client,
    };
    let opened = |host: &MockHost| {
        let emitted = host.take_emissions();
        let to_halo = (emitted.iter()).find(|sent| sent.target == halo_contract::PROGRAM);
        assert_eq!(to_halo.unwrap().payload, abi::encode(&open));
    };
    let before = ::program::BlobId::Sha256([0; 32]);
    Secrets::upgraded(::program::Upgrade::new(
        host.exec(MockHost::env(PROGRAM)),
        before,
    ))
    .unwrap();
    opened(&host);
    by(&host, STRANGER, Op::Register).unwrap();
    opened(&host);
}

#[test]
fn an_upgrade_walks_every_move_over_what_an_earlier_build_kept() {
    let host = world();
    github(&host);
    let waited = asked_before_choices(&host, "github", AskState::WaitingOwner);
    told(&host);
    moves::walked(|| host.exec(env()), crate::upgrade::MOVES);
    let (choices, reports) = told(&host);
    assert_eq!(choices, [asked_of(waited)]);
    assert_eq!(cleared(&reports), [(waited.to_string(), 2)]);
}

#[test]
fn an_upgrade_in_the_block_that_fills_approvals_asks_for_a_choice_in_the_block_after() {
    let host = world();
    github(&host);
    let waited = asked_before_choices(&host, "github", AskState::WaitingOwner);
    told(&host);
    let landing = Env {
        roles: MockHost::roles_with(notifications_contract::ROLE, attribution::PROGRAM),
        ..env()
    };
    crate::upgrade::upgraded(&host.exec(landing)).unwrap();
    assert!(told(&host).0.is_empty());
    for _ in crate::upgrade::MOVES {
        crate::upgrade::carry_on(&host.exec(env())).unwrap();
    }
    assert_eq!(told(&host).0, [asked_of(waited)]);
}

fn asks_of_many(host: &MockHost, devices: u8) {
    for device in 0..devices {
        deliver(host, [device; 32]).unwrap();
    }
}

fn open_asks(host: &MockHost) -> Vec<AskEntry> {
    let ctx = host.query(env());
    let page = PageRequest {
        after: None,
        limit: Some(100),
    };
    let query = Query::OpenAsks {
        owner: ORTHORY,
        page,
    };
    match Secrets::query(&ctx, query).unwrap() {
        Reply::Asks(page) => page.items,
        other => panic!("{other:?}"),
    }
}

fn follow() -> Op {
    Op::Follow {
        owner: ORTHORY,
        name: "github".into(),
    }
}

#[test]
fn a_value_reaches_the_open_asks_a_page_at_a_time_and_no_ended_one() {
    let host = world();
    OPEN_NOTED.begun(&host.exec(env()));
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    asks_of_many(&host, 60);
    for id in [0, 55] {
        by(&host, ORTHORY, Op::Approve { id }).unwrap();
    }
    for id in 1..5 {
        by(&host, ORTHORY, Op::Decline { id }).unwrap();
    }
    assert_eq!(open_asks(&host).len(), 56);
    let states = |waits: AskState| {
        let asks = open_asks(&host).into_iter();
        asks.filter(|entry| entry.ask.state == waits).count()
    };
    lost(&host, VAULT).unwrap();
    assert_eq!(states(AskState::WaitingValue), 50);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    let answer = Op::Answer {
        id: 55,
        sealed: b"sealed".to_vec(),
    };
    let refused = by_node(&host, VAULT, answer).unwrap_err();
    assert!(refused.message.contains("a value that is gone"));
    by(&host, STRANGER, follow()).unwrap();
    assert_eq!(states(AskState::WaitingOwner), 56);
    let before = asks(&host);
    by(&host, STRANGER, follow()).unwrap();
    assert_eq!(asks(&host), before, "all have followed");
}

#[test]
fn a_removed_secrets_asks_go_a_page_at_a_time_and_its_name_frees_after_the_last() {
    let host = world();
    OPEN_NOTED.begun(&host.exec(env()));
    github(&host);
    asks_of_many(&host, 60);
    let offer = Op::Offer {
        name: "github".into(),
        accounts: vec![STRANGER],
    };
    by(&host, ORTHORY, offer).unwrap();
    let remove = Op::Remove {
        name: "github".into(),
    };
    by(&host, ORTHORY, remove).unwrap();
    assert_eq!(open_asks(&host).len(), 10);
    let create = Op::Create {
        name: "github".into(),
        kind: SecretKind::Value,
        label: String::new(),
        access: Access::default(),
    };
    let refused = by(&host, ORTHORY, create.clone()).unwrap_err();
    assert_eq!(refused.code, code::ALREADY_EXISTS);
    by(&host, STRANGER, follow()).unwrap();
    assert_eq!(open_asks(&host), []);
    by(&host, ORTHORY, create).unwrap();
}

#[test]
fn the_owner_closes_an_ask_for_their_secret_and_no_one_else_but_the_device() {
    let host = world();
    github(&host);
    deliver(&host, PHONE).unwrap();
    by(&host, ORTHORY, Op::Decline { id: 0 }).unwrap();
    let refused = by(&host, STRANGER, Op::Close { id: 0 }).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    by(&host, ORTHORY, Op::Close { id: 0 }).unwrap();
    assert_eq!(asks(&host), []);
}

#[test]
fn asks_kept_before_the_index_of_open_ones_are_noted_in_it() {
    let host = world();
    github(&host);
    let waits = asked_before_choices(&host, "github", AskState::WaitingOwner);
    asked_before_choices(&host, "github", AskState::Declined);
    let open = || {
        let asks = open_asks(&host).into_iter();
        asks.map(|entry| entry.id).collect::<Vec<_>>()
    };
    assert_eq!(open(), [waits]);
    let noted = |limit| crate::asks::note_open_page(&host.exec(env()), limit).unwrap();
    assert_eq!([noted(1), noted(10)], [false, true]);
    assert_eq!(open(), [waits]);
}
