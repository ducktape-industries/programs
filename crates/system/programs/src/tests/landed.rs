// Every change ends in Landed or in Unlanded: the kernel tells what it refused, a cancel and the
// vote's overruling end a change too, whoever scheduled it with told hears which. A program's
// changes land in turn, each over what it was made over, and the schedule holds no other.
use ::program::implements::Called;
use ::program::requires::{self, Stated};
use ::program::{
    AccountNumber, BlobId, Env, Error, MessageId, MockHost, Origin, Outcome, Program, code,
};
use abi::Refusal;
use abi::kernel::programs::Ask;
use abi::version::Version;
use store::PageRequest;
use store::ends::{LinkEnds, WaitEnd};

use super::since::{UPGRADED, upgrading};
use super::{
    authority, cancel, entry, env, fold_to, founded, founded_with_blobs, module, over_what_runs,
    programs, publish, readable, roles, schedule, scheduled_heights, set_with,
};
use crate::{
    Asked, Before, Change, ChangeEnded, ENDED_KIND, Entry, Holder, Landed, NOTICE, Op, Pending,
    Programs, Query, Reply, SCHEDULED_KIND, Scheduled, Step, Unlanded, View, Why,
};

pub(super) const APP: &str = "acme/app";
const RENAMED_APP: &str = "acme/renamed";
const CAROL: AccountNumber = 7;

pub(super) fn all_landed() -> Ask {
    Ask::Landed {
        refused: Vec::new(),
        roles: Vec::new(),
        waits: Vec::new(),
    }
}

pub(super) fn no(why: &str) -> Refusal {
    Refusal::new("trap", why)
}

fn refusing(name: &str, why: &str) -> Ask {
    Ask::Landed {
        refused: vec![(name.into(), no(why))],
        roles: Vec::new(),
        waits: Vec::new(),
    }
}

fn stayed(role: &str, why: &str) -> Ask {
    Ask::Landed {
        refused: Vec::new(),
        roles: vec![(role.into(), no(why))],
        waits: Vec::new(),
    }
}

pub(super) fn waiting(name: &str) -> Ask {
    Ask::Landed {
        refused: Vec::new(),
        roles: Vec::new(),
        waits: vec![name.into()],
    }
}

pub(super) fn tell_at(store: &MockHost, height: u64, time: u64, told: Ask) {
    let block = Env {
        time,
        ..env(height, Origin::Root).root()
    };
    Programs::kernel(&store.exec(block), abi::kernel::Ask::Programs(told)).unwrap();
}

pub(super) fn tell(store: &MockHost, height: u64, told: Ask) {
    tell_at(store, height, 0, told);
}

pub(super) fn unlanded(store: &MockHost, height: u64) -> Vec<Unlanded> {
    let asked = Query::Unlanded {
        page: PageRequest::first(20),
    };
    match Programs::query(&store.query(env(height, Origin::Root)), asked).unwrap() {
        Reply::Unlanded(page) => page.items,
        other => panic!("{other:?}"),
    }
}

pub(super) fn runs(store: &MockHost, height: u64, name: &str) -> Option<BlobId> {
    let asked = Query::Program(name.into());
    match Programs::query(&store.query(env(height, Origin::Root)), asked).unwrap() {
        Reply::Program { entry, .. } => entry.map(|entry| entry.code),
        other => panic!("{other:?}"),
    }
}

pub(super) fn wanted(store: &MockHost, height: u64, name: &str) -> Option<BlobId> {
    match kernel_reads(store, height, abi::kernel::programs::Read::At(height)) {
        abi::kernel::programs::Reply::Programs(entries) => entries
            .into_iter()
            .find(|entry| entry.program == name)
            .map(|entry| entry.code),
        other => panic!("{other:?}"),
    }
}

pub(super) fn to_come(store: &MockHost, height: u64) -> Vec<(u64, String)> {
    let asked = Query::Scheduled {
        page: PageRequest::first(20),
    };
    match Programs::query(&store.query(env(height, Origin::Root)), asked).unwrap() {
        Reply::Scheduled(page) => page
            .items
            .into_iter()
            .map(|pending| (pending.height, pending.change.program().to_owned()))
            .collect(),
        other => panic!("{other:?}"),
    }
}

pub(super) fn landed(store: &MockHost, height: u64) -> Vec<Landed> {
    let asked = Query::Landed {
        page: PageRequest::first(20),
    };
    match Programs::query(&store.query(env(height, Origin::Root)), asked).unwrap() {
        Reply::Landed(page) => page.items,
        other => panic!("{other:?}"),
    }
}

#[test]
fn each_change_the_kernel_landed_is_listed_newest_first() {
    let (store, code) = founded();
    schedule(&store, 10, Change::Set(entry(APP, code))).unwrap();
    schedule(&store, 20, Change::Remove(APP.into())).unwrap();
    fold_to(&store, 9);
    assert!(landed(&store, 9).is_empty());
    tell_at(&store, 20, 5_000, all_landed());
    let asked = Some(Asked { height: 1, time: 0 });
    let [removed, set] = landed(&store, 20).try_into().unwrap();
    assert_eq!(
        (removed.height, removed.time, removed.program.as_str()),
        (20, 5_000, APP)
    );
    assert_eq!(
        (removed.change, removed.before, removed.by),
        (Change::Remove(APP.into()), Some(code), None)
    );
    assert_eq!((removed.asked, removed.source), (asked, None));
    assert_eq!(
        (set.height, set.change, set.before, set.asked),
        (10, Change::Set(entry(APP, code)), None, asked)
    );
    assert!(set.source.is_some());
}

#[test]
fn where_the_kernel_does_not_tell_a_change_books_the_fold_at_its_height() {
    let (store, code) = founded();
    store.take_emissions();
    schedule(&store, 10, Change::Set(entry(APP, code))).unwrap();
    let booked: Vec<_> = store
        .take_emissions()
        .into_iter()
        .map(|message| {
            let op: scheduler_role::Op = abi::decode(&message.payload).unwrap();
            (message.target, op)
        })
        .collect();
    let fold = scheduler_role::Op::Book {
        when: scheduler_role::When::Height(10),
        target: crate::PROGRAM.into(),
        payload: abi::encode(&Op::Fold),
        told: None,
    };
    assert_eq!(booked, [(MockHost::role(abi::role::SCHEDULER), fold)]);
}

fn told_awaits(store: &MockHost) -> Vec<awaits_role::Op> {
    let sent = store.take_emissions().into_iter();
    let told = sent.filter(|message| message.target == MockHost::role(abi::role::AWAITS));
    let read = told.map(|message| {
        assert!(message.reply, "awaits' refusal undoes no change");
        abi::decode(&message.payload).unwrap()
    });
    read.collect()
}

fn ends(store: &MockHost) -> Vec<(awaits_role::WorkWent, Option<String>)> {
    let told = told_awaits(store).into_iter();
    let ends = told.filter_map(|op| match op {
        awaits_role::Op::End { outcome, .. } => Some((outcome.went, outcome.link)),
        _ => None,
    });
    ends.collect()
}

#[test]
fn a_change_ends_its_schedulers_call_as_it_lands_is_refused_or_is_cancelled() {
    use awaits_role::WorkWent;
    let (store, code) = founded();
    let at = crate::address_of(crate::PROGRAM, APP);
    schedule(&store, 10, Change::Set(entry(APP, code))).unwrap();
    assert_eq!(ends(&store), []);
    tell(&store, 10, all_landed());
    assert_eq!(ends(&store), [(WorkWent::Done, at.clone())]);
    schedule(&store, 20, Change::Remove(APP.into())).unwrap();
    store.take_emissions();
    tell(&store, 20, refusing(APP, "it stays"));
    assert_eq!(ends(&store), [(WorkWent::Failed, at.clone())]);
    schedule(&store, 30, Change::Remove(APP.into())).unwrap();
    store.take_emissions();
    cancel(&store, 30, APP).unwrap();
    assert_eq!(ends(&store), [(WorkWent::Withdrawn, at)]);
}

#[test]
fn a_code_put_up_as_what_it_was_not_written_as_is_told_its_own_id() {
    let (store, blobs) = founded_with_blobs();
    let own = "acme/poll";
    let written = |programs: Vec<String>| {
        let stated = Stated {
            id: Some(own.into()),
            programs,
            ..Stated::default()
        };
        let code = module(requires::SECTION, &requires::write(&stated));
        readable(&store, &blobs, &code)
    };
    let said = |height, program: &str, code| {
        schedule(&store, height, Change::Set(entry(program, code))).unwrap();
        store.take_emissions();
        tell(&store, height, all_landed());
        let told = told_awaits(&store).into_iter();
        let mut said = told.filter_map(|op| match op {
            awaits_role::Op::End { outcome, .. } => Some(outcome.said),
            _ => None,
        });
        said.next().unwrap()
    };
    let (first, next) = (written(Vec::new()), written(vec!["boot".into()]));
    let refused = schedule(&store, 10, Change::Set(entry("poll", first))).unwrap_err();
    assert!(refused.message.contains("put it up as acme/poll"));
    let alone = Change::SetView(View {
        name: own.into(),
        view: first,
    });
    let refused = schedule(&store, 10, alone).unwrap_err();
    assert!(
        refused
            .message
            .contains("schedule it as a Set of acme/poll")
    );
    assert!(said(10, APP, first).contains("the code was written as acme/poll"));
    let upgraded = said(20, APP, next);
    assert_eq!(upgraded, "acme/app runs the new code since block 20");
    let under_its_own = said(30, own, first);
    assert_eq!(under_its_own, "acme/poll runs the new code since block 30");
}

#[test]
fn a_removal_that_landed_tells_awaits_what_stopped() {
    let (store, code) = founded();
    schedule(&store, 10, Change::Set(entry(APP, code))).unwrap();
    schedule(&store, 20, Change::Remove(APP.into())).unwrap();
    store.take_emissions();
    tell(&store, 10, all_landed());
    tell(&store, 20, refusing(APP, "it stays"));
    let stopped = awaits_role::Op::Stopped {
        program: APP.into(),
    };
    assert!(!told_awaits(&store).contains(&stopped));
    schedule(&store, 30, Change::Remove(APP.into())).unwrap();
    store.take_emissions();
    tell(&store, 30, all_landed());
    let told = told_awaits(&store).into_iter();
    assert_eq!(told.filter(|op| *op == stopped).count(), 1);
    let id = MessageId {
        program: crate::PROGRAM.into(),
        seq: 0,
    };
    let refused = Outcome::Rejected(Error::new(code::INVALID_INPUT, "awaits reads no such op"));
    Programs::reply(&store.exec(env(30, Origin::Root)), &id, &refused).unwrap();
}

#[test]
fn a_cancelled_change_is_never_listed() {
    let (store, code) = founded();
    schedule(&store, 10, Change::Set(entry(APP, code))).unwrap();
    let cancel = Op::Cancel {
        height: 10,
        program: APP.into(),
    };
    Programs::execute(&store.exec(super::authority(2)), cancel).unwrap();
    fold_to(&store, 10);
    assert!(landed(&store, 10).is_empty());
}

#[test]
fn a_vote_that_cancels_what_does_not_wait_is_refused_with_how_a_program_goes_off() {
    let (store, code) = founded();
    schedule(&store, 10, Change::Set(entry(APP, code))).unwrap();
    fold_to(&store, 10);
    let landed = store.refused(|| cancel(&store, 10, APP));
    assert_eq!(landed.code, code::WRONG_STATE);
    let never = store.refused(|| cancel(&store, 40, APP));
    assert_eq!(never.code, code::NOT_FOUND);
    for refused in [landed, never] {
        assert!(refused.message.contains("with a Remove"), "{refused:?}");
    }
}

#[test]
fn a_set_the_kernel_refused_reads_back_as_refused_with_its_reason_and_the_old_code() {
    let (store, code) = founded();
    let old = runs(&store, 1, "boot");
    schedule(&store, 10, Change::Set(entry("boot", code))).unwrap();
    schedule(&store, 10, Change::Set(entry(APP, code))).unwrap();
    tell(&store, 10, refusing("boot", "its init trapped"));
    assert_eq!(runs(&store, 10, "boot"), old, "the old code runs on");
    assert_eq!(runs(&store, 10, APP), Some(code));
    let [only] = landed(&store, 10).try_into().unwrap();
    assert_eq!(only.program, APP, "what never ran is not listed as landed");
    let [refused] = unlanded(&store, 10).try_into().unwrap();
    assert_eq!((refused.height, refused.program.as_str()), (10, "boot"));
    assert_eq!(refused.change, Change::Set(entry("boot", code)));
    assert_eq!(refused.stays, old);
    assert_eq!(refused.asked, Some(Asked { height: 1, time: 0 }));
    assert_eq!(refused.why, Why::Refused(no("its init trapped")));
    assert_eq!(runs(&store, 11, "boot"), old);
    schedule(&store, 20, Change::Set(entry("boot", code))).unwrap();
    tell(&store, 20, all_landed());
    assert_eq!(runs(&store, 20, "boot"), Some(code), "it is set again");
}

#[test]
fn a_roster_refused_whole_lands_nothing() {
    let (store, code) = founded();
    let old = runs(&store, 1, "boot");
    schedule(&store, 10, Change::Set(entry("boot", code))).unwrap();
    schedule(&store, 10, Change::Set(entry(APP, code))).unwrap();
    tell(&store, 10, Ask::Refused(no("the roster is malformed")));
    assert_eq!(
        (runs(&store, 10, "boot"), runs(&store, 10, APP)),
        (old, None)
    );
    assert!(landed(&store, 10).is_empty());
    let whys: Vec<Why> = unlanded(&store, 10)
        .into_iter()
        .map(|row| row.why)
        .collect();
    assert_eq!(
        whys,
        [(); 2].map(|()| Why::Refused(no("the roster is malformed")))
    );
}

#[test]
fn a_role_that_stayed_refuses_the_changes_that_would_move_it_and_no_others() {
    let (store, code) = founded();
    let before = roles(&store, 1);
    let scheduler = MockHost::role(abi::role::SCHEDULER);
    let runs_it = runs(&store, 1, &scheduler);
    schedule(&store, 10, publish(APP, code, &[abi::role::SCHEDULER])).unwrap();
    schedule(&store, 10, Change::Remove(scheduler.clone())).unwrap();
    schedule(&store, 10, publish("acme/eyes", code, &["eyes"])).unwrap();
    schedule(&store, 10, Change::Set(entry("boot", code))).unwrap();
    let does_not_answer = "acme/app does not answer";
    tell(&store, 10, stayed(abi::role::SCHEDULER, does_not_answer));
    let now = roles(&store, 10);
    assert_eq!(now.get(abi::role::SCHEDULER), Some(&scheduler));
    assert_eq!(now.get("eyes").map(String::as_str), Some("acme/eyes"));
    assert_eq!(now.iter().count(), before.iter().count() + 1);
    assert_eq!(runs(&store, 10, &scheduler), runs_it);
    assert_eq!(runs(&store, 10, APP), None);
    assert_eq!(runs(&store, 10, "boot"), Some(code));
    let ended: Vec<(String, Why)> = unlanded(&store, 10)
        .into_iter()
        .map(|row| (row.program, row.why))
        .collect();
    let why = Why::Refused(no(does_not_answer));
    assert_eq!(ended, [(scheduler, why.clone()), (APP.into(), why)]);
}

#[test]
fn a_program_that_gives_up_a_role_nobody_took_lands_and_still_fills_it() {
    let (store, code) = founded();
    let awaits = MockHost::role(abi::role::AWAITS);
    schedule(&store, 10, publish(APP, code, &[abi::role::AWAITS])).unwrap();
    schedule(&store, 10, publish(&awaits, code, &[])).unwrap();
    tell(&store, 10, stayed(abi::role::AWAITS, "it does not answer"));
    assert_eq!(roles(&store, 10).get(abi::role::AWAITS), Some(&awaits));
    assert_eq!(runs(&store, 10, &awaits), Some(code));
    let [only] = landed(&store, 10).try_into().unwrap();
    assert_eq!(only.change, publish(&awaits, code, &[abi::role::AWAITS]));
    let [refused] = unlanded(&store, 10).try_into().unwrap();
    assert_eq!(refused.program, APP);
}

#[test]
fn a_program_that_gives_up_a_role_fills_it_until_the_one_that_takes_it_lands() {
    let (store, code) = founded();
    let awaits = MockHost::role(abi::role::AWAITS);
    schedule(&store, 10, publish(APP, code, &[abi::role::AWAITS])).unwrap();
    schedule(&store, 10, publish(&awaits, code, &[])).unwrap();
    tell(&store, 10, waiting(APP));
    assert_eq!(roles(&store, 10).get(abi::role::AWAITS), Some(&awaits));
    assert_eq!(runs(&store, 10, &awaits), Some(code));
    assert_eq!(runs(&store, 10, APP), None);
    assert!(unlanded(&store, 10).is_empty(), "nothing was refused");
    tell(&store, 11, all_landed());
    let now = roles(&store, 11);
    assert_eq!(now.get(abi::role::AWAITS).map(String::as_str), Some(APP));
    assert_eq!(landed(&store, 11).len(), 2);
}

#[test]
fn what_rested_on_a_change_the_kernel_refused_at_the_same_height_falls_with_it() {
    let (store, code) = founded();
    schedule(&store, 10, Change::Set(entry("zeta/app", code))).unwrap();
    schedule(&store, 11, Change::SetHook("zeta/app".into())).unwrap();
    schedule(&store, 11, publish(APP, code, &[abi::role::AWAITS])).unwrap();
    schedule(
        &store,
        11,
        Change::Remove(MockHost::role(abi::role::AWAITS)),
    )
    .unwrap();
    tell(&store, 10, all_landed());
    tell(&store, 11, refusing(APP, "its init trapped"));
    let [removal, publish] = unlanded(&store, 11).try_into().unwrap();
    assert_eq!(publish.program, APP);
    assert_eq!(removal.program, MockHost::role(abi::role::AWAITS));
    assert!(matches!(removal.why, Why::Refused(_)), "{removal:?}");
    let landed: Vec<String> = landed(&store, 11)
        .into_iter()
        .map(|row| row.program)
        .collect();
    assert_eq!(
        landed,
        ["zeta/app", "zeta/app"],
        "the hook had what it acts on"
    );
}

#[test]
fn a_refused_rename_keeps_the_old_id_and_retires_nothing() {
    let (store, code) = founded();
    let rename = Change::Rename {
        from: "boot".into(),
        to: "o/boot".into(),
    };
    schedule(&store, 10, rename.clone()).unwrap();
    tell(&store, 10, refusing("boot", "identity refused"));
    assert_eq!(programs(&store, 10), ["boot"]);
    schedule(&store, 20, Change::Set(entry("boot", code))).unwrap();
    schedule(&store, 30, rename).unwrap();
    tell(&store, 30, all_landed());
    assert_eq!(programs(&store, 30), ["o/boot"]);
}

#[test]
fn a_change_waiting_on_one_the_kernel_refused_ends_with_it() {
    let (store, code) = founded();
    schedule(&store, 10, Change::Set(entry(APP, code))).unwrap();
    schedule(&store, 20, Change::SetHook(APP.into())).unwrap();
    schedule(&store, 20, Change::Set(entry("boot", code))).unwrap();
    tell(&store, 10, refusing(APP, "its init trapped"));
    let [hook, set] = unlanded(&store, 10).try_into().unwrap();
    assert_eq!(
        (set.height, set.why),
        (10, Why::Refused(no("its init trapped")))
    );
    assert_eq!((hook.height, hook.ended.height), (20, 10));
    assert!(matches!(hook.why, Why::Refused(_)), "{hook:?}");
    assert_eq!(scheduled_heights(&store), [20], "boot's Set still waits");
}

#[test]
fn a_cancel_and_the_votes_overruling_say_what_ended_a_change() {
    let (store, code) = founded();
    let own = Op::Own {
        program: "boot".into(),
        holder: Holder::Account(CAROL),
    };
    Programs::execute(&store.exec(authority(1)), own).unwrap();
    let carol = Env {
        sender: Some(::program::Principal::Account(CAROL)),
        ..env(1, Origin::Signed(vec![CAROL as u8; 32]))
    };
    let mine = |height| {
        let op = Op::ScheduleOver {
            scheduled: Scheduled {
                height,
                change: Change::Set(entry("boot", code)),
            },
            expected: None,
        };
        let op = over_what_runs(&store, &carol, op);
        Programs::execute(&store.exec(carol.clone()), op).unwrap();
    };
    mine(1 + NOTICE);
    let take_back = Op::Cancel {
        height: 1 + NOTICE,
        program: "boot".into(),
    };
    Programs::execute(&store.exec(carol.clone()), take_back).unwrap();
    mine(1 + NOTICE);
    schedule(&store, 5, Change::Set(entry("boot", code))).unwrap();
    let [overruled, cancelled] = unlanded(&store, 1).try_into().unwrap();
    assert_eq!(cancelled.why, Why::Cancelled { by: Some(CAROL) });
    assert_eq!((overruled.why, overruled.by), (Why::Overruled, Some(CAROL)));
    assert_eq!(scheduled_heights(&store), [5]);
    cancel(&store, 5, "boot").unwrap();
    mine(1 + NOTICE);
    mine(2 + NOTICE);
    schedule(&store, 2 + NOTICE, Change::Set(entry("boot", code))).unwrap();
    assert_eq!(scheduled_heights(&store), [2 + NOTICE], "over what runs");
}

#[test]
fn cancelling_one_half_of_a_role_swap_is_refused_and_leaves_both() {
    let (store, code) = founded();
    let scheduler = MockHost::role(abi::role::AWAITS);
    schedule(&store, 10, publish(APP, code, &[abi::role::AWAITS])).unwrap();
    schedule(&store, 11, Change::Remove(scheduler.clone())).unwrap();
    let refused = store.refused(|| cancel(&store, 10, APP).map(drop));
    assert!(refused.message.contains(&scheduler), "{refused:?}");
    assert_eq!(scheduled_heights(&store), [10, 11]);
    cancel(&store, 11, &scheduler).unwrap();
    cancel(&store, 10, APP).unwrap();
    assert!(scheduled_heights(&store).is_empty());
}

#[test]
fn an_earlier_change_that_would_undo_a_waiting_one_is_refused() {
    let (store, code) = founded();
    schedule(&store, 10, Change::Set(entry(APP, code))).unwrap();
    schedule(&store, 30, Change::SetHook(APP.into())).unwrap();
    let removal = store.refused(|| schedule(&store, 20, Change::Remove(APP.into())));
    assert_eq!(removal.code, code::NOT_FOUND);
    assert!(removal.message.contains("30"), "{removal:?}");
}

const LISTENER: &str = "acme/subscriptions";

pub(super) fn with_a_listener(env: Env) -> Env {
    Env {
        roles: MockHost::roles_with(subscriptions_trait::NAME, LISTENER),
        ..env
    }
}

fn told_apart(store: &MockHost) -> Vec<(String, Vec<u8>)> {
    let sent = store.take_emissions().into_iter();
    let apart = sent.filter(|message| message.target != MockHost::role(abi::role::AWAITS));
    let told = apart.map(|message| {
        assert_eq!(message.target, MockHost::role(abi::role::SCHEDULER));
        assert!(message.reply, "the scheduler's refusal undoes nothing");
        match abi::decode(&message.payload).unwrap() {
            scheduler_role::Op::Book {
                target, payload, ..
            } => (target, payload),
            other => panic!("{other:?}"),
        }
    });
    told.collect()
}

#[test]
fn a_name_answers_what_stands_under_it_at_a_height_and_what_still_waits() {
    const TOOL: &str = "acme/tool";
    let (store, code) = founded();
    schedule(&store, 10, Change::Set(entry(APP, code))).unwrap();
    let renames = Change::Rename {
        from: APP.into(),
        to: TOOL.into(),
    };
    schedule(&store, 20, renames).unwrap();
    let standing = |name: &str, at_height| {
        let names = vec!["boot".to_owned(), name.to_owned()];
        let asked = Query::Standing { names, at_height };
        let reply = Programs::query(&store.query(env(1, Origin::Root)), asked).unwrap();
        let Reply::Standing(standing) = reply else {
            panic!("{reply:?}");
        };
        let [boot, asked] = standing.try_into().unwrap();
        assert_eq!(boot.program.unwrap().program, "boot");
        assert!(boot.waits.is_empty());
        let waits: Vec<u64> = asked.waits.iter().map(|waits| waits.height).collect();
        let runs = asked.program.map(|entry| (entry.program, entry.code));
        (asked.names, runs, waits)
    };
    let owned =
        |names: &[&str]| -> Vec<String> { names.iter().map(|name| (*name).to_owned()).collect() };
    let nothing_yet = (owned(&[APP]), None, vec![10, 20]);
    assert_eq!(standing(APP, 1), nothing_yet);
    let runs = (owned(&[APP]), Some((APP.to_owned(), code)), vec![10, 20]);
    assert_eq!(standing(APP, 10), runs);
    let renamed = (
        owned(&[TOOL, APP]),
        Some((TOOL.to_owned(), code)),
        vec![10, 20],
    );
    assert_eq!(standing(APP, 20), renamed);
    assert_eq!(standing(TOOL, 20), renamed);
}

#[test]
#[allow(deprecated)]
fn a_program_that_scheduled_a_change_hears_how_it_ended() {
    let (store, code) = founded();
    let caller = authority(1).origin;
    let Origin::Program(caller) = caller else {
        panic!("the vote comes from a program");
    };
    let told = |blocks| Op::ScheduleTold {
        blocks,
        change: Change::Set(entry(APP, code)),
        expected: match blocks {
            9 => None,
            _ => Some(code),
        },
        told: b"ended:".to_vec(),
    };
    for blocks in [9, 19, 29] {
        let ctx = store.exec(authority(1));
        Programs::execute(&ctx, told(blocks)).unwrap();
        let height: u64 = abi::decode(&store.take_output()).unwrap();
        assert_eq!(height, 1 + blocks);
    }
    store.take_emissions();
    let heard = |unlanded: Option<Why>, height| {
        let [(target, payload)] = told_apart(&store).try_into().unwrap();
        assert_eq!(target, caller);
        let ended = ChangeEnded {
            height,
            program: APP.into(),
            unlanded,
        };
        assert_eq!(payload, [b"ended:".to_vec(), abi::encode(&ended)].concat());
    };
    tell(&store, 10, all_landed());
    heard(None, 10);
    tell(&store, 20, refusing(APP, "its code does not load"));
    heard(Some(Why::Refused(no("its code does not load"))), 20);
    let take_back = Op::Cancel {
        height: 30,
        program: APP.into(),
    };
    Programs::execute(&store.exec(authority(21)), take_back).unwrap();
    heard(Some(Why::Cancelled { by: None }), 30);
}

pub(super) fn announced(store: &MockHost) -> Vec<subscriptions_trait::Announced> {
    let told = told_apart(store).into_iter();
    let announced = told.filter(|(target, _)| target == LISTENER);
    let opened = |payload: &[u8]| Called::opened::<subscriptions_trait::Op, _>(payload);
    let read = announced.map(|(_, payload)| match opened(&payload) {
        Some(subscriptions_trait::Op::Announce { announced, .. }) => announced,
        other => panic!("{other:?}"),
    });
    read.collect()
}

fn ending(
    addresses: &[&str],
    ended: ChangeEnded,
    how: &str,
    by: Option<AccountNumber>,
) -> subscriptions_trait::Announced {
    let ChangeEnded {
        height, program, ..
    } = &ended;
    subscriptions_trait::Announced {
        addresses: addresses.iter().map(|at| (*at).to_owned()).collect(),
        kind: ENDED_KIND.into(),
        by,
        text: format!("{program}'s change for block {height} {how}"),
        settles: true,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(&ended),
    }
}

fn scheduling(addresses: &[&str], pending: &Pending) -> subscriptions_trait::Announced {
    let program = pending.change.program();
    subscriptions_trait::Announced {
        addresses: addresses.iter().map(|at| (*at).to_owned()).collect(),
        kind: SCHEDULED_KIND.into(),
        by: pending.by,
        text: format!(
            "{program}'s change for block {} was scheduled",
            pending.height
        ),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(pending),
    }
}

#[test]
fn a_change_is_announced_as_it_is_scheduled_at_each_name_it_moves() {
    let (store, _) = founded();
    let pending = Pending {
        height: 10,
        change: boot_becomes("o/boot"),
        by: None,
    };
    let op = Op::ScheduleOver {
        scheduled: Scheduled {
            height: pending.height,
            change: pending.change.clone(),
        },
        expected: None,
    };
    let op = over_what_runs(&store, &authority(1), op);
    Programs::execute(&store.exec(with_a_listener(authority(1))), op).unwrap();
    let both = ["programs/program/boot", "programs/program/o/boot"];
    assert_eq!(announced(&store), [scheduling(&both, &pending)]);
}

#[test]
fn every_end_of_a_change_is_announced_once_at_each_name_it_moves() {
    let (store, code) = founded();
    let told = |height, told: Ask| {
        let block = with_a_listener(env(height, Origin::Root).root());
        Programs::kernel(&store.exec(block), abi::kernel::Ask::Programs(told)).unwrap();
        announced(&store)
    };
    let ended = |height, unlanded| ChangeEnded {
        height,
        program: APP.into(),
        unlanded,
    };
    for (height, params) in [(10, 1), (20, 2)] {
        schedule(&store, height, set_with(APP, code, params)).unwrap();
    }
    let moves = Change::Rename {
        from: APP.into(),
        to: "o/moved".into(),
    };
    schedule(&store, 30, moves).unwrap();
    store.take_emissions();
    let at_app = "programs/program/acme/app";
    let waits = told(10, waiting(APP));
    assert_eq!(waits, [], "a change that is due and waits has not ended");
    let landed = ending(&[at_app], ended(10, None), "landed", None);
    assert_eq!(told(12, all_landed()), [landed]);
    let why = "its code does not load";
    let refused = ending(
        &[at_app],
        ended(20, Some(Why::Refused(no(why)))),
        "did not land: its code does not load",
        None,
    );
    assert_eq!(told(20, refusing(APP, why)), [refused]);
    let both = [at_app, "programs/program/o/moved"];
    let moved = ending(&both, ended(30, None), "landed", None);
    assert_eq!(told(30, all_landed()), [moved]);
    assert_eq!(told(31, all_landed()), [], "it is announced once");
}

#[test]
fn what_an_account_or_the_vote_did_to_a_change_is_announced_as_theirs() {
    let (store, code) = founded();
    let own = Op::Own {
        program: "boot".into(),
        holder: Holder::Account(CAROL),
    };
    Programs::execute(&store.exec(authority(1)), own).unwrap();
    let carol = with_a_listener(Env {
        sender: Some(::program::Principal::Account(CAROL)),
        ..env(1, Origin::Signed(vec![CAROL as u8; 32]))
    });
    let change = Change::Set(entry("boot", code));
    let height = 1 + NOTICE;
    let mine = || {
        let op = Op::ScheduleOver {
            scheduled: Scheduled {
                height,
                change: change.clone(),
            },
            expected: None,
        };
        let op = over_what_runs(&store, &carol, op);
        Programs::execute(&store.exec(carol.clone()), op).unwrap();
    };
    let ended = |unlanded| ChangeEnded {
        height,
        program: "boot".into(),
        unlanded: Some(unlanded),
    };
    let at = ["programs/program/boot"];
    let waits = |height, by| {
        let change = change.clone();
        scheduling(&at, &Pending { height, change, by })
    };
    mine();
    assert_eq!(announced(&store), [waits(height, Some(CAROL))]);
    let take_back = Op::Cancel {
        height,
        program: "boot".into(),
    };
    Programs::execute(&store.exec(carol.clone()), take_back).unwrap();
    let by = Some(CAROL);
    let cancelled = ending(&at, ended(Why::Cancelled { by }), "was cancelled", by);
    assert_eq!(announced(&store), [cancelled]);
    mine();
    store.take_emissions();
    let votes = Op::ScheduleOver {
        scheduled: Scheduled {
            height: 5,
            change: change.clone(),
        },
        expected: None,
    };
    let votes = over_what_runs(&store, &authority(1), votes);
    Programs::execute(&store.exec(with_a_listener(authority(1))), votes).unwrap();
    let how = "was overruled by the people who approve changes here";
    let overruled = ending(&at, ended(Why::Overruled), how, None);
    assert_eq!(announced(&store), [overruled, waits(5, None)]);
}

#[test]
fn a_wait_ends_at_the_address_of_a_name_and_at_no_other() {
    let (store, _) = founded();
    let end = |path: &[&str]| {
        let asked = Query::LinkEnds(LinkEnds {
            paths: vec![path.iter().map(|part| (*part).to_owned()).collect()],
            page: PageRequest::default(),
        });
        let answer = Programs::query(&store.query(authority(9)), asked).unwrap();
        let Reply::LinkEnds(mut page) = answer else {
            panic!("what ends a wait at {path:?}");
        };
        page.items.remove(0).1.map(|end| end.read().unwrap())
    };
    let names: [&[&str]; 3] = [
        &["program", "boot"],
        &["program", "o", "boot"],
        &["program", "acme", "not-up-yet"],
    ];
    for path in names {
        assert_eq!(end(path), Some(WaitEnd::Comes), "{path:?}");
    }
    let never: [&[&str]; 4] = [&[], &["program"], &["boot"], &["program", "No Name"]];
    for path in never {
        assert_eq!(end(path), None, "{path:?}");
    }
}

#[test]
fn a_network_with_no_scheduler_takes_a_set() {
    let (store, code) = founded();
    let without = |env: Env| Env {
        roles: MockHost::roles()
            .iter()
            .filter(|(role, _)| *role != abi::role::SCHEDULER)
            .map(|(role, program)| (role.to_owned(), program.clone()))
            .collect(),
        ..env
    };
    let op = Op::ScheduleOver {
        scheduled: Scheduled {
            height: 10,
            change: Change::Set(entry(APP, code)),
        },
        expected: None,
    };
    Programs::execute(&store.exec(without(authority(1))), op).unwrap();
    assert!(
        store.take_emissions().is_empty(),
        "it sends no other program anything"
    );
    tell(&store, 10, all_landed());
    assert_eq!(landed(&store, 10).len(), 1);
}

#[test]
fn only_the_kernel_says_what_landed_and_new_code_takes_in_a_height_it_never_scheduled() {
    let (store, _) = founded();
    let ask = || abi::kernel::Ask::Programs(all_landed());
    let forged = store.refused(|| Programs::kernel(&store.exec(authority(5)), ask()));
    assert_eq!(forged.code, code::UNAUTHORIZED);
    tell(&store, 50, all_landed());
    tell(&store, 50, all_landed());
    assert!(landed(&store, 50).is_empty() && unlanded(&store, 50).is_empty());
}

#[test]
fn a_change_the_kernel_has_wait_is_to_come_until_it_says_what_it_did() {
    let (store, code) = founded();
    let old = runs(&store, 1, "boot");
    schedule(&store, 10, Change::Set(entry("boot", code))).unwrap();
    schedule(&store, 10, Change::Set(entry(APP, code))).unwrap();
    tell(&store, 10, waiting("boot"));
    assert_eq!(runs(&store, 10, "boot"), old, "the old code runs on");
    assert_eq!(runs(&store, 10, APP), Some(code));
    assert_eq!(landed(&store, 10).len(), 1);
    assert!(unlanded(&store, 10).is_empty());
    assert_eq!(to_come(&store, 10), [(10, "boot".to_owned())]);
    assert_eq!(wanted(&store, 11, "boot"), Some(code));
    fold_to(&store, 11);
    assert_eq!(runs(&store, 11, "boot"), old, "an op does not land it");
    tell(&store, 12, waiting("boot"));
    assert_eq!(runs(&store, 12, "boot"), old);
    tell_at(&store, 13, 5_000, all_landed());
    assert_eq!(runs(&store, 13, "boot"), Some(code));
    let set = landed(&store, 13)
        .into_iter()
        .find(|row| row.program == "boot")
        .unwrap();
    assert_eq!((set.height, set.time, set.before), (10, 5_000, old));
    assert!(to_come(&store, 13).is_empty());
}

#[test]
fn a_change_that_waits_can_still_be_refused_or_taken_back() {
    let (store, code) = founded();
    let old = runs(&store, 1, "boot");
    schedule(&store, 10, Change::Set(entry("boot", code))).unwrap();
    schedule(&store, 10, Change::Set(entry(APP, code))).unwrap();
    let both = Ask::Landed {
        refused: Vec::new(),
        roles: Vec::new(),
        waits: vec!["boot".into(), APP.into()],
    };
    tell(&store, 10, both);
    let take_back = Op::Cancel {
        height: 10,
        program: APP.into(),
    };
    Programs::execute(&store.exec(authority(11)), take_back).unwrap();
    tell(&store, 12, refusing("boot", "its code does not load"));
    let [set, cancelled] = unlanded(&store, 12).try_into().unwrap();
    assert_eq!(
        (cancelled.program.as_str(), cancelled.ended.height),
        (APP, 11)
    );
    assert_eq!(cancelled.why, Why::Cancelled { by: None });
    assert_eq!((set.height, set.ended.height), (10, 12));
    assert_eq!(set.why, Why::Refused(no("its code does not load")));
    assert_eq!(runs(&store, 12, "boot"), old);
    assert!(landed(&store, 12).is_empty() && to_come(&store, 12).is_empty());
}

#[test]
fn what_rests_on_a_change_that_waits_waits_with_it() {
    let (store, code) = founded();
    let awaits = MockHost::role(abi::role::AWAITS);
    let runs_it = runs(&store, 1, &awaits);
    schedule(&store, 10, publish(APP, code, &[abi::role::AWAITS])).unwrap();
    schedule(&store, 10, Change::Remove(awaits.clone())).unwrap();
    schedule(&store, 11, Change::SetHook(APP.into())).unwrap();
    let app_waits = || Ask::Landed {
        refused: Vec::new(),
        roles: Vec::new(),
        waits: vec![APP.into(), awaits.clone()],
    };
    tell(&store, 10, app_waits());
    tell(&store, 11, app_waits());
    assert_eq!(roles(&store, 11).get(abi::role::AWAITS), Some(&awaits));
    assert_eq!(runs(&store, 11, &awaits), runs_it);
    assert!(landed(&store, 11).is_empty() && unlanded(&store, 11).is_empty());
    assert_eq!(to_come(&store, 11).len(), 3);
    tell(&store, 12, all_landed());
    assert_eq!(landed(&store, 12).len(), 2);
    let now = roles(&store, 12);
    assert_eq!(now.get(abi::role::AWAITS).map(String::as_str), Some(APP));
    assert_eq!(runs(&store, 12, &awaits), None);
    tell(&store, 13, all_landed());
    assert_eq!(landed(&store, 13).len(), 3, "the hook came behind it");
}

pub(super) fn founded_told() -> (MockHost, BlobId) {
    let (store, code) = founded();
    super::since::upgrading(&store, abi::version::Version::Told as u64);
    (store, code)
}

fn set_after(store: &MockHost, name: &str, code: BlobId, after: &[&str]) {
    let set = Op::ScheduleAfter {
        scheduled: Scheduled {
            height: 10,
            change: Change::Set(entry(name, code)),
        },
        expected: runs(store, 1, name),
        after: after.iter().map(|name| (*name).to_owned()).collect(),
    };
    Programs::execute(&store.exec(authority(1)), set).unwrap();
}

pub(super) fn needs(store: &MockHost, height: u64) -> Vec<(String, Vec<String>)> {
    let asked = Query::Needs {
        page: PageRequest::first(20),
    };
    match Programs::query(&store.query(env(height, Origin::Root)), asked).unwrap() {
        Reply::Needs(page) => page
            .items
            .into_iter()
            .map(|needs| (needs.program, needs.after))
            .collect(),
        other => panic!("{other:?}"),
    }
}

fn before(store: &MockHost) -> Vec<Before> {
    let asked = Query::Before {
        names: vec![APP.into(), RENAMED_APP.into()],
    };
    match Programs::query(&store.query(env(90, Origin::Root)), asked).unwrap() {
        Reply::Before(before) => before.into_iter().flatten().collect(),
        other => panic!("{other:?}"),
    }
}

fn lands(store: &MockHost, height: u64, change: Change) {
    let env = authority(height - 1);
    let op = Op::ScheduleOver {
        scheduled: Scheduled { height, change },
        expected: None,
    };
    let op = over_what_runs(store, &env, op);
    Programs::execute(&store.exec(env), op).unwrap();
    tell_at(store, height, height * 100, all_landed());
}

fn came_before(program: &str, code: BlobId, height: u64, undone: bool) -> Before {
    Before {
        program: program.into(),
        code,
        height,
        time: height * 100,
        undone,
    }
}

fn with_other_params(code: BlobId) -> Change {
    let params = b"other params".to_vec();
    Change::Set(Entry {
        params,
        ..entry(APP, code)
    })
}

#[test]
fn the_code_a_change_replaced_is_kept_and_going_back_to_it_marks_the_one_it_took_back() {
    let (store, blobs) = founded_with_blobs();
    let [first, second, third] =
        [b"first", b"other", b"third"].map(|code| readable(&store, &blobs, code));
    lands(&store, 10, Change::Set(entry(APP, first)));
    assert!(
        before(&store).is_empty(),
        "a program added replaced nothing"
    );

    lands(&store, 20, Change::Set(entry(APP, second)));
    assert_eq!(before(&store), [came_before(APP, first, 20, false)]);

    lands(&store, 30, Change::Set(entry(APP, first)));
    assert_eq!(before(&store), [came_before(APP, second, 30, true)]);

    lands(&store, 40, Change::Set(entry(APP, third)));
    assert_eq!(before(&store), [came_before(APP, first, 40, false)]);
}

#[test]
fn only_a_change_of_params_ends_what_ran_before_where_the_code_stays() {
    let (store, blobs) = founded_with_blobs();
    let [first, second] = [b"first", b"other"].map(|code| readable(&store, &blobs, code));
    lands(&store, 10, Change::Set(entry(APP, first)));
    lands(&store, 20, Change::Set(entry(APP, second)));
    lands(&store, 30, Change::Set(entry(APP, second)));
    assert_eq!(before(&store), [came_before(APP, first, 20, false)]);
    lands(&store, 40, with_other_params(second));
    assert!(before(&store).is_empty());
}

#[test]
fn code_that_came_with_other_params_is_not_taken_back() {
    let (store, blobs) = founded_with_blobs();
    let [first, second] = [b"first", b"other"].map(|code| readable(&store, &blobs, code));
    lands(&store, 10, Change::Set(entry(APP, first)));
    lands(&store, 20, with_other_params(second));
    assert!(before(&store).is_empty());
}

#[test]
fn code_that_came_with_a_role_is_not_taken_back() {
    let (store, blobs) = founded_with_blobs();
    let [first, second, third] =
        [b"first", b"other", b"third"].map(|code| readable(&store, &blobs, code));
    lands(&store, 10, Change::Set(entry(APP, first)));
    lands(&store, 20, publish(APP, second, &["eyes"]));
    assert!(before(&store).is_empty());
    lands(&store, 30, publish(APP, third, &["eyes"]));
    assert_eq!(before(&store), [came_before(APP, second, 30, false)]);
}

#[test]
fn what_ran_before_ends_with_a_rename_and_with_its_program() {
    let (store, blobs) = founded_with_blobs();
    let [first, second] = [b"first", b"other"].map(|code| readable(&store, &blobs, code));
    let rename = Change::Rename {
        from: APP.into(),
        to: RENAMED_APP.into(),
    };
    lands(&store, 10, Change::Set(entry(APP, first)));
    lands(&store, 20, Change::Set(entry(APP, second)));
    lands(&store, 30, rename);
    assert!(before(&store).is_empty());

    lands(&store, 40, Change::Set(entry(RENAMED_APP, first)));
    assert_eq!(
        before(&store),
        [came_before(RENAMED_APP, second, 40, false)]
    );
    lands(&store, 50, Change::Remove(RENAMED_APP.into()));
    assert!(before(&store).is_empty());
}

#[test]
fn a_name_a_rename_gives_has_nothing_before_even_where_new_code_lands_with_it() {
    let (store, blobs) = founded_with_blobs();
    let [first, second] = [b"first", b"other"].map(|code| readable(&store, &blobs, code));
    let rename = Change::Rename {
        from: APP.into(),
        to: RENAMED_APP.into(),
    };
    lands(&store, 10, Change::Set(entry(APP, first)));
    schedule(&store, 20, rename).unwrap();
    schedule(&store, 20, Change::Set(entry(RENAMED_APP, second))).unwrap();
    tell(&store, 20, all_landed());
    assert_eq!(runs(&store, 20, RENAMED_APP), Some(second));
    assert!(before(&store).is_empty());
}

/// When the code each of `names` runs came, and by whom.
fn brought<const N: usize>(store: &MockHost, names: [&str; N]) -> [Option<(u64, Maker)>; N] {
    let asked = Query::Names {
        names: names.map(str::to_owned).to_vec(),
        at_height: None,
    };
    let reply = Programs::query(&store.query(env(900, Origin::Root)), asked).unwrap();
    let Reply::Names(told) = reply else {
        panic!("{reply:?}");
    };
    let told = told.iter().map(|name| {
        let brought = name.read().unwrap().brought.0?;
        assert_eq!(brought.time, brought.height * 100);
        Some((brought.height, brought.by))
    });
    told.collect::<Vec<_>>().try_into().unwrap()
}

type Maker = Option<AccountNumber>;

#[test]
fn a_name_says_which_change_brought_the_code_it_runs_and_who_made_it() {
    let (store, blobs) = founded_with_blobs();
    let [first, second] = [b"first", b"other"].map(|code| readable(&store, &blobs, code));
    let carol = Env {
        sender: Some(::program::Principal::Account(CAROL)),
        ..env(1, Origin::Signed(vec![CAROL as u8; 32]))
    };
    let height = 1 + NOTICE;
    let set = Op::ScheduleOver {
        scheduled: Scheduled {
            height,
            change: Change::Set(entry(APP, first)),
        },
        expected: None,
    };
    Programs::execute(&store.exec(carol), set).unwrap();
    assert_eq!(brought(&store, [APP, "boot"]), [None, None]);
    tell_at(&store, height, height * 100, all_landed());
    let carols = Some((height, Some(CAROL)));
    assert_eq!(brought(&store, [APP, "boot"]), [carols, None]);

    lands(&store, 100, with_other_params(first));
    assert_eq!(brought(&store, [APP]), [carols], "it brought no code");
    let rename = Change::Rename {
        from: APP.into(),
        to: RENAMED_APP.into(),
    };
    lands(&store, 200, rename);
    assert_eq!(brought(&store, [RENAMED_APP]), [carols]);

    lands(&store, 300, Change::Set(entry(RENAMED_APP, second)));
    assert_eq!(brought(&store, [RENAMED_APP]), [Some((300, None))]);
    lands(&store, 400, Change::Remove(RENAMED_APP.into()));
    assert_eq!(brought(&store, [RENAMED_APP]), [None]);
}

#[test]
fn a_change_from_before_that_was_kept_is_found_by_the_code_it_replaced() {
    let (store, blobs) = founded_with_blobs();
    let [first, second] = [b"first", b"other"].map(|code| readable(&store, &blobs, code));
    lands(&store, 10, Change::Set(entry(APP, first)));
    lands(&store, 20, Change::Set(entry("acme/other", first)));
    lands(&store, 30, Change::Set(entry(APP, second)));
    let ctx = store.exec(env(31, Origin::Root));
    for name in [APP, "acme/other"] {
        crate::ran::BROUGHT.remove(&ctx, &name.to_owned());
    }
    assert_eq!(
        brought(&store, [APP, "acme/other"]),
        [Some((30, None)), None]
    );
}

#[test]
fn what_ran_before_changes_taken_in_at_once_is_what_ran_before_them_all() {
    let (store, blobs) = founded_with_blobs();
    let [first, second, third] =
        [b"first", b"other", b"third"].map(|code| readable(&store, &blobs, code));
    lands(&store, 10, Change::Set(entry(APP, first)));
    schedule(&store, 20, Change::Set(entry(APP, second))).unwrap();
    schedule(&store, 30, Change::Set(entry(APP, third))).unwrap();
    fold_to(&store, 30);
    assert_eq!(runs(&store, 30, APP), Some(third));
    let [kept] = before(&store).try_into().unwrap();
    assert_eq!((kept.code, kept.height, kept.undone), (first, 30, false));
}

#[test]
fn a_change_from_code_nobody_can_read_any_more_has_no_way_back() {
    let (store, blobs) = founded_with_blobs();
    let [first, second] = [b"first", b"other"].map(|code| readable(&store, &blobs, code));
    lands(&store, 10, Change::Set(entry(APP, first)));
    store.borrow_mut().blobs.remove(&first);
    lands(&store, 20, Change::Set(entry(APP, second)));
    assert!(before(&store).is_empty());
}

pub(super) const READER: &str = "acme/reader";

#[test]
fn a_change_lands_in_a_block_after_the_ones_it_needs() {
    let (store, code) = founded_told();
    set_after(&store, READER, code, &[APP]);
    set_after(&store, APP, code, &["boot"]);
    schedule(&store, 10, Change::Set(entry("boot", code))).unwrap();
    assert_eq!(needs(&store, 1).len(), 2);
    assert_eq!(wanted(&store, 10, "boot"), Some(code));
    assert_eq!(wanted(&store, 10, APP), None);
    tell(&store, 10, waiting("boot"));
    assert_eq!(
        wanted(&store, 11, APP),
        None,
        "it waits as long as boot does"
    );
    tell(&store, 11, all_landed());
    assert_eq!(landed(&store, 11).len(), 1);
    assert_eq!(next_landing(&store, 12), Some(12), "its turn came");
    assert_eq!(wanted(&store, 12, APP), Some(code));
    assert_eq!(wanted(&store, 12, READER), None);
    tell(&store, 12, all_landed());
    assert_eq!(wanted(&store, 13, READER), Some(code));
    tell(&store, 13, all_landed());
    assert_eq!(landed(&store, 13).len(), 3);
    assert!(needs(&store, 13).is_empty() && unlanded(&store, 13).is_empty());
}

#[test]
fn a_change_ends_with_the_one_it_needs_and_what_needs_nothing_lands() {
    let (store, code) = founded_told();
    set_after(&store, READER, code, &[APP]);
    set_after(&store, APP, code, &["boot"]);
    set_after(&store, "acme/alone", code, &[]);
    schedule(&store, 10, Change::Set(entry("boot", code))).unwrap();
    tell(&store, 10, all_landed());
    tell(&store, 11, refusing("boot", "its code does not load"));
    let ended: Vec<_> = unlanded(&store, 11)
        .into_iter()
        .map(|row| (row.program, row.why))
        .collect();
    let after = |name: &str| {
        let why = format!("it needs the change of {name}, which did not land");
        Why::Refused(::program::kernel::refusal_from(::program::wrong_state(why)))
    };
    assert_eq!(
        ended
            .into_iter()
            .collect::<std::collections::BTreeMap<_, _>>(),
        [
            (
                "boot".to_owned(),
                Why::Refused(no("its code does not load"))
            ),
            (APP.to_owned(), after("boot")),
            (READER.to_owned(), after(APP)),
        ]
        .into()
    );
    let [alone] = landed(&store, 11).try_into().unwrap();
    assert_eq!(alone.program, "acme/alone");
    assert!(needs(&store, 11).is_empty() && to_come(&store, 11).is_empty());
}

#[test]
fn a_change_whose_need_was_taken_back_ends_at_its_height() {
    let (store, code) = founded_told();
    set_after(&store, APP, code, &["boot"]);
    schedule(&store, 10, Change::Set(entry("boot", code))).unwrap();
    let take_back = Op::Cancel {
        height: 10,
        program: "boot".into(),
    };
    Programs::execute(&store.exec(authority(2)), take_back).unwrap();
    assert_eq!(wanted(&store, 10, APP), None);
    store.take_emissions();
    tell(&store, 10, all_landed());
    let failed = awaits_role::WorkWent::Failed;
    let at = crate::address_of(crate::PROGRAM, APP);
    assert_eq!(ends(&store), [(failed, at)]);
    assert!(landed(&store, 10).is_empty() && to_come(&store, 10).is_empty());
    assert_eq!(unlanded(&store, 10).len(), 2);
}

#[test]
fn what_comes_free_as_another_change_ends_is_told_too() {
    const NEEDED: &str = "acme/needed";
    let (store, code) = founded_told();
    set_after(&store, "boot", code, &[NEEDED]);
    schedule(&store, 10, Change::Set(entry(NEEDED, code))).unwrap();
    schedule(&store, 12, Change::Remove("boot".into())).unwrap();
    for height in [10, 11, 12] {
        tell(&store, height, waiting(NEEDED));
    }
    assert_eq!(next_landing(&store, 13), None, "all of it waits");
    let take_back = Op::Cancel {
        height: 10,
        program: NEEDED.into(),
    };
    Programs::execute(&store.exec(authority(15)), take_back).unwrap();
    tell(&store, 16, all_landed());
    assert_eq!(to_come(&store, 16), [(12, "boot".to_owned())]);
    assert_eq!(next_landing(&store, 17), Some(17), "the removal is free");
    tell(&store, 17, all_landed());
    assert_eq!(runs(&store, 17, "boot"), None);
    assert!(to_come(&store, 17).is_empty());
}

#[test]
fn a_change_whose_need_runs_already_or_never_waited_lands_at_its_height() {
    let (store, code) = founded_told();
    set_after(&store, APP, code, &["boot", "acme/unknown"]);
    assert_eq!(wanted(&store, 10, APP), Some(code));
    tell(&store, 10, all_landed());
    assert_eq!(runs(&store, 10, APP), Some(code));
}

#[test]
fn changes_that_need_each_other_take_one_turn_after_what_both_need() {
    let (store, code) = founded_told();
    set_after(&store, APP, code, &[READER]);
    set_after(&store, READER, code, &[APP, "boot"]);
    schedule(&store, 10, Change::Set(entry("boot", code))).unwrap();
    assert_eq!(wanted(&store, 10, APP), None);
    assert_eq!(wanted(&store, 10, READER), None);
    tell(&store, 10, all_landed());
    assert_eq!(wanted(&store, 11, APP), Some(code));
    assert_eq!(wanted(&store, 11, READER), Some(code));
}

#[test]
fn a_program_takes_a_role_in_one_block_with_the_one_it_needs_that_gives_it_up() {
    let (store, code) = founded_told();
    let awaits = MockHost::role(abi::role::AWAITS);
    let take = Op::ScheduleAfter {
        scheduled: Scheduled {
            height: 10,
            change: publish(APP, code, &[abi::role::AWAITS]),
        },
        expected: None,
        after: vec![awaits.clone()],
    };
    Programs::execute(&store.exec(authority(1)), take).unwrap();
    schedule(&store, 10, Change::Remove(awaits)).unwrap();
    assert_eq!(wanted(&store, 10, APP), Some(code));
    tell(&store, 10, all_landed());
    assert_eq!(landed(&store, 10).len(), 2);
}

#[test]
fn a_change_never_lands_after_itself() {
    let (store, code) = founded();
    let set = Op::ScheduleAfter {
        scheduled: Scheduled {
            height: 10,
            change: Change::Set(entry(APP, code)),
        },
        expected: None,
        after: vec![APP.to_owned()],
    };
    let refused = Programs::execute(&store.exec(authority(1)), set).unwrap_err();
    assert_eq!(refused.message, format!("{APP} cannot land after itself"));
}

fn step(store: &MockHost, name: &str, code: BlobId, after: &[&str]) -> Step {
    Step {
        change: Change::Set(entry(name, code)),
        expected: runs(store, 1, name),
        after: after.iter().map(|name| (*name).to_owned()).collect(),
    }
}

fn set_together(store: &MockHost, changes: Vec<Step>) -> Result<Vec<String>, Error> {
    let set = Op::ScheduleTogether { blocks: 9, changes };
    Programs::execute(&store.exec(authority(1)), set)?;
    Ok(abi::decode(&store.borrow().output).unwrap())
}

#[test]
fn several_changes_go_in_one_op_in_the_order_they_need() {
    let (store, code) = founded_told();
    let changes = vec![
        step(&store, READER, code, &[APP]),
        step(&store, APP, code, &["boot"]),
        step(&store, "boot", code, &[]),
    ];
    assert_eq!(set_together(&store, changes).unwrap(), Vec::<String>::new());
    assert_eq!(wanted(&store, 10, "boot"), Some(code));
    assert_eq!(wanted(&store, 10, APP), None);
    tell(&store, 10, all_landed());
    assert_eq!(wanted(&store, 11, APP), Some(code));
    tell(&store, 11, all_landed());
    tell(&store, 12, all_landed());
    assert_eq!(landed(&store, 12).len(), 3);
}

#[test]
fn a_change_whose_program_moved_is_left_out_with_what_needs_it_and_the_rest_goes() {
    let (store, code) = founded_told();
    let moved = Step {
        expected: Some(code),
        ..step(&store, "boot", code, &[])
    };
    let changes = vec![
        step(&store, READER, code, &[APP]),
        moved,
        step(&store, APP, code, &["boot"]),
        step(&store, "acme/alone", code, &[]),
    ];
    let left_out = set_together(&store, changes).unwrap();
    assert_eq!(left_out, [APP, READER, "boot"]);
    assert_eq!(to_come(&store, 1), [(10, "acme/alone".to_owned())]);
    let why: std::collections::BTreeMap<_, _> = unlanded(&store, 1)
        .into_iter()
        .map(|row| (row.program, row.why))
        .collect();
    let after = |name: &str| {
        let why = format!("it needs the change of {name}, which was left out");
        Why::Refused(::program::kernel::refusal_from(::program::wrong_state(why)))
    };
    assert_eq!((&why[APP], &why[READER]), (&after("boot"), &after(APP)));
    assert!(matches!(&why["boot"], Why::Refused(why) if why.sentence.contains("not the expected")));
}

#[test]
fn a_change_somebody_made_meanwhile_is_done_and_what_needs_it_goes() {
    let (store, code) = founded_told();
    let boot = step(&store, "boot", code, &[]);
    let reader = step(&store, READER, code, &["boot"]);
    schedule(&store, 10, boot.change.clone()).unwrap();
    tell(&store, 10, all_landed());
    let set = |boot: Step| {
        let changes = vec![boot, reader.clone()];
        let set = Op::ScheduleTogether { blocks: 9, changes };
        Programs::execute(&store.exec(authority(11)), set).unwrap();
        abi::decode::<Vec<String>>(&store.borrow().output).unwrap()
    };
    let with_other_params = Step {
        change: set_with("boot", code, 1),
        ..boot.clone()
    };
    assert_eq!(set(with_other_params), [READER, "boot"]);
    assert_eq!(set(boot), Vec::<String>::new());
    assert_eq!(to_come(&store, 11), [(20, READER.to_owned())]);
}

#[test]
fn one_left_out_is_no_end_of_the_change_that_waits_for_the_same_block() {
    let (store, code) = founded_told();
    schedule(&store, 10, Change::Set(entry("boot", code))).unwrap();
    store.take_emissions();
    let moved = Step {
        change: set_with("boot", code, 1),
        expected: None,
        after: Vec::new(),
    };
    let set = Op::ScheduleTogether {
        blocks: 9,
        changes: vec![moved],
    };
    let vote = with_a_listener(authority(1));
    Programs::execute(&store.exec(vote), set).unwrap();
    let left_out: Vec<String> = abi::decode(&store.borrow().output).unwrap();
    assert_eq!(left_out, ["boot"]);
    assert_eq!(unlanded(&store, 1).len(), 1);
    assert_eq!(to_come(&store, 1), [(10, "boot".to_owned())]);
    assert_eq!(announced(&store), []);
}

#[test]
fn an_account_schedules_no_several_changes_in_one_op() {
    let (store, code) = founded_told();
    let own = Op::Own {
        program: "boot".into(),
        holder: Holder::Account(CAROL),
    };
    Programs::execute(&store.exec(authority(1)), own).unwrap();
    let carol = with_a_listener(Env {
        sender: Some(::program::Principal::Account(CAROL)),
        ..env(1, Origin::Signed(vec![CAROL as u8; 32]))
    });
    let changes = vec![
        step(&store, "boot", code, &[]),
        step(&store, APP, code, &[]),
    ];
    let set = Op::ScheduleTogether {
        blocks: NOTICE,
        changes,
    };
    let refused = store.refused(|| Programs::execute(&store.exec(carol), set));
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(to_come(&store, 1).is_empty() && unlanded(&store, 1).is_empty());
}

#[test]
fn one_op_changes_a_program_once_and_none_after_itself() {
    let (store, code) = founded_told();
    let twice = vec![step(&store, APP, code, &[]), step(&store, APP, code, &[])];
    let refused = set_together(&store, twice).unwrap_err();
    assert_eq!(refused.message, format!("{APP} is changed twice in one op"));
    let itself = vec![step(&store, APP, code, &[APP])];
    let refused = set_together(&store, itself).unwrap_err();
    assert_eq!(refused.message, format!("{APP} cannot land after itself"));
    assert!(to_come(&store, 1).is_empty() && unlanded(&store, 1).is_empty());
}

fn boot_becomes(to: &str) -> Change {
    Change::Rename {
        from: "boot".into(),
        to: to.into(),
    }
}

pub(super) fn kernel_reads(
    store: &MockHost,
    height: u64,
    read: abi::kernel::programs::Read,
) -> abi::kernel::programs::Reply {
    let read = abi::kernel::Read::Programs(read);
    let reply = Programs::kernel_read(&store.query(env(height, Origin::Root)), read).unwrap();
    abi::decode(&reply).unwrap()
}

pub(super) fn next_landing(store: &MockHost, from: u64) -> Option<u64> {
    match kernel_reads(store, from, abi::kernel::programs::Read::Lands(from)) {
        abi::kernel::programs::Reply::Lands(lands) => lands,
        other => panic!("{other:?}"),
    }
}

fn hooks_told(store: &MockHost, height: u64) -> Vec<String> {
    match kernel_reads(store, height, abi::kernel::programs::Read::Hooks(height)) {
        abi::kernel::programs::Reply::Hooks(hooks) => hooks,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_programs_changes_land_one_after_another_each_over_the_one_before() {
    let (store, blobs) = super::founded_with_blobs();
    let [first, second] = [b"first", b"other"].map(|body| super::readable(&store, &blobs, body));
    schedule(&store, 10, Change::Set(entry("boot", first))).unwrap();
    schedule(&store, 12, Change::Set(entry("boot", second))).unwrap();
    schedule(&store, 14, boot_becomes("o/boot")).unwrap();
    tell(&store, 10, waiting("boot"));
    assert_eq!(next_landing(&store, 11), Some(12), "it knows what it told");
    tell(&store, 12, waiting("boot"));
    assert_eq!(wanted(&store, 13, "boot"), Some(first), "its turn first");
    let still = [10, 12, 14].map(|height| (height, "boot".to_owned()));
    assert_eq!(to_come(&store, 12), still);
    tell(&store, 13, all_landed());
    assert_eq!(runs(&store, 13, "boot"), Some(first));
    assert_eq!(next_landing(&store, 14), Some(14), "the next one's turn");
    assert_eq!(wanted(&store, 14, "boot"), Some(second));
    tell(&store, 14, waiting("boot"));
    assert_eq!(programs(&store, 14), ["boot"], "the rename comes behind it");
    tell(&store, 15, all_landed());
    assert_eq!(runs(&store, 15, "boot"), Some(second));
    assert_eq!(wanted(&store, 16, "o/boot"), Some(second));
    tell(&store, 16, all_landed());
    assert_eq!(programs(&store, 16), ["o/boot"]);
    assert_eq!(landed(&store, 16).len(), 3);
    assert!(to_come(&store, 16).is_empty() && unlanded(&store, 16).is_empty());
    assert_eq!(next_landing(&store, 17), None);
}

pub(super) fn roles_wanted(store: &MockHost, height: u64) -> ::program::Roles {
    match kernel_reads(store, height, abi::kernel::programs::Read::Roles) {
        abi::kernel::programs::Reply::Roles(roles) => roles,
        other => panic!("{other:?}"),
    }
}

pub(super) const EYES: &str = "eyes";
pub(super) const FIRST_EYES: &str = "m/eyes";

fn founded_with_eyes() -> (MockHost, BlobId) {
    let (store, code) = founded();
    schedule(&store, 5, publish(FIRST_EYES, code, &[EYES])).unwrap();
    tell(&store, 5, all_landed());
    (store, code)
}

#[test]
fn both_halves_of_a_role_move_take_one_turn() {
    let awaits = MockHost::role(abi::role::AWAITS);
    for (role, filler) in [(abi::role::AWAITS, awaits.as_str()), (EYES, FIRST_EYES)] {
        for (taker, removes) in [
            ("a/app", true),
            ("a/app", false),
            ("z/app", true),
            ("z/app", false),
        ] {
            let (store, code) = founded_with_eyes();
            let gives_up = match removes {
                true => Change::Remove(filler.into()),
                false => publish(filler, code, &[]),
            };
            schedule(&store, 10, Change::Set(entry(taker, code))).unwrap();
            schedule(&store, 12, publish(taker, code, &[role])).unwrap();
            schedule(&store, 12, gives_up).unwrap();
            schedule(&store, 12, Change::Set(entry("boot", code))).unwrap();
            tell(&store, 10, waiting(taker));
            let fills = |roles: ::program::Roles| roles.get(role).cloned();
            let still = Some(filler.to_owned());
            assert_eq!(fills(roles_wanted(&store, 12)), still, "{taker} {removes}");
            assert!(wanted(&store, 12, filler).is_some(), "it runs on");
            assert_eq!(wanted(&store, 12, "boot"), Some(code), "nothing it shares");
            tell(&store, 12, all_landed());
            assert_eq!(fills(roles(&store, 12)), still);
            assert_eq!(runs(&store, 12, "boot"), Some(code));
            assert_eq!(to_come(&store, 12).len(), 2);
            assert_eq!(fills(roles_wanted(&store, 13)), Some(taker.to_owned()));
            tell(&store, 13, all_landed());
            assert_eq!(fills(roles(&store, 13)), Some(taker.to_owned()));
            assert_eq!(runs(&store, 13, filler).is_none(), removes);
            assert!(to_come(&store, 13).is_empty() && unlanded(&store, 13).is_empty());
        }
    }
}

#[test]
fn a_roles_changes_land_one_after_another() {
    let (store, blobs) = super::founded_with_blobs();
    let [first, second] = [b"first", b"other"].map(|body| super::readable(&store, &blobs, body));
    schedule(&store, 5, publish(FIRST_EYES, first, &[EYES])).unwrap();
    tell(&store, 5, all_landed());
    schedule(&store, 10, publish("z/eyes", first, &[EYES])).unwrap();
    schedule(&store, 12, Change::Set(entry(FIRST_EYES, second))).unwrap();
    schedule(&store, 13, publish("a/eyes", first, &[EYES])).unwrap();
    tell(&store, 10, waiting("z/eyes"));
    let fills = |roles: ::program::Roles| roles.get(EYES).cloned();
    tell(&store, 13, waiting("z/eyes"));
    assert_eq!(fills(roles(&store, 13)).as_deref(), Some(FIRST_EYES));
    assert_eq!(
        runs(&store, 13, FIRST_EYES),
        Some(first),
        "it fills the role"
    );
    assert_eq!(fills(roles_wanted(&store, 14)).as_deref(), Some("z/eyes"));
    tell(&store, 14, all_landed());
    tell(&store, 15, all_landed());
    assert_eq!(runs(&store, 15, FIRST_EYES), Some(second));
    assert_eq!(fills(roles(&store, 15)).as_deref(), Some("a/eyes"));
    assert!(to_come(&store, 15).is_empty() && unlanded(&store, 15).is_empty());
}

// A round over a network whose kernel tells what landed from `UPGRADED` on.
pub(super) struct Round {
    pub(super) store: MockHost,
    blobs: MockHost,
}

impl Round {
    fn new() -> Round {
        Round::by(Version::Told)
    }

    pub(super) fn by(rules: Version) -> Round {
        let (store, blobs) = founded_with_blobs();
        upgrading(&store, rules as u64);
        Round { store, blobs }
    }

    pub(super) fn code(&self, id: &str, needs: (&[&str], &[&str])) -> BlobId {
        let named = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect();
        let stated = Stated {
            id: Some(id.into()),
            programs: named(needs.0),
            roles: named(needs.1),
            ..Stated::default()
        };
        let code = module(requires::SECTION, &requires::write(&stated));
        readable(&self.store, &self.blobs, &code)
    }

    fn brings(&self, height: u64, id: &str, needs: (&[&str], &[&str]), fills: &[&str]) {
        let code = self.code(id, needs);
        schedule(&self.store, height, publish(id, code, fills)).unwrap();
    }

    fn asked_for<const N: usize>(&self, height: u64, ids: [&str; N]) -> [bool; N] {
        ids.map(|id| wanted(&self.store, height, id).is_some())
    }
}

#[test]
fn a_change_comes_a_turn_after_the_ones_that_bring_what_its_code_needs() {
    let round = Round::new();
    let ids = ["acme/chat", "acme/tree", "acme/words"];
    round.brings(20, ids[0], (&["acme/words"], &["tree"]), &["chat"]);
    round.brings(20, ids[1], (&[], &[]), &["tree"]);
    round.brings(20, ids[2], (&[], &[]), &[]);
    assert_eq!(round.asked_for(20, ids), [false, true, false]);
    tell(&round.store, 20, all_landed());
    assert_eq!(round.asked_for(21, ids), [false, true, true]);
    tell(&round.store, 21, waiting("acme/words"));
    assert_eq!(next_landing(&round.store, 22), None, "it waits there");
    assert_eq!(
        round.asked_for(22, ids),
        [false, true, true],
        "its need waits"
    );
    tell(&round.store, 22, all_landed());
    assert_eq!(next_landing(&round.store, 23), Some(23));
    assert_eq!(round.asked_for(23, ids), [true; 3]);
    tell(&round.store, 23, all_landed());
    assert_eq!(landed(&round.store, 23).len(), 3);
    assert_eq!(next_landing(&round.store, 24), None);
}

#[test]
fn changes_that_need_each_other_take_one_turn_and_a_refused_need_holds_nobody() {
    let round = Round::new();
    let ids = ["acme/last", "acme/one", "acme/other"];
    round.brings(20, ids[0], (&["acme/none", "acme/other"], &[]), &[]);
    round.brings(20, ids[1], (&["acme/other"], &[]), &["one"]);
    round.brings(20, ids[2], (&[], &["one"]), &[]);
    assert_eq!(round.asked_for(20, ids), [false, true, true]);
    tell(&round.store, 20, refusing("acme/other", "it stays"));
    assert_eq!(next_landing(&round.store, 21), Some(21));
    assert_eq!(round.asked_for(21, ids), [true, true, false]);
    tell(&round.store, 21, all_landed());
    assert_eq!(landed(&round.store, 21).len(), 2);
    assert!(to_come(&round.store, 21).is_empty());
}

#[test]
fn what_a_change_was_said_to_need_is_its_order_whatever_its_code_requires() {
    let round = Round::new();
    let ids = ["acme/forge", "acme/runner", "acme/by-hand"];
    let forge = round.code(ids[0], (&[ids[1]], &[]));
    let runner = round.code(ids[1], (&[ids[0]], &[]));
    set_after(&round.store, ids[0], forge, &[ids[1]]);
    set_after(&round.store, ids[1], runner, &[]);
    round.brings(10, ids[2], (&[ids[0]], &[]), &[]);
    let said = [
        (ids[0].to_owned(), vec![ids[1].to_owned()]),
        (ids[1].to_owned(), Vec::new()),
    ];
    assert_eq!(needs(&round.store, 1), said);
    assert_eq!(round.asked_for(10, ids), [false, true, false]);
    tell(&round.store, 10, all_landed());
    assert_eq!(round.asked_for(11, ids), [true, true, false]);
    tell(&round.store, 11, all_landed());
    assert_eq!(round.asked_for(12, ids), [true; 3]);
    tell(&round.store, 12, all_landed());
    assert!(to_come(&round.store, 12).is_empty() && unlanded(&round.store, 12).is_empty());
}

#[test]
fn a_round_is_one_turn_where_the_kernel_does_not_tell() {
    let round = Round::new();
    let ids = ["acme/chat", "acme/words"];
    let height = UPGRADED - 1;
    round.brings(height, ids[0], (&["acme/words"], &[]), &[]);
    round.brings(height, ids[1], (&[], &[]), &[]);
    assert_eq!(round.asked_for(height, ids), [true, true]);
    fold_to(&round.store, height);
    assert_eq!(landed(&round.store, height).len(), 2);
    assert!(to_come(&round.store, height).is_empty());
}

#[test]
fn a_change_whose_turn_an_op_brings_past_its_height_is_asked_for_at_the_next_block() {
    let (store, code) = founded();
    schedule(&store, 10, Change::Set(entry("boot", code))).unwrap();
    schedule(&store, 12, boot_becomes("o/boot")).unwrap();
    for height in [10, 12] {
        tell(&store, height, waiting("boot"));
    }
    assert_eq!(next_landing(&store, 13), None, "nothing new to ask for");
    fold_to(&store, 13);
    cancel(&store, 10, "boot").unwrap();
    fold_to(&store, 14);
    assert_eq!(next_landing(&store, 15), Some(15));
    tell(&store, 15, all_landed());
    assert_eq!(programs(&store, 15), ["o/boot"]);
    assert_eq!(next_landing(&store, 16), None);
}

#[test]
fn a_renamed_program_whose_code_waits_goes_on_under_its_new_id() {
    let (store, code) = founded();
    let old = runs(&store, 1, "boot");
    schedule(&store, 10, boot_becomes("a/boot")).unwrap();
    schedule(&store, 10, Change::Set(entry("a/boot", code))).unwrap();
    tell(&store, 10, waiting("boot"));
    assert_eq!(programs(&store, 10), ["boot"], "both wait");
    assert_eq!(hooks_told(&store, 10), ["boot"], "a hook that still runs");
    assert_eq!(wanted(&store, 11, "a/boot"), Some(code), "one turn");
    tell(&store, 11, waiting("a/boot"));
    assert_eq!(programs(&store, 11), ["a/boot"]);
    assert_eq!(hooks_told(&store, 11), ["a/boot"]);
    assert_eq!(runs(&store, 11, "a/boot"), old);
    tell(&store, 12, waiting("a/boot"));
    assert_eq!(to_come(&store, 12), [(10, "a/boot".to_owned())]);
    tell(&store, 13, all_landed());
    assert_eq!(runs(&store, 13, "a/boot"), Some(code));
    assert!(to_come(&store, 13).is_empty() && unlanded(&store, 13).is_empty());
}

#[test]
fn a_change_under_the_id_a_rename_gives_rests_on_that_rename() {
    for (to, height) in [("o/boot", 20), ("o/boot", 10), ("a/boot", 10)] {
        for removes in [false, true] {
            let (store, code) = founded();
            let old = runs(&store, 1, "boot");
            let change = match removes {
                true => Change::Remove(to.into()),
                false => Change::Set(entry(to, code)),
            };
            schedule(&store, 10, boot_becomes(to)).unwrap();
            schedule(&store, height, change).unwrap();
            let refused = store.refused(|| cancel(&store, 10, "boot"));
            assert!(refused.message.contains(to), "{refused:?}");
            tell(&store, 10, refusing("boot", "identity refused"));
            assert_eq!(programs(&store, 20), ["boot"], "no second program starts");
            assert_eq!(runs(&store, 20, "boot"), old);
            assert_eq!(unlanded(&store, 10).len(), 2);
            assert!(landed(&store, 10).is_empty() && to_come(&store, 10).is_empty());
        }
    }
}

#[test]
fn code_lands_only_over_the_code_it_was_made_over() {
    let (store, blobs) = super::founded_with_blobs();
    let old = runs(&store, 1, "boot");
    let [first, second] = [b"first", b"other"].map(|body| super::readable(&store, &blobs, body));
    schedule(&store, 10, Change::Set(entry("boot", first))).unwrap();
    schedule(&store, 20, Change::Set(entry("boot", second))).unwrap();
    schedule(&store, 30, boot_becomes("o/boot")).unwrap();
    let refused = store.refused(|| cancel(&store, 10, "boot"));
    assert!(refused.message.contains("20"), "{refused:?}");
    tell(&store, 10, refusing("boot", "its code does not load"));
    assert_eq!(runs(&store, 20, "boot"), old);
    let [made_over_it, first_set] = unlanded(&store, 10).try_into().unwrap();
    assert_eq!(first_set.why, Why::Refused(no("its code does not load")));
    assert_eq!((made_over_it.height, made_over_it.stays), (20, old));
    let Why::Refused(why) = made_over_it.why else {
        panic!("{:?}", made_over_it.why);
    };
    assert!(why.sentence.contains(&abi::hex(first.digest())), "{why:?}");
    let still = [(30, "boot".to_owned())];
    assert_eq!(
        to_come(&store, 10),
        still,
        "a rename needs only its program"
    );
}

#[test]
fn what_came_due_before_the_kernel_began_to_tell_landed() {
    let (store, blobs) = super::founded_with_blobs();
    let [first, second] = [b"first", b"other"].map(|body| super::readable(&store, &blobs, body));
    schedule(&store, 10, Change::Set(entry("boot", first))).unwrap();
    schedule(&store, 12, Change::Set(entry("boot", second))).unwrap();
    tell(&store, 12, refusing("boot", "its code does not load"));
    assert_eq!(runs(&store, 12, "boot"), Some(first));
    let [set] = landed(&store, 12).try_into().unwrap();
    assert_eq!(set.height, 10);
    let [refused] = unlanded(&store, 12).try_into().unwrap();
    assert_eq!((refused.height, refused.stays), (12, Some(first)));
}
