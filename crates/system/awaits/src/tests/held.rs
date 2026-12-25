//! Ends that come after a first answer: a shop that takes orders, buyers that ask for their end, and
//! a middleman whose own work ends with the call it makes.
use awaits_contract::{
    Answer, AwaitedCall, BringTo, CallBrought, CallCame, Ending, Ends as _, HeldCall, Holder, Op,
    Query, Reply, Resolve as _, Ticket, WorkEnd, WorkWent,
};
use borsh::{BorshDeserialize, BorshSerialize};
use program::{Awaiting, Ctx, Error, ExecCtx, MockChain, Program, QueryCtx, code};
use store::LISTED;

use super::ada;
use crate::{Awaits, PROGRAM};

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
enum Order {
    AtOnce,
    Later(String),
    Refused(String),
    Owed,
    OwedLater(String),
    Answer { ticket: Ticket, refused: bool },
    AnswerLater { ticket: Ticket, work: String },
    Over { work: String, outcome: WorkEnd },
    Claim { ticket: Ticket, work: String },
}

struct Shop;

impl Program for Shop {
    const NAME: &'static str = "shop";
    const ENDS: &'static str = "Later later\nAtOnce at_once\n";
    type Op = Order;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, order: Order) -> Result<(), Error> {
        match order {
            Order::AtOnce => ctx.set_return_data(b"sold".to_vec()),
            Order::Later(work) => {
                ctx.set_return_data(b"in line".to_vec());
                ctx.ending(Ending::later(&work, Some(format!("@shop/{work}"))))?;
            }
            Order::Refused(work) => {
                ctx.ending(Ending::later(&work, None))?;
                return Err(Error::new(code::WRONG_STATE, "closed"));
            }
            Order::Owed => {
                ctx.defer()?;
            }
            Order::OwedLater(work) => {
                ctx.defer()?;
                ctx.ending(Ending::later(&work, None))?;
            }
            Order::Answer { ticket, refused } => {
                let answer = match refused {
                    true => Err(Error::new(code::WRONG_STATE, "sold out")),
                    false => Ok(b"sold".to_vec()),
                };
                ctx.resolve(ticket, answer)?;
            }
            Order::AnswerLater { ticket, work } => {
                let later = Op::Later {
                    ticket,
                    work: abi::encode(&work),
                    about: None,
                };
                ctx.emit(PROGRAM, &later, program::Reply::None);
                ctx.resolve(ticket, Ok(b"in line".to_vec()))?;
            }
            Order::Over { work, outcome } => ctx.end(&work, outcome)?,
            Order::Claim { ticket, work } => {
                let claim = Op::Later {
                    ticket,
                    work: abi::encode(&work),
                    about: None,
                };
                ctx.emit(PROGRAM, &claim, program::Reply::None);
                ctx.end(&work, WorkEnd::done("claimed"))?;
            }
        }
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Buy {
    From { shop: String, order: Order },
    Unheld { order: Order },
    Deaf(bool),
    Follow { call: AwaitedCall },
    Came { order: u8, brought: CallBrought },
}

type Heard = Vec<(u8, Ticket, CallCame)>;

struct Buyer;

impl Program for Buyer {
    const NAME: &'static str = "buyer";
    type Op = Buy;
    type Query = ();
    type Reply = (Heard, Vec<(Answer, bool)>);

    fn query(ctx: &QueryCtx, (): ()) -> Result<Self::Reply, Error> {
        let heard = ctx.record("heard")?.unwrap_or_default();
        Ok((heard, ctx.record("answers")?.unwrap_or_default()))
    }
}

fn to_me() -> BringTo {
    CallBrought::to_op(|brought| Buy::Came { order: 7, brought })
}

impl Awaiting for Buyer {
    async fn execute(ctx: Ctx, buy: Buy) -> Result<(), Error> {
        match buy {
            Buy::From { shop, order } => {
                let mut call = ctx.call_raw(shop.clone(), abi::encode(&order));
                let ticket = call.ticket()?;
                ctx.hold(
                    AwaitedCall {
                        program: shop,
                        ticket,
                    },
                    to_me(),
                )?;
                let answer = call.await.map_err(program::kernel::refusal_from);
                let goes_on = ctx.ends_later(ticket)?.is_some();
                let mut answers: Vec<(Answer, bool)> = ctx.record("answers")?.unwrap_or_default();
                answers.push((answer, goes_on));
                ctx.put("answers", &answers);
            }
            Buy::Unheld { order } => {
                ctx.call_raw("shop", abi::encode(&order)).await?;
            }
            Buy::Deaf(deaf) => ctx.put("deaf", &deaf),
            Buy::Follow { call } => ctx.hold(call, to_me())?,
            Buy::Came { order, brought } => {
                assert_eq!(ctx.env().sending_program()?, PROGRAM);
                if ctx.record("deaf")?.unwrap_or(false) {
                    return Err(Error::new(code::WRONG_STATE, "I am deaf"));
                }
                let mut heard: Heard = ctx.record("heard")?.unwrap_or_default();
                heard.push((order, brought.call.ticket, brought.came));
                ctx.put("heard", &heard);
            }
        }
        Ok(())
    }
}

struct Middleman;

impl Program for Middleman {
    const NAME: &'static str = "middleman";
    const ENDS: &'static str = "Later later\nOwed later\nAtOnce later\n";
    type Op = Order;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for Middleman {
    async fn execute(ctx: Ctx, order: Order) -> Result<(), Error> {
        let mut call = ctx.call_raw("shop", abi::encode(&order));
        let ticket = call.ticket()?;
        let mine = "passed on".to_owned();
        ctx.hold(
            AwaitedCall {
                program: "shop".into(),
                ticket,
            },
            BringTo::Work(abi::encode(&mine)),
        )?;
        let answer = call.await?;
        ctx.set_return_data(answer);
        ctx.ending_with(ticket, &mine)
    }
}

struct WithoutShop;

impl Program for WithoutShop {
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
        let entry = (program != "shop").then(|| programs_contract::Entry {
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
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<Shop>("shop");
    chain.seat_awaiting::<Buyer>("buyer");
    chain.seat_awaiting::<Buyer>("neighbour");
    chain.seat_awaiting::<Middleman>("middleman");
    chain.seat::<WithoutShop>(programs_contract::PROGRAM);
    chain.hold(b"ada".to_vec(), 1);
    chain
}

fn buy(chain: &MockChain, buyer: &str, shop: &str, order: Order) {
    let shop = shop.to_owned();
    chain
        .submit(ada(), buyer, &Buy::From { shop, order })
        .unwrap();
}

fn over(chain: &MockChain, work: &str, outcome: WorkEnd) {
    let work = work.to_owned();
    chain
        .submit(ada(), "shop", &Order::Over { work, outcome })
        .unwrap();
}

fn heard(chain: &MockChain, buyer: &str) -> Heard {
    let (heard, _) = chain
        .query::<_, (Heard, Vec<(Answer, bool)>)>(buyer, &())
        .unwrap();
    heard
}

fn answers(chain: &MockChain, buyer: &str) -> Vec<(Answer, bool)> {
    let (_, answers) = chain
        .query::<_, (Heard, Vec<(Answer, bool)>)>(buyer, &())
        .unwrap();
    answers
}

fn held(chain: &MockChain) -> Vec<HeldCall> {
    let asked = Query::HeldFrom {
        target: "shop".into(),
        after: None,
        limit: 9,
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::HeldList(held) => held,
        other => panic!("{other:?}"),
    }
}

fn holders(chain: &MockChain, ticket: Ticket) -> Vec<Holder> {
    let asked = Query::Holders {
        ticket,
        after: None,
        limit: 9,
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Holders(holders) => holders,
        other => panic!("{other:?}"),
    }
}

fn nothing_is_kept(chain: &MockChain) {
    assert_eq!(held(chain), []);
    let host = chain.host(PROGRAM).borrow();
    let kept: Vec<_> = host
        .state
        .keys()
        .map(|key| String::from_utf8_lossy(key).into_owned())
        .filter(|key| !key.starts_with("fresh/") && !key.starts_with("next-end"))
        .filter(|key| !key.starts_with("program-name/"))
        .collect();
    assert_eq!(kept, Vec::<String>::new());
}

fn merged() -> WorkEnd {
    WorkEnd::done("change 2400 merged into main").at("@shop/2400".to_owned())
}

#[test]
fn an_end_reaches_the_caller_a_block_after_it_is_given() {
    let chain = chain();
    buy(&chain, "buyer", "shop", Order::Later("2400".into()));
    assert_eq!(answers(&chain, "buyer"), [(Ok(b"in line".to_vec()), true)]);
    let [call] = held(&chain).try_into().unwrap();
    assert_eq!(
        (call.caller.as_str(), call.target.as_str(), call.opened),
        ("buyer", "shop", 1)
    );
    let later = call.later.unwrap();
    assert_eq!(later.about.as_deref(), Some("@shop/2400"));

    chain.at(5, 50);
    over(&chain, "2400", merged());
    assert_eq!(heard(&chain, "buyer"), []);
    chain.at(7, 70);
    assert_eq!(
        heard(&chain, "buyer"),
        [(7, call.ticket, CallCame::End(merged()))]
    );
    nothing_is_kept(&chain);
}

#[test]
fn a_call_whose_answer_is_its_end_leaves_nothing() {
    let chain = chain();
    buy(&chain, "buyer", "shop", Order::AtOnce);
    assert_eq!(answers(&chain, "buyer"), [(Ok(b"sold".to_vec()), false)]);
    chain.at(3, 30);
    assert_eq!(heard(&chain, "buyer"), []);
    nothing_is_kept(&chain);
}

#[test]
fn a_deferred_call_that_ends_with_its_answer_is_told_only_in_the_run_that_waits() {
    let chain = chain();
    buy(&chain, "buyer", "shop", Order::Owed);
    let [call] = held(&chain).try_into().unwrap();
    assert!(call.parked && call.later.is_none());
    chain.at(4, 40);
    let answer = Order::Answer {
        ticket: call.ticket,
        refused: false,
    };
    chain.submit(ada(), "shop", &answer).unwrap();
    chain.at(6, 60);
    assert_eq!(answers(&chain, "buyer"), [(Ok(b"sold".to_vec()), false)]);
    assert_eq!(heard(&chain, "buyer"), []);
    nothing_is_kept(&chain);
}

#[test]
fn a_deferred_answer_may_say_that_the_end_comes_later() {
    let chain = chain();
    buy(&chain, "buyer", "shop", Order::Owed);
    let [call] = held(&chain).try_into().unwrap();
    chain.at(4, 40);
    let answer = Order::AnswerLater {
        ticket: call.ticket,
        work: "9".into(),
    };
    chain.submit(ada(), "shop", &answer).unwrap();
    assert_eq!(answers(&chain, "buyer"), [(Ok(b"in line".to_vec()), true)]);
    over(&chain, "9", merged());
    chain.at(6, 60);
    assert_eq!(
        heard(&chain, "buyer"),
        [(7, call.ticket, CallCame::End(merged()))]
    );
    nothing_is_kept(&chain);
}

#[test]
fn a_later_said_first_and_refused_after_is_over_with_the_refusal() {
    let chain = chain();
    buy(&chain, "buyer", "shop", Order::Refused("1".into()));
    let answered = answers(&chain, "buyer");
    let [(Err(refused), false)] = answered.as_slice() else {
        panic!("a refused call is over");
    };
    assert_eq!(refused.sentence, "closed");
    nothing_is_kept(&chain);

    buy(&chain, "buyer", "shop", Order::OwedLater("2".into()));
    let [call] = held(&chain).try_into().unwrap();
    let answer = Order::Answer {
        ticket: call.ticket,
        refused: true,
    };
    chain.submit(ada(), "shop", &answer).unwrap();
    over(&chain, "2", merged());
    chain.at(4, 40);
    assert_eq!(heard(&chain, "buyer"), []);
    assert_eq!(answers(&chain, "buyer").len(), 2);
    assert_eq!(held(&chain), []);
}

#[test]
fn an_end_nobody_asked_for_is_let_be_and_undoes_nothing() {
    let chain = chain();
    let order = Order::Later("2400".into());
    chain
        .submit(ada(), "buyer", &Buy::Unheld { order })
        .unwrap();
    chain
        .submit(ada(), "shop", &Order::Later("2400".into()))
        .unwrap();
    over(&chain, "2400", merged());
    over(&chain, "never begun", merged());
    chain.at(3, 30);
    assert_eq!(heard(&chain, "buyer"), []);
    nothing_is_kept(&chain);
}

#[test]
fn every_call_that_waits_on_one_work_hears_its_end() {
    let chain = chain();
    buy(&chain, "buyer", "shop", Order::Later("2400".into()));
    buy(&chain, "neighbour", "shop", Order::Later("2400".into()));
    buy(&chain, "buyer", "shop", Order::Later("2401".into()));
    over(&chain, "2400", merged());
    buy(&chain, "buyer", "shop", Order::Later("2400".into()));
    chain.at(6, 60);
    assert_eq!(heard(&chain, "buyer").len(), 1);
    assert_eq!(heard(&chain, "neighbour").len(), 1);
    assert_eq!(
        held(&chain).len(),
        2,
        "what was asked after the end goes on"
    );
}

#[test]
fn a_program_that_learns_of_an_open_call_may_ask_for_its_end_too() {
    let chain = chain();
    buy(&chain, "buyer", "shop", Order::Later("2400".into()));
    let [open] = held(&chain).try_into().unwrap();
    let call = AwaitedCall {
        program: "shop".into(),
        ticket: open.ticket,
    };
    chain
        .submit(ada(), "neighbour", &Buy::Follow { call })
        .unwrap();
    over(&chain, "2400", merged());
    chain.at(5, 50);
    assert_eq!(heard(&chain, "buyer").len(), 1);
    assert_eq!(heard(&chain, "neighbour").len(), 1);
    nothing_is_kept(&chain);
}

#[test]
fn a_caller_whose_run_is_gone_is_brought_the_answer_and_then_the_end() {
    let chain = chain();
    buy(&chain, "buyer", "shop", Order::OwedLater("2400".into()));
    buy(&chain, "buyer", "shop", Order::Owed);
    let [goes_on, ends] = held(&chain).try_into().unwrap();
    chain.cancel_parked("buyer");
    assert_eq!(chain.frames(), 0);
    for call in [&goes_on, &ends] {
        let answer = Order::Answer {
            ticket: call.ticket,
            refused: false,
        };
        chain.submit(ada(), "shop", &answer).unwrap();
    }
    chain.at(3, 30);
    let sold = || CallCame::Answer(Ok(b"sold".to_vec()));
    assert_eq!(
        heard(&chain, "buyer"),
        [(7, goes_on.ticket, sold()), (7, ends.ticket, sold())]
    );
    assert_eq!(held(&chain).len(), 1);
    over(&chain, "2400", merged());
    chain.at(5, 50);
    assert_eq!(
        heard(&chain, "buyer").last().unwrap(),
        &(7, goes_on.ticket, CallCame::End(merged()))
    );
    nothing_is_kept(&chain);
}

#[test]
fn work_that_hangs_on_a_call_ends_as_the_call_does() {
    let chain = chain();
    buy(&chain, "buyer", "middleman", Order::Later("2400".into()));
    buy(&chain, "buyer", "middleman", Order::AtOnce);
    assert_eq!(
        answers(&chain, "buyer"),
        [
            (Ok(b"in line".to_vec()), true),
            (Ok(b"sold".to_vec()), false)
        ]
    );
    let lost = WorkEnd::failed("change 2400 left the line");
    over(&chain, "2400", lost.clone());
    chain.at(4, 40);
    let brought = heard(&chain, "buyer");
    let [(7, _, CallCame::End(came))] = brought.as_slice() else {
        panic!("one end is brought");
    };
    assert_eq!((came.went, came), (WorkWent::Failed, &lost));
    nothing_is_kept(&chain);
}

#[test]
fn a_holder_that_refuses_keeps_the_end_and_undoes_no_work() {
    let chain = chain();
    buy(&chain, "buyer", "shop", Order::Later("2400".into()));
    let [call] = held(&chain).try_into().unwrap();
    chain.submit(ada(), "buyer", &Buy::Deaf(true)).unwrap();
    over(&chain, "2400", merged());
    chain.at(3, 30);
    let [holder] = holders(&chain, call.ticket).try_into().unwrap();
    assert_eq!(holder.refused.unwrap().sentence, "I am deaf");
    assert_eq!(heard(&chain, "buyer"), []);

    chain.submit(ada(), "buyer", &Buy::Deaf(false)).unwrap();
    let end = call.later.unwrap().end;
    let again = Op::Bring { end, after: None };
    chain.submit(ada(), PROGRAM, &again).unwrap();
    assert_eq!(
        heard(&chain, "buyer"),
        [(7, call.ticket, CallCame::End(merged()))]
    );
    nothing_is_kept(&chain);
}

#[test]
fn only_the_called_program_says_when_a_call_is_over() {
    let chain = chain();
    buy(&chain, "buyer", "shop", Order::Later("2400".into()));
    let [call] = held(&chain).try_into().unwrap();
    let claim = Order::Claim {
        ticket: call.ticket + 1,
        work: "2400".into(),
    };
    chain.submit(ada(), "shop", &claim).unwrap();
    chain.at(3, 30);
    let brought = heard(&chain, "buyer");
    let [(7, ticket, _)] = brought.as_slice() else {
        panic!("the shop ends its own work");
    };
    assert_eq!(*ticket, call.ticket);
    let end = Op::End {
        work: abi::encode(&"2400".to_owned()),
        outcome: merged(),
    };
    let refused = chain.submit(ada(), PROGRAM, &end).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}

#[test]
fn a_program_that_is_removed_ends_what_it_owed_and_what_hangs_on_it() {
    let chain = chain();
    buy(&chain, "buyer", "shop", Order::Later("2400".into()));
    buy(&chain, "buyer", "middleman", Order::Later("2401".into()));
    let stopped = Op::Stopped {
        program: "shop".into(),
    };
    chain.submit(ada(), PROGRAM, &stopped).unwrap();
    chain.at(4, 40);
    let gone = WorkEnd::failed("shop was removed before this was over");
    let heard = heard(&chain, "buyer");
    assert_eq!(heard.len(), 2);
    assert!(
        heard
            .iter()
            .all(|(_, _, came)| *came == CallCame::End(gone.clone()))
    );
    nothing_is_kept(&chain);
}

#[test]
fn a_program_that_is_removed_ends_the_calls_whose_run_was_gone_before_it_answered() {
    let chain = chain();
    let owed = LISTED + 1;
    for _ in 0..owed {
        buy(&chain, "buyer", "shop", Order::Owed);
    }
    chain.cancel_parked("buyer");
    assert_eq!(chain.frames(), 0);
    let stopped = Op::Stopped {
        program: "shop".into(),
    };
    chain.submit(ada(), PROGRAM, &stopped).unwrap();
    chain.at(6, 60);
    let heard = heard(&chain, "buyer");
    assert_eq!(heard.len() as u64, owed);
    for (_, _, came) in heard {
        let CallCame::Answer(Err(refusal)) = came else {
            panic!("the answer it owed is refused");
        };
        let why = "shop stopped while it owed this answer";
        assert_eq!(refusal.sentence, why);
    }
    nothing_is_kept(&chain);
}

#[test]
fn work_whose_last_call_was_refused_leaves_no_name_behind() {
    let chain = chain();
    buy(&chain, "buyer", "shop", Order::OwedLater("2400".into()));
    let [call] = held(&chain).try_into().unwrap();
    let refused = Order::Answer {
        ticket: call.ticket,
        refused: true,
    };
    chain.submit(ada(), "shop", &refused).unwrap();
    nothing_is_kept(&chain);
    over(&chain, "2400", merged());
    nothing_is_kept(&chain);
}
