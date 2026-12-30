//! What a connection hears of an op it sent, from a desk that answers at once, later or not at all,
//! and whose work may go on past its answer.
use awaits_contract::{CallCame, Ending, Ends as _, Op as Awaits, Resolve as _, Ticket, WorkEnd};
use borsh::BorshSerialize;

use super::*;

const LATER: &str = "@desk/7";
const CALL: u64 = 81;

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
enum Order {
    AtOnce,
    Refused,
    GoesOn(String),
    Owed,
    Answer { ticket: Ticket, refused: bool },
    AnswerAndGoOn { ticket: Ticket, work: String },
    Over { work: String, outcome: WorkEnd },
}

const OWED: Item<Vec<Ticket>> = Item::new("owed");

struct Desk;

impl Program for Desk {
    const NAME: &'static str = DESK;
    const ENDS: &'static str = "GoesOn later\n";
    type Op = Order;
    type Query = ();
    type Reply = Vec<Ticket>;

    fn execute(ctx: &ExecCtx, order: Order) -> Result<(), Error> {
        match order {
            Order::AtOnce => ctx.set_return_data(b"done".to_vec()),
            Order::Refused => return Err(invalid("closed")),
            Order::GoesOn(work) => {
                ctx.set_return_data(b"in line".to_vec());
                ctx.ending(Ending::later(&work, Some(LATER.to_owned())))?;
            }
            Order::Owed => {
                let mut owed = OWED.get(ctx)?.unwrap_or_default();
                owed.push(ctx.defer()?);
                OWED.put(ctx, &owed);
            }
            Order::Answer { ticket, refused } => {
                let answer = match refused {
                    true => Err(invalid("sold out")),
                    false => Ok(b"done".to_vec()),
                };
                ctx.resolve(ticket, answer)?;
            }
            Order::AnswerAndGoOn { ticket, work } => {
                let later = Awaits::Later {
                    ticket,
                    work: abi::encode(&work),
                    about: Some(LATER.to_owned()),
                };
                ctx.emit(awaits::PROGRAM, &later, ::program::Reply::None);
                ctx.resolve(ticket, Ok(b"in line".to_vec()))?;
            }
            Order::Over { work, outcome } => ctx.end(&work, outcome)?,
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Ticket>, Error> {
        Ok(OWED.get(ctx)?.unwrap_or_default())
    }
}

pub(super) fn desk(chain: &mut MockChain) {
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<Desk>(DESK);
}

fn sends(chain: &MockChain, token: u8, call: u64, order: &Order) -> Result<Vec<u8>, Error> {
    sent_by(chain, token, DESK, call, abi::encode(order))
}

pub(super) fn sent_to(
    chain: &MockChain,
    target: &str,
    call: u64,
    payload: Vec<u8>,
) -> Result<Vec<u8>, Error> {
    sent_by(chain, 2, target, call, payload)
}

fn sent_by(
    chain: &MockChain,
    token: u8,
    target: &str,
    call: u64,
    payload: Vec<u8>,
) -> Result<Vec<u8>, Error> {
    let op = Op::Send {
        token: hash(token),
        resource: RESOURCE.into(),
        target: target.into(),
        payload,
        call,
    };
    done(chain, &NODE, &op)
}

fn at_the_desk(chain: &MockChain, order: &Order) {
    (chain.submit(Origin::Signed(ORTHORY.to_vec()), DESK, order)).unwrap();
}

fn last_owed(chain: &MockChain) -> Ticket {
    let owed: Vec<Ticket> = chain.query(DESK, &()).unwrap();
    *owed.last().expect("the desk owes an answer")
}

fn answers(chain: &MockChain, refused: bool) {
    let ticket = last_owed(chain);
    at_the_desk(chain, &Order::Answer { ticket, refused });
}

fn asked(chain: &MockChain, by: &[u8], token: u8, call: u64) -> Result<Option<CallRow>, Error> {
    let query = Query::Called {
        token: hash(token),
        call,
    };
    match chain.query_as(Origin::Signed(by.to_vec()), PROGRAM, &query)? {
        Reply::Called(row) => Ok(row.map(|row| row.read().unwrap())),
        _ => panic!("connect answers Called with a call"),
    }
}

pub(super) fn stands(chain: &MockChain, token: u8, call: u64) -> Option<Stands> {
    let row = asked(chain, &NODE, token, call).unwrap();
    row.map(|row| row.stands)
}

fn listed(chain: &MockChain, by: &[u8], token: u8) -> Result<Vec<CallGlance>, Error> {
    let query = Query::Calls {
        token: hash(token),
        page: PageRequest::default(),
    };
    match chain.query_as(Origin::Signed(by.to_vec()), PROGRAM, &query)? {
        Reply::Calls(page) => Ok(page.items.iter().filter_map(Open::read).collect()),
        _ => panic!("connect answers Calls with calls"),
    }
}

fn hands(chain: &MockChain, by: &[u8], token: u8, call: u64) -> Result<Vec<u8>, Error> {
    let op = Op::Handed {
        token: hash(token),
        call,
    };
    done(chain, by, &op)
}

pub(super) fn over(answer: &[u8]) -> Option<Stands> {
    Some(Stands::Over {
        answer: Ok(answer.to_vec()),
        end: None,
    })
}

fn merged() -> WorkEnd {
    WorkEnd::done("change 2400 merged into main")
}

#[test]
fn an_op_answered_at_once_answers_whole_and_keeps_nothing() {
    let chain = chain();
    connected(&chain);
    let before = rows(&chain);
    assert_eq!(sends(&chain, 2, CALL, &Order::AtOnce).unwrap(), b"done");
    assert_eq!(stands(&chain, 2, CALL), None);
    let refused = sends(&chain, 2, CALL, &Order::Refused).unwrap_err();
    assert_eq!(refused.message, "closed");
    assert_eq!((rows(&chain), chain.frames()), (before, 0));
}

#[test]
fn an_answer_that_comes_later_is_kept_until_the_product_has_read_it() {
    let chain = chain();
    connected(&chain);
    let before = rows(&chain);
    assert_eq!(sends(&chain, 2, CALL, &Order::Owed).unwrap(), b"");
    let row = asked(&chain, &NODE, 2, CALL).unwrap().unwrap();
    let tag = abi::encode(&Order::Owed);
    assert_eq!((row.program.as_str(), row.op), (DESK, tag));
    assert_eq!(row.stands, Stands::Open);
    let early = refused(hands(&chain, &NODE, 2, CALL));
    assert_eq!(early, code::WRONG_STATE);
    chain.at(4, 40);
    answers(&chain, false);
    assert_eq!(stands(&chain, 2, CALL), over(b"done"));
    assert_eq!(stands(&chain, 2, CALL), over(b"done"), "it may ask again");
    hands(&chain, &NODE, 2, CALL).unwrap();
    assert_eq!(stands(&chain, 2, CALL), None);
    hands(&chain, &NODE, 2, CALL).unwrap();
    chain.at(6, 60);
    assert_eq!((rows(&chain), chain.frames()), (before, 0));
}

#[test]
fn a_refusal_that_comes_later_is_what_the_call_came_to() {
    let chain = chain();
    connected(&chain);
    sends(&chain, 2, CALL, &Order::Owed).unwrap();
    answers(&chain, true);
    let Some(Stands::Over {
        answer: Err(refusal),
        end: None,
    }) = stands(&chain, 2, CALL)
    else {
        panic!("a refused call is over")
    };
    assert_eq!(refusal.sentence, "sold out");
}

#[test]
fn work_that_goes_on_past_its_answer_is_over_once_its_end_came() {
    let chain = chain();
    connected(&chain);
    let going_on = Some(Stands::GoesOn {
        output: b"in line".to_vec(),
        about: Some(LATER.to_owned()),
    });
    let at_once = Order::GoesOn("2400".into());
    assert_eq!(sends(&chain, 2, CALL, &at_once).unwrap(), b"in line");
    assert_eq!(stands(&chain, 2, CALL), going_on);
    sends(&chain, 2, 82, &Order::Owed).unwrap();
    let ticket = last_owed(&chain);
    let work = "2400".to_owned();
    at_the_desk(&chain, &Order::AnswerAndGoOn { ticket, work });
    assert_eq!(stands(&chain, 2, 82), going_on);
    let early = refused(hands(&chain, &NODE, 2, CALL));
    assert_eq!(early, code::WRONG_STATE);
    let work = "2400".to_owned();
    let outcome = merged();
    at_the_desk(&chain, &Order::Over { work, outcome });
    chain.at(5, 50);
    let ended = Some(Stands::Over {
        answer: Ok(b"in line".to_vec()),
        end: Some(merged()),
    });
    assert_eq!(stands(&chain, 2, CALL), ended);
    assert_eq!(stands(&chain, 2, 82), ended);
    hands(&chain, &NODE, 2, CALL).unwrap();
}

#[test]
fn connects_new_code_loses_no_answer_that_was_waited_for() {
    let chain = chain();
    connected(&chain);
    sends(&chain, 2, CALL, &Order::Owed).unwrap();
    chain.cancel_parked(PROGRAM);
    assert_eq!(chain.frames(), 0);
    assert_eq!(stands(&chain, 2, CALL), Some(Stands::Open));
    answers(&chain, false);
    chain.at(4, 40);
    assert_eq!(stands(&chain, 2, CALL), over(b"done"));
}

fn second_connection(chain: &MockChain) {
    let (eddy, account) = (account_of(chain, EDDY), agent_of(chain));
    let again = signed_in(asking(eddy, Agent::Existing { account }, 6), SECOND);
    let id = request(chain, again).unwrap();
    approve(chain, EDDY, id).unwrap();
    issue(chain, verified_by(issuing(id, 6, 7, 8), SECOND)).unwrap();
}

fn agent_of(chain: &MockChain) -> AccountNumber {
    let connections = shown(chain, account_of(chain, EDDY));
    connections[0].account
}

#[test]
fn only_the_connection_that_sent_a_call_reads_its_answer_and_only_at_its_own_door() {
    let chain = chain();
    connected(&chain);
    second_connection(&chain);
    sends(&chain, 2, CALL, &Order::Owed).unwrap();
    answers(&chain, false);
    let glance = CallGlance {
        call: CALL,
        program: DESK.into(),
        since: 1,
        about: None,
        over: true,
    };
    assert_eq!(listed(&chain, &NODE, 2).unwrap(), [glance]);
    assert_eq!(stands(&chain, 7, CALL), None, "of the same account");
    assert_eq!(listed(&chain, &NODE, 7).unwrap(), []);
    hands(&chain, &NODE, 7, CALL).unwrap();
    for other in [&OTHER_DOOR[..], &STRANGER, EDDY] {
        let read = refused(asked(&chain, other, 2, CALL));
        assert_eq!(read, code::UNAUTHORIZED);
        let all = refused(listed(&chain, other, 2));
        assert_eq!(all, code::UNAUTHORIZED);
        let dropped = refused(hands(&chain, other, 2, CALL));
        assert_eq!(dropped, code::UNAUTHORIZED);
    }
    let unsigned: Result<Reply, Error> = chain.query(
        PROGRAM,
        &Query::Called {
            token: hash(2),
            call: CALL,
        },
    );
    assert_eq!(refused(unsigned), code::UNAUTHORIZED);
    assert_eq!(stands(&chain, 2, CALL), over(b"done"));
}

#[test]
fn a_connections_calls_go_along_with_a_refresh_and_end_with_the_connection() {
    let chain = chain();
    let before = rows(&chain);
    let (_, account) = connected(&chain);
    sends(&chain, 2, CALL, &Order::Owed).unwrap();
    sends(&chain, 2, 82, &Order::Owed).unwrap();
    let refresh = Op::Refresh {
        refresh: hash(3),
        client: CLIENT.into(),
        access: hash(4),
        new_refresh: hash(5),
    };
    done(&chain, &NODE, &refresh).unwrap();
    let gone = refused(asked(&chain, &NODE, 2, CALL));
    assert_eq!(gone, code::UNAUTHORIZED);
    answers(&chain, false);
    assert_eq!(stands(&chain, 4, CALL), Some(Stands::Open));
    assert_eq!(stands(&chain, 4, 82), over(b"done"));
    done(&chain, EDDY, &Op::Disconnect { account }).unwrap();
    assert_eq!(rows(&chain), before);
    let owed: Vec<Ticket> = chain.query(DESK, &()).unwrap();
    let late = Order::Answer {
        ticket: owed[0],
        refused: false,
    };
    at_the_desk(&chain, &late);
    chain.at(4, 40);
    assert_eq!((rows(&chain), chain.frames()), (before, 0));
}

#[test]
fn a_revoked_connection_leaves_no_call_behind() {
    let chain = chain();
    let before = rows(&chain);
    connected(&chain);
    sends(&chain, 2, CALL, &Order::GoesOn("2400".into())).unwrap();
    done(&chain, &NODE, &Op::Revoke { token: hash(3) }).unwrap();
    assert_eq!(rows(&chain), before);
    let work = "2400".to_owned();
    let outcome = merged();
    at_the_desk(&chain, &Order::Over { work, outcome });
    chain.at(4, 40);
    assert_eq!(rows(&chain), before);
}

#[test]
fn a_number_names_one_kept_call_of_a_connection() {
    let chain = chain();
    connected(&chain);
    second_connection(&chain);
    sends(&chain, 2, CALL, &Order::Owed).unwrap();
    let again = refused(sends(&chain, 2, CALL, &Order::AtOnce));
    assert_eq!(again, code::ALREADY_EXISTS);
    sends(&chain, 7, CALL, &Order::GoesOn("2400".into())).unwrap();
    assert_eq!(stands(&chain, 2, CALL), Some(Stands::Open));
}

#[test]
fn only_awaits_says_what_a_call_came_to() {
    let chain = chain();
    connected(&chain);
    sends(&chain, 2, CALL, &Order::Owed).unwrap();
    let mut forged = crate::examples::brought();
    let Op::Brought { brought } = &mut forged else {
        panic!("the example is of Brought")
    };
    brought.call.ticket = last_owed(&chain);
    brought.came = CallCame::Answer(Ok(b"forged".to_vec()));
    for other in [&NODE[..], EDDY] {
        assert_eq!(refused(done(&chain, other, &forged)), code::UNAUTHORIZED);
    }
    assert_eq!(stands(&chain, 2, CALL), Some(Stands::Open));
}

#[test]
#[allow(deprecated)]
fn act_answers_as_it_did_and_keeps_nothing_of_a_later_answer() {
    let chain = chain();
    connected(&chain);
    let before = rows(&chain);
    let op = Op::Act {
        token: hash(2),
        resource: RESOURCE.into(),
        target: DESK.into(),
        payload: abi::encode(&Order::Owed),
    };
    assert_eq!(done(&chain, &NODE, &op).unwrap(), b"");
    answers(&chain, false);
    assert_eq!((rows(&chain), chain.frames()), (before, 0));
}
