//! Lines of a program's log, from the op that asks for them to the computer's answer: whose yes each reading
//! waits for, and what ends one.

use std::rc::Rc;

use ::program::{
    Acts, Awaiting, Book, Cause, Ctx, Error, ExecCtx, IdentityAnswers, MockChain, Program,
    ProgramId, QueryCtx, code,
};
use abi::carrier::{self, halo};
use abi::open::{Later, Open};
use abi::role::halo::{Class, LogAsk};
use ahead_trait::Ahead as _;
use approvals::{Answered, Approval, State, Target};
use borsh::{BorshDeserialize, BorshSerialize};
use identity_role::mock::HostIdentity as _;
use identity_role::mock::Profiles as _;
use identity_role::{Ground, Kind, Profile};
use notifications_trait::Report;
use notifier_trait::{
    Actor, Change, Kind as Told, Object, PanelMark, PanelRow, PanelsFor, Reason, Source, Unanswered,
};
use store::{Item, Map};

use super::may::owned;
use super::older::agent;
use super::slots::{OPERATOR, OPERATOR_KEY, OUTSIDER, nobody_new, placement, places, renaming};
use super::{PLACER, as_key, key, owned_by};
use crate::logs::{ASKS, KEPT, READERS, READINGS};
use crate::{Capability, LINES_TO_SEE, LogLines, LogSeen, Logs, Op, PROGRAM, Query, Reply, Runs};

const NODE: u8 = 20;
const EGRESS: &str = "egress";
const HARNESS: &str = "harness";
const FEED: &str = "feed";
const SCOUT: u64 = 80;
const PUP: u64 = 81;
const IN_THE_APP: bool = true;
const ON_ITS_OWN: bool = false;
const LINES: &str = "41 2026-12-31T03:12:07.000000Z 7 program provider answered 429\n";

type Came = Result<Vec<u8>, Error>;
type Heard = Vec<(u64, Result<Vec<u8>, String>)>;

const CAME: Item<Heard> = Item::new("came");

/// What an agent calls through: it sends the op as the agent and waits for what comes of it.
struct Harness;

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
struct Calls {
    by: u64,
    op: Vec<u8>,
}

impl Program for Harness {
    const NAME: &'static str = HARNESS;
    type Op = Calls;
    type Query = ();
    type Reply = Heard;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Self::Reply, Error> {
        Ok(CAME.get(ctx)?.unwrap_or_default())
    }
}

impl Awaiting for Harness {
    async fn execute(ctx: Ctx, Calls { by, op }: Calls) -> Result<(), Error> {
        let came: Came = ctx.call_raw_as(by, PROGRAM, op).await;
        let mut all = CAME.get(&ctx)?.unwrap_or_default();
        all.push((by, came.map_err(|refused| refused.message)));
        CAME.put(&ctx, &all);
        Ok(())
    }
}

const CONCERNS: Map<(String, String), Vec<u64>> = Map::new("concerns/");

/// Fills the notifications role: whom each object concerns, as it was last reported.
struct Feed;

impl Program for Feed {
    const NAME: &'static str = FEED;
    type Op = ();
    type Query = ();
    type Reply = Vec<((String, String), Vec<u64>)>;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Feed: notifications_trait));

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Self::Reply, Error> {
        CONCERNS.all(ctx)
    }
}

impl notifications_trait::Notifications for Feed {
    fn report(ctx: &ExecCtx, reports: Vec<Report>) -> Result<(), Error> {
        for Report {
            object, relations, ..
        } in reports
        {
            let concerned = relations.iter().map(|related| related.recipient).collect();
            let object = (object.kind().to_owned(), object.id().to_owned());
            CONCERNS.put(ctx, &object, &concerned);
        }
        Ok(())
    }

    notifications_trait::tells_no_one!();
}

fn computer(in_app: bool) -> MockChain {
    let mut chain = owned();
    chain.seat_awaiting::<Harness>(HARNESS);
    chain.register(PROGRAM, 900);
    for number in [SCOUT, PUP] {
        agent(&chain, number, PLACER);
        acts_through_harness(&chain, number);
    }
    places(
        &chain,
        OPERATOR_KEY,
        NODE,
        EGRESS,
        &[Capability::Http],
        nobody_new(),
    )
    .unwrap();
    says(&chain, true, in_app);
    chain
}

fn asking(in_app: bool) -> MockChain {
    let mut chain = computer(in_app);
    chain.give_role(abi::role::APPROVALS, approvals::PROGRAM);
    chain.seat::<approvals::Approvals>(approvals::PROGRAM);
    chain.register(approvals::PROGRAM, 901);
    chain.give_role(notifications_trait::NAME, FEED);
    chain.seat::<Feed>(FEED);
    chain.profile(Profile {
        number: OPERATOR,
        name: "Ada".into(),
        kind: Kind::User,
    });
    chain
}

fn acts_through_harness(chain: &MockChain, number: u64) {
    let through = Acts::Program {
        calls: Some(HARNESS.into()),
        active: true,
    };
    chain.book_mut().accounts.insert(number, through);
}

fn says(chain: &MockChain, keeps_logs: bool, in_app: bool) {
    let runs = Runs {
        commit: None,
        core: None,
        protocol: 3,
        leaves: Later(None),
        went_back: Later(None),
        starts_again: Later(true),
        caught_up: Later(None),
        keeps_logs: Later(keeps_logs),
        in_app: Later(in_app),
        reads_given: Later(false),
    };
    let act = carrier::Act::Halo(halo::Act::Runs(Open::of(&runs)));
    chain.carry(&key(NODE), PROGRAM, act).unwrap();
}

fn read_log(program: &str) -> Op {
    Op::ReadLog {
        node: key(NODE),
        program: program.into(),
        before: None,
        lines: LINES_TO_SEE,
    }
}

fn readers(add: &[u64], remove: &[u64]) -> Op {
    Op::ChangeLogReaders {
        node: key(NODE),
        add: add.to_vec(),
        remove: remove.to_vec(),
    }
}

fn answers(ask: u64, lets: Option<LogSeen>) -> Op {
    Op::AnswerLogAsk {
        node: key(NODE),
        ask,
        lets,
    }
}

fn refuses(ask: u64) -> Op {
    answers(ask, None)
}

fn lets_go(ask: u64) -> Op {
    answers(
        ask,
        Some(LogSeen {
            before: 42,
            lines: 6,
            sha256: [5; 32],
        }),
    )
}

fn calls(chain: &MockChain, by: u64, op: &Op) {
    let calls = Calls {
        by,
        op: abi::encode(op),
    };
    chain.submit(as_key(OUTSIDER), HARNESS, &calls).unwrap();
}

fn reads(chain: &MockChain, by: u64) {
    calls(chain, by, &read_log(EGRESS));
}

fn signs(chain: &MockChain, op: &Op) -> Result<(), Error> {
    chain.submit(as_key(OPERATOR_KEY), PROGRAM, op).map(drop)
}

fn takes_off(chain: &MockChain) {
    let slots = (0..9).filter(|id| placement(chain, *id).is_some());
    for id in slots.collect::<Vec<_>>() {
        signs(chain, &Op::Unplace { id }).unwrap();
    }
}

fn tells(chain: &MockChain, ask: u64) -> Result<(), Error> {
    let lines = LogLines {
        text: LINES.into(),
        older: Some(41),
    };
    let read = Ok(Open::of(&lines));
    let told = Op::LogRead { ask, read };
    chain.submit(as_key(NODE), PROGRAM, &told).map(drop)
}

fn came(chain: &MockChain) -> Vec<(u64, Result<String, String>)> {
    let all: Heard = chain.query(HARNESS, &()).unwrap();
    let lines = |answer: Vec<u8>| {
        let lines: Open<LogLines> = abi::decode(&answer).unwrap();
        lines.read().unwrap().text
    };
    let each = all.into_iter();
    each.map(|(by, came)| (by, came.map(lines))).collect()
}

fn refused(chain: &MockChain) -> (u64, String) {
    let (by, came) = came(chain).pop().expect("a call is over");
    (by, came.expect_err("it was refused"))
}

fn lines_for(by: u64) -> (u64, Result<String, String>) {
    (by, Ok(LINES.to_owned()))
}

fn asks_there(chain: &MockChain) -> Vec<(u64, LogAsk)> {
    let store = chain.host(PROGRAM);
    let ctx = store.exec(chain.env(PROGRAM));
    let asks = ASKS.scan(&ctx, ASKS.prefix_of(&key(NODE))).unwrap();
    let each = asks.into_iter();
    each.map(|((_, number), ask)| (number, ask.read().unwrap()))
        .collect()
}

fn asked_of_the_computer(chain: &MockChain) -> Vec<u64> {
    asks_there(chain).into_iter().map(|(ask, _)| ask).collect()
}

fn to_be_seen(chain: &MockChain) -> Vec<u64> {
    logs(chain).asks.iter().map(|asked| asked.ask).collect()
}

fn told(chain: &MockChain) -> Vec<(String, Vec<u64>)> {
    let concerns: Vec<((String, String), Vec<u64>)> = chain.query(FEED, &()).unwrap();
    let each = concerns.into_iter();
    let of_logs = each.filter(|((kind, _), who)| kind == "log-ask" && !who.is_empty());
    of_logs.map(|((_, id), who)| (id, who)).collect()
}

fn notice_of(ask: u64) -> (String, Vec<u64>) {
    (format!("{}.{ask}", abi::hex(&key(NODE))), vec![OPERATOR])
}

fn waits_on(chain: &MockChain, account: u64) -> Vec<PanelRow> {
    let store = chain.host(PROGRAM);
    let ctx = store.exec(chain.env(PROGRAM));
    crate::logs::asks(&ctx, PanelsFor { account, rows: 5 }).unwrap()
}

fn requests(chain: &MockChain) -> Vec<Approval> {
    let waiting = approvals::Query::Waiting {
        signer: OPERATOR,
        page: approvals::PageRequest::default(),
    };
    match chain.query(approvals::PROGRAM, &waiting).unwrap() {
        approvals::Reply::Approvals(page) => page.items,
        other => panic!("{other:?}"),
    }
}

fn request(chain: &MockChain) -> Approval {
    let [request] = requests(chain).try_into().unwrap();
    request
}

fn presses(chain: &MockChain, request: &Approval, yes: bool) {
    let Target::Choice {
        program,
        approve,
        decline,
        ..
    } = &request.target
    else {
        panic!("{request:?}");
    };
    let op = if yes { approve } else { decline };
    let ada = as_key(OPERATOR_KEY);
    chain.submit_raw(ada, program.clone(), op).unwrap();
}

fn became(chain: &MockChain, request: &Approval) -> (State, Vec<Answered>) {
    let asked = approvals::Query::Approval { n: request.n };
    match chain.query(approvals::PROGRAM, &asked).unwrap() {
        approvals::Reply::Approval(Some(now)) => {
            let answers = now.answers.into_iter().map(|answer| answer.answered);
            (now.state, answers.collect())
        }
        other => panic!("{other:?}"),
    }
}

fn logs(chain: &MockChain) -> Logs {
    let asked = Query::Logs { node: key(NODE) };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Logs(Some(logs)) => logs.read().unwrap(),
        other => panic!("{other:?}"),
    }
}

fn let_in(chain: &MockChain) -> Vec<u64> {
    let readers = logs(chain).readers.into_iter();
    readers.map(|reader| reader.account).collect()
}

#[test]
fn where_the_halo_runs_in_its_persons_app_they_see_the_lines_first_and_let_go_those_alone() {
    let chain = asking(IN_THE_APP);
    reads(&chain, SCOUT);
    assert_eq!(came(&chain), []);
    assert_eq!(asked_of_the_computer(&chain), [0; 0]);
    assert_eq!(requests(&chain), [], "no yes stands where no lines do");
    assert_eq!(to_be_seen(&chain), [1]);
    assert_eq!(told(&chain), [notice_of(1)]);

    signs(&chain, &lets_go(1)).unwrap();
    let let_go = LogAsk {
        by: SCOUT,
        program: EGRESS.into(),
        before: Some(42),
        lines: 6,
        exactly: Some([5; 32]),
    };
    assert_eq!(asks_there(&chain), [(1, let_go)]);
    assert_eq!(told(&chain), []);
    assert_eq!(to_be_seen(&chain), [0; 0]);
    let twice = signs(&chain, &lets_go(1)).unwrap_err();
    assert_eq!(twice.code, code::WRONG_STATE);
    tells(&chain, 1).unwrap();
    assert_eq!(came(&chain), [lines_for(SCOUT)]);
    assert_eq!(asked_of_the_computer(&chain), [0; 0]);

    reads(&chain, SCOUT);
    reads(&chain, SCOUT);
    assert_eq!(told(&chain), [notice_of(2), notice_of(3)]);
    assert_eq!(asked_of_the_computer(&chain), [0; 0]);
    assert_eq!(let_in(&chain), [0; 0]);
    assert!(logs(&chain).asks_each_time);
}

#[test]
fn a_reading_that_is_seen_first_is_no_longer_than_a_person_reads() {
    let chain = asking(IN_THE_APP);
    let too_long = Op::ReadLog {
        node: key(NODE),
        program: EGRESS.into(),
        before: None,
        lines: LINES_TO_SEE + 1,
    };
    calls(&chain, SCOUT, &too_long);
    assert!(refused(&chain).1.contains("100 lines at most"));
    reads(&chain, SCOUT);
    for lines in [0, LINES_TO_SEE + 1] {
        let seen = LogSeen {
            before: 42,
            lines,
            sha256: [5; 32],
        };
        let never_shown = signs(&chain, &answers(1, Some(seen))).unwrap_err();
        assert_eq!(never_shown.code, code::INVALID_INPUT);
    }
    assert_eq!(to_be_seen(&chain), [1]);
}

#[test]
fn a_yes_cannot_move_the_reading_past_the_lines_asked_for() {
    let chain = asking(IN_THE_APP);
    let mut request = read_log(EGRESS);
    let Op::ReadLog { before, .. } = &mut request else {
        unreachable!()
    };
    *before = Some(41);
    calls(&chain, SCOUT, &request);
    let after = signs(&chain, &lets_go(1)).unwrap_err();
    assert_eq!(after.code, code::INVALID_INPUT);
    assert_eq!(to_be_seen(&chain), [1]);
    assert!(asks_there(&chain).is_empty());
}

#[test]
fn what_waits_for_the_owner_says_who_wants_which_log_opens_the_lines_and_is_refused_by_a_press() {
    let chain = asking(IN_THE_APP);
    reads(&chain, SCOUT);
    reads(&chain, PUP);
    assert_eq!(waits_on(&chain, SCOUT), []);
    let [newest, row] = waits_on(&chain, OPERATOR).try_into().unwrap();
    assert_eq!((newest.who, row.who), (Some(PUP), Some(SCOUT)));
    assert!(
        row.text
            .starts_with("agent 80 asks to read what egress logged on "),
        "{}",
        row.text
    );
    let lines_page = format!("log-ask/{}/1", abi::hex(&key(NODE)));
    assert!(row.link.clone().unwrap().ends_with(&lines_page), "{row:?}");
    assert_eq!((row.mark, row.press.0), (PanelMark::Due, None));

    let words = |ask: u64| {
        let id = format!("{}.{ask}", abi::hex(&key(NODE)));
        let change = Change {
            seq: 1,
            source: Source {
                program: PROGRAM.into(),
                object: Object::new("log-ask", id).unwrap(),
            },
            revision: 1,
            recipient: OPERATOR,
            reason: Reason::Mention,
            kind: Told::Added,
            detail: Vec::new(),
            actor: Actor::Account(SCOUT),
            cause: Cause::Direct,
            height: 1,
        };
        let store = chain.host(PROGRAM);
        let ctx = store.exec(chain.env(PROGRAM));
        crate::logs::words(&ctx, &change).unwrap()
    };
    let notice = words(1).unwrap();
    assert_eq!((notice.title, notice.link), (row.text, row.link));
    assert!(notice.waits);

    let clears = row.clears.0.unwrap();
    assert_eq!(clears.leaves_it, Unanswered::Declined);
    let ada = as_key(OPERATOR_KEY);
    chain.submit_raw(ada, PROGRAM, &clears.op).unwrap();
    let (by, why) = refused(&chain);
    assert_eq!(by, SCOUT);
    assert!(why.contains("does not let you read its logs"), "{why}");
    assert_eq!(words(1), None);
    assert_eq!(told(&chain), [notice_of(2)]);
}

#[test]
fn the_lane_a_computer_shows_its_owner_a_log_on_is_listed_once_one_is_kept() {
    let lanes = |chain: &MockChain| {
        let Reply::Lanes(lanes) = chain.query(PROGRAM, &Query::Lanes).unwrap() else {
            panic!("the lanes are listed");
        };
        let of_logs = lanes.into_iter().filter(|lane| lane.name == "halo/logs");
        of_logs.map(|lane| lane.cap).collect::<Vec<_>>()
    };
    assert_eq!(lanes(&owned()), []);
    let chain = computer(ON_ITS_OWN);
    assert_eq!(lanes(&chain), [Class::Client]);
    takes_off(&chain);
    places(
        &chain,
        OPERATOR_KEY,
        NODE,
        EGRESS,
        &[Capability::Http],
        nobody_new(),
    )
    .unwrap();
    assert_eq!(lanes(&chain), [Class::Client]);
}

#[test]
fn on_any_other_computer_one_yes_lets_an_agent_read_from_then_on() {
    let chain = asking(ON_ITS_OWN);
    reads(&chain, SCOUT);
    reads(&chain, SCOUT);
    let scouts = request(&chain);
    assert!(
        scouts
            .why
            .starts_with("agent 80 asks to read the logs of the apps on "),
        "{}",
        scouts.why
    );
    reads(&chain, PUP);
    assert_eq!(requests(&chain).len(), 2);
    assert_eq!(asked_of_the_computer(&chain), [0; 0]);

    presses(&chain, &scouts, true);
    assert_eq!(asked_of_the_computer(&chain), [1, 2]);
    assert_eq!(
        became(&chain, &scouts),
        (State::Closed, vec![Answered::Approved])
    );
    assert_eq!(let_in(&chain), [SCOUT]);
    assert_eq!(logs(&chain).programs, [EGRESS]);
    assert!(!logs(&chain).asks_each_time);
    reads(&chain, SCOUT);
    assert_eq!(asked_of_the_computer(&chain), [1, 2, 4]);
    assert_eq!(request(&chain).asker, 900);
    for ask in [1, 2, 4] {
        tells(&chain, ask).unwrap();
    }
    assert_eq!(came(&chain), vec![lines_for(SCOUT); 3]);
}

#[test]
fn a_no_ends_what_waited_for_it() {
    let refused_by_ada = |chain: &MockChain| {
        let (by, why) = refused(chain);
        assert_eq!(by, SCOUT);
        assert!(why.contains("does not let you read its logs"), "{why}");
        assert_eq!(asked_of_the_computer(chain), [0; 0]);
        assert_eq!(let_in(chain), [0; 0]);
    };
    let chain = asking(ON_ITS_OWN);
    reads(&chain, SCOUT);
    let asked = request(&chain);
    presses(&chain, &asked, false);
    refused_by_ada(&chain);
    assert_eq!(
        became(&chain, &asked),
        (State::Closed, vec![Answered::Declined])
    );
    let in_the_app = asking(IN_THE_APP);
    reads(&in_the_app, SCOUT);
    signs(&in_the_app, &refuses(1)).unwrap();
    refused_by_ada(&in_the_app);
    assert_eq!(told(&in_the_app), []);
}

#[test]
fn whoever_is_taken_off_the_list_reads_nothing_more_whatever_was_under_way() {
    let chain = asking(ON_ITS_OWN);
    signs(&chain, &readers(&[SCOUT, PUP], &[])).unwrap();
    assert_eq!(let_in(&chain), [SCOUT, PUP]);
    reads(&chain, SCOUT);
    reads(&chain, PUP);
    assert_eq!(asked_of_the_computer(&chain), [1, 2]);

    signs(&chain, &readers(&[], &[SCOUT])).unwrap();
    assert_eq!(refused(&chain).0, SCOUT);
    assert_eq!(asked_of_the_computer(&chain), [2]);
    let late = tells(&chain, 1).unwrap_err();
    assert_eq!(late.code, code::NOT_FOUND);
    assert_eq!(came(&chain).len(), 1);
    tells(&chain, 2).unwrap();
    assert_eq!(came(&chain).pop(), Some(lines_for(PUP)));

    reads(&chain, SCOUT);
    assert_eq!(request(&chain).signers, [OPERATOR]);
    signs(&chain, &readers(&[], &[SCOUT])).unwrap();
    assert_eq!(refused(&chain).0, SCOUT);
    assert_eq!(requests(&chain), []);
}

#[test]
fn since_when_somebody_reads_goes_with_them_off_the_list() {
    let chain = asking(ON_ITS_OWN);
    let since = |time, op: &Op| {
        chain.at(chain.env(PROGRAM).height + 1, time);
        signs(&chain, op).unwrap();
        let readers = logs(&chain).readers.into_iter();
        readers.map(|reader| reader.since_ms).collect::<Vec<_>>()
    };
    let let_in = readers(&[SCOUT], &[]);
    assert_eq!(since(5_000, &let_in), [5_000]);
    assert_eq!(since(6_000, &let_in), [5_000]);
    assert_eq!(since(7_000, &readers(&[], &[SCOUT])), [0; 0]);
    assert_eq!(since(8_000, &let_in), [8_000]);
}

#[test]
fn whoever_asked_takes_their_reading_back_and_nobody_elses() {
    let chain = asking(IN_THE_APP);
    reads(&chain, SCOUT);
    for (by, not_theirs) in [(PUP, refuses(1)), (SCOUT, lets_go(1))] {
        calls(&chain, by, &not_theirs);
        let (refused_to, why) = refused(&chain);
        assert_eq!(refused_to, by);
        assert!(why.contains("'s owner"), "{why}");
    }
    assert_eq!(to_be_seen(&chain), [1]);

    calls(&chain, SCOUT, &refuses(1));
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    assert!(!READINGS.has(&ctx, &(key(NODE), 1)));
    assert_eq!(told(&chain), []);
    assert_eq!(waits_on(&chain, OPERATOR), []);
}

#[test]
fn a_reading_ends_with_what_it_read() {
    let chain = asking(ON_ITS_OWN);
    signs(&chain, &readers(&[SCOUT], &[])).unwrap();
    reads(&chain, SCOUT);
    reads(&chain, PUP);
    let pups = request(&chain);
    takes_off(&chain);
    let over = came(&chain);
    assert_eq!(over.len(), 2);
    for (_, came) in over {
        assert!(came.unwrap_err().contains("taken off that computer"));
    }
    assert_eq!(asked_of_the_computer(&chain), [0; 0]);
    assert_eq!(became(&chain, &pups).0, State::Withdrawn);
    assert_eq!(logs(&chain).programs, [""; 0]);
    assert_eq!(let_in(&chain), [SCOUT]);
    reads(&chain, SCOUT);
    let (_, why) = refused(&chain);
    assert!(why.contains("there is no log of it"), "{why}");
}

#[test]
fn a_halo_that_comes_to_run_in_its_persons_app_has_no_readers_from_then_on() {
    let chain = asking(ON_ITS_OWN);
    signs(&chain, &readers(&[SCOUT], &[])).unwrap();
    reads(&chain, SCOUT);
    reads(&chain, PUP);
    let pups = request(&chain);
    says(&chain, true, IN_THE_APP);
    let over = came(&chain);
    assert_eq!(over.len(), 2);
    for (_, came) in over {
        assert!(came.unwrap_err().contains("ask again"));
    }
    assert_eq!(became(&chain, &pups).0, State::Withdrawn);
    assert_eq!(asked_of_the_computer(&chain), [0; 0]);

    reads(&chain, SCOUT);
    says(&chain, true, IN_THE_APP);
    assert_eq!(to_be_seen(&chain), [3]);
    signs(&chain, &lets_go(3)).unwrap();
    says(&chain, true, IN_THE_APP);
    assert_eq!(asked_of_the_computer(&chain), [3]);
    says(&chain, true, ON_ITS_OWN);
    assert_eq!(let_in(&chain), [0; 0]);
}

#[test]
fn the_reading_the_owner_is_shown_waits_for_that_yes_even_when_the_halo_moves_out_of_the_app() {
    let chain = asking(IN_THE_APP);
    reads(&chain, SCOUT);
    says(&chain, true, ON_ITS_OWN);
    reads(&chain, SCOUT);
    let standing = request(&chain);
    presses(&chain, &standing, true);
    assert_eq!(to_be_seen(&chain), [1]);
    assert_eq!(asked_of_the_computer(&chain), [2]);
    signs(&chain, &lets_go(1)).unwrap();
    let asks = asks_there(&chain);
    assert_eq!(asks[0].1.exactly, Some([5; 32]));
    assert_eq!(asks[1].1.exactly, None);
}

#[test]
fn a_new_owner_let_nobody_read_yet() {
    let chain = asking(ON_ITS_OWN);
    signs(&chain, &readers(&[SCOUT], &[])).unwrap();
    reads(&chain, SCOUT);
    owned_by(&chain, NODE, PLACER);
    assert_eq!(refused(&chain).0, SCOUT);
    let store = chain.host(PROGRAM);
    let ctx = store.exec(chain.env(PROGRAM));
    assert!(!READERS.has(&ctx, &(key(NODE), SCOUT)));
    assert_eq!(asked_of_the_computer(&chain), [0; 0]);
}

#[test]
fn a_renamed_programs_log_is_kept_and_read_under_the_new_name() {
    const RENAMED: &str = "ducktape-industries/egress";
    let chain = asking(ON_ITS_OWN);
    signs(&chain, &readers(&[SCOUT], &[])).unwrap();
    reads(&chain, SCOUT);
    renaming(&chain, EGRESS, RENAMED).unwrap();
    assert_eq!(logs(&chain).programs, [RENAMED]);
    assert_eq!(asked_of_the_computer(&chain), [0; 0]);
    calls(&chain, SCOUT, &read_log(RENAMED));
    assert_eq!(asked_of_the_computer(&chain), [2]);
}

/// Identity where `owner` agreed ahead to whatever `asks` asks.
struct Agreed {
    owner: u64,
    asks: u64,
    others: Rc<dyn IdentityAnswers>,
}

impl IdentityAnswers for Agreed {
    fn answer(
        &self,
        book: &Book,
        crosspond: Option<&ProgramId>,
        request: &[u8],
    ) -> Result<Vec<u8>, Error> {
        match abi::decode(request) {
            Ok(identity_role::Query::ActsAs {
                among,
                on: Ground::Agreed(by),
            }) if by == self.asks => {
                let agreed = among.into_iter().filter(|of| *of == self.owner).collect();
                Ok(abi::encode(&identity_role::Reply::MayActFor(agreed)))
            }
            _ => self.others.answer(book, crosspond, request),
        }
    }
}

#[test]
fn what_the_owner_agreed_to_ahead_lets_nobody_read() {
    for in_app in [IN_THE_APP, ON_ITS_OWN] {
        let chain = asking(in_app);
        chain.answer_identity_with(Rc::new(Agreed {
            owner: OPERATOR,
            asks: SCOUT,
            others: chain.identity_answers().unwrap(),
        }));
        reads(&chain, SCOUT);
        assert_eq!(asked_of_the_computer(&chain), [0; 0]);

        let host = chain.host(PROGRAM);
        let as_ada = host.sent_for(OPERATOR, SCOUT, chain.env(PROGRAM));
        let ctx = host.exec(as_ada);
        let as_it_is_asked = if in_app {
            lets_go(1)
        } else {
            readers(&[SCOUT], &[])
        };
        for lets_one_read in [read_log(EGRESS), as_it_is_asked] {
            let refused = crate::Halo::execute(&ctx, lets_one_read.clone()).unwrap_err();
            assert_eq!(refused.code, code::UNAUTHORIZED, "{lets_one_read:?}");
            assert!(crate::Halo::in_person(OPERATOR, &lets_one_read));
        }
        for takes_back in [refuses(1), readers(&[], &[SCOUT])] {
            assert!(!crate::Halo::in_person(OPERATOR, &takes_back));
        }
        match in_app {
            true => signs(&chain, &lets_go(1)).unwrap(),
            false => presses(&chain, &request(&chain), true),
        }
        assert_eq!(asked_of_the_computer(&chain), [1]);
    }
}

#[test]
fn the_owner_reads_with_nobody_asked() {
    for in_app in [IN_THE_APP, ON_ITS_OWN] {
        let chain = asking(in_app);
        acts_through_harness(&chain, OPERATOR);
        reads(&chain, OPERATOR);
        assert_eq!(requests(&chain), []);
        tells(&chain, 1).unwrap();
        assert_eq!(came(&chain), [lines_for(OPERATOR)]);
    }
}

#[test]
fn where_nothing_asks_people_a_refusal_says_what_lets_one_read_and_lines_wait_untold() {
    let on_its_own = computer(ON_ITS_OWN);
    reads(&on_its_own, SCOUT);
    let (_, why) = refused(&on_its_own);
    let op = format!(
        r#"{{"change_log_readers":{{"node":"{}","add":[80],"remove":[]}}}}"#,
        abi::hex(&key(NODE))
    );
    assert!(why.contains(&op), "{why}");
    let store = on_its_own.host(PROGRAM);
    let ctx = store.exec(on_its_own.env(PROGRAM));
    assert!(!READINGS.has(&ctx, &(key(NODE), 1)));

    let in_the_app = computer(IN_THE_APP);
    reads(&in_the_app, SCOUT);
    assert_eq!(to_be_seen(&in_the_app), [1]);
    signs(&in_the_app, &lets_go(1)).unwrap();
    assert_eq!(asked_of_the_computer(&in_the_app), [1]);
}

#[test]
fn a_log_is_read_where_its_owner_let_it_be_kept_and_by_a_call_that_waits() {
    let chain = asking(ON_ITS_OWN);
    let by_hand = signs(&chain, &read_log(EGRESS)).unwrap_err();
    assert_eq!(by_hand.code, code::WRONG_STATE);
    assert!(by_hand.message.contains("answer of a call"), "{by_hand}");

    let refuses = |op: &Op, says: &str| {
        calls(&chain, SCOUT, op);
        let (_, why) = refused(&chain);
        assert!(why.contains(says), "{why}");
    };
    refuses(&read_log("compute"), "there is no log of it");
    let none = Op::ReadLog {
        node: key(NODE),
        program: EGRESS.into(),
        before: None,
        lines: 0,
    };
    refuses(&none, "at least one line");
    let store = chain.host(PROGRAM);
    KEPT.remove(
        &store.exec(chain.env(PROGRAM)),
        &(key(NODE), EGRESS.to_owned()),
    );
    refuses(&read_log(EGRESS), r#"{"place_within":{"#);
    says(&chain, false, false);
    refuses(&read_log(EGRESS), "keeps no logs");
    assert_eq!(requests(&chain), []);
}

#[test]
fn only_the_owner_themself_says_who_reads_and_whoever_they_entrusted_may_take_one_off() {
    let chain = asking(ON_ITS_OWN);
    calls(&chain, SCOUT, &readers(&[SCOUT], &[]));
    assert!(refused(&chain).1.contains("'s owner"));
    let unknown = signs(&chain, &readers(&[404], &[])).unwrap_err();
    assert!(unknown.message.contains("404"), "{unknown}");
    signs(&chain, &readers(&[SCOUT], &[])).unwrap();

    let host = chain.host(PROGRAM);
    let as_ada = host.sent_for(OPERATOR, PUP, chain.env(PROGRAM));
    let ctx = host.exec(as_ada);
    let lets_pup = crate::Halo::execute(&ctx, readers(&[PUP], &[])).unwrap_err();
    assert_eq!(lets_pup.code, code::UNAUTHORIZED);
    crate::Halo::execute(&ctx, readers(&[], &[SCOUT])).unwrap();

    says(&chain, true, IN_THE_APP);
    let in_the_app = signs(&chain, &readers(&[SCOUT], &[])).unwrap_err();
    assert_eq!(in_the_app.code, code::WRONG_STATE);
}
