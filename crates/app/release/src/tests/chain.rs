//! release on a `MockChain`, where each message, its reply and all they emit run before the next:
//! beside stand-ins for attribution, which takes only a later revision, programs and crosspond
//! that refuse what those refuse, every way an arrival ends is kept and told.
use ::program::{ExecCtx, MockChain, Origin, QueryCtx, Reply as Wanted, wrong_state};
use notifications_contract::Report;
use store::{Item, Map};

use super::*;

const LAST_REPORT: Item<Report> = Item::new("report");
const LINK_CLOSED: Item<bool> = Item::new("closed");
const LAST_REQUEST: Item<u64> = Item::new("last");
const REQUESTS: Map<u64, Asked> = Map::new("requests/");

#[derive(borsh::BorshSerialize, borsh::BorshDeserialize)]
struct Asked {
    told: Vec<u8>,
    blob: BlobId,
    ended: bool,
}

struct Attribution;

impl Program for Attribution {
    const NAME: &'static str = ATTRIBUTION;
    type Op = notifications_contract::Op;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, op: notifications_contract::Op) -> Result<(), Error> {
        let notifications_contract::Op::ReportWorded { report, .. } = op else {
            return Err(Error::new(
                code::UNSUPPORTED,
                "release reports its arrivals worded",
            ));
        };
        let reported = LAST_REPORT
            .get(ctx)?
            .is_some_and(|last| report.revision <= last.revision);
        if reported {
            return Err(wrong_state("a later revision was reported"));
        }
        LAST_REPORT.put(ctx, &report);
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

struct Programs;

impl Program for Programs {
    const NAME: &'static str = "programs";
    type Op = programs::Op;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, op: programs::Op) -> Result<(), Error> {
        match op {
            programs::Op::ScheduleTold { expected, .. } if expected == Some(LIVE_CODE.get()) => {
                ctx.set_return_data(abi::encode(&LANDS));
                Ok(())
            }
            _ => Err(wrong_state("another code runs")),
        }
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

struct Crosspond;

impl Program for Crosspond {
    const NAME: &'static str = CROSSPOND;
    type Op = crosspond_contract::Op;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, op: crosspond_contract::Op) -> Result<(), Error> {
        use crosspond_contract::Op;
        match op {
            Op::Request { blob, told, .. } => {
                if LINK_CLOSED.get(ctx)?.is_some() {
                    return Err(wrong_state("the link is closed"));
                }
                let request = LAST_REQUEST.get(ctx)?.unwrap_or(0) + 1;
                LAST_REQUEST.put(ctx, &request);
                let asked = Asked {
                    told: told.expect("where to tell what became of it"),
                    blob,
                    ended: false,
                };
                REQUESTS.put(ctx, &request, &asked);
                ctx.set_return_data(abi::encode(&request));
                Ok(())
            }
            Op::Received { request } => ended(ctx, request, Carrying::Received),
            Op::Failed { request, why } => ended(ctx, request, Carrying::Failed { why }),
            Op::Cancel { request } => ended(ctx, request, Carrying::Cancelled),
            other => Err(Error::new(code::UNSUPPORTED, format!("{other:?}"))),
        }
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn ended(ctx: &ExecCtx, request: u64, state: Carrying) -> Result<(), Error> {
    let asked = REQUESTS.get(ctx, &request)?.expect("a request asked");
    if asked.ended {
        return Err(wrong_state(format!("request {request} ended already")));
    }
    let Asked { told, blob, .. } = asked;
    let carried = Carried {
        request,
        blob,
        state,
    };
    let op = [told.clone(), abi::encode(&carried)].concat();
    let over = Asked {
        told,
        blob,
        ended: true,
    };
    REQUESTS.put(ctx, &request, &over);
    ctx.emit_raw(PROGRAM, op, Wanted::Wanted);
    Ok(())
}

fn announced(blob: BlobId) -> MockChain {
    let mut chain = MockChain::founded(roles());
    chain.seat::<Attribution>(ATTRIBUTION);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<Programs>("programs");
    chain.seat::<Crosspond>(CROSSPOND);
    let host = chain.seat::<Release>(PROGRAM);
    scripted(&host);
    chain.register(PROGRAM, OWN);
    chain.hold(vec![RING as u8; 32], RING);
    follow(&host, STABLE, false);
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(blob, Params::Kept)),
    )
    .unwrap();
    host.take_emitted();
    chain
}

fn by_the_ring_account(chain: &MockChain, op: Op) {
    let ring = Origin::Signed(vec![RING as u8; 32]);
    chain.submit(ring, PROGRAM, &op).unwrap();
}

fn go(chain: &MockChain) {
    by_the_ring_account(chain, Op::Go { arrival: 1 });
}

fn crosspond(chain: &MockChain, op: crosspond_contract::Op) {
    chain.submit(Origin::Root, CROSSPOND, &op).unwrap();
}

fn received(chain: &MockChain, request: u64) {
    crosspond(chain, crosspond_contract::Op::Received { request });
}

fn rows_of(chain: &MockChain, program: &str) -> ExecCtx {
    chain.host(program).exec(MockHost::env(program))
}

fn state(chain: &MockChain) -> State {
    arrival(chain.host(PROGRAM), 1).state
}

const LANDS: u64 = 1 + programs::NOTICE;

fn is_scheduled(chain: &MockChain) {
    ends(
        chain,
        State::Scheduled { at: LANDS },
        &format!("It lands at block {LANDS}"),
    );
}

#[track_caller]
fn ends(chain: &MockChain, ended: State, said: &str) {
    assert_eq!(state(chain), ended);
    let last = LAST_REPORT.get(&rows_of(chain, ATTRIBUTION)).unwrap();
    let told: Vec<(AccountNumber, String)> = last
        .expect("a report of the arrival")
        .relations
        .into_iter()
        .map(|noted| (noted.recipient, String::from_utf8(noted.detail).unwrap()))
        .collect();
    assert_eq!(told, [(RING, format!("A new release of {CHAT}. {said}"))]);
}

#[test]
fn a_release_told_go_is_scheduled_once_its_bytes_arrive() {
    let chain = announced(NEW);
    go(&chain);
    assert_eq!(state(&chain), State::Requesting);
    received(&chain, 1);
    is_scheduled(&chain);
}

#[test]
fn a_reviewed_release_told_go_is_scheduled_or_says_why_programs_refused_it() {
    let review = || {
        let chain = announced(BREAKS);
        go(&chain);
        received(&chain, 1);
        assert!(matches!(state(&chain), State::Review { .. }));
        chain
    };
    let taken = review();
    go(&taken);
    is_scheduled(&taken);
    let refused = review();
    LIVE_CODE.set(OTHER);
    go(&refused);
    let why = "another code runs".to_owned();
    let said = format!("It could not be applied: {why}");
    ends(&refused, State::SetRefused { why }, &said);
}

#[test]
fn a_request_crosspond_refuses_fails_the_arrival() {
    let chain = announced(NEW);
    LINK_CLOSED.put(&rows_of(&chain, CROSSPOND), &true);
    go(&chain);
    let why = "crosspond refused the request: the link is closed".to_owned();
    let said = format!("It could not be fetched: {why}");
    ends(&chain, State::Failed { why }, &said);
}

#[test]
fn a_failed_fetch_fails_the_arrival_and_a_go_fetches_it_again() {
    let chain = announced(NEW);
    go(&chain);
    let why = "the other network holds it no more".to_owned();
    let failed = crosspond_contract::Op::Failed {
        request: 1,
        why: why.clone(),
    };
    crosspond(&chain, failed);
    let said = format!("It could not be fetched: {why}");
    ends(&chain, State::Failed { why }, &said);
    go(&chain);
    received(&chain, 2);
    is_scheduled(&chain);
}

#[test]
fn an_arrival_that_never_heard_its_request_end_is_withdrawn_and_told_go_again() {
    let chain = announced(NEW);
    go(&chain);
    let ended_unheard = Asked {
        told: Vec::new(),
        blob: NEW,
        ended: true,
    };
    REQUESTS.put(&rows_of(&chain, CROSSPOND), &1, &ended_unheard);
    by_the_ring_account(&chain, Op::Withdraw { arrival: 1 });
    assert_eq!(state(&chain), State::Withdrawn);
    go(&chain);
    received(&chain, 2);
    is_scheduled(&chain);
}
