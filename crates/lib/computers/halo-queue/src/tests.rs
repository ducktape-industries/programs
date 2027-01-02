//! The queue on a MockChain: a call parks until the placed node it names or claims answers, hears
//! its events in order and their end (open as delivering until then), expires by its own run or is
//! withdrawn; a queued call expires from when it was made unless a node claims it first; another
//! key, a claim by an unplaced node and an expire not from its own run are refused, and an expiry
//! clears what its stream kept.
use ::program::{
    Awaiting, Ctx, Error, MockChain, MockHost, Origin, Program, ProgramId, QueryCtx, code,
};
use abi::role::halo::HTTP_WHILE;
use abi::role::halo::http::Method;
use borsh::{BorshDeserialize, BorshSerialize};
use store::{Item, PageRequest, PageResponse};

use crate::*;

mod holds;

const WORKER: &str = "worker";
const ASKER: &str = "asker";
const NODE: [u8; 32] = [7; 32];
const UNPLACED: [u8; 32] = [8; 32];
const OTHER: [u8; 32] = [6; 32];
const OWNER_KEY: [u8; 32] = [30; 32];
const OWNER: u64 = 40;

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Work {
    Ask(Asked),
    Answer {
        id: u64,
        answer: Answer,
    },
    Events(Vec<Event>),
    End {
        id: u64,
        events: u64,
        end: End,
    },
    Expire {
        id: u64,
    },
    Queue(Queue),
    Claim {
        id: u64,
    },
    Withdraw {
        id: u64,
    },
    Hand {
        id: u64,
        node: Vec<u8>,
    },
    Requeue {
        id: u64,
        told: Vec<u8>,
    },
    Converting(Asked),
    Untimed {
        id: u64,
    },
    Lose {
        id: u64,
    },
    HandOver {
        id: u64,
        node: Vec<u8>,
    },
    AssignUntimed {
        id: u64,
        node: Vec<u8>,
        ask: Vec<u8>,
    },
    RequeueUntold {
        id: u64,
    },
    PutBackUntold {
        id: u64,
    },
    FailQueued {
        id: u64,
    },
    LoseUnplaced {
        node: Vec<u8>,
        limit: u64,
    },
    WithdrawDelivering(Delivery),
    Hold {
        id: u64,
        blobs: Vec<::program::BlobId>,
    },
    BookingRefused(Asked),
    Refused {
        id: u64,
    },
}

struct Worker;

type Look = (PageRequest, Option<(ProgramId, Delivery)>);

impl Program for Worker {
    const NAME: &'static str = WORKER;
    type Op = Work;
    type Query = Look;
    type Reply = (PageResponse<Row>, bool);

    fn query(ctx: &QueryCtx, (page, open): Look) -> Result<(PageResponse<Row>, bool), Error> {
        let open = match open {
            Some((requester, delivery)) => {
                let first = PageRequest::first(1);
                let named = delivering_calls(ctx, &requester, &delivery, &first)?;
                !named.items.is_empty()
            }
            None => false,
        };
        Ok((pending(ctx, &NODE, &page)?, open))
    }
}

impl Awaiting for Worker {
    async fn execute(ctx: Ctx, work: Work) -> Result<(), Error> {
        let expiring = |id| Work::Expire { id };
        match work {
            Work::Ask(asked) => request(&ctx, asked, expiring).await.map(drop),
            Work::Answer { id, answer: given } => answer(&ctx, id, given).await,
            Work::Events(given) => events(&ctx, given, expiring).await,
            Work::End {
                id,
                events: count,
                end: given,
            } => end(&ctx, id, count, given).await,
            Work::Expire { id } => expire(&ctx, id),
            Work::Queue(queued) => queue(&ctx, queued, expiring).await.map(drop),
            Work::Claim { id } => claim(&ctx, id, expiring).await.map(drop),
            Work::Withdraw { id } => withdraw(&ctx, id, "withdrawn".into()).await,
            Work::Hand { id, node } => hand(&ctx, id, node, b"handed".to_vec()).map(drop),
            Work::Requeue { id, told } => requeue(&ctx, id, told).await,
            Work::Converting(asked) => {
                let untimed_at_expiry = |id| Work::Untimed { id };
                request(&ctx, asked, untimed_at_expiry).await.map(drop)
            }
            Work::Untimed { id } => untimed(&ctx, id).await,
            Work::BookingRefused(asked) => {
                let refused_at_expiry = |id| Work::Refused { id };
                request(&ctx, asked, refused_at_expiry).await.map(drop)
            }
            Work::Refused { .. } => Err(invalid("this build takes no such run")),
            Work::Lose { id } => lose(&ctx, id, "lost".into()).await,
            Work::HandOver { id, node } => {
                hand_over(&ctx, id, node, b"handed over".to_vec()).map(drop)
            }
            Work::AssignUntimed { id, node, ask } => {
                let call = assign_untimed_as(&ctx, id, node, ask).await?;
                ctx.set_return_data(call.ask);
                Ok(())
            }
            Work::RequeueUntold { id } => requeue_untold(&ctx, id).await,
            Work::PutBackUntold { id } => put_back_untold(&ctx, id).await,
            Work::Hold { id, blobs } => hold(&ctx, id, &blobs),
            Work::FailQueued { id } => fail_queued(&ctx, id, "none can".into()).await,
            Work::WithdrawDelivering(delivery) => {
                withdraw_delivering(&ctx, &delivery).await.map(drop)
            }
            Work::LoseUnplaced { node, limit } => {
                let lost = left_by(&ctx, &node, limit)?;
                for id in &lost.0 {
                    lose_left(&ctx, &node, *id).await?;
                }
                ctx.set_return_data(abi::encode(&lost));
                Ok(())
            }
        }
    }
}

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Ask {
    Call(Asked),
    Heard(Event),
    Batch(Vec<Event>),
    Queue(Queue),
    Converting(Asked),
    BookingRefused(Asked),
    Withdraw(Delivery),
    WithdrawUnawaited(Delivery),
}

type Answers = Vec<Result<Vec<u8>, Error>>;

const ANSWERS: Item<Answers> = Item::new("answers");
const HEARD: Item<Vec<Event>> = Item::new("heard");

struct Asker;

impl Program for Asker {
    const NAME: &'static str = ASKER;
    type Op = Ask;
    type Query = ();
    type Reply = (Answers, Vec<Event>);

    fn query(ctx: &QueryCtx, (): ()) -> Result<(Answers, Vec<Event>), Error> {
        let answers = ANSWERS.get(ctx)?.unwrap_or_default();
        Ok((answers, HEARD.get(ctx)?.unwrap_or_default()))
    }
}

impl Awaiting for Asker {
    async fn execute(ctx: Ctx, ask: Ask) -> Result<(), Error> {
        let heard = match ask {
            Ask::Call(asked) => return called(&ctx, Work::Ask(asked)).await,
            Ask::Queue(queued) => return called(&ctx, Work::Queue(queued)).await,
            Ask::Converting(asked) => return called(&ctx, Work::Converting(asked)).await,
            Ask::BookingRefused(asked) => return called(&ctx, Work::BookingRefused(asked)).await,
            Ask::Withdraw(delivery) => {
                let withdrawn = Work::WithdrawDelivering(delivery);
                return ctx
                    .call_raw(WORKER, abi::encode(&withdrawn))
                    .await
                    .map(drop);
            }
            Ask::WithdrawUnawaited(delivery) => {
                let withdrawn = Work::WithdrawDelivering(delivery);
                ctx.emit(WORKER, &withdrawn, ::program::Reply::None);
                return Ok(());
            }
            Ask::Heard(event) => vec![event],
            Ask::Batch(events) => events,
        };
        if ctx.env().sending_program()? != WORKER {
            return Err(::program::unauthorized("events come from the worker"));
        }
        let mut kept = HEARD.get(&ctx)?.unwrap_or_default();
        kept.extend(heard);
        HEARD.put(&ctx, &kept);
        Ok(())
    }
}

async fn called(ctx: &Ctx, work: Work) -> Result<(), Error> {
    let answer = ctx.call_raw(WORKER, abi::encode(&work)).await;
    let mut answers = ANSWERS.get(ctx)?.unwrap_or_default();
    answers.push(answer);
    ANSWERS.put(ctx, &answers);
    Ok(())
}

fn tag(ask: &Ask) -> Vec<u8> {
    abi::encode(ask)[..1].to_vec()
}

fn chain() -> MockChain {
    let mut chain = MockChain::founded(MockHost::roles());
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<HoldsEveryBlobAsCode>("blobs");
    chain.seat::<programs_role::mock::Rostered>(abi::role::PROGRAMS);
    chain.seat_awaiting::<Worker>(WORKER);
    chain.seat_awaiting::<Asker>(ASKER);
    chain
        .init(halo::PROGRAM, &halo::Genesis::default())
        .unwrap();
    chain.hold(OWNER_KEY.to_vec(), OWNER);
    for node in [NODE, UNPLACED] {
        let register = halo::Op::Register { owner: OWNER };
        chain
            .submit(Origin::Signed(node.to_vec()), halo::PROGRAM, &register)
            .unwrap();
        let claim = halo::Op::Claim {
            node: node.to_vec(),
        };
        chain
            .submit(Origin::Signed(OWNER_KEY.to_vec()), halo::PROGRAM, &claim)
            .unwrap();
    }
    serves(&chain, &NODE);
    chain
}

fn serves(chain: &MockChain, node: &[u8]) {
    chain.register("valset", 9_999);
    halo::mock::needs(chain, WORKER, &[]);
    halo::mock::serves(chain, &OWNER_KEY, node, WORKER, &[]);
}

fn asked(node: [u8; 32], delivery: Delivery, wait: Option<u64>) -> Asked {
    Asked {
        ask: b"work".to_vec(),
        node: node.to_vec(),
        delivery,
        wait,
    }
}

fn ask(chain: &MockChain, asked: Asked) {
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), ASKER, &Ask::Call(asked))
        .unwrap();
}

fn work(chain: &MockChain, key: [u8; 32], work: &Work) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Signed(key.to_vec()), WORKER, work)
}

fn asker(chain: &MockChain) -> (Answers, Vec<Event>) {
    chain.query(ASKER, &()).unwrap()
}

fn pending_rows(chain: &MockChain) -> Vec<Row> {
    let look: Look = (PageRequest::first(10), None);
    let (page, _): (PageResponse<Row>, bool) = chain.query(WORKER, &look).unwrap();
    page.items
}

fn pending_ids(chain: &MockChain) -> Vec<u64> {
    pending_rows(chain).iter().map(|row| row.id).collect()
}

fn open(chain: &MockChain, requester: &ProgramId, delivery: &Delivery) -> bool {
    let look: Look = (
        PageRequest::first(1),
        Some((requester.clone(), delivery.clone())),
    );
    let (_, open): (PageResponse<Row>, bool) = chain.query(WORKER, &look).unwrap();
    open
}

fn event(seq: u64, data: &[u8]) -> Event {
    Event {
        id: 1,
        seq,
        data: data.to_vec(),
    }
}

#[test]
fn a_call_parks_until_its_placed_node_answers_and_another_key_is_refused() {
    let chain = chain();
    ask(&chain, asked(NODE, Delivery::Whole, None));
    assert_eq!(pending_ids(&chain), [1]);
    let done = Work::Answer {
        id: 1,
        answer: Answer::Output(b"done".to_vec()),
    };
    let same_block = work(&chain, NODE, &done).unwrap_err();
    assert_eq!(same_block.code, code::WRONG_STATE);
    chain.at(2, 0);
    let stranger = work(&chain, UNPLACED, &done).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    assert!(asker(&chain).0.is_empty());
    work(&chain, NODE, &done).unwrap();
    let [answered] = asker(&chain).0.try_into().unwrap();
    assert_eq!(answered.unwrap(), b"done");
    assert!(pending_ids(&chain).is_empty());
    let late = work(&chain, NODE, &done).unwrap_err();
    assert_eq!(late.code, code::NOT_FOUND);
}

#[test]
fn a_request_goes_to_the_node_its_caller_elected() {
    let chain = chain();
    ask(&chain, asked(UNPLACED, Delivery::Whole, None));
    assert!(asker(&chain).0.is_empty());
    chain.at(2, 0);
    let done = Work::Answer {
        id: 1,
        answer: Answer::Output(b"done".to_vec()),
    };
    work(&chain, UNPLACED, &done).unwrap();
    let [answered] = asker(&chain).0.try_into().unwrap();
    assert_eq!(answered.unwrap(), b"done");
}

#[test]
fn an_expiry_while_events_wait_clears_the_stream_and_what_came_early() {
    let chain = chain();
    let deliver = tag(&Ask::Heard(event(0, b"")));
    ask(&chain, asked(NODE, Delivery::Events { deliver }, Some(3)));
    chain.at(2, 0);
    work(
        &chain,
        NODE,
        &Work::Events(vec![event(1, b"b"), event(2, b"c")]),
    )
    .unwrap();
    let kept = |chain: &MockChain| {
        let ctx = chain.host(WORKER).query(chain.env(WORKER));
        let early = state::EARLY
            .scan(&ctx, state::EARLY.prefix_of(&1u64))
            .unwrap();
        (state::STREAMS.has(&ctx, &1), early.len())
    };
    assert_eq!(kept(&chain), (true, 2));
    chain.at(2 + 3 + 1, 0);
    let [expired] = asker(&chain).0.try_into().unwrap();
    assert_eq!(expired.unwrap_err().code.as_str(), EXPIRED);
    assert_eq!(kept(&chain), (false, 0));
}

#[test]
fn events_reach_the_asker_in_order_and_their_end_answers_the_call() {
    let chain = chain();
    let deliver = tag(&Ask::Heard(event(0, b"")));
    let delivery = Delivery::Events { deliver };
    ask(&chain, asked(NODE, delivery.clone(), None));
    let requester = pending_rows(&chain)[0].requester.clone();
    assert!(open(&chain, &requester, &delivery));
    let other = Delivery::Events { deliver: vec![9] };
    assert!(
        !open(&chain, &requester, &other),
        "another delivery is not open"
    );
    chain.at(2, 0);
    let early = Work::Events(vec![event(1, b"b"), event(0, b"a")]);
    work(&chain, NODE, &early).unwrap();
    let ended = Work::End {
        id: 1,
        events: 3,
        end: End::Complete(b"ok".to_vec()),
    };
    work(&chain, NODE, &ended).unwrap();
    assert!(asker(&chain).0.is_empty());
    work(&chain, NODE, &Work::Events(vec![event(2, b"c")])).unwrap();
    let (answers, heard) = asker(&chain);
    let data: Vec<&[u8]> = heard.iter().map(|event| event.data.as_slice()).collect();
    assert_eq!(data, [b"a".as_slice(), b"b", b"c"]);
    let [answered] = answers.try_into().unwrap();
    assert_eq!(answered.unwrap(), b"ok");
    assert!(
        !open(&chain, &requester, &delivery),
        "its end closes the delivery"
    );
}

#[test]
fn a_named_call_its_node_streams_tells_its_asker_nothing_and_is_answered_by_its_end() {
    let chain = chain();
    let name = b"tests".to_vec();
    ask(&chain, asked(NODE, Delivery::Named { name }, None));
    ask(&chain, asked(NODE, Delivery::Whole, None));
    chain.at(2, 0);
    let on_the_way = Work::Events(vec![event(0, b"a")]);
    work(&chain, NODE, &on_the_way).unwrap();
    let ended = |id| Work::End {
        id,
        events: 1,
        end: End::Complete(b"ok".to_vec()),
    };
    work(&chain, NODE, &ended(1)).unwrap();
    let (answers, heard) = asker(&chain);
    assert!(heard.is_empty(), "{heard:?}");
    let [answered] = answers.try_into().unwrap();
    assert_eq!(answered.unwrap(), b"ok");
    let unnamed = work(&chain, NODE, &ended(2)).unwrap_err();
    assert_eq!(unnamed.code, code::WRONG_STATE);
}

#[test]
fn a_batch_delivery_hands_the_asker_each_ready_run_at_once() {
    let chain = chain();
    let deliver = tag(&Ask::Batch(Vec::new()));
    ask(&chain, asked(NODE, Delivery::Batches { deliver }, None));
    chain.at(2, 0);
    let batch = Work::Events(vec![event(0, b"a"), event(1, b"b")]);
    work(&chain, NODE, &batch).unwrap();
    assert_eq!(asker(&chain).1.len(), 2);
    let cut = Work::End {
        id: 1,
        events: 2,
        end: End::Cut("the process died".into()),
    };
    work(&chain, NODE, &cut).unwrap();
    let [answered] = asker(&chain).0.try_into().unwrap();
    assert_eq!(answered.unwrap_err().code.as_str(), CUT);
}

#[test]
fn an_unanswered_request_expires_by_its_own_run_alone() {
    let chain = chain();
    ask(&chain, asked(NODE, Delivery::Whole, Some(3)));
    let signed = work(&chain, OWNER_KEY, &Work::Expire { id: 1 }).unwrap_err();
    assert_eq!(signed.code, code::UNAUTHORIZED);
    chain.at(4, 0);
    assert!(asker(&chain).0.is_empty());
    chain.at(5, 0);
    let [expired] = asker(&chain).0.try_into().unwrap();
    assert_eq!(expired.unwrap_err().code.as_str(), EXPIRED);
    assert!(pending_ids(&chain).is_empty());
}

fn how_many_wait(chain: &MockChain) -> u64 {
    let ctx = chain.host(WORKER).query(chain.env(WORKER));
    crate::how_many_wait(&ctx).unwrap()
}

fn queued(chain: &MockChain, wait: Option<u64>, unclaimed: Option<u64>) {
    let queued = Queue {
        ask: b"work".to_vec(),
        delivery: Delivery::Whole,
        wait,
        unclaimed,
    };
    chain
        .submit(
            Origin::Signed(OWNER_KEY.to_vec()),
            ASKER,
            &Ask::Queue(queued),
        )
        .unwrap();
}

#[test]
fn a_queued_request_waits_for_a_placed_node_to_claim_it_and_expires_from_the_claim() {
    let chain = chain();
    queued(&chain, Some(3), Some(3));
    assert!(pending_ids(&chain).is_empty());
    let claim = Work::Claim { id: 1 };
    let unplaced = work(&chain, UNPLACED, &claim).unwrap_err();
    assert_eq!(unplaced.code, code::NOT_FOUND);
    chain.at(3, 0);
    work(&chain, NODE, &claim).unwrap();
    assert_eq!(pending_ids(&chain), [1]);
    let again = work(&chain, NODE, &claim).unwrap_err();
    assert_eq!(again.code, code::NOT_FOUND);
    let done = Work::Answer {
        id: 1,
        answer: Answer::Output(b"done".to_vec()),
    };
    let same_block = work(&chain, NODE, &done).unwrap_err();
    assert_eq!(same_block.code, code::WRONG_STATE);
    chain.at(6, 0);
    assert!(
        asker(&chain).0.is_empty(),
        "the claim cancelled the queued expiry"
    );
    chain.at(7, 0);
    let [expired] = asker(&chain).0.try_into().unwrap();
    assert_eq!(expired.unwrap_err().code.as_str(), EXPIRED);
}

#[test]
fn how_many_wait_is_kept_as_each_comes_goes_and_comes_back() {
    let chain = chain();
    assert_eq!(how_many_wait(&chain), 0);
    queued(&chain, None, None);
    queued(&chain, None, None);
    assert_eq!(how_many_wait(&chain), 2);
    counts_anew(&chain.host(WORKER).exec(chain.env(WORKER)));
    assert_eq!(how_many_wait(&chain), 2, "older code kept no count");
    chain.at(3, 0);
    work(&chain, NODE, &Work::Claim { id: 1 }).unwrap();
    assert_eq!(how_many_wait(&chain), 1);
    chain.at(4, 0);
    let told = Work::Requeue {
        id: 1,
        told: Vec::new(),
    };
    work(&chain, NODE, &told).unwrap();
    assert_eq!(how_many_wait(&chain), 2);
}

#[test]
fn a_queued_request_no_node_claims_expires_from_when_it_was_made() {
    let chain = chain();
    queued(&chain, Some(3), Some(3));
    chain.at(4, 0);
    assert!(asker(&chain).0.is_empty());
    chain.at(5, 0);
    let [expired] = asker(&chain).0.try_into().unwrap();
    assert_eq!(expired.unwrap_err().code.as_str(), EXPIRED);
    let gone = work(&chain, NODE, &Work::Claim { id: 1 }).unwrap_err();
    assert_eq!(gone.code, code::NOT_FOUND);
}

#[test]
fn a_queued_request_with_no_unclaimed_bound_waits_past_the_unheard_wait_for_a_claim() {
    let chain = chain();
    queued(&chain, Some(3), None);
    chain.at(80, 0);
    assert!(asker(&chain).0.is_empty(), "nothing expired it unclaimed");
    work(&chain, NODE, &Work::Claim { id: 1 }).unwrap();
    assert_eq!(pending_ids(&chain), [1]);
}

#[test]
fn an_unclaimed_request_is_withdrawn_and_then_no_node_claims_it() {
    let chain = chain();
    queued(&chain, None, None);
    work(&chain, OWNER_KEY, &Work::Withdraw { id: 1 }).unwrap();
    let [withdrawn] = asker(&chain).0.try_into().unwrap();
    assert_eq!(withdrawn.unwrap_err().code.as_str(), WITHDRAWN);
    let gone = work(&chain, NODE, &Work::Claim { id: 1 }).unwrap_err();
    assert_eq!(gone.code, code::NOT_FOUND);
    chain.at(80, 0);
    assert_eq!(asker(&chain).0.len(), 1, "its expiry went with it");
}

fn placed_other(chain: &MockChain) {
    let register = halo::Op::Register { owner: OWNER };
    chain
        .submit(Origin::Signed(OTHER.to_vec()), halo::PROGRAM, &register)
        .unwrap();
    let claim = halo::Op::Claim {
        node: OTHER.to_vec(),
    };
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), halo::PROGRAM, &claim)
        .unwrap();
    serves(chain, &OTHER);
}

#[test]
fn a_node_hands_a_request_it_has_not_streamed_to_another_placed_node_which_answers_it() {
    let chain = chain();
    placed_other(&chain);
    ask(&chain, asked(NODE, Delivery::Whole, None));
    chain.at(2, 0);
    let to = |node: [u8; 32]| Work::Hand {
        id: 1,
        node: node.to_vec(),
    };
    let stranger = work(&chain, OTHER, &to(OTHER)).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    work(&chain, NODE, &to(OTHER)).unwrap();
    assert!(pending_ids(&chain).is_empty());
    let done = Work::Answer {
        id: 1,
        answer: Answer::Output(b"done".to_vec()),
    };
    assert_eq!(
        work(&chain, OTHER, &done).unwrap_err().code,
        code::WRONG_STATE
    );
    chain.at(3, 0);
    assert_eq!(
        work(&chain, NODE, &done).unwrap_err().code,
        code::UNAUTHORIZED
    );
    work(&chain, OTHER, &done).unwrap();
    let [answered] = asker(&chain).0.try_into().unwrap();
    assert_eq!(answered.unwrap(), b"done");
}

#[test]
fn a_request_that_delivered_events_is_not_handed_on() {
    let chain = chain();
    placed_other(&chain);
    let deliver = Delivery::Events {
        deliver: tag(&Ask::Heard(event(0, b""))),
    };
    ask(&chain, asked(NODE, deliver, None));
    chain.at(2, 0);
    work(&chain, NODE, &Work::Events(vec![event(0, b"a")])).unwrap();
    let hand = Work::Hand {
        id: 1,
        node: OTHER.to_vec(),
    };
    assert_eq!(
        work(&chain, NODE, &hand).unwrap_err().code,
        code::WRONG_STATE
    );
    assert_eq!(pending_ids(&chain), [1]);
}

#[test]
fn a_node_puts_a_claimed_request_back_in_the_queue_telling_its_asker_and_a_claim_runs_it_again() {
    let chain = chain();
    let deliver = tag(&Ask::Heard(event(0, b"")));
    let queue = Queue {
        ask: b"work".to_vec(),
        delivery: Delivery::Events { deliver },
        wait: Some(3),
        unclaimed: None,
    };
    let asker_key = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(asker_key, ASKER, &Ask::Queue(queue)).unwrap();
    chain.at(3, 0);
    work(&chain, NODE, &Work::Claim { id: 1 }).unwrap();
    chain.at(4, 0);
    work(&chain, NODE, &Work::Events(vec![event(0, b"alive")])).unwrap();
    let told = Work::Requeue {
        id: 1,
        told: b"evicted".to_vec(),
    };
    let other = work(&chain, OTHER, &told).unwrap_err();
    assert_eq!(other.code, code::UNAUTHORIZED);
    work(&chain, NODE, &told).unwrap();
    assert!(pending_ids(&chain).is_empty());
    let heard: Vec<Vec<u8>> = asker(&chain).1.into_iter().map(|said| said.data).collect();
    assert_eq!(heard, [b"alive".to_vec(), b"evicted".to_vec()]);
    chain.at(20, 0);
    assert!(
        asker(&chain).0.is_empty(),
        "the requeue cancelled the claim's expiry"
    );
    work(&chain, NODE, &Work::Claim { id: 1 }).unwrap();
    assert_eq!(pending_ids(&chain), [1]);
    chain.at(21, 0);
    work(&chain, NODE, &Work::Events(vec![event(0, b"again")])).unwrap();
    let heard = asker(&chain).1;
    assert_eq!(
        heard.last().unwrap().data,
        b"again",
        "a restarted stream is heard from 0"
    );
}

#[test]
fn a_node_that_lost_a_request_ends_it_with_the_lost_code_whole_or_streamed() {
    let chain = chain();
    ask(&chain, asked(NODE, Delivery::Whole, None));
    let deliver = tag(&Ask::Heard(event(0, b"")));
    ask(&chain, asked(NODE, Delivery::Events { deliver }, None));
    chain.at(2, 0);
    let whole = Work::Answer {
        id: 1,
        answer: Answer::Lost("the halo restarted".into()),
    };
    work(&chain, NODE, &whole).unwrap();
    let second = Event {
        id: 2,
        ..event(0, b"a")
    };
    work(&chain, NODE, &Work::Events(vec![second])).unwrap();
    let streamed = Work::End {
        id: 2,
        events: 1,
        end: End::Lost("the halo restarted".into()),
    };
    work(&chain, NODE, &streamed).unwrap();
    let (answers, heard) = asker(&chain);
    let codes: Vec<String> = answers
        .into_iter()
        .map(|answer| answer.unwrap_err().code.as_str().to_owned())
        .collect();
    assert_eq!(codes, [NODE_LOST, NODE_LOST]);
    assert_eq!(heard.len(), 1);
    assert!(pending_ids(&chain).is_empty());
    chain.at(70, 0);
    assert_eq!(asker(&chain).0.len(), 2, "no expiry is left behind");
}

#[test]
fn a_claimed_request_stays_assigned_to_its_node_until_it_is_requeued_or_ended() {
    let chain = chain();
    let deliver = tag(&Ask::Heard(event(0, b"")));
    let queue = Queue {
        ask: b"work".to_vec(),
        delivery: Delivery::Events { deliver },
        wait: Some(3),
        unclaimed: None,
    };
    let asker_key = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(asker_key, ASKER, &Ask::Queue(queue)).unwrap();
    assert!(pending_ids(&chain).is_empty());
    chain.at(3, 0);
    work(&chain, NODE, &Work::Claim { id: 1 }).unwrap();
    chain.at(4, 0);
    assert_eq!(pending_ids(&chain), [1]);
    let restarted = Work::Requeue {
        id: 1,
        told: b"restarted".to_vec(),
    };
    work(&chain, NODE, &restarted).unwrap();
    assert!(pending_ids(&chain).is_empty());
    chain.at(5, 0);
    work(&chain, NODE, &Work::Claim { id: 1 }).unwrap();
    chain.at(6, 0);
    assert_eq!(pending_ids(&chain), [1]);
    let ended = Work::End {
        id: 1,
        events: 0,
        end: End::Lost("the halo restarted".into()),
    };
    work(&chain, NODE, &ended).unwrap();
    assert!(pending_ids(&chain).is_empty());
}

fn call_at(id: u64, assigned: u64) -> Call {
    Call {
        id,
        requester: "harness".into(),
        ask: Vec::new(),
        node: NODE.to_vec(),
        delivery: Delivery::Events { deliver: vec![1] },
        assigned,
    }
}

fn ids(calls: Vec<Call>) -> Vec<u64> {
    calls.into_iter().map(|call| call.id).collect()
}

#[test]
fn a_window_holds_the_calls_assigned_in_it_and_a_load_seed_loses_the_ones_before_the_load() {
    let calls = || vec![call_at(1, 3), call_at(2, 5), call_at(3, 6)];
    assert_eq!(ids(in_window(calls(), 3, 5)), [2]);
    assert_eq!(ids(in_window(calls(), 5, 6)), [3]);
    let (due, left) = split_at_load(calls(), 5, 6);
    assert_eq!((ids(due), ids(left)), (vec![3], vec![1, 2]));
}

#[test]
fn the_calls_a_follow_names_are_the_assigned_keys_its_writes_add() {
    let key = |id: u64| crate::state::ASSIGNED.key(&(NODE.to_vec(), id));
    let writes = vec![
        (key(4), Some(Vec::new())),
        (key(5), None),
        (b"queue/queued/x".to_vec(), Some(Vec::new())),
    ];
    assert_eq!(crate::assigned_ids(crate::added(writes)).unwrap(), [4]);
    assert!(assigned_to(&NODE).starts_with(b"queue/assigned/"));
    assert!(key(4).starts_with(&assigned_to(&NODE)));
    assert!(!key(4).starts_with(&assigned_to(&OTHER)));
}

#[test]
fn the_calls_a_follow_of_the_queue_names_are_the_rows_it_put_and_never_one_that_left() {
    use abi::role::halo::{Event as Handed, Seeding};
    const QUEUE: u32 = 3;
    let key = |id: u64| crate::state::QUEUED.key(&id);
    assert!(key(4).starts_with(&queued_rows()));
    let writes = || {
        vec![
            (key(4), Some(Vec::new())),
            (key(5), None),
            (b"routed/x".to_vec(), Some(Vec::new())),
        ]
    };
    let changed = |id| Handed::Changed {
        id,
        since: 5,
        height: 6,
        writes: writes(),
    };
    let unanswered = Handed::Unanswered {
        id: QUEUE,
        since: 5,
        height: 6,
        why: "the node stopped".to_owned(),
        writes: writes(),
    };
    let seeded = Handed::Seeded {
        id: QUEUE,
        since: 5,
        height: 6,
        entries: vec![(key(4), Vec::new()), (key(6), Vec::new())],
        after: Seeding::Load,
    };
    let ids = |event: &Handed| crate::queued_ids(event, QUEUE).unwrap();
    assert_eq!(ids(&changed(QUEUE)), [4]);
    assert_eq!(ids(&unanswered), [4]);
    assert_eq!(ids(&seeded), [4, 6]);
    assert!(ids(&changed(FOLLOWED)).is_empty());
    assert!(ids(&Handed::Placed { id: 5 }).is_empty());
}

#[test]
fn the_calls_a_load_left_and_the_ones_a_refused_run_left_stay_apart_until_asked_as_one() {
    let mut assigned = Assigned {
        due: vec![call_at(3, 6)],
        left: vec![call_at(1, 2)],
        refused: vec![(call_at(2, 4), "refused".to_owned())],
    };
    let lost = assigned.lost("restarted");
    let named: Vec<(u64, &str)> = lost
        .iter()
        .map(|(call, why)| (call.id, why.as_str()))
        .collect();
    assert_eq!(named, [(1, "restarted"), (2, "refused")]);
    assert_eq!(ids(assigned.due), [3]);
    assert!(assigned.left.is_empty() && assigned.refused.is_empty());
}

fn node_of(chain: &MockChain) -> MockHost {
    let node = MockHost::placed();
    let worker = chain.host(WORKER).clone();
    let scanned: ::program::Sibling = Box::new(move |_, request| {
        let scan: abi::Scan = abi::decode(request).expect("a node asks a scan of rows");
        let rows = (worker.borrow().state.iter())
            .filter(|(key, _)| scan.admits(key))
            .map(|(key, value)| abi::role::halo::Row {
                key: key.clone(),
                value: value.clone(),
            })
            .collect();
        Ok(abi::encode(&abi::role::halo::Rows { rows, next: None }))
    });
    node.borrow_mut().siblings.insert(WORKER.into(), scanned);
    node
}

fn handed_again(chain: &MockChain, call: u64) -> Vec<(u64, String)> {
    let key = state::ASSIGNED.key(&(NODE.to_vec(), call));
    let unanswered = abi::role::halo::Event::Unanswered {
        id: FOLLOWED,
        since: 0,
        height: 100,
        why: "refused".to_owned(),
        writes: vec![(key, Some(Vec::new()))],
    };
    let ctx = node_of(chain).exec(MockHost::env(WORKER));
    let assigned = placed_assigned(&ctx, unanswered)
        .unwrap()
        .expect("the follow of assigned calls was handed");
    assert!(assigned.due.is_empty() && assigned.left.is_empty());
    (assigned.refused.into_iter())
        .map(|(row, why)| (row.id, why))
        .collect()
}

#[test]
fn a_refused_runs_call_is_handed_again_while_it_is_open_and_never_once_the_chain_closed_it() {
    let answered = chain();
    ask(&answered, asked(NODE, Delivery::Whole, Some(3)));
    let open = [(1, "refused".to_owned())];
    assert_eq!(handed_again(&answered, 1), open);
    answered.at(3, 0);
    work(&answered, NODE, &done(1)).unwrap();
    assert_eq!(handed_again(&answered, 1), []);

    let expired = chain();
    ask(&expired, asked(NODE, Delivery::Whole, Some(3)));
    assert_eq!(handed_again(&expired, 1), open);
    expired.at(5, 0);
    assert_eq!(handed_again(&expired, 1), []);
}

struct AsksOutside;

impl Program for AsksOutside {
    const NAME: &'static str = WORKER;
    type Op = u64;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for AsksOutside {
    async fn execute(ctx: Ctx, call: u64) -> Result<(), Error> {
        let head = Head {
            method: Method::Get,
            target: "https://example.com/".to_owned(),
            headers: Vec::new(),
        };
        let opened = placed_http_open(&ctx, &NODE, call, &head, b"").await;
        opened.map(drop)
    }
}

fn row_a_request_goes_on_for(call: u64) -> While {
    let opened = Opened {
        status: 200,
        headers: Vec::new(),
        stream: 1,
    };
    let (ran, calls) =
        MockHost::placed().run_placed::<AsksOutside>(&call, |_| Ok(abi::encode(&opened)));
    ran.unwrap();
    let [asked] = calls.as_slice() else {
        panic!("{calls:?}");
    };
    assert_eq!(asked.target, HTTP_WHILE);
    let (row, _, _): (While, Head, Vec<u8>) = abi::decode(&asked.payload).unwrap();
    row
}

#[test]
fn a_request_sent_for_a_call_goes_on_for_a_row_that_goes_however_the_call_is_over_on_its_node() {
    let row = row_a_request_goes_on_for(1);
    assert_eq!((&*row.program, &row.under), (WORKER, &assigned_to(&NODE)));
    assert!(row.key.starts_with(&row.under));
    let named = || Delivery::Named {
        name: b"call".to_vec(),
    };
    let over: [fn(&MockChain, Delivery); 4] = [
        |chain, _| {
            chain.at(3, 0);
            work(chain, NODE, &done(1)).unwrap();
        },
        |chain, _| {
            chain.at(5, 0);
        },
        |chain, named| {
            let withdraw = Ask::Withdraw(named);
            chain
                .submit(Origin::Signed(OWNER_KEY.to_vec()), ASKER, &withdraw)
                .unwrap();
        },
        |chain, _| {
            placed_other(chain);
            chain.at(2, 0);
            let node = OTHER.to_vec();
            work(chain, NODE, &Work::Hand { id: 1, node }).unwrap();
        },
    ];
    for ends in over {
        let chain = chain();
        ask(&chain, asked(NODE, named(), Some(3)));
        let stands = || chain.host(WORKER).borrow().state.contains_key(&row.key);
        assert!(stands());
        ends(&chain, named());
        assert!(!stands());
    }
}

fn call_with_no_expiry(chain: &MockChain, id: u64, node: [u8; 32], delivery: Delivery) {
    let queue = Queue {
        ask: b"asked".to_vec(),
        delivery,
        wait: None,
        unclaimed: None,
    };
    let asker_key = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(asker_key, ASKER, &Ask::Queue(queue)).unwrap();
    let ask = b"work".to_vec();
    let assign = Work::AssignUntimed {
        id,
        node: node.to_vec(),
        ask,
    };
    work(chain, node, &assign).unwrap();
}

fn kept_as(chain: &MockChain, id: u64) -> (bool, bool) {
    let ctx = chain.host(WORKER).query(chain.env(WORKER));
    let timed = state::REQUESTS.get(&ctx, &id).unwrap().is_some();
    let untimed = state::CALLS.get(&ctx, &id).unwrap().is_some();
    (timed, untimed)
}

fn calls_on(chain: &MockChain, node: [u8; 32]) -> Vec<(u64, Vec<u8>)> {
    let ctx = chain.host(WORKER).query(chain.env(WORKER));
    let page = pending_calls(&ctx, &node, &PageRequest::first(10)).unwrap();
    page.items
        .into_iter()
        .map(|call| (call.id, call.ask))
        .collect()
}

fn booked(chain: &MockChain, entry: scheduler_role::EntryId) -> bool {
    let asked = scheduler_role::Query::Entry { id: entry };
    let scheduler_role::Reply::Entry(entry) = chain.query(::scheduler::PROGRAM, &asked).unwrap();
    entry.is_some()
}

fn done(id: u64) -> Work {
    Work::Answer {
        id,
        answer: Answer::Output(b"done".to_vec()),
    }
}

#[test]
fn a_call_with_no_expiry_stays_open_past_any_height_until_its_node_answers() {
    let chain = chain();
    call_with_no_expiry(&chain, 1, NODE, Delivery::Whole);
    assert_eq!(kept_as(&chain, 1), (false, true));
    assert_eq!(calls_on(&chain, NODE), [(1, b"work".to_vec())]);
    chain.at(10_000, 0);
    assert!(asker(&chain).0.is_empty(), "no clock ends it");
    let stranger = work(&chain, UNPLACED, &done(1)).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    work(&chain, NODE, &done(1)).unwrap();
    let [answered] = asker(&chain).0.try_into().unwrap();
    assert_eq!(answered.unwrap(), b"done");
    assert_eq!(kept_as(&chain, 1), (false, false));
}

#[test]
fn pending_answers_every_call_and_one_with_no_expiry_names_none() {
    let chain = chain();
    ask(&chain, asked(NODE, Delivery::Whole, Some(3)));
    call_with_no_expiry(&chain, 2, NODE, Delivery::Whole);
    let expiries: Vec<bool> = pending_rows(&chain)
        .iter()
        .map(|row| row.expiry == NO_EXPIRY)
        .collect();
    assert_eq!(expiries, [false, true]);
    let every: Vec<u64> = calls_on(&chain, NODE)
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(every, [1, 2]);
}

#[test]
fn a_call_with_no_wait_named_is_open_a_thousand_blocks_on_and_its_late_answer_reaches_the_asker() {
    let chain = chain();
    ask(&chain, asked(NODE, Delivery::Whole, None));
    queued(&chain, None, None);
    work(&chain, NODE, &Work::Claim { id: 2 }).unwrap();
    chain.at(1_001, 0);
    assert!(asker(&chain).0.is_empty(), "no number of blocks ends it");
    assert_eq!(pending_ids(&chain), [1, 2]);
    work(&chain, NODE, &done(1)).unwrap();
    work(&chain, NODE, &done(2)).unwrap();
    let answers: Vec<Vec<u8>> = asker(&chain).0.into_iter().map(Result::unwrap).collect();
    assert_eq!(answers, [b"done", b"done"]);
}

#[test]
fn its_requester_withdraws_a_streamed_call_by_its_delivery_claimed_or_not() {
    let chain = chain();
    let deliver = tag(&Ask::Heard(event(0, b"")));
    let queue = |seq: u8| Queue {
        ask: b"work".to_vec(),
        delivery: Delivery::Events {
            deliver: [deliver.clone(), vec![seq]].concat(),
        },
        wait: None,
        unclaimed: None,
    };
    let send = |ask: &Ask| chain.submit(Origin::Signed(OWNER_KEY.to_vec()), ASKER, ask);
    send(&Ask::Queue(queue(1))).unwrap();
    send(&Ask::Queue(queue(2))).unwrap();
    work(&chain, NODE, &Work::Claim { id: 1 }).unwrap();
    send(&Ask::Withdraw(queue(1).delivery)).unwrap();
    send(&Ask::Withdraw(queue(2).delivery)).unwrap();
    let codes: Vec<String> = (asker(&chain).0.into_iter())
        .map(|answer| answer.unwrap_err().code.as_str().to_owned())
        .collect();
    assert_eq!(codes, [WITHDRAWN, WITHDRAWN]);
    assert!(pending_ids(&chain).is_empty());
    let gone = send(&Ask::Withdraw(queue(1).delivery)).unwrap_err();
    assert_eq!(gone.code, code::NOT_FOUND);
}

#[test]
fn its_requester_withdraws_a_call_without_waiting_for_it_claimed_or_not() {
    let chain = chain();
    let queue = |name: &[u8]| Queue {
        ask: b"work".to_vec(),
        delivery: Delivery::Named {
            name: name.to_vec(),
        },
        wait: None,
        unclaimed: None,
    };
    let send = |ask: &Ask| chain.submit(Origin::Signed(OWNER_KEY.to_vec()), ASKER, ask);
    send(&Ask::Queue(queue(b"claimed"))).unwrap();
    send(&Ask::Queue(queue(b"queued"))).unwrap();
    work(&chain, NODE, &Work::Claim { id: 1 }).unwrap();
    send(&Ask::WithdrawUnawaited(queue(b"claimed").delivery)).unwrap();
    send(&Ask::WithdrawUnawaited(queue(b"queued").delivery)).unwrap();
    let codes: Vec<String> = (asker(&chain).0.into_iter())
        .map(|answer| answer.unwrap_err().code.as_str().to_owned())
        .collect();
    assert_eq!(codes, [WITHDRAWN, WITHDRAWN]);
    assert!(pending_ids(&chain).is_empty());
}

#[test]
fn its_requester_withdraws_a_call_answered_whole_by_its_name_claimed_or_not() {
    let chain = chain();
    let queue = |delivery: Delivery| Queue {
        ask: b"work".to_vec(),
        delivery,
        wait: None,
        unclaimed: None,
    };
    let named = |name: &[u8]| Delivery::Named {
        name: name.to_vec(),
    };
    let send = |ask: &Ask| chain.submit(Origin::Signed(OWNER_KEY.to_vec()), ASKER, ask);
    for delivery in [named(b"claimed"), named(b"queued"), named(b"answered")] {
        send(&Ask::Queue(queue(delivery))).unwrap();
    }
    send(&Ask::Queue(queue(Delivery::Whole))).unwrap();
    work(&chain, NODE, &Work::Claim { id: 1 }).unwrap();
    work(&chain, NODE, &Work::Claim { id: 3 }).unwrap();
    chain.at(1_001, 0);
    send(&Ask::Withdraw(named(b"claimed"))).unwrap();
    send(&Ask::Withdraw(named(b"queued"))).unwrap();
    work(&chain, NODE, &done(3)).unwrap();
    let ended: Vec<Option<String>> = (asker(&chain).0.into_iter())
        .map(|answer| answer.err().map(|error| error.code.as_str().to_owned()))
        .collect();
    let withdrawn = Some(WITHDRAWN.to_owned());
    assert_eq!(ended, [withdrawn.clone(), withdrawn, None]);
    let gone = send(&Ask::Withdraw(named(b"claimed"))).unwrap_err();
    assert_eq!(gone.code, code::NOT_FOUND);
    let unnamed = send(&Ask::Withdraw(Delivery::Whole)).unwrap_err();
    assert_eq!(unnamed.code, code::INVALID_INPUT);
}

#[test]
fn a_wait_of_no_blocks_is_refused() {
    let chain = chain();
    let none = Ask::Call(asked(NODE, Delivery::Whole, Some(0)));
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), ASKER, &none)
        .unwrap();
    let refused: Vec<bool> = (asker(&chain).0.into_iter())
        .map(|answer| answer.is_err_and(|error| error.code == code::INVALID_INPUT))
        .collect();
    assert_eq!(refused, [true]);
}

#[test]
fn the_calls_of_a_node_with_no_placement_end_lost_a_page_at_a_time_and_a_placed_ones_stay() {
    let chain = chain();
    for _ in 0..3 {
        ask(&chain, asked(UNPLACED, Delivery::Whole, None));
    }
    ask(&chain, asked(NODE, Delivery::Whole, None));
    chain.at(2, 0);
    let lose = |node: [u8; 32]| {
        let node = node.to_vec();
        let told = work(&chain, NODE, &Work::LoseUnplaced { node, limit: 2 }).unwrap();
        abi::decode::<(Vec<u64>, bool)>(&told).unwrap()
    };
    assert_eq!(lose(UNPLACED), (vec![1, 2], true));
    assert_eq!(lose(UNPLACED), (vec![3], false));
    assert_eq!(lose(NODE), (Vec::new(), false));
    let codes: Vec<String> = (asker(&chain).0.into_iter())
        .map(|answer| answer.unwrap_err().code.as_str().to_owned())
        .collect();
    assert_eq!(codes, [NODE_LOST, NODE_LOST, NODE_LOST]);
    assert_eq!(pending_ids(&chain), [4]);
}

#[test]
fn a_request_moved_untimed_by_an_op_loses_its_expiry_and_keeps_its_node_and_ticket() {
    let chain = chain();
    ask(&chain, asked(NODE, Delivery::Whole, Some(3)));
    let [row] = pending_rows(&chain).try_into().unwrap();
    assert!(booked(&chain, row.expiry));
    chain.at(2, 0);
    work(&chain, NODE, &Work::Untimed { id: 1 }).unwrap();
    assert_eq!(kept_as(&chain, 1), (false, true));
    assert!(!booked(&chain, row.expiry));
    assert_eq!(calls_on(&chain, NODE), [(1, b"work".to_vec())]);
    work(&chain, NODE, &Work::Untimed { id: 1 }).unwrap();
    chain.at(50, 0);
    assert!(asker(&chain).0.is_empty());
    work(&chain, NODE, &done(1)).unwrap();
    let [answered] = asker(&chain).0.try_into().unwrap();
    assert_eq!(answered.unwrap(), b"done");
}

#[test]
fn a_request_its_own_expiry_run_moves_untimed_stays_open_for_its_node() {
    let chain = chain();
    let converting = Ask::Converting(asked(NODE, Delivery::Whole, Some(3)));
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), ASKER, &converting)
        .unwrap();
    assert_eq!(pending_ids(&chain), [1]);
    chain.at(5, 0);
    assert_eq!(kept_as(&chain, 1), (false, true), "its expiry run moved it");
    assert!(asker(&chain).0.is_empty());
    chain.at(6, 0);
    work(&chain, NODE, &done(1)).unwrap();
    let [answered] = asker(&chain).0.try_into().unwrap();
    assert_eq!(answered.unwrap(), b"done");
}

#[test]
fn a_request_whose_expiry_ran_and_was_refused_still_moves_untimed() {
    let chain = chain();
    let booking = Ask::BookingRefused(asked(NODE, Delivery::Whole, Some(3)));
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), ASKER, &booking)
        .unwrap();
    let [row] = pending_rows(&chain).try_into().unwrap();
    chain.at(5, 0);
    assert!(booked(&chain, row.expiry), "the refused run is kept");
    assert_eq!(kept_as(&chain, 1), (true, false));
    work(&chain, NODE, &Work::Untimed { id: 1 }).unwrap();
    assert_eq!(kept_as(&chain, 1), (false, true));
    work(&chain, NODE, &done(1)).unwrap();
    let [answered] = asker(&chain).0.try_into().unwrap();
    assert_eq!(answered.unwrap(), b"done");
}

#[test]
fn handing_an_untouched_delivery_discards_its_early_events_and_waiting_end() {
    for next in [NODE, UNPLACED] {
        let chain = chain();
        let deliver = tag(&Ask::Heard(event(0, b"")));
        call_with_no_expiry(&chain, 1, NODE, Delivery::Events { deliver });
        chain.at(2, 0);
        let part = |seq, text: &[u8]| Work::Events(vec![event(seq, text)]);
        let last = |text: &[u8]| Work::End {
            id: 1,
            events: 2,
            end: End::Complete(text.to_vec()),
        };
        work(&chain, NODE, &part(1, b"old tail")).unwrap();
        work(&chain, NODE, &last(b"old end")).unwrap();
        let hand = Work::HandOver {
            id: 1,
            node: next.to_vec(),
        };
        work(&chain, NODE, &hand).unwrap();
        chain.at(3, 0);
        work(&chain, next, &part(0, b"new head")).unwrap();
        let (answers, heard) = asker(&chain);
        assert!(answers.is_empty());
        assert_eq!(heard, [event(0, b"new head")]);
        work(&chain, next, &part(1, b"new tail")).unwrap();
        assert!(asker(&chain).0.is_empty());
        work(&chain, next, &last(b"new end")).unwrap();
        let (answers, heard) = asker(&chain);
        assert_eq!(heard, [event(0, b"new head"), event(1, b"new tail")]);
        let [answer] = answers.try_into().unwrap();
        assert_eq!(answer.unwrap(), b"new end");
    }
}

#[test]
fn a_call_not_yet_delivered_is_handed_over_and_one_that_delivered_is_lost() {
    let chain = chain();
    let deliver = tag(&Ask::Heard(event(0, b"")));
    call_with_no_expiry(&chain, 1, NODE, Delivery::Events { deliver });
    call_with_no_expiry(&chain, 2, NODE, Delivery::Whole);
    chain.at(2, 0);
    work(&chain, NODE, &Work::Events(vec![event(0, b"a")])).unwrap();
    assert_eq!(asker(&chain).1.len(), 1);
    let delivered = Work::HandOver {
        id: 1,
        node: UNPLACED.to_vec(),
    };
    let refused = work(&chain, NODE, &delivered).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    work(&chain, NODE, &Work::Lose { id: 1 }).unwrap();
    let undelivered = Work::HandOver {
        id: 2,
        node: UNPLACED.to_vec(),
    };
    work(&chain, NODE, &undelivered).unwrap();
    assert!(calls_on(&chain, NODE).is_empty());
    assert_eq!(calls_on(&chain, UNPLACED), [(2, b"handed over".to_vec())]);
    chain.at(3, 0);
    work(&chain, UNPLACED, &done(2)).unwrap();
    let ended: Vec<Result<Vec<u8>, String>> = (asker(&chain).0.into_iter())
        .map(|answer| answer.map_err(|error| error.code.as_str().to_owned()))
        .collect();
    assert_eq!(ended, [Err(NODE_LOST.to_owned()), Ok(b"done".to_vec())]);
}

struct HoldsEveryBlobAsCode;

impl Program for HoldsEveryBlobAsCode {
    const NAME: &'static str = "blobs";
    type Op = ();
    type Query = blob::contract::Query;
    type Reply = blob::contract::Reply;

    fn query(_: &QueryCtx, _: blob::contract::Query) -> Result<blob::contract::Reply, Error> {
        let holding = blob::contract::Holding {
            bundle: 1,
            len: 0,
            kind: programs_role::CODE_KIND.into(),
            since: 1,
        };
        Ok(blob::contract::Reply::Held(Some(holding)))
    }
}

#[test]
fn a_queued_call_is_assigned_to_the_node_named_with_no_expiry_under_the_ask_given() {
    let chain = chain();
    queued(&chain, None, None);
    let claim = Work::AssignUntimed {
        id: 1,
        node: NODE.to_vec(),
        ask: b"taken".to_vec(),
    };
    chain.at(3, 0);
    assert_eq!(work(&chain, NODE, &claim).unwrap(), b"taken");
    let again = work(&chain, NODE, &claim).unwrap_err();
    assert_eq!(again.code, code::NOT_FOUND);
    chain.at(80, 0);
    assert!(
        asker(&chain).0.is_empty(),
        "the assignment booked no expiry"
    );
    let done = Work::Answer {
        id: 1,
        answer: Answer::Output(b"done".to_vec()),
    };
    work(&chain, NODE, &done).unwrap();
    let [answered] = asker(&chain).0.try_into().unwrap();
    assert_eq!(answered.unwrap(), b"done");
}

#[test]
fn a_call_that_delivered_nothing_goes_back_in_the_queue_untold_and_one_that_delivered_does_not() {
    let chain = chain();
    let deliver = tag(&Ask::Heard(event(0, b"")));
    let queue = Queue {
        ask: b"work".to_vec(),
        delivery: Delivery::Events { deliver },
        wait: None,
        unclaimed: None,
    };
    let asker_key = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(asker_key, ASKER, &Ask::Queue(queue)).unwrap();
    let claim = Work::AssignUntimed {
        id: 1,
        node: NODE.to_vec(),
        ask: b"taken".to_vec(),
    };
    chain.at(3, 0);
    work(&chain, NODE, &claim).unwrap();
    chain.at(4, 0);
    let requeue = Work::RequeueUntold { id: 1 };
    let other = work(&chain, OTHER, &requeue).unwrap_err();
    assert_eq!(other.code, code::UNAUTHORIZED);
    work(&chain, NODE, &requeue).unwrap();
    work(&chain, NODE, &claim).unwrap();
    let put_back = Work::PutBackUntold { id: 1 };
    work(&chain, OWNER_KEY, &put_back).unwrap();
    let (answers, heard) = asker(&chain);
    assert!(answers.is_empty(), "going back answers nothing");
    assert!(heard.is_empty(), "going back in the queue tells nothing");
    work(&chain, NODE, &claim).unwrap();
    chain.at(5, 0);
    work(&chain, NODE, &Work::Events(vec![event(0, b"alive")])).unwrap();
    let began = work(&chain, NODE, &requeue).unwrap_err();
    assert_eq!(began.code, code::WRONG_STATE);
    let began = work(&chain, OWNER_KEY, &put_back).unwrap_err();
    assert_eq!(began.code, code::WRONG_STATE);
}

#[test]
fn a_queued_call_no_node_can_take_is_failed_and_then_none_is_assigned_it() {
    let chain = chain();
    queued(&chain, None, None);
    work(&chain, OWNER_KEY, &Work::FailQueued { id: 1 }).unwrap();
    let [failed] = asker(&chain).0.try_into().unwrap();
    assert_eq!(failed.unwrap_err().code, code::WRONG_STATE);
    let claim = Work::AssignUntimed {
        id: 1,
        node: NODE.to_vec(),
        ask: b"taken".to_vec(),
    };
    let gone = work(&chain, NODE, &claim).unwrap_err();
    assert_eq!(gone.code, code::NOT_FOUND);
}

#[test]
fn what_a_refusal_points_to_stands_in_halos_guide() {
    let guide = include_str!("../../../../system/halo/README.md");
    for heading in [PUT_TO_WORK, TAKE_BACK] {
        assert!(guide.lines().any(|line| line == heading), "{heading}");
    }
}

#[test]
fn an_event_reads_back_as_its_word_and_value_whoever_wrote_it() {
    use crate::stream;
    let ended = stream::event(stream::ENDED, "{\"run\":7}");
    let said = (stream::ENDED.to_owned(), "{\"run\":7}".to_owned());
    assert_eq!(stream::read(&ended), said);
    let theirs = stream::read(b"data:one\ndata: two\nid: 4\n");
    assert_eq!(theirs, ("message".to_owned(), "one\ntwo".to_owned()));
}
