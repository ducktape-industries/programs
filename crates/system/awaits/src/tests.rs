use std::cell::RefCell;

use abi::role::reads;
use awaits_contract::Resolve as _;
use awaits_contract::{Op, Query, Reply, Ticket, TicketRow};
use borsh::{BorshDeserialize, BorshSerialize};
use program::{
    Awaiting, Ctx, Error, ExecCtx, MessageId, MockChain, OpenRead, Origin, Outcome, Program,
    QueryCtx, code,
};

use crate::{Awaits, PROGRAM};

#[derive(Debug, BorshSerialize, BorshDeserialize)]
struct Plan {
    target: String,
    asks: Vec<Vec<u8>>,
    fail: bool,
}

type Answers = Vec<Result<Vec<u8>, Error>>;

struct Asker;

impl Program for Asker {
    const NAME: &'static str = "asker";
    type Op = Plan;
    type Query = ();
    type Reply = Option<Answers>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Option<Answers>, Error> {
        ctx.record("answers")
    }
}

impl Awaiting for Asker {
    async fn execute(ctx: Ctx, plan: Plan) -> Result<(), Error> {
        let mut answers = Answers::new();
        for ask in plan.asks {
            let answer = ctx.call_raw(plan.target.clone(), ask).await;
            answers.push(answer);
            ctx.put("answers", &answers);
        }
        if plan.fail {
            return Err(Error::new(code::INVALID_INPUT, "asked to fail"));
        }
        ctx.set_return_data(abi::encode(&(answers, ctx.env().height)));
        Ok(())
    }
}

struct Gatherer;

impl Program for Gatherer {
    const NAME: &'static str = "gatherer";
    type Op = Plan;
    type Query = ();
    type Reply = Option<Answers>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Option<Answers>, Error> {
        ctx.record("answers")
    }
}

impl Awaiting for Gatherer {
    async fn execute(ctx: Ctx, plan: Plan) -> Result<(), Error> {
        let target = plan.target;
        let asked = plan
            .asks
            .into_iter()
            .map(|ask| ctx.call_raw(target.clone(), ask));
        let answers: Answers = program::all(asked).await;
        ctx.put("answers", &answers);
        Ok(())
    }
}

struct Both;

impl Program for Both {
    const NAME: &'static str = "both";
    type Op = Plan;
    type Query = ();
    type Reply = Option<Answers>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Option<Answers>, Error> {
        ctx.record("answers")
    }
}

impl Awaiting for Both {
    async fn execute(ctx: Ctx, plan: Plan) -> Result<(), Error> {
        let came = RefCell::new(Answers::new());
        let (caller, target, as_they_come) = (&ctx, &plan.target, &came);
        let asks = plan.asks.iter().map(|ask| async move {
            let answer = caller.call_raw(target.clone(), ask.clone()).await;
            as_they_come.borrow_mut().push(answer);
        });
        program::all(asks).await;
        ctx.put("answers", &came.take());
        Ok(())
    }
}

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Tell {
    Now(Vec<u8>),
    Later,
    Refuse(String),
    LaterAtOnce(Vec<u8>),
    Answer { ticket: Ticket, bytes: Vec<u8> },
}

struct Teller;

impl Program for Teller {
    const NAME: &'static str = "teller";
    type Op = Tell;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, tell: Tell) -> Result<(), Error> {
        match tell {
            Tell::Now(bytes) => ctx.set_return_data(bytes),
            Tell::Later => {
                let ticket = ctx.defer()?;
                ctx.put("owed", &ticket);
            }
            Tell::Refuse(sentence) => return Err(Error::new(code::INVALID_INPUT, sentence)),
            Tell::LaterAtOnce(bytes) => {
                let ticket = ctx.defer()?;
                ctx.resolve(ticket, Ok(bytes))?;
            }
            Tell::Answer { ticket, bytes } => {
                ctx.resolve(ticket, Ok(bytes))?;
            }
        }
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

struct Sender;

impl Program for Sender {
    const NAME: &'static str = "sender";
    type Op = Plan;
    type Query = ();
    type Reply = Option<Outcome>;

    fn execute(ctx: &ExecCtx, plan: Plan) -> Result<(), Error> {
        ctx.emit("asker", &plan, program::Reply::Wanted);
        Ok(())
    }

    fn reply(ctx: &ExecCtx, _: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        ctx.put("outcome", outcome);
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Option<Outcome>, Error> {
        ctx.record("outcome")
    }
}

struct Shelf;

impl Program for Shelf {
    const NAME: &'static str = "shelf";
    type Op = Vec<u8>;
    type Query = ();
    type Reply = (Vec<u8>, Origin);

    fn execute(ctx: &ExecCtx, shelved: Vec<u8>) -> Result<(), Error> {
        ctx.set("shelf", shelved);
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<(Vec<u8>, Origin), Error> {
        let shelved = ctx.get("shelf").unwrap_or_default();
        Ok((shelved, ctx.env().origin.clone()))
    }
}

struct WithoutTeller;

impl Program for WithoutTeller {
    const NAME: &'static str = programs_contract::PROGRAM;
    type Op = ();
    type Query = programs_contract::Query;
    type Reply = programs_contract::Reply;

    fn query(
        ctx: &QueryCtx,
        query: programs_contract::Query,
    ) -> Result<programs_contract::Reply, Error> {
        let programs_contract::Query::Program(program) = query else {
            return Err(Error::new(code::UNSUPPORTED, "only Program is asked"));
        };
        let entry = (program != "teller").then(|| programs_contract::Entry {
            program,
            code: programs_contract::mock::ROSTERED,
            params: Vec::new(),
        });
        let height = ctx.env().height;
        Ok(programs_contract::Reply::Program { height, entry })
    }
}

fn chain() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<Awaits>(PROGRAM);
    chain.seat_awaiting::<Asker>("asker");
    chain.seat_awaiting::<Asker>("outer");
    chain.seat::<Teller>("teller");
    chain.seat::<Sender>("sender");
    chain.hold(b"ada".to_vec(), 1);
    chain
}

fn ada() -> Origin {
    Origin::Signed(b"ada".to_vec())
}

fn plan(target: &str, asks: Vec<Tell>, fail: bool) -> Plan {
    Plan {
        target: target.into(),
        asks: asks.iter().map(abi::encode).collect(),
        fail,
    }
}

fn answer(chain: &MockChain, ticket: Ticket, bytes: &[u8]) -> Result<Vec<u8>, Error> {
    let bytes = bytes.to_vec();
    chain.submit(ada(), "teller", &Tell::Answer { ticket, bytes })
}

fn ticket(chain: &MockChain, ticket: Ticket) -> Option<TicketRow> {
    match chain.query(PROGRAM, &Query::Ticket { ticket }).unwrap() {
        Reply::Ticket(row) => row,
        other => panic!("{other:?}"),
    }
}

fn tickets(chain: &MockChain, query: Query) -> Vec<Ticket> {
    match chain.query(PROGRAM, &query).unwrap() {
        Reply::Tickets(rows) => rows.into_iter().map(|row| row.ticket).collect(),
        other => panic!("{other:?}"),
    }
}

fn answers(chain: &MockChain, program: &str) -> Answers {
    chain
        .query::<_, Option<Answers>>(program, &())
        .unwrap()
        .unwrap_or_default()
}

fn finished(output: &[u8]) -> (Answers, u64) {
    abi::decode(output).unwrap()
}

#[test]
fn a_call_answered_at_once_resumes_the_frame_in_the_same_submission() {
    let chain = chain();
    let asks = vec![Tell::Now(b"one".to_vec()), Tell::Refuse("no".into())];
    let output = chain
        .submit(ada(), "asker", &plan("teller", asks, false))
        .unwrap();
    let refused = Error::new(code::INVALID_INPUT, "no");
    assert_eq!(
        finished(&output),
        (vec![Ok(b"one".to_vec()), Err(refused)], 1)
    );
    assert_eq!(chain.frames(), 0);
    assert_eq!(ticket(&chain, 0), None);
}

#[test]
fn a_deferred_call_parks_the_frame_until_the_called_program_resolves_it() {
    let chain = chain();
    let asks = vec![Tell::Later, Tell::Later];
    chain
        .submit(ada(), "asker", &plan("teller", asks, false))
        .unwrap();
    assert_eq!(chain.frames(), 1);
    let row = ticket(&chain, 0).expect("the call holds a ticket");
    assert_eq!(
        (row.caller.as_str(), row.target.as_str(), row.opened),
        ("asker", "teller", 1)
    );
    assert_eq!(
        tickets(
            &chain,
            Query::Owed {
                target: "teller".into(),
                after: None,
                limit: 9
            }
        ),
        [0]
    );

    chain.at(2, 20);
    answer(&chain, 0, b"A").unwrap();
    assert_eq!(answers(&chain, "asker"), vec![Ok(b"A".to_vec())]);
    assert_eq!(
        (ticket(&chain, 0), ticket(&chain, 1).is_some()),
        (None, true)
    );

    chain.at(3, 30);
    answer(&chain, 1, b"B").unwrap();
    assert_eq!(
        answers(&chain, "asker"),
        vec![Ok(b"A".to_vec()), Ok(b"B".to_vec())]
    );
    assert_eq!(chain.frames(), 0);
    assert_eq!(ticket(&chain, 1), None);
}

#[test]
fn a_parked_frame_replies_to_its_sender_in_the_block_it_finishes() {
    let chain = chain();
    chain
        .submit(ada(), "sender", &plan("teller", vec![Tell::Later], false))
        .unwrap();
    assert_eq!(
        chain.query::<_, Option<Outcome>>("sender", &()).unwrap(),
        None
    );
    chain.at(7, 70);
    answer(&chain, 0, b"A").unwrap();
    let outcome: Option<Outcome> = chain.query("sender", &()).unwrap();
    let Some(Outcome::Applied { output }) = outcome else {
        panic!("sender got {outcome:?}");
    };
    assert_eq!(finished(&output), (vec![Ok(b"A".to_vec())], 7));
}

#[test]
fn only_the_called_program_resolves() {
    let chain = chain();
    chain
        .submit(ada(), "asker", &plan("teller", vec![Tell::Later], false))
        .unwrap();
    let forged = Op::Resolve {
        ticket: 0,
        answer: Ok(b"forged".to_vec()),
    };
    let refused = chain.submit(ada(), PROGRAM, &forged).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(ticket(&chain, 0).is_some());
    assert_eq!(chain.frames(), 1);
}

#[test]
fn a_called_frame_that_parks_answers_its_caller_once_it_finishes() {
    let chain = chain();
    let inner = plan("teller", vec![Tell::Later], false);
    let outer = Plan {
        target: "asker".into(),
        asks: vec![abi::encode(&inner)],
        fail: false,
    };
    chain.submit(ada(), "outer", &outer).unwrap();
    assert_eq!(chain.frames(), 2);
    answer(&chain, 1, b"A").unwrap();
    let inner_answers = vec![Ok(b"A".to_vec())];
    assert_eq!(answers(&chain, "asker"), inner_answers);
    assert_eq!(
        answers(&chain, "outer"),
        vec![Ok(abi::encode(&(inner_answers, 1u64)))]
    );
    assert_eq!(chain.frames(), 0);
}

#[test]
fn a_chain_of_waits_as_long_as_calls_nest_ends_whole_when_its_last_call_is_answered() {
    let chain = chain();
    let waits = 10;
    let mut call = plan("teller", vec![Tell::Later], false);
    for _ in 1..waits {
        call = Plan {
            target: "asker".into(),
            asks: vec![abi::encode(&call)],
            fail: false,
        };
    }
    chain.submit(ada(), "asker", &call).unwrap();
    assert_eq!(chain.frames(), waits);
    answer(&chain, waits as Ticket - 1, b"A").unwrap();
    assert_eq!(chain.frames(), 0);
}

fn tell(ticket: Ticket, bytes: &[u8]) -> Tell {
    let bytes = bytes.to_vec();
    Tell::Answer { ticket, bytes }
}

#[test]
fn two_answers_one_submission_gives_a_frame_come_lowest_ticket_first() {
    let mut chain = chain();
    chain.seat_awaiting::<Both>("both");
    let both = plan("teller", vec![Tell::Later, Tell::Later], false);
    chain.submit(ada(), "both", &both).unwrap();
    let last_first = plan("teller", vec![tell(1, b"B"), tell(0, b"A")], false);
    chain.submit(ada(), "asker", &last_first).unwrap();
    assert_eq!(
        answers(&chain, "both"),
        vec![Ok(b"A".to_vec()), Ok(b"B".to_vec())]
    );
}

#[test]
fn a_frame_answered_again_as_it_moves_moves_next_as_the_block_ends() {
    let chain = chain();
    let twice = plan("teller", vec![Tell::Later, Tell::Later], false);
    chain.submit(ada(), "outer", &twice).unwrap();
    let answers_outer_again = plan("teller", vec![Tell::Later, tell(4, b"B")], false);
    chain.submit(ada(), "asker", &answers_outer_again).unwrap();
    let answers_both = plan("teller", vec![tell(0, b"A"), tell(1, b"go")], false);
    chain.submit(ada(), "asker", &answers_both).unwrap();
    let first = vec![Ok(b"A".to_vec())];
    assert_eq!(
        (answers(&chain, "outer"), chain.frames()),
        (first.clone(), 1)
    );

    let unrelated = plan("teller", vec![Tell::Now(b"one".to_vec())], false);
    chain.submit(ada(), "asker", &unrelated).unwrap();
    assert_eq!(answers(&chain, "outer"), first);

    chain.at(2, 20);
    assert_eq!(
        answers(&chain, "outer"),
        vec![Ok(b"A".to_vec()), Ok(b"B".to_vec())]
    );
    assert_eq!(chain.frames(), 0);
}

#[test]
fn a_rejected_resume_keeps_what_earlier_submissions_wrote() {
    let chain = chain();
    chain
        .submit(
            ada(),
            "asker",
            &plan("teller", vec![Tell::Later, Tell::Later], true),
        )
        .unwrap();
    answer(&chain, 0, b"A").unwrap();
    answer(&chain, 1, b"B").unwrap();
    assert_eq!(answers(&chain, "asker"), vec![Ok(b"A".to_vec())]);
    assert_eq!(chain.frames(), 0);
}

#[test]
fn an_answer_before_its_caller_waits_fails_the_caller_and_a_late_one_is_let_be() {
    let chain = chain();
    let early = plan("teller", vec![Tell::LaterAtOnce(b"A".to_vec())], false);
    let refused = chain.submit(ada(), "asker", &early).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert_eq!((chain.frames(), ticket(&chain, 0)), (0, None));

    let failing = plan("teller", vec![Tell::Later], false);
    chain.submit(ada(), "asker", &failing).unwrap();
    let asked = Query::Owed {
        target: "teller".into(),
        after: None,
        limit: 9,
    };
    let [open] = tickets(&chain, asked).try_into().unwrap();
    answer(&chain, open, b"A").unwrap();
    answer(&chain, open, b"B").unwrap();
    assert_eq!(answers(&chain, "asker"), vec![Ok(b"A".to_vec())]);
    chain.submit(ada(), "asker", &failing).unwrap();
    assert_eq!(chain.frames(), 1);
}

#[test]
fn a_word_on_an_unopened_ticket_from_one_that_was_not_called_changes_nothing() {
    let mut chain = chain();
    chain.seat::<Teller>("stranger");
    for ticket in 0..4 {
        let signed = Op::Resolve {
            ticket,
            answer: Ok(b"signed".to_vec()),
        };
        chain.submit(ada(), PROGRAM, &signed).unwrap();
        let guessed = Tell::Answer {
            ticket,
            bytes: b"guessed".to_vec(),
        };
        chain.submit(ada(), "stranger", &guessed).unwrap();
    }
    chain
        .submit(ada(), "asker", &plan("teller", vec![Tell::Later], false))
        .unwrap();
    assert_eq!(chain.frames(), 1);
    assert!(ticket(&chain, 0).is_some());
    answer(&chain, 0, b"A").unwrap();
    assert_eq!(answers(&chain, "asker"), vec![Ok(b"A".to_vec())]);
}

#[test]
fn a_frame_waiting_on_two_calls_of_a_program_that_stopped_hears_both_and_holds_up_no_other() {
    let mut chain = chain();
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat_awaiting::<Gatherer>("gatherer");
    let two = plan("teller", vec![Tell::Later, Tell::Later], false);
    chain.submit(ada(), "gatherer", &two).unwrap();
    chain
        .submit(ada(), "asker", &plan("teller", vec![Tell::Later], false))
        .unwrap();
    assert_eq!(chain.frames(), 2);

    chain.seat::<WithoutTeller>("programs");
    let stopped = Op::Stopped {
        program: "teller".into(),
    };
    chain.submit(ada(), PROGRAM, &stopped).unwrap();
    let heard = Error::new(
        code::WRONG_STATE,
        "teller stopped while it owed this answer",
    );
    assert_eq!(answers(&chain, "asker"), vec![Err(heard.clone())]);
    assert_eq!(chain.frames(), 1);

    chain.at(2, 20);
    chain.at(3, 30);
    assert_eq!(chain.frames(), 0);
    let both = vec![Err(heard.clone()), Err(heard)];
    assert_eq!(answers(&chain, "gatherer"), both);
}

#[test]
fn a_program_that_stopped_has_what_it_owed_refused_and_one_that_runs_answers_itself() {
    let mut chain = chain();
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<programs_contract::mock::Rostered>("programs");
    let waiting = 2 * store::LISTED as usize + 1;
    for _ in 0..waiting {
        chain
            .submit(ada(), "asker", &plan("teller", vec![Tell::Later], false))
            .unwrap();
    }
    let stopped = Op::Stopped {
        program: "teller".into(),
    };
    let runs = chain.submit(ada(), PROGRAM, &stopped).unwrap_err();
    assert_eq!(runs.code, code::WRONG_STATE);
    assert_eq!(chain.frames(), waiting);

    chain.seat::<WithoutTeller>("programs");
    chain.submit(ada(), PROGRAM, &stopped).unwrap();
    assert_eq!(chain.frames(), waiting - store::LISTED as usize);
    chain.at(2, 20);
    chain.at(3, 30);
    chain.at(4, 40);
    assert_eq!(chain.frames(), 0);
    let heard = Error::new(
        code::WRONG_STATE,
        "teller stopped while it owed this answer",
    );
    assert_eq!(answers(&chain, "asker"), vec![Err(heard)]);
}

#[test]
fn migrate_moves_open_tickets_to_renamed_ids_and_the_new_target_resolves_them() {
    let mut chain = chain();
    chain.seat::<Teller>("o/teller");
    chain.seat::<programs_contract::mock::Renamer>("programs");
    for _ in 0..2 {
        chain
            .submit(ada(), "asker", &plan("teller", vec![Tell::Later], false))
            .unwrap();
    }
    let renames = vec![
        ("asker".to_owned(), "o/asker".to_owned()),
        ("teller".to_owned(), "o/teller".to_owned()),
    ];
    chain.submit(ada(), "programs", &renames).unwrap();
    chain.at(3, 30);
    let migrate = |first, last| crate::Op::Migrate {
        height: 3,
        first,
        last,
    };
    chain
        .submit(ada(), PROGRAM, &migrate(Some(1), Some(1)))
        .unwrap();
    let ids = |at| {
        let row = ticket(&chain, at).unwrap();
        (row.caller, row.target)
    };
    assert_eq!(ids(0), ("asker".into(), "teller".into()));
    assert_eq!(ids(1), ("o/asker".into(), "o/teller".into()));
    chain.submit(ada(), PROGRAM, &migrate(None, None)).unwrap();
    assert_eq!(ids(0), ("o/asker".into(), "o/teller".into()));
    let owed = |target: &str| {
        let asked = Query::Owed {
            target: target.into(),
            after: None,
            limit: 9,
        };
        tickets(&chain, asked)
    };
    assert_eq!((owed("teller"), owed("o/teller")), (vec![], vec![0, 1]));
    let before = chain.host(PROGRAM).borrow().state.clone();
    chain.submit(ada(), PROGRAM, &migrate(None, None)).unwrap();
    assert_eq!(
        chain.host(PROGRAM).borrow().state,
        before,
        "a second run writes nothing"
    );
    let by_new_id = Tell::Answer {
        ticket: 0,
        bytes: b"A".to_vec(),
    };
    chain.submit(ada(), "o/teller", &by_new_id).unwrap();
    assert_eq!(answers(&chain, "asker"), vec![Ok(b"A".to_vec())]);
}

fn read_plan(query: Vec<u8>) -> Plan {
    let read = reads::Op::Read {
        target: "shelf".into(),
        query,
    };
    Plan {
        target: reads::PROGRAM.into(),
        asks: vec![abi::encode(&read)],
        fail: false,
    }
}

fn reading() -> MockChain {
    let mut chain = chain();
    chain.seat::<Shelf>("shelf");
    chain.submit(ada(), "shelf", &b"shelved".to_vec()).unwrap();
    chain
}

fn line(id: Ticket) -> (String, Vec<u8>) {
    (
        "asker".to_owned(),
        [b"read/".as_slice(), &id.to_be_bytes()].concat(),
    )
}

#[test]
fn a_read_parks_the_caller_until_the_reply_a_member_put_is_held_for_it() {
    let chain = reading();
    chain
        .submit(ada(), "asker", &read_plan(abi::encode(&())))
        .unwrap();
    assert_eq!(chain.frames(), 1);
    let open: Vec<(Ticket, OpenRead)> = chain.reads();
    let [(id, asked)] = open.as_slice() else {
        panic!("open reads {open:?}");
    };
    let asked = (asked.requester.as_str(), asked.target.as_str(), asked.made);
    assert_eq!(asked, ("asker", "shelf", 1));

    chain.at(2, 20);
    chain.answer_read(*id).unwrap();
    assert_eq!(chain.frames(), 1, "an answer alone resumes no one");
    chain.ready_read(*id).unwrap();
    assert_eq!(chain.frames(), 0);
    assert!(chain.reads().is_empty());
    assert_eq!(chain.ready_read(*id).unwrap_err().code, code::NOT_FOUND);

    let got = answers(&chain, "asker");
    let [Ok(answer)] = got.as_slice() else {
        panic!("asker got {got:?}");
    };
    let read: reads::Read = abi::decode(answer).unwrap();
    assert_eq!((read.at, read.entry.kind.as_str()), (2, reads::KIND));
    let reply = abi::encode(&(b"shelved".to_vec(), Origin::Program("asker".into())));
    let host = chain.host("asker").borrow();
    let blob = &host.blobs[&read.entry.id];
    assert_eq!((blob.kind.as_str(), &blob.body), (reads::KIND, &reply));
    let header = format!("{} {}\0", reads::KIND, reply.len());
    assert_eq!(read.entry.len, (header.len() + reply.len()) as u64);
    assert_eq!(host.lines.get(&line(*id)), Some(&read.entry.id));
}

#[test]
fn a_read_no_member_serves_is_refused_in_the_callers_frame() {
    let chain = reading();
    chain.serve_reads(false);
    let output = chain
        .submit(ada(), "asker", &read_plan(abi::encode(&())))
        .unwrap();
    assert_eq!((chain.frames(), chain.reads().len()), (0, 0));
    let unserved = program::kernel::error_from(reads::unserved());
    assert_eq!(finished(&output), (vec![Err(unserved)], 1));
}

#[test]
fn a_read_its_target_refuses_resumes_the_caller_with_the_refusal_and_holds_nothing() {
    let chain = reading();
    chain.submit(ada(), "asker", &read_plan(vec![9])).unwrap();
    chain.answer_read(0).unwrap();
    assert_eq!((chain.frames(), chain.reads().len()), (0, 0));
    let got = answers(&chain, "asker");
    assert!(matches!(got.as_slice(), [Err(_)]), "asker got {got:?}");
    assert!(chain.host("asker").borrow().lines.is_empty());
}

#[test]
fn a_read_no_member_answered_is_refused_once_its_wait_has_passed() {
    let chain = reading();
    chain
        .submit(ada(), "asker", &read_plan(abi::encode(&())))
        .unwrap();
    chain.at(1 + reads::WAIT, 0);
    assert_eq!(chain.frames(), 1);
    chain.at(2 + reads::WAIT, 0);
    assert_eq!((chain.frames(), chain.reads().len()), (0, 0));
    let expired = program::kernel::error_from(reads::expired(0));
    assert_eq!(answers(&chain, "asker"), vec![Err(expired)]);
}

#[test]
fn reads_that_expire_together_are_all_refused_before_a_caller_resumes() {
    let chain = reading();
    let read = read_plan(abi::encode(&()));
    let after = plan("teller", vec![Tell::Now(b"after".to_vec())], false);
    let outer = Plan {
        target: "asker".into(),
        asks: vec![abi::encode(&read), abi::encode(&after)],
        fail: false,
    };
    chain.submit(ada(), "outer", &outer).unwrap();
    chain.submit(ada(), "asker", &read).unwrap();
    assert_eq!((chain.frames(), chain.reads().len()), (3, 2));
    chain.at(2 + reads::WAIT, 0);
    assert_eq!((chain.frames(), chain.reads().len()), (0, 0));
    assert_eq!(answers(&chain, "asker"), vec![Ok(b"after".to_vec())]);
}

#[test]
fn a_read_whose_caller_was_cancelled_is_dropped_and_nothing_is_held() {
    let chain = reading();
    chain
        .submit(ada(), "asker", &read_plan(abi::encode(&())))
        .unwrap();
    chain.cancel_parked("asker");
    chain.answer_reads().unwrap();
    assert!(chain.reads().is_empty());
    assert!(chain.host("asker").borrow().lines.is_empty());
    assert_eq!(answers(&chain, "asker"), Vec::new());
}

#[test]
fn only_a_member_answers_a_read() {
    let chain = reading();
    let answer = reads::Op::Ready { id: 0 };
    let plan = Plan {
        target: reads::PROGRAM.into(),
        asks: vec![abi::encode(&answer)],
        fail: false,
    };
    let output = chain.submit(ada(), "asker", &plan).unwrap();
    let (got, _) = finished(&output);
    assert!(
        matches!(got.as_slice(), [Err(refused)] if refused.code == code::UNSUPPORTED),
        "asker got {got:?}"
    );
}
