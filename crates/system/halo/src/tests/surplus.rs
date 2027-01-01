//! A vote and a computer owner's yes go only as far as every version has asked for.
use super::may::{beside, code_that_states, owned, row, said, with_declaration};
use super::slots::{
    OPERATOR_KEY, granting, grants_of, nobody_new, optional, placed_on, places, renaming,
};
use super::{COMPUTE_CODE, enacted};
use crate::{Capability::*, Grants, Op, PROGRAM};
use ::program::implements::Called;
use ::program::{
    Error, MockChain, Origin, Outcome, code, requires::StatedHalo, section::MODULE, within::Sealed,
};
use abi::{BlobId, open::Open};
use programs_role::{Came, Change, ChangeEnded, Course, ENDED_KIND, Entry, PageRequest, PageRows};
use std::cell::{Cell, RefCell};
use subscriber_trait::Announcement;
use subscriptions_trait::{Hears, Op as Subscription, Place};

const COMPUTE: &str = "compute";
const EVENTS: &str = "events";

#[derive(Clone, Copy)]
enum Records {
    All,
    NoHistory,
    OlderSchedule,
    UnknownAt(u64),
}

thread_local! {
    static RECORDS: Cell<Records> = const { Cell::new(Records::All) };
    static LANDED: RefCell<Vec<Course>> = const { RefCell::new(Vec::new()) };
    static WAITING: RefCell<Option<Course>> = const { RefCell::new(None) };
}

pub(super) fn reset() {
    RECORDS.set(Records::All);
    LANDED.with_borrow_mut(Vec::clear);
    WAITING.set(None);
}

const DECLARES: store::Map<[u8; 32], Option<Vec<u8>>> = store::Map::new("declares/");

// Keep what the code says as it comes in. Leave its blob for hearing about older versions.
pub(super) fn module(chain: &MockChain, bytes: Vec<u8>, stated: Option<Vec<u8>>) -> [u8; 32] {
    let BlobId::Sha256(code) = chain.put_blob("program", bytes).unwrap() else {
        panic!("expected program code by sha256")
    };
    let roster = abi::role::PROGRAMS;
    let ctx = chain.host(roster).exec(chain.env(roster));
    DECLARES.put(&ctx, &code, &stated);
    code
}

pub(super) fn carries(
    ctx: &::program::QueryCtx,
    programs: Vec<String>,
    sections: Vec<String>,
) -> Result<programs_role::Reply, Error> {
    use programs_role::Section;
    if matches!(RECORDS.get(), Records::NoHistory) {
        return Err(Error::new(code::UNSUPPORTED, "no sections"));
    }
    assert_eq!(sections, [::program::requires::SECTION]);
    Ok(programs_role::mock::carries(programs, |program| {
        let BlobId::Sha256(code) = super::roster_entry(program)?.code else {
            unreachable!()
        };
        let stated = match DECLARES.get(ctx, &code).unwrap() {
            Some(Some(bytes)) => Section::Read(bytes),
            Some(None) => Section::Absent,
            None => Section::Unread("code unavailable".into()),
        };
        Some(vec![stated])
    }))
}

pub(super) fn scheduled(height: u64) -> Result<programs_role::Reply, Error> {
    if !matches!(RECORDS.get(), Records::OlderSchedule) {
        return Err(Error::new(code::UNSUPPORTED, "no schedule"));
    }
    Ok(programs_role::Reply::Scheduled(
        programs_role::PageResponse {
            height,
            items: WAITING.with_borrow(|pending| pending.iter().cloned().map(Into::into).collect()),
            next: None,
        },
    ))
}

fn record(row: &Course) -> Open<Course> {
    match RECORDS.get() {
        Records::UnknownAt(height) if row.height == height => Open::carried(Vec::new()),
        _ => Open::of(row),
    }
}

pub(super) fn waiting() -> Result<programs_role::Reply, Error> {
    if matches!(RECORDS.get(), Records::NoHistory | Records::OlderSchedule) {
        return Err(Error::new(code::UNSUPPORTED, "no waiting changes"));
    }
    let items = WAITING.with_borrow(|pending| pending.iter().map(record).collect());
    Ok(programs_role::Reply::Changes {
        as_one: true,
        page: PageRows { items, next: None },
    })
}

pub(super) fn history(page: PageRequest) -> Result<programs_role::Reply, Error> {
    if matches!(RECORDS.get(), Records::NoHistory) {
        return Err(Error::new(code::UNSUPPORTED, "no changes"));
    }
    let at: u64 = page.after.map_or(0, |after| abi::decode(&after).unwrap());
    let page = LANDED.with_borrow(|rows| {
        let mut rows = rows.iter().rev().skip(at as usize);
        let items = rows.next().map(record).into_iter().collect();
        let next = rows.next().map(|_| abi::encode(&(at + 1)));
        PageRows { items, next }
    });
    Ok(programs_role::Reply::Changes { as_one: true, page })
}

pub(super) fn lands(height: u64, change: Change, before: Option<BlobId>) {
    LANDED.with_borrow_mut(|rows| {
        rows.push(Course {
            height,
            change,
            by: None,
            asked: None,
            source: None,
            came: Came::Landed {
                time: height,
                before,
            },
        });
        rows.sort_by_key(|row| row.height);
    });
}

fn builds() -> StatedHalo {
    StatedHalo {
        grants: vec![Process, Workdir, Secrets, Lane],
        optional: vec![Http],
        targets: vec!["vault".into()],
    }
}

pub(super) fn listening() -> MockChain {
    let mut chain = owned();
    chain.give_role(subscriptions_trait::NAME, EVENTS);
    chain
}

#[test]
fn halo_is_founded_ahead_of_subscriptions_and_asks_it_at_the_next_op_until_it_can_hear() {
    let mut chain = MockChain::default();
    chain.give_role(subscriptions_trait::NAME, EVENTS);
    let chain = super::founded_on(chain);
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let asks = || {
        crate::surplus::before(&ctx, &Op::CarryOn).unwrap();
        let sent = chain.host(PROGRAM).take_emissions();
        sent.iter().filter(|sent| sent.target == EVENTS).count()
    };
    assert_eq!((asks(), asks()), (1, 0), "asked once and not refused yet");
    let asked = crate::surplus::ASKED.get(&ctx).unwrap().unwrap();
    let applied = Outcome::Applied { output: Vec::new() };
    let refused = Outcome::Rejected(Error::new(code::UNKNOWN_PROGRAM, EVENTS));
    crate::surplus::answered(&ctx, asked, &applied).unwrap();
    assert_eq!(asks(), 0);
    crate::surplus::answered(&ctx, asked, &refused).unwrap();
    assert_eq!(asks(), 1);
}

fn building() -> MockChain {
    let chain = listening();
    let StatedHalo {
        grants,
        targets,
        optional,
    } = builds();
    enacted(&chain, &granting(COMPUTE, Some(Grants { grants, targets }))).unwrap();
    enacted(&chain, &beside(COMPUTE, &optional)).unwrap();
    let does = [Process, Workdir, Secrets, Http];
    places(&chain, OPERATOR_KEY, 20, COMPUTE, &does, nobody_new()).unwrap();
    COMPUTE_CODE.set(code_that_states(&chain, builds()));
    chain
}

pub(super) fn set(chain: &MockChain, height: u64, asks: StatedHalo) {
    install(height, code_that_states(chain, asks));
}

fn install(height: u64, code: [u8; 32]) {
    let before = BlobId::Sha256(COMPUTE_CODE.replace(code));
    let entry = Entry {
        program: COMPUTE.into(),
        code: BlobId::Sha256(code),
        params: Vec::new(),
    };
    lands(height, Change::Set(entry), Some(before));
}

fn less() -> StatedHalo {
    StatedHalo {
        grants: vec![Process],
        optional: vec![Workdir],
        targets: Vec::new(),
    }
}

pub(super) fn heard(chain: &MockChain, height: u64) {
    delivered(chain, height, EVENTS).unwrap();
}

fn delivered(chain: &MockChain, height: u64, from: &str) -> Result<(), ::program::Error> {
    let ended = ChangeEnded {
        height,
        program: COMPUTE.into(),
        unlanded: None,
    };
    let address = programs_role::address_of(abi::role::PROGRAMS, COMPUTE).unwrap();
    let heard = subscriber_trait::Op::Heard(Announcement {
        n: height,
        addresses: vec![address],
        kind: ENDED_KIND.into(),
        by: None,
        height: height + 1,
        text: String::new(),
        settles: true,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(&ended),
    });
    let sealed = Sealed::of::<subscriber_trait::Op>(&heard);
    chain
        .submit(Origin::Program(from.into()), PROGRAM, &sealed)
        .map(drop)
}

fn kept(chain: &MockChain, name: &str) {
    let both = vec![Process, Workdir];
    assert_eq!(grants_of(chain, name), Some(row(&[Process])));
    assert_eq!(optional(chain, name), [Workdir]);
    assert_eq!(said(chain), [(name.to_owned(), both)]);
    assert_eq!(placed_on(chain, name, 20), Some(0));
}

#[test]
fn hearing_a_landing_takes_back_the_powers_no_longer_named_without_reading_a_blob() {
    let chain = building();
    set(&chain, 10, less());
    chain.at(11, 0);
    let reads = || {
        [PROGRAM, abi::role::PROGRAMS].map(|name| {
            let work = chain.host(name).borrow().work;
            (work.blob_stats, work.blob_gets, work.blob_reads)
        })
    };
    let before = reads();
    heard(&chain, 10);
    assert_eq!(reads(), before);
    kept(&chain, COMPUTE);
}

#[test]
fn an_unreadable_declaration_of_the_running_code_is_not_an_omission() {
    let chain = building();
    let grants = grants_of(&chain, COMPUTE);
    let allowed = said(&chain);
    install(10, [8; 32]);
    chain.at(11, 0);
    heard(&chain, 10);
    assert_eq!(grants_of(&chain, COMPUTE), grants);
    assert_eq!(optional(&chain, COMPUTE), [Http]);
    assert_eq!(said(&chain), allowed);
}

#[test]
fn a_power_dropped_in_between_is_gone_even_if_only_the_later_notice_arrives() {
    let chain = building();
    set(&chain, 10, less());
    set(&chain, 11, builds());
    chain.at(12, 0);
    heard(&chain, 11);
    kept(&chain, COMPUTE);
    let offered = beside(COMPUTE, &[Http]);
    enacted(&chain, &offered).unwrap();
    heard(&chain, 10);
    heard(&chain, 11);
    assert_eq!(optional(&chain, COMPUTE), [Http, Workdir]);
    assert_eq!(said(&chain), [(COMPUTE.to_owned(), vec![Process, Workdir])]);
}

#[test]
fn a_rename_before_the_notice_moves_the_reduction_too() {
    let chain = building();
    set(&chain, 10, less());
    let to = "team/builds";
    renaming(&chain, COMPUTE, to).unwrap();
    lands(
        11,
        Change::Rename {
            from: COMPUTE.into(),
            to: to.into(),
        },
        None,
    );
    chain.at(12, 0);
    heard(&chain, 10);
    kept(&chain, to);
}

#[test]
fn a_rename_does_not_inherit_the_removal_or_reduction_of_the_names_former_user() {
    let chain = building();
    let to = "team/builds";
    let old = Entry {
        program: to.into(),
        code: BlobId::Sha256(code_that_states(&chain, less())),
        params: Vec::new(),
    };
    lands(9, Change::Set(old), None);
    lands(10, Change::Remove(to.into()), None);
    let grants = grants_of(&chain, COMPUTE);
    let allowed = said(&chain)[0].1.clone();
    renaming(&chain, COMPUTE, to).unwrap();
    lands(
        80,
        Change::Rename {
            from: COMPUTE.into(),
            to: to.into(),
        },
        None,
    );
    chain.at(81, 0);
    heard(&chain, 80);
    assert_eq!(placed_on(&chain, to, 20), Some(0));
    assert_eq!(grants_of(&chain, to), grants);
    assert_eq!(optional(&chain, to), [Http]);
    assert_eq!(said(&chain), [(to.to_owned(), allowed)]);
}

#[test]
fn a_new_install_under_the_same_name_does_not_inherit_a_removed_programs_slot() {
    let chain = building();
    lands(
        10,
        Change::Remove(COMPUTE.into()),
        Some(BlobId::Sha256(COMPUTE_CODE.get())),
    );
    let entry = Entry {
        program: COMPUTE.into(),
        code: BlobId::Sha256(COMPUTE_CODE.get()),
        params: Vec::new(),
    };
    lands(11, Change::Set(entry), None);
    chain.at(12, 0);
    heard(&chain, 11);
    assert_eq!(placed_on(&chain, COMPUTE, 20), None);
    assert_eq!(grants_of(&chain, COMPUTE), None);
    assert!(optional(&chain, COMPUTE).is_empty());
    assert!(said(&chain).is_empty());
}

#[test]
fn only_the_subscriptions_role_delivers_and_a_vote_catches_up_even_without_it() {
    let chain = building();
    set(&chain, 10, less());
    chain.at(11, 0);
    assert!(delivered(&chain, 10, COMPUTE).is_err());
    assert_eq!(optional(&chain, COMPUTE), [Http]);
    enacted(&chain, &beside(COMPUTE, &[Screen])).unwrap();
    heard(&chain, 10);
    assert_eq!(grants_of(&chain, COMPUTE), Some(row(&[Process])));
    assert_eq!(optional(&chain, COMPUTE), [Workdir, Screen]);
    assert_eq!(said(&chain), [(COMPUTE.to_owned(), vec![Process, Workdir])]);
}

fn preparing_less(chain: &MockChain) {
    let less = BlobId::Sha256(code_that_states(chain, less()));
    waits(COMPUTE, less, 10);
}

pub(super) fn waits(program: &str, code: BlobId, height: u64) {
    let entry = Entry {
        program: program.into(),
        code,
        params: Vec::new(),
    };
    let pending = Course {
        height,
        source: None,
        asked: None,
        came: Came::Waits { after: Vec::new() },
        change: Change::Set(entry),
        by: None,
    };
    WAITING.set(Some(pending));
}

#[test]
fn an_upgrade_does_not_replay_an_old_removal_beside_a_still_pending_change() {
    let chain = building();
    preparing_less(&chain);
    lands(11, Change::Remove("egress".into()), None);
    chain.at(12, 0);
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    crate::surplus::SEEN.remove(&ctx);
    crate::surplus::hear(&ctx).unwrap();
    let [sent] = chain.host(PROGRAM).take_emissions().try_into().unwrap();
    assert_eq!(sent.target, EVENTS);
    let programs = Place::Role {
        role: abi::role::PROGRAMS.into(),
        tail: Vec::new(),
    };
    assert_eq!(
        Called::opened::<Subscription, Subscription>(&sent.payload),
        Some(Subscription::Subscribe {
            at: programs,
            hears: Hears::All,
        })
    );
    WAITING.set(None);
    set(&chain, 10, less());
    chain.at(13, 0);
    heard(&chain, 10);
    kept(&chain, COMPUTE);
    assert_eq!(grants_of(&chain, "egress"), Some(row(&[Http, Lane])));
}

#[test]
fn a_later_slot_is_not_a_receipt_for_an_earlier_change_still_in_preparation() {
    for records in [Records::All, Records::OlderSchedule, Records::UnknownAt(10)] {
        let chain = building();
        RECORDS.set(records);
        preparing_less(&chain);
        lands(11, Change::Remove("egress".into()), None);
        chain.at(12, 0);
        heard(&chain, 11);
        assert_eq!(optional(&chain, COMPUTE), [Http]);
        enacted(&chain, &granting("egress", Some(row(&[Lane])))).unwrap();
        WAITING.set(None);
        RECORDS.set(Records::All);
        set(&chain, 10, less());
        chain.at(13, 0);
        heard(&chain, 10);
        kept(&chain, COMPUTE);
        assert_eq!(grants_of(&chain, "egress"), Some(row(&[Lane])));
    }
}

#[test]
fn an_unreadable_version_is_not_a_withdrawal() {
    let chain = building();
    let grants = grants_of(&chain, COMPUTE);
    let allowed = said(&chain);
    install(10, [8; 32]);
    set(&chain, 11, builds());
    chain.at(12, 0);
    heard(&chain, 11);
    assert_eq!(grants_of(&chain, COMPUTE), grants);
    assert_eq!(optional(&chain, COMPUTE), [Http]);
    assert_eq!(said(&chain), allowed);
    assert_eq!(placed_on(&chain, COMPUTE, 20), Some(0));
}

#[test]
fn a_readable_omission_after_an_unreadable_version_is_still_a_withdrawal() {
    let chain = building();
    install(10, [8; 32]);
    install(11, without_section(&chain));
    chain.at(12, 0);
    heard(&chain, 11);
    assert_eq!(grants_of(&chain, COMPUTE), Some(Grants::default()));
    assert!(optional(&chain, COMPUTE).is_empty());
    assert!(said(&chain).is_empty());
}

fn upgrade(chain: &MockChain) {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let mut after = None;
    loop {
        after = crate::surplus::of_earlier_code(&ctx, after, 1).unwrap();
        if after.is_none() {
            break;
        }
    }
}

#[test]
fn the_upgrade_removes_old_excess_and_even_an_optional_offer_left_without_a_grants_row() {
    let chain = building();
    COMPUTE_CODE.set(code_that_states(&chain, less()));
    enacted(&chain, &beside(super::UNROSTERED, &[Http])).unwrap();
    upgrade(&chain);
    kept(&chain, COMPUTE);
    assert!(optional(&chain, super::UNROSTERED).is_empty());
    assert_eq!(grants_of(&chain, "egress"), Some(row(&[Http, Lane])));
}

#[test]
fn a_notice_a_placement_and_a_withdrawal_use_the_installed_code_when_history_is_incomplete() {
    for records in [Records::NoHistory, Records::UnknownAt(10)] {
        for notice_first in [true, false] {
            let chain = building();
            RECORDS.set(records);
            set(&chain, 10, less());
            chain.at(11, 0);
            if notice_first {
                heard(&chain, 10);
                kept(&chain, COMPUTE);
            }
            places(
                &chain,
                OPERATOR_KEY,
                20,
                COMPUTE,
                &[Process, Workdir],
                nobody_new(),
            )
            .unwrap();
            kept(&chain, COMPUTE);
            let take_back = Op::ChangeGrants {
                program: COMPUTE.into(),
                add: Grants::default(),
                remove: row(&[Workdir]),
            };
            enacted(&chain, &take_back).unwrap();
            assert_eq!(grants_of(&chain, COMPUTE), Some(row(&[Process])));
        }
    }
}

#[test]
fn a_change_from_a_newer_roster_does_not_hide_a_withdrawal_on_another_page() {
    let chain = building();
    set(&chain, 10, less());
    lands(11, Change::Remove("egress".into()), None);
    RECORDS.set(Records::UnknownAt(11));
    set(&chain, 12, builds());
    chain.at(13, 0);
    heard(&chain, 12);
    kept(&chain, COMPUTE);
    enacted(&chain, &beside(COMPUTE, &[Http])).unwrap();
    heard(&chain, 10);
    assert_eq!(optional(&chain, COMPUTE), [Http, Workdir]);
}

fn without_section(chain: &MockChain) -> [u8; 32] {
    module(chain, MODULE.to_vec(), None)
}

#[test]
fn a_program_that_never_declared_its_powers_keeps_the_vote_and_owner_decisions() {
    let chain = building();
    let grants = grants_of(&chain, COMPUTE);
    let allowed = said(&chain);
    let unchanged = || {
        assert_eq!(placed_on(&chain, COMPUTE, 20), Some(0));
        assert_eq!(grants_of(&chain, COMPUTE), grants);
        assert_eq!(optional(&chain, COMPUTE), [Http]);
        assert_eq!(said(&chain), allowed);
    };
    let legacy = without_section(&chain);
    COMPUTE_CODE.set(legacy);
    upgrade(&chain);
    unchanged();
    install(10, with_declaration(&chain, None));
    chain.at(11, 0);
    heard(&chain, 10);
    unchanged();
    install(12, [8; 32]);
    install(13, legacy);
    chain.at(14, 0);
    heard(&chain, 13);
    unchanged();
}

#[test]
fn omitting_the_declaration_after_naming_powers_gives_them_all_back() {
    let chain = building();
    install(10, without_section(&chain));
    install(11, with_declaration(&chain, None));
    set(&chain, 12, builds());
    chain.at(13, 0);
    heard(&chain, 12);
    assert_eq!(grants_of(&chain, COMPUTE), Some(Grants::default()));
    assert!(optional(&chain, COMPUTE).is_empty());
    assert!(said(&chain).is_empty());
}
