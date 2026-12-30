// The program natively over `program::MockHost`, told of frames as the kernel tells a hook.

use ::program::abi::role;
use ::program::{Env, MockHost, Program, Work, code, hook};

use programs_contract::mock::Renamer;
use store::PageRequest;

use crate::{Activity, Day, Frame, PROGRAM, Query, Reply, Sent, Used};

mod frames;
mod tool;

const ADA: &[u8] = &[1; 32];
const ADA_PHONE: &[u8] = &[2; 32];
const STRANGER: &[u8] = &[3; 32];

fn kernel(height: u64) -> Env {
    Env {
        height,
        time: height * 1000,
        ..MockHost::env(PROGRAM).root()
    }
}

fn record(
    height: u64,
    position: u32,
    signer: &[u8],
    account: Option<u64>,
    target: &str,
) -> hook::Record {
    hook::Record {
        height,
        position,
        signer: signer.to_vec(),
        account,
        target: target.into(),
        applied: true,
    }
}

fn frame(record: &hook::Record) -> Frame {
    Frame {
        height: record.height,
        position: record.position,
        time: record.height * 1000,
        signer: record.signer.clone(),
        target: record.target.clone(),
        applied: record.applied,
    }
}

fn tell(host: &MockHost, record: &hook::Record) {
    ::program::hook::<Activity>(&host.exec(kernel(record.height)), record.clone()).unwrap();
}

fn ask(host: &MockHost, query: Query) -> Reply {
    Activity::query(&host.query(MockHost::env(PROGRAM)), query).unwrap()
}

fn frames(reply: Reply) -> (Vec<Frame>, Option<Vec<u8>>) {
    match reply {
        Reply::Frames(page) => (page.items, page.next),
        other => panic!("{other:?}"),
    }
}

fn founded() -> MockHost {
    let host = MockHost::default();
    Activity::init(&host.exec(kernel(0)), &[]).unwrap();
    host
}

fn told() -> (MockHost, Vec<hook::Record>) {
    told_to(MockHost::default())
}

fn told_to(host: MockHost) -> (MockHost, Vec<hook::Record>) {
    let records = vec![
        record(3, 0, ADA, Some(5), "chat"),
        hook::Record {
            applied: false,
            ..record(3, 1, ADA_PHONE, Some(5), "forge")
        },
        record(3, 2, STRANGER, None, "identity"),
        record(4, 0, ADA, Some(5), "chat"),
        record(9, 3, ADA_PHONE, Some(5), "chat"),
    ];
    for record in &records {
        tell(&host, record);
    }
    (host, records)
}

#[test]
fn an_account_reads_what_it_did_newest_first() {
    let (host, records) = told();
    let (acted, next) = frames(ask(
        &host,
        Query::Acted {
            account: 5,
            page: PageRequest::default(),
        },
    ));
    let newest_first: Vec<Frame> = [4, 3, 1, 0].iter().map(|at| frame(&records[*at])).collect();
    assert_eq!(acted, newest_first);
    assert_eq!(next, None);
}

#[test]
fn what_an_account_sent_reads_as_its_frames_without_the_key() {
    let (host, records) = told();
    let page = PageRequest::first(3);
    let Reply::Sent(sent) = ask(&host, Query::Sent { account: 5, page }) else {
        panic!("Sent answers its own rows")
    };
    let rows: Vec<Sent> = sent.items.iter().map(|row| row.read().unwrap()).collect();
    let newest_first = [4, 3, 1].map(|at| {
        let frame = frame(&records[at]);
        Sent {
            height: frame.height,
            position: frame.position,
            time: frame.time,
            program: frame.target,
            applied: frame.applied,
        }
    });
    assert_eq!(rows, newest_first);
    assert!(sent.next.is_some());
}

fn sent_to(host: &MockHost, program: &str, page: PageRequest) -> (Vec<u64>, Option<Vec<u8>>) {
    let query = Query::SentTo {
        account: 5,
        program: program.into(),
        page,
    };
    let Reply::Sent(sent) = ask(host, query) else {
        panic!("SentTo answers rows of Sent")
    };
    let heights = sent.items.iter().map(|row| row.read().unwrap().height);
    (heights.collect(), sent.next)
}

#[test]
fn what_an_account_sent_one_program_is_every_frame_its_count_counted() {
    let (host, _) = told_to(founded());
    let every = |program| sent_to(&host, program, PageRequest::default());
    assert_eq!(every("chat"), (vec![9, 4, 3], None));
    assert_eq!(every("forge"), (vec![3], None));
    assert_eq!(every("identity"), (vec![], None));
}

#[test]
fn an_op_an_account_sent_is_found_by_its_place_for_that_account_alone() {
    let (host, _) = told();
    let at = |account, height, position| {
        let query = Query::SentAt {
            account,
            height,
            position,
        };
        match ask(&host, query) {
            Reply::SentAt(sent) => sent.map(|sent| sent.read().unwrap()),
            other => panic!("{other:?}"),
        }
    };
    let refused = at(5, 3, 1).expect("Ada's phone sent it");
    assert_eq!(
        (refused.height, refused.position, refused.applied),
        (3, 1, false)
    );
    assert_eq!(refused.program, "forge");
    assert_eq!(at(5, 3, 2), None, "a stranger's");
    assert_eq!(at(8, 3, 1), None);
}

#[test]
fn a_page_of_what_went_to_one_program_reads_its_own_rows_however_many_went_elsewhere() {
    let read = |elsewhere: u64| {
        let host = founded();
        for height in 1..=3 {
            tell(&host, &record(height, 0, ADA, Some(5), "forge"));
        }
        for height in 4..4 + elsewhere {
            tell(&host, &record(height, 0, ADA, Some(5), "chat"));
        }
        host.borrow_mut().work = Work::default();
        let (newest, next) = sent_to(&host, "forge", PageRequest::first(2));
        assert_eq!(newest, [3, 2]);
        let scanned = host.borrow().work.scanned;
        let oldest = sent_to(&host, "forge", PageRequest::resume(next, 2));
        assert_eq!(oldest, (vec![1], None));
        scanned
    };
    assert!(read(1_000) <= read(1) + 2, "a pack more on either side");
}

#[test]
fn what_went_to_a_program_before_its_rename_is_found_under_its_new_id() {
    let (host, _) = told_to(founded());
    rename(&host, "chat", "o/chat");
    tell(&host, &record(10, 0, ADA, Some(5), "o/chat"));
    let every = sent_to(&host, "o/chat", PageRequest::default());
    assert_eq!(every, (vec![10, 9, 4, 3], None));
}

#[test]
fn a_page_resumes_where_the_last_one_stopped() {
    let (host, records) = told();
    let acted = |page| frames(ask(&host, Query::Acted { account: 5, page }));
    let (first, next) = acted(PageRequest::first(3));
    assert_eq!(first.len(), 3);
    let (rest, last) = acted(PageRequest::resume(next, 3));
    assert_eq!(rest, [frame(&records[0])]);
    assert_eq!(last, None);
}

#[test]
fn each_account_counts_its_frames_by_program_and_the_count_pages() {
    let (host, _) = told();
    tell(&host, &record(10, 0, b"\x04", Some(8), "chat"));
    let used = |page| match ask(&host, Query::Used { page }) {
        Reply::Used(page) => (page.items, page.next),
        other => panic!("{other:?}"),
    };
    let count = |account, program: &str, frames| Used {
        account,
        program: program.into(),
        frames,
    };
    let (all, next) = used(PageRequest::default());
    assert_eq!(
        all,
        [
            count(5, "chat", 3),
            count(5, "forge", 1),
            count(8, "chat", 1)
        ]
    );
    assert_eq!(next, None);
    let (first, next) = used(PageRequest::first(2));
    assert_eq!(first, all[..2]);
    assert_eq!(used(PageRequest::resume(next, 2)).0, all[2..]);
    let of = |accounts: &[u64]| {
        let accounts = accounts.to_vec();
        match ask(&host, Query::UsedBy { accounts }) {
            Reply::UsedBy(used) => used,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(of(&[8, 3]), all[2..]);
    assert_eq!(of(&[5]), all[..2]);
}

#[test]
fn only_the_kernel_tells_it_of_a_frame_and_an_empty_op_is_refused() {
    let host = MockHost::default();
    let forged = record(3, 0, ADA, Some(5), "chat");
    for env in [
        Env {
            height: 3,
            ..MockHost::env(PROGRAM)
        },
        Env {
            height: 3,
            ..MockHost::env(PROGRAM).from_program("chat", Some(8))
        },
    ] {
        let refused = host.refused(|| ::program::hook::<Activity>(&host.exec(env), forged.clone()));
        assert_eq!(refused.code, code::UNAUTHORIZED);
    }
    let op =
        host.refused(|| ::program::execute::<Activity>(&host.exec(MockHost::env(PROGRAM)), &[]));
    assert_eq!(op.code, code::INVALID_INPUT);
}

fn counts(host: &MockHost) -> Vec<(u64, String, u64)> {
    match ask(
        host,
        Query::Used {
            page: PageRequest::default(),
        },
    ) {
        Reply::Used(page) => page
            .items
            .into_iter()
            .map(|used| (used.account, used.program, used.frames))
            .collect(),
        other => panic!("{other:?}"),
    }
}

fn rename(host: &MockHost, from: &str, to: &str) {
    Activity::renamed(&host.exec(MockHost::env(PROGRAM)), from, to).unwrap();
}

#[test]
fn a_renamed_programs_counts_go_on_under_its_new_id_and_each_frame_keeps_the_id_it_called() {
    let (host, records) = told();
    rename(&host, "chat", "o/chat");
    tell(&host, &record(10, 0, ADA, Some(5), "o/chat"));
    assert_eq!(
        counts(&host),
        [(5, "o/chat".to_owned(), 4), (5, "forge".to_owned(), 1)]
    );
    let (acted, _) = frames(ask(
        &host,
        Query::Acted {
            account: 5,
            page: PageRequest::default(),
        },
    ));
    assert_eq!(acted.last(), Some(&frame(&records[0])));
    rename(&host, "o/chat", "chat");
    tell(&host, &record(11, 0, ADA, Some(5), "chat"));
    assert_eq!(
        counts(&host),
        [(5, "chat".to_owned(), 5), (5, "forge".to_owned(), 1)]
    );
}

#[test]
fn a_rename_is_the_same_work_however_many_accounts_sent_to_the_program() {
    let work = |accounts: u64| {
        let host = MockHost::default();
        for account in 0..accounts {
            tell(&host, &record(account, 0, b"\x04", Some(account), "chat"));
        }
        host.borrow_mut().work = Work::default();
        rename(&host, "chat", "o/chat");
        host.borrow().work
    };
    assert_eq!(work(1), work(200));
}

const DAY: u64 = 86_400_000;
const HOUR: u64 = 3_600_000;

fn tell_at(host: &MockHost, height: u64, time: u64, account: u64) {
    let env = Env {
        time,
        ..kernel(height)
    };
    let told = record(height, 0, ADA, Some(account), "chat");
    ::program::hook::<Activity>(&host.exec(env), told).unwrap();
}

fn days(host: &MockHost, account: u64) -> Vec<(u64, Vec<(usize, u32)>)> {
    let page = PageRequest::default();
    let Reply::Days(page) = ask(host, Query::Days { account, page }) else {
        panic!("Days answers Days");
    };
    let hours = |day: ::program::abi::open::Open<Day>| {
        let day = day.read().unwrap();
        let hours = day.hours.into_iter().enumerate();
        (day.day, hours.filter(|(_, frames)| *frames > 0).collect())
    };
    page.items.into_iter().map(hours).collect()
}

#[test]
fn each_day_an_account_acted_on_counts_its_frames_by_hour_newest_first() {
    let host = MockHost::default();
    tell_at(&host, 3, 400 * DAY + 23 * HOUR, 5);
    tell_at(&host, 4, 401 * DAY, 5);
    tell_at(&host, 5, 401 * DAY + HOUR - 1, 5);
    tell_at(&host, 6, 401 * DAY + 9 * HOUR, 5);
    tell_at(&host, 7, 403 * DAY, 8);
    assert_eq!(
        days(&host, 5),
        [(401, vec![(0, 2), (9, 1)]), (400, vec![(23, 1)])]
    );
    assert_eq!(days(&host, 8), [(403, vec![(0, 1)])]);
}

fn each_block_from(host: &MockHost, mut height: u64) -> impl FnMut() -> ::program::ExecCtx {
    move || {
        height += 1;
        host.exec(kernel(height))
    }
}

fn before_days_were_counted(host: &MockHost) {
    let since = [crate::rules::DAYS.prefix(), "counted-from"];
    (host.borrow_mut().state).retain(|key, _| {
        let counted = |prefix: &&str| key.starts_with(prefix.as_bytes());
        !since.iter().any(counted)
    });
}

#[test]
fn an_upgrade_counts_the_days_of_every_earlier_frame() {
    let host = MockHost::default();
    for (height, account) in [(3, 5), (4, 5), (5, 8)] {
        tell_at(&host, height, height * DAY, account);
    }
    let whole = [days(&host, 5), days(&host, 8)];
    before_days_were_counted(&host);
    renames_landed(&host, &[]);
    moves::walked(each_block_from(&host, 6), crate::upgrade::MOVES);
    assert_eq!([days(&host, 5), days(&host, 8)], whole);
}

#[test]
fn the_walk_counts_every_earlier_frame_once_and_none_that_was_counted_as_it_came() {
    let host = MockHost::default();
    for (height, account) in [(3, 5), (4, 5), (5, 8)] {
        tell_at(&host, height, height * DAY, account);
    }
    let whole = [days(&host, 5), days(&host, 8)];
    before_days_were_counted(&host);
    assert!(days(&host, 5).is_empty());
    tell_at(&host, 6, 6 * DAY, 5);
    let mut walked = 0;
    loop {
        walked += 1;
        if crate::rules::count_days_page(&host.exec(kernel(7)), 2).unwrap() {
            break;
        }
    }
    assert_eq!(
        walked, 3,
        "four frames, two a step, and the step that finds the end"
    );
    let today = (6, vec![(0, 1)]);
    assert_eq!(days(&host, 5), [vec![today], whole[0].clone()].concat());
    assert_eq!(days(&host, 8), whole[1]);
    host.borrow_mut().touched.clear();
    assert!(crate::rules::count_days_page(&host.exec(kernel(8)), 2).unwrap());
    assert!(host.borrow().touched.is_empty(), "the walk ended");
}

fn before_frames_were_listed_by_program(host: &MockHost) {
    let since = ["to/", "sent-to/", "sent-to-noted"];
    (host.borrow_mut().state).retain(|key, _| {
        let listed = |prefix: &&str| key.starts_with(prefix.as_bytes());
        !since.iter().any(listed)
    });
}

#[test]
fn an_upgrade_lists_every_earlier_frame_by_program_and_answers_once_all_are() {
    let (host, _) = told_to(founded());
    rename(&host, "chat", "o/chat");
    before_frames_were_listed_by_program(&host);
    tell(&host, &record(10, 0, ADA, Some(5), "o/chat"));
    let page = |height| crate::rules::note_sent_to_page(&host.exec(kernel(height)), 2).unwrap();
    assert!(!page(11));
    tell(&host, &record(12, 0, ADA, Some(5), "o/chat"));
    let query = Query::SentTo {
        account: 5,
        program: "o/chat".into(),
        page: PageRequest::default(),
    };
    let asked = Activity::query(&host.query(MockHost::env(PROGRAM)), query);
    assert_eq!(asked.unwrap_err().code, code::WRONG_STATE);
    while !page(13) {}
    let every = |program| sent_to(&host, program, PageRequest::default());
    assert_eq!(every("o/chat"), (vec![12, 10, 9, 4, 3], None));
    assert_eq!(every("forge"), (vec![3], None));
}

fn renames_landed(host: &MockHost, renames: &[(&str, &str)]) {
    let programs = MockHost::default();
    host.sibling::<Renamer>(MockHost::role(role::PROGRAMS), &programs);
    let renames = (renames.iter())
        .map(|(before, now)| ((*before).to_owned(), (*now).to_owned()))
        .collect();
    Renamer::execute(&programs.exec(MockHost::env("programs")), renames).unwrap();
}

fn renamed_before_names_were_kept(host: &MockHost, from: &str, to: &str) {
    let ctx = host.exec(MockHost::env(PROGRAM));
    let used = crate::rules::USED;
    for ((account, program), frames) in used.all(&ctx).unwrap() {
        if program == from {
            used.remove(&ctx, &(account, program));
            used.put(&ctx, &(account, to.to_owned()), &frames);
        }
    }
}

fn upgraded_from_a_build_that_kept_no_names(host: &MockHost) {
    let run = || {
        host.exec(Env {
            height: 20,
            ..MockHost::env(PROGRAM)
        })
    };
    store::REACHED.remove(&run(), &"counts under first ids".to_owned());
    while !moves::are_done(&run(), crate::upgrade::MOVES).unwrap() {
        crate::upgrade::carry_on(&run()).unwrap();
    }
}

#[test]
fn a_program_renamed_before_names_were_kept_has_one_count_and_the_whole_list_of_it() {
    let (host, _) = told_to(founded());
    renamed_before_names_were_kept(&host, "chat", "o/chat");
    tell(&host, &record(10, 0, ADA, Some(5), "o/chat"));
    renamed_before_names_were_kept(&host, "o/chat", "p/chat");
    tell(&host, &record(11, 0, ADA, Some(5), "p/chat"));
    tell(&host, &record(12, 0, ADA, Some(5), "chat"));
    let listed = |program| sent_to(&host, program, PageRequest::default()).0;
    assert_eq!(listed("p/chat"), [11], "as an earlier build answered");
    renames_landed(&host, &[("chat", "p/chat"), ("o/chat", "p/chat")]);
    upgraded_from_a_build_that_kept_no_names(&host);
    assert_eq!(
        counts(&host),
        [(5, "p/chat".to_owned(), 6), (5, "forge".to_owned(), 1)]
    );
    for id in ["chat", "o/chat", "p/chat"] {
        assert_eq!(listed(id), [12, 11, 10, 9, 4, 3], "{id}");
    }
    assert_eq!(listed("forge"), [3]);
}

#[test]
fn a_page_of_every_id_a_program_had_goes_on_where_the_last_one_stopped() {
    let (host, _) = told_to(founded());
    renamed_before_names_were_kept(&host, "chat", "o/chat");
    for (height, called) in [(10, "o/chat"), (11, "chat"), (12, "o/chat"), (13, "o/chat")] {
        tell(&host, &record(height, 0, ADA, Some(5), called));
    }
    renames_landed(&host, &[("chat", "o/chat")]);
    upgraded_from_a_build_that_kept_no_names(&host);
    tell(&host, &record(14, 0, ADA, Some(5), "o/chat"));
    for limit in 1..=9 {
        let (mut read, mut next) = sent_to(&host, "o/chat", PageRequest::first(limit));
        while next.is_some() {
            let page = PageRequest::resume(next, limit);
            let more = sent_to(&host, "o/chat", page);
            read.extend(more.0);
            next = more.1;
        }
        assert_eq!(read, [14, 13, 12, 11, 10, 9, 4, 3], "{limit} a page");
    }
}

#[test]
fn a_page_of_every_id_reads_its_own_rows_however_many_stand_under_each() {
    let scanned = |under_each: u64| {
        let host = founded();
        for height in 1..=under_each {
            tell(&host, &record(height, 0, ADA, Some(5), "chat"));
            tell(&host, &record(height, 1, ADA, Some(5), "o/chat"));
        }
        renames_landed(&host, &[("chat", "o/chat")]);
        upgraded_from_a_build_that_kept_no_names(&host);
        host.borrow_mut().work = Work::default();
        sent_to(&host, "o/chat", PageRequest::first(4));
        host.borrow().work.scanned
    };
    assert!(
        scanned(1_000) <= scanned(10) + 8,
        "a few packs more beside each, of the forty they fill"
    );
}

#[test]
fn a_page_of_that_walk_writes_a_row_for_many_frames() {
    let host = founded();
    for height in 1..=600 {
        let target = ["chat", "forge", "files"][height as usize % 3];
        tell(&host, &record(height, 0, ADA, Some(5), target));
    }
    before_frames_were_listed_by_program(&host);
    host.borrow_mut().work = Work::default();
    assert!(crate::rules::note_sent_to_page(&host.exec(kernel(601)), 2_000).unwrap());
    assert!(host.borrow().work.sets <= 60, "{:?}", host.borrow().work);
}

#[test]
fn a_frame_of_the_block_the_walk_begins_in_is_counted_once() {
    let host = MockHost::default();
    tell_at(&host, 3, 3 * DAY, 5);
    tell_at(&host, 4, 3 * DAY, 5);
    before_days_were_counted(&host);
    let walks_at = |height| {
        let env = Env {
            height,
            ..MockHost::env(PROGRAM)
        };
        let run = host.exec(env);
        crate::rules::count_days_page(&run, 9).unwrap()
    };
    assert!(!walks_at(6));
    assert!(!walks_at(6), "anyone may ask for a page in that block");
    tell_at(&host, 6, 3 * DAY + HOUR, 8);
    assert!(days(&host, 8).is_empty(), "the walk comes to it");
    tell_at(&host, 7, 3 * DAY + HOUR, 5);
    assert!(walks_at(7));
    assert_eq!(days(&host, 5), [(3, vec![(0, 2), (1, 1)])]);
    assert_eq!(days(&host, 8), [(3, vec![(1, 1)])]);
}

#[test]
fn an_upgrade_walks_every_move_over_what_an_earlier_build_kept() {
    let (host, _) = told();
    before_days_were_counted(&host);
    let run = || host.exec(kernel(9));
    let earlier = [&b"n/chat"[..], b"named-walk"];
    for row in earlier {
        host.borrow_mut().state.insert(row.to_vec(), Vec::new());
    }
    Activity::renamed(&run(), "chat", "o/chat").unwrap();
    renames_landed(&host, &[("chat", "o/chat")]);
    moves::walked(each_block_from(&host, 9), crate::upgrade::MOVES);
    let state = &host.borrow().state;
    assert!(earlier.iter().all(|row| !state.contains_key(*row)));
}

#[test]
fn what_an_account_sent_reads_by_the_trait_as_by_its_own_query() {
    let (host, _) = told();
    let page = || PageRequest::first(2);
    let ctx = host.query(MockHost::env(PROGRAM));
    let asked = activity_trait::Query::Sent {
        account: 5,
        page: page(),
    };
    let activity_trait::Reply::Sent(by_trait) =
        activity_trait::answer::<Activity>(&ctx, asked).unwrap();
    let own = Query::Sent {
        account: 5,
        page: page(),
    };
    let Reply::Sent(own) = ask(&host, own) else {
        panic!("Sent answers its own rows")
    };
    let by_trait_rows = by_trait.items.iter().map(|sent| sent.read().unwrap());
    let own_rows = own.items.iter().map(|sent| sent.read().unwrap());
    assert_eq!(
        by_trait_rows.collect::<Vec<_>>(),
        own_rows.collect::<Vec<_>>()
    );
    assert_eq!(by_trait.next, own.next);
    assert_eq!(own.items.len(), 2);
}
