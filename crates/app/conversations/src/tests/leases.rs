//! A place's hold: Take grants it while no one else holds or drafts in that exact place; its holder's
//! post, Release, Break, an archive, an unseat or a room kept to its members ends it, Busy names who
//! else is there, and each end is announced; checked against a model from a fixed seed.
use std::collections::{BTreeMap, BTreeSet};

use proptest::collection::{SizeRange, vec};
use proptest::prelude::*;
use proptest::test_runner::{Config, TestCaseError, TestRng, TestRunner};

use super::*;
use crate::refused::ASKED;
use crate::state::{LEASES, PLACE_WATCHERS};
use crate::{Holder, Holding, PlaceEvent};

const DELIVER: u8 = 7;
const PEOPLE: [Principal; 3] = [ADA, BO, CY];
const TEAM: &str = "team";
const THREADS: [Option<u64>; 3] = [None, Some(1), Some(2)];

fn rooms() -> [String; 3] {
    ["general".into(), TEAM.into(), "dm-1-2".into()]
}

fn take(channel: &str, thread: Option<u64>) -> Op {
    Op::Take {
        resource: room(channel),
        thread,
    }
}

fn release(channel: &str, thread: Option<u64>) -> Op {
    Op::Release {
        resource: room(channel),
        thread,
    }
}

fn clear(channel: &str, thread: Option<u64>) -> Op {
    Op::Break {
        resource: room(channel),
        thread,
    }
}

fn watch(deliver: Vec<u8>) -> Op {
    Op::WatchPlaces { deliver }
}

fn number(who: &Principal) -> u64 {
    who.account().expect("people hold accounts")
}

impl Talk {
    fn rooted() -> Talk {
        let mut chat = Talk::with_room(Posting::Anyone);
        chat.open_room(TEAM, Posting::Asked);
        chat.seat(TEAM, &BO, true);
        chat.open_dm(1, 2);
        for room in rooms() {
            for root in 1..=2 {
                chat.ok(&ADA, post(&room, &format!("{room}-r{root}"), "root", None));
            }
        }
        chat
    }

    fn busy(
        &self,
        channel: &str,
        thread: Option<u64>,
        who: &Principal,
    ) -> Option<(Principal, Holding)> {
        let asked = Query::Busy {
            resource: room(channel),
            thread,
            for_account: number(who),
        };
        let Reply::Busy(holder) = self.ask(asked) else {
            panic!("Busy answers a holder");
        };
        holder.map(
            |Holder {
                 principal, kind, ..
             }| (principal, kind),
        )
    }

    fn told(&self) -> Vec<(String, Option<u64>)> {
        let cleared = announced(&self.store, "cleared").into_iter();
        cleared
            .map(|said| {
                assert!(!said.settles, "a hold let go is no answer to a wait");
                let event: PlaceEvent = borsh::from_slice(&said.event).expect("a place event");
                let PlaceEvent::Cleared { root_key, thread } = event;
                (root_key, thread)
            })
            .collect()
    }
}

fn at(channel: &str, thread: Option<u64>) -> (String, Option<u64>) {
    (key(channel), thread)
}

#[test]
fn holding_and_place_event_variants_only_append() {
    assert_eq!(describe::variants::<Holding>(), ["Lease", "Draft"]);
    assert_eq!(describe::variants::<PlaceEvent>(), ["Cleared"]);
}

#[test]
fn a_hold_is_taken_where_its_taker_may_post_under_a_threads_root() {
    let mut chat = Talk::with_room(Posting::Asked);
    assert_eq!(chat.refused(&BO, take("general", None)), code::UNAUTHORIZED);
    chat.post(&ADA, "a1", "root", None);
    chat.post(&ADA, "a2", "reply", Some(1));
    chat.ok(&ADA, take("general", Some(2)));
    assert_eq!(
        chat.busy("general", Some(1), &BO),
        Some((ADA, Holding::Lease))
    );
    let own = chat.busy("general", Some(1), &ADA);
    assert_eq!(own, None, "the holder is not busy for itself");
    let foot = chat.busy("general", None, &BO);
    assert_eq!(foot, None, "a thread is not its channel's foot");
    chat.ok(&ADA, release("general", Some(2)));
    let let_go = chat.busy("general", Some(1), &BO);
    assert_eq!(let_go, None, "a release under a reply lets go of its root");
}

#[test]
fn holders_page_only_the_explicit_hold_in_that_exact_place() {
    let mut chat = Talk::rooted();
    let holders = |chat: &Talk, thread| {
        let mut named = Vec::new();
        let mut after = None;
        loop {
            let asked = Query::Holders {
                resource: room("general"),
                thread,
                page: crate::PageRequest::resume(after, 1),
            };
            let Reply::Holders(page) = chat.ask(asked) else {
                panic!("Holders answers holders");
            };
            assert!(page.items.len() <= 1, "a page holds at most its limit");
            let holders = page.items.into_iter();
            named.extend(holders.map(|holder| (holder.principal, holder.kind)));
            match page.next {
                Some(next) => after = Some(next),
                None => return named,
            }
        }
    };
    assert!(holders(&chat, None).is_empty(), "no one is there");
    chat.ok(&BO, take("general", None));
    chat.ok(&CY, take("general", Some(1)));
    assert_eq!(holders(&chat, None), [(BO, Holding::Lease)]);
    assert_eq!(holders(&chat, Some(1)), [(CY, Holding::Lease)]);
    chat.ok(&BO, release("general", None));
    assert!(holders(&chat, None).is_empty());
}

#[test]
fn a_busy_refusal_names_who_is_there_and_how() {
    let mut chat = Talk::rooted();
    chat.ok(&BO, take("general", None));
    let refusal = format!("{:?}", chat.run(&CY, take("general", None)).unwrap_err());
    assert!(
        refusal.contains("busy: acct:2 holds rooms room general"),
        "{refusal}"
    );
    chat.ok(&ADA, take("general", Some(1)));
    let refusal = format!("{:?}", chat.run(&CY, take("general", Some(1))).unwrap_err());
    let expected = "busy: acct:1 holds thread 1 of rooms room general";
    assert!(refusal.contains(expected), "{refusal}");
    chat.ok(&ADA, take("general", Some(1)));
    assert_eq!(
        chat.busy("general", Some(1), &CY),
        Some((ADA, Holding::Lease))
    );
}

#[test]
fn a_holder_takes_its_own_hold_again() {
    let mut chat = Talk::rooted();
    chat.ok(&BO, take("general", None));
    chat.ok(&BO, take("general", None));
    assert_eq!(chat.busy("general", None, &CY), Some((BO, Holding::Lease)));
    assert_eq!(chat.busy("general", None, &BO), None);
}

#[test]
fn a_hold_never_refuses_a_post_and_its_holders_post_there_lets_go() {
    let mut chat = Talk::rooted();
    chat.ok(&BO, take("general", Some(1)));
    chat.post(&CY, "c1", "meanwhile", Some(1));
    chat.post(&BO, "b1", "elsewhere", None);
    let held = chat.busy("general", Some(1), &CY);
    assert_eq!(
        held,
        Some((BO, Holding::Lease)),
        "a post elsewhere keeps it"
    );
    chat.post(&BO, "b2", "the answer", Some(1));
    assert_eq!(chat.busy("general", Some(1), &CY), None);
}

#[test]
fn release_lets_go_of_the_senders_own_hold_alone() {
    let mut chat = Talk::rooted();
    chat.ok(&BO, take("general", None));
    chat.ok(&CY, release("general", None));
    assert_eq!(chat.busy("general", None, &CY), Some((BO, Holding::Lease)));
    chat.ok(&BO, release("general", None));
    chat.ok(&BO, release("general", None));
    assert_eq!(chat.busy("general", None, &CY), None);
}

#[test]
fn a_release_or_a_break_says_whether_there_was_a_hold_to_end() {
    let mut chat = Talk::rooted();
    let ended = |chat: &mut Talk, who: &Principal, op: Op| {
        chat.ok(who, op);
        abi::decode::<bool>(&chat.store.borrow().output).unwrap()
    };
    chat.ok(&CY, take("general", Some(1)));
    let foot = ended(&mut chat, &BO, clear("general", None));
    assert!(!foot, "a hold in a thread is not the foot's");
    assert!(ended(&mut chat, &BO, clear("general", Some(1))));
    assert!(!ended(&mut chat, &BO, clear("general", Some(1))));
    chat.ok(&CY, take("general", None));
    assert!(!ended(&mut chat, &BO, release("general", None)));
    assert!(ended(&mut chat, &CY, release("general", None)));

    chat.ok(&CY, take("general", None));
    chat.store.take_output();
    chat.post(&CY, "c-ends-it", "the answer", None);
    assert_eq!(chat.busy("general", None, &BO), None);
    assert!(
        chat.store.take_output().is_empty(),
        "a post ends its author's hold and answers nothing of it"
    );
}

#[test]
fn an_unseat_ends_the_holds_of_whom_it_takes_posting_from_and_tells_watchers() {
    let mut chat = Talk::rooted();
    chat.announcing = true;
    chat.ok(&BO, take(TEAM, None));
    chat.ok(&BO, take(TEAM, Some(1)));
    chat.ok(&ADA, take(TEAM, Some(2)));
    chat.told();
    chat.seat(TEAM, &BO, false);
    assert_eq!(chat.told(), [at(TEAM, None), at(TEAM, Some(1))]);
    assert_eq!(chat.busy(TEAM, None, &ADA), None);
    assert_eq!(chat.busy(TEAM, Some(1), &ADA), None);
    let kept = chat.busy(TEAM, Some(2), &BO);
    assert_eq!(kept, Some((ADA, Holding::Lease)), "another's hold stays");
    chat.seat(TEAM, &BO, true);
    assert_eq!(
        chat.busy(TEAM, None, &ADA),
        None,
        "a reseat brings nothing back"
    );
    assert_eq!(chat.busy(TEAM, Some(1), &ADA), None);
    chat.ok(&BO, take("general", None));
    chat.told();
    chat.seat("general", &BO, false);
    assert!(chat.told().is_empty(), "an open room still admits them");
    assert_eq!(chat.busy("general", None, &CY), Some((BO, Holding::Lease)));
}

#[test]
fn a_room_kept_to_its_members_ends_the_holds_of_whom_it_shuts_out_and_tells_watchers() {
    let mut chat = Talk::rooted();
    chat.announcing = true;
    chat.seat("general", &BO, true);
    chat.ok(&BO, take("general", None));
    chat.ok(&CY, take("general", Some(1)));
    chat.ok(&ADA, take("general", Some(2)));
    chat.told();
    chat.set_posting("general", Posting::Asked);
    assert_eq!(chat.told(), [at("general", Some(1))]);
    assert_eq!(chat.busy("general", Some(1), &ADA), None);
    let bos = Some((BO, Holding::Lease));
    assert_eq!(chat.busy("general", None, &ADA), bos, "a member keeps it");
    let adas = Some((ADA, Holding::Lease));
    assert_eq!(chat.busy("general", Some(2), &BO), adas);
}

#[test]
fn an_archive_ends_every_hold_in_the_room_and_tells_watchers() {
    let mut chat = Talk::rooted();
    chat.announcing = true;
    chat.ok(&BO, take("general", None));
    chat.ok(&CY, take("general", Some(1)));
    chat.ok(&BO, take(TEAM, None));
    chat.told();
    chat.archive("general", true);
    assert_eq!(chat.told(), [at("general", None), at("general", Some(1))]);
    chat.archive("general", false);
    for who in &PEOPLE {
        for thread in THREADS {
            assert_eq!(
                chat.busy("general", thread, who),
                None,
                "an unarchive brings nothing back"
            );
        }
    }
    let other = chat.busy(TEAM, None, &ADA);
    assert_eq!(
        other,
        Some((BO, Holding::Lease)),
        "another room keeps its holds"
    );
}

#[test]
fn break_ends_a_places_hold_and_tells_watchers_once() {
    let mut chat = Talk::rooted();
    chat.announcing = true;
    chat.ok(&BO, take("general", Some(1)));
    chat.ok(&ADA, take("general", None));
    chat.told();
    chat.ok(&ADA, clear("general", Some(1)));
    assert_eq!(chat.told(), [at("general", Some(1))]);
    for who in &PEOPLE {
        assert_eq!(chat.busy("general", Some(1), who), None);
    }
    let foot = chat.busy("general", None, &BO);
    assert_eq!(
        foot,
        Some((ADA, Holding::Lease)),
        "another place keeps its hold"
    );
    chat.ok(&ADA, clear("general", Some(1)));
    assert!(chat.told().is_empty(), "an empty place ends nothing");
}

#[test]
fn migrate_is_refused_and_a_renamed_place_watcher_stays_under_its_first_name() {
    let mut chat = Talk::rooted();
    PLACE_WATCHERS.put(&chat.next(&ADA), &"forge".into(), &vec![DELIVER]);
    let migrate = Op::Migrate {
        height: 0,
        first: None,
        last: None,
    };
    chat.refused(&ADA, migrate);
    let ctx = chat.next(&ADA);
    <crate::Conversations as Program>::renamed(&ctx, "forge", "o/forge").unwrap();
    let watchers = PLACE_WATCHERS.all(&chat.next(&ADA)).unwrap();
    assert_eq!(watchers, vec![("forge".to_owned(), vec![DELIVER])]);
}

#[test]
fn a_place_clears_once_its_last_hold_ends_and_watch_places_only_drops_a_kept_watch() {
    let mut chat = Talk::rooted();
    chat.refused(&ADA, watch(Vec::new()));
    chat.refused(&FORGE, watch(vec![DELIVER]));
    PLACE_WATCHERS.put(&chat.next(&ADA), &"forge".into(), &vec![DELIVER]);
    chat.ok(&FORGE, watch(Vec::new()));
    assert!(PLACE_WATCHERS.all(&chat.next(&ADA)).unwrap().is_empty());
    chat.announcing = true;
    chat.ok(&BO, take("general", None));
    assert!(chat.told().is_empty(), "taking a hold ends none");
    chat.ok(&BO, release("general", None));
    assert_eq!(chat.told(), [at("general", None)]);
}

#[derive(Clone, Copy, Debug)]
enum Act {
    Take,
    Release,
    Post,
    Break,
    Archive(bool),
    Seat(bool),
}

#[derive(Clone, Copy, Debug)]
struct Step {
    who: usize,
    room: usize,
    thread: usize,
    act: Act,
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let act = prop_oneof![
        Just(Act::Take),
        Just(Act::Release),
        Just(Act::Post),
        Just(Act::Break),
        any::<bool>().prop_map(Act::Archive),
        any::<bool>().prop_map(Act::Seat),
    ];
    let step = (0..PEOPLE.len(), 0..rooms().len(), 0..THREADS.len(), act);
    let step = step.prop_map(|(who, room, thread, act)| Step {
        who,
        room,
        thread,
        act,
    });
    vec(step, SizeRange::default())
}

fn runner() -> TestRunner {
    let config = Config {
        failure_persistence: None,
        ..Config::default()
    };
    let rng = TestRng::deterministic_rng(config.rng_algorithm);
    TestRunner::new_with_rng(config, rng)
}

type Told = Vec<(usize, Option<u64>)>;

struct Model {
    leases: BTreeMap<(usize, Option<u64>), Principal>,
    archived: bool,
    seated: BTreeSet<u64>,
}

impl Model {
    fn new() -> Model {
        Model {
            leases: BTreeMap::new(),
            archived: false,
            seated: BTreeSet::from([number(&BO)]),
        }
    }

    fn may_post(&self, room: usize, who: &Principal) -> Result<(), &'static str> {
        let me = number(who);
        let admitted = match room {
            0 if self.archived => return Err(code::WRONG_STATE),
            0 => true,
            1 => me == number(&ADA) || self.seated.contains(&me),
            _ => me == number(&ADA) || me == number(&BO),
        };
        match admitted {
            true => Ok(()),
            false => Err(code::UNAUTHORIZED),
        }
    }

    fn busy(
        &self,
        room: usize,
        thread: Option<u64>,
        me: &Principal,
    ) -> Option<(Principal, Holding)> {
        let lease = self.leases.get(&(room, thread));
        if let Some(holder) = lease.filter(|holder| *holder != me) {
            return Some((holder.clone(), Holding::Lease));
        }
        None
    }

    fn release(&mut self, room: usize, thread: Option<u64>, who: &Principal) -> Told {
        if self.leases.get(&(room, thread)) != Some(who) {
            return Vec::new();
        }
        self.leases.remove(&(room, thread));
        vec![(room, thread)]
    }

    fn vacate(&mut self, room: usize, who: Option<u64>) -> Told {
        let theirs = |holder: u64| who.is_none_or(|who| who == holder);
        let mut places = BTreeSet::new();
        self.leases.retain(|(at, thread), holder| {
            let ends = *at == room && theirs(number(holder));
            if ends {
                places.insert(*thread);
            }
            !ends
        });
        places.into_iter().map(|thread| (room, thread)).collect()
    }

    fn step(&mut self, step: &Step) -> Result<Told, &'static str> {
        let who = &PEOPLE[step.who];
        let (me, room, thread) = (number(who), step.room, THREADS[step.thread]);
        match step.act {
            Act::Take => {
                self.may_post(room, who)?;
                if self.leases.get(&(room, thread)) == Some(who) {
                    return Ok(Vec::new());
                }
                if self.busy(room, thread, who).is_some() {
                    return Err(code::WRONG_STATE);
                }
                self.leases.insert((room, thread), who.clone());
                Ok(Vec::new())
            }
            Act::Release => Ok(self.release(room, thread, who)),
            Act::Post => {
                self.may_post(room, who)?;
                Ok(self.release(room, thread, who))
            }
            Act::Break => {
                self.may_post(room, &ADA)?;
                let held = self.leases.remove(&(room, thread)).is_some();
                Ok(held.then_some((room, thread)).into_iter().collect())
            }
            Act::Archive(archived) => {
                self.archived = archived;
                match archived {
                    true => Ok(self.vacate(0, None)),
                    false => Ok(Vec::new()),
                }
            }
            Act::Seat(true) => {
                self.seated.insert(me);
                Ok(Vec::new())
            }
            Act::Seat(false) => {
                self.seated.remove(&me);
                match self.may_post(1, who) {
                    Ok(()) => Ok(Vec::new()),
                    Err(_) => Ok(self.vacate(1, Some(me))),
                }
            }
        }
    }
}

fn sender(step: &Step) -> Principal {
    match step.act {
        Act::Break | Act::Archive(_) | Act::Seat(_) => ADA,
        _ => PEOPLE[step.who].clone(),
    }
}

fn op(step: &Step, n: usize) -> Op {
    let (room, thread) = (&rooms()[step.room], THREADS[step.thread]);
    match step.act {
        Act::Take => take(room, thread),
        Act::Release => release(room, thread),
        Act::Post => post(room, &format!("m{n}"), "hi", thread),
        Act::Break => clear(room, thread),
        Act::Archive(_) | Act::Seat(_) => {
            unreachable!("a room act is the rooms program's, never an op")
        }
    }
}

fn leased(steps: &[Step]) -> Result<Talk, TestCaseError> {
    let mut chat = Talk::rooted();
    chat.announcing = true;
    chat.store.take_emissions();
    let mut model = Model::new();
    let names = rooms();
    for (n, step) in steps.iter().enumerate() {
        if let Act::Archive(_) | Act::Seat(_) = step.act {
            let expected = model.step(step).map_err(|refusal| {
                TestCaseError::fail(format!(
                    "step {n} {step:?}: a room act is never refused: {refusal}"
                ))
            })?;
            match step.act {
                Act::Archive(archived) => chat.archive("general", archived),
                Act::Seat(member) => chat.seat(TEAM, &PEOPLE[step.who], member),
                _ => {}
            }
            let expected: Vec<_> = (expected.into_iter())
                .map(|(room, thread)| (key(&names[room]), thread))
                .collect();
            prop_assert_eq!(chat.told(), expected, "step {} {:?} told", n, step);
            continue;
        }
        match model.step(step) {
            Err(refusal) => {
                let answer = chat.refused(&sender(step), op(step, n));
                prop_assert_eq!(answer, refusal, "step {} {:?}", n, step);
                prop_assert!(
                    chat.told().is_empty(),
                    "step {} {:?} refused yet told",
                    n,
                    step
                );
            }
            Ok(expected) => {
                if let Err(refusal) = chat.run(&sender(step), op(step, n)) {
                    let refused = format!("step {n} {step:?} refused: {refusal:?}");
                    return Err(TestCaseError::fail(refused));
                }
                let expected: Vec<_> = (expected.into_iter())
                    .map(|(room, thread)| (key(&names[room]), thread))
                    .collect();
                prop_assert_eq!(chat.told(), expected, "step {} {:?} told", n, step);
            }
        }
        for (room, name) in names.iter().enumerate() {
            for thread in THREADS {
                for other in &PEOPLE {
                    let asked = chat.busy(name, thread, other);
                    let modelled = model.busy(room, thread, other);
                    let place = (name, thread, other);
                    prop_assert_eq!(
                        asked,
                        modelled,
                        "step {} {:?}: busy at {:?}",
                        n,
                        step,
                        place
                    );
                }
            }
        }
    }
    Ok(chat)
}

fn plain(steps: &[Step]) -> Talk {
    let mut chat = Talk::rooted();
    for (n, step) in steps.iter().enumerate() {
        match step.act {
            Act::Take | Act::Release => chat.height += 1,
            Act::Archive(archived) => chat.archive("general", archived),
            Act::Seat(member) => chat.seat(TEAM, &PEOPLE[step.who], member),
            _ => {
                let _ = chat.run(&sender(step), op(step, n));
            }
        }
    }
    chat
}

fn kept(chat: &Talk) -> BTreeMap<Vec<u8>, Vec<u8>> {
    let held = [LEASES.key(&()), PLACE_WATCHERS.key(&()), ASKED.key(&())];
    let state = BTreeMap::clone(&chat.store.borrow().state);
    let others = state.into_iter();
    (others.filter(|(key, _)| !held.iter().any(|prefix| key.starts_with(prefix)))).collect()
}

#[test]
fn holds_follow_the_model_in_every_place_and_change_nothing_any_other_op_writes() {
    let checked = runner().run(&steps(), |steps| {
        let leased = leased(&steps)?;
        let (with, without) = (kept(&leased), kept(&plain(&steps)));
        prop_assert!(with == without, "a hold changed what another op wrote");
        Ok(())
    });
    checked.unwrap();
}

#[test]
fn a_place_watch_kept_from_before_is_told_after_an_upgrade_until_its_program_drops_it() {
    let mut chat = Talk::rooted();
    PLACE_WATCHERS.put(&chat.next(&ADA), &"forge".into(), &vec![DELIVER]);
    moves::walked(|| chat.next(&ADA), crate::upgrade::MOVES);
    let mut told = || {
        chat.ok(&BO, take("general", None));
        chat.ok(&BO, release("general", None));
        let told = told_program(&chat.store, "forge");
        chat.ok(&FORGE, watch(Vec::new()));
        told
    };
    let (root_key, thread) = at("general", None);
    let cleared = abi::encode(&PlaceEvent::Cleared { root_key, thread });
    assert_eq!(told(), [[vec![DELIVER], cleared].concat()]);
    assert!(told().is_empty(), "it dropped the watch");
}
