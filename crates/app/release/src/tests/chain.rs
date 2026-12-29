//! release on a `MockChain`, where each message, its reply and all they emit run before the next:
//! beside stand-ins for attribution, which leaves a relation that stands as it was told, programs and
//! crosspond that refuse what those refuse, every way an arrival ends is kept and told.
use ::program::{ExecCtx, MockChain, Origin, ProgramId, QueryCtx, Reply as Answer, wrong_state};
use crosspond_trait::Wanted;
use notifications_trait::{Noted, Report};
use store::{Item, Map};

use super::*;

const REPORTS: Map<(String, String), Report> = Map::new("reports/");
const LINK_CLOSED: Item<bool> = Item::new("closed");
const TAKES_NO_REPORT: Item<bool> = Item::new("refuses");
const LAST_REQUEST: Item<u64> = Item::new("last");
const REQUESTS: Map<u64, Asked> = Map::new("requests/");
const TAKES_NO_SUBSCRIPTION: Item<bool> = Item::new("deaf");
const NUMBERS_NO_MESSAGE_OF_THE_CHAIN_HAS: u64 = 1 << 32;

#[derive(borsh::BorshSerialize, borsh::BorshDeserialize)]
struct Asked {
    told: Vec<u8>,
    blob: BlobId,
    ended: bool,
}

struct Attribution;

impl Program for Attribution {
    const NAME: &'static str = ATTRIBUTION;
    type Op = ();
    type Query = ();
    type Reply = ();
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Attribution: notifications_trait));

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl notifications_trait::Notifications for Attribution {
    fn report(ctx: &ExecCtx, reports: Vec<notifications_trait::Report>) -> Result<(), Error> {
        if TAKES_NO_REPORT.get(ctx)?.is_some() {
            return Err(wrong_state("this program takes no report now"));
        }
        for mut report in reports {
            let object = (
                report.object.kind().to_owned(),
                report.object.id().to_owned(),
            );
            let stood = REPORTS.get(ctx, &object)?;
            let stood = stood.map(|last| last.relations).unwrap_or_default();
            for relation in &mut report.relations {
                let concerns = |noted: &&Noted| {
                    (noted.recipient, &noted.reason) == (relation.recipient, &relation.reason)
                };
                if let Some(told) = stood.iter().find(concerns) {
                    *relation = told.clone();
                }
            }
            REPORTS.put(ctx, &object, &report);
        }
        Ok(())
    }

    fn concerned(
        _: &QueryCtx,
        _: notifier_trait::Object,
    ) -> Result<Vec<notifications_trait::Relation>, Error> {
        Ok(Vec::new())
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
            programs::Op::ScheduleAfter {
                scheduled,
                expected,
                ..
            } if expected == Some(LIVE_CODE.get()) => {
                let programs::Scheduled { height, change } = scheduled;
                assert_eq!(height, ctx.env().height + programs::NOTICE);
                WAITING.set(change.code().map(|code| (height, code, OWN)));
                Ok(())
            }
            _ => Err(wrong_state("another code runs")),
        }
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

struct Subscriptions;

impl Program for Subscriptions {
    const NAME: &'static str = SUBSCRIPTIONS;
    type Op = ();
    type Query = ();
    type Reply = ();
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Subscriptions: subscriptions_trait));

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl subscriptions_trait::Subscriptions for Subscriptions {
    fn announce(
        _: &ExecCtx,
        _: subscriptions_trait::Announced,
        _: Option<Vec<u64>>,
    ) -> Result<(), Error> {
        Ok(())
    }

    fn subscribe(
        ctx: &ExecCtx,
        _: subscriptions_trait::Place,
        _: subscriptions_trait::Hears,
    ) -> Result<(), Error> {
        match TAKES_NO_SUBSCRIPTION.get(ctx)? {
            Some(_) => Err(wrong_state("this program takes no subscription now")),
            None => Ok(()),
        }
    }

    fn unsubscribe(_: &ExecCtx, _: subscriptions_trait::Place) -> Result<(), Error> {
        Ok(())
    }

    fn is_heard(_: &QueryCtx, _: String, _: Option<ProgramId>) -> Result<bool, Error> {
        Ok(false)
    }
}

struct Crosspond;

/// How a test ends a blob's request.
#[derive(Debug, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema)]
enum Comes {
    Whole { request: u64 },
    Not { request: u64, why: String },
}

impl Program for Crosspond {
    const NAME: &'static str = CROSSPOND;
    type Op = Comes;
    type Query = ();
    type Reply = ();
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Crosspond: crosspond_trait));

    fn execute(ctx: &ExecCtx, op: Comes) -> Result<(), Error> {
        match op {
            Comes::Whole { request } => ended(ctx, request, Carrying::Received),
            Comes::Not { request, why } => ended(ctx, request, Carrying::Failed { why }),
        }
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl mock::StandIn for Crosspond {
    fn takes(ctx: &ExecCtx, op: Crosses) -> Result<u64, Error> {
        match op {
            Crosses::Request(Wanted { blob, told, .. }) => {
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
                Ok(request)
            }
            Crosses::Withdraw(Withdrawn::Asked(request)) => {
                let request = request.number();
                ended(ctx, request, Carrying::Cancelled).map(|()| request)
            }
            other => Err(Error::new(code::UNSUPPORTED, format!("{other:?}"))),
        }
    }
}

fn ended(ctx: &ExecCtx, request: u64, state: Carrying) -> Result<(), Error> {
    let asked = REQUESTS.get(ctx, &request)?.expect("a request asked");
    if asked.ended {
        return Err(wrong_state(format!("request {request} ended already")));
    }
    let Asked { told, blob, .. } = asked;
    let carried = Carried {
        request: crosspond_trait::mock::numbered(request),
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
    ctx.emit_raw(PROGRAM, op, Answer::Wanted);
    Ok(())
}

fn withdrawn(blob: BlobId) -> MockChain {
    WAITING.set(None);
    let mut chain = MockChain::founded(roles());
    chain.seat::<Attribution>(ATTRIBUTION);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<Programs>("programs");
    chain.seat::<Crosspond>(CROSSPOND);
    chain.seat::<Subscriptions>(SUBSCRIPTIONS);
    let host = chain.seat::<Release>(PROGRAM);
    scripted(&host);
    chain.register(PROGRAM, OWN);
    chain.hold(vec![RING as u8; 32], RING);
    follow(&host, STABLE, true);
    host.borrow_mut().next_message = NUMBERS_NO_MESSAGE_OF_THE_CHAIN_HAS;
    arrive(
        &host,
        &peer(THEIRS),
        released(STABLE, chat(blob, Params::Kept)),
    )
    .unwrap();
    host.take_emitted();
    by_the_ring_account(&chain, Op::Withdraw { arrival: 1 });
    assert_eq!(state(&chain), State::Withdrawn);
    chain
}

fn by_the_ring_account(chain: &MockChain, op: Op) {
    let ring = Origin::Signed(vec![RING as u8; 32]);
    chain.submit(ring, PROGRAM, &op).unwrap();
}

fn go(chain: &MockChain) {
    by_the_ring_account(chain, Op::Go { arrival: 1 });
}

fn crosspond(chain: &MockChain, op: Comes) {
    chain.submit(Origin::Root, CROSSPOND, &op).unwrap();
}

fn received(chain: &MockChain, request: u64) {
    crosspond(chain, Comes::Whole { request });
    what_was_booked_runs(chain);
}

fn what_was_booked_runs(chain: &MockChain) {
    const JUDGED_SET_AND_TOLD: u64 = 4;
    let now = chain.env(PROGRAM).height;
    chain.at(now + JUDGED_SET_AND_TOLD, 0);
}

fn rows_of(chain: &MockChain, program: &str) -> ExecCtx {
    chain.host(program).exec(MockHost::env(program))
}

fn state(chain: &MockChain) -> State {
    arrival(chain.host(PROGRAM), 1).state
}

fn told_of(chain: &MockChain, arrival: &str) -> Vec<(AccountNumber, String)> {
    let object = (crate::OBJECT.to_owned(), arrival.to_owned());
    let last = REPORTS.get(&rows_of(chain, ATTRIBUTION), &object).unwrap();
    last.expect("a report of the object")
        .relations
        .into_iter()
        .map(|noted| (noted.recipient, String::from_utf8(noted.detail).unwrap()))
        .collect()
}

#[track_caller]
fn ends(chain: &MockChain, ended: State, says: String) {
    assert_eq!(state(chain), ended);
    let told = told_of(chain, "1");
    let says = format!("A new release of {CHAT}. {says}");
    assert_eq!(told, [(RING, says)]);
}

#[track_caller]
fn is_scheduled(chain: &MockChain) {
    let (at, ..) = WAITING.get().expect("a Set programs took");
    let says = format!("It lands at block {at}");
    ends(chain, State::Scheduled { at }, says);
}

#[track_caller]
fn fails(chain: &MockChain, why: String) {
    let says = format!("It could not be fetched, and your go tries it again: {why}");
    ends(chain, State::Failed { why }, says);
}

#[test]
fn a_release_told_go_is_scheduled_once_its_bytes_arrive() {
    let chain = withdrawn(NEW);
    go(&chain);
    assert_eq!(state(&chain), State::Requesting);
    received(&chain, 1);
    is_scheduled(&chain);
}

#[test]
fn a_release_is_set_though_every_notice_of_it_is_refused() {
    let chain = withdrawn(NEW);
    TAKES_NO_REPORT.put(&rows_of(&chain, ATTRIBUTION), &true);
    go(&chain);
    received(&chain, 1);
    let (at, ..) = WAITING.get().expect("a Set programs took");
    assert_eq!(state(&chain), State::Scheduled { at });
}

#[test]
fn a_release_is_set_though_its_subscription_is_refused_and_it_hears_once_that_is_taken() {
    let chain = withdrawn(NEW);
    go(&chain);
    let hears_now = || crate::state::HEARS.get(&rows_of(&chain, PROGRAM)).unwrap();
    crate::state::HEARS.remove(&rows_of(&chain, PROGRAM));
    TAKES_NO_SUBSCRIPTION.put(&rows_of(&chain, SUBSCRIPTIONS), &true);
    received(&chain, 1);
    is_scheduled(&chain);
    assert_eq!(hears_now(), None);
    TAKES_NO_SUBSCRIPTION.remove(&rows_of(&chain, SUBSCRIPTIONS));
    by_the_ring_account(&chain, Op::GoLatest { after: None });
    what_was_booked_runs(&chain);
    assert_eq!(hears_now(), Some(hears()));
}

#[test]
fn a_release_held_for_its_callee_that_cannot_be_judged_again_ends_with_the_reason_told() {
    let chain = withdrawn(CALLS_GONE);
    go(&chain);
    received(&chain, 1);
    assert!(matches!(state(&chain), State::Review { .. }));
    let pending = programs::Pending {
        height: chain.env(PROGRAM).height + programs::NOTICE,
        change: sets(GONE, OTHER),
        by: None,
    };
    let subscriptions = Origin::Program(SUBSCRIPTIONS.into());
    let says = programs_says(GONE, SCHEDULED_KIND, abi::encode(&pending));
    chain.submit(subscriptions, PROGRAM, &says).unwrap();
    PROGRAMS_ANSWERS.set(false);
    what_was_booked_runs(&chain);
    let why = "programs answers nothing".to_owned();
    let says = format!("It could not be applied: {why}");
    ends(&chain, State::SetRefused { why }, says);
}

#[test]
fn a_release_replaced_before_it_is_judged_is_never_set() {
    let chain = withdrawn(NEW);
    go(&chain);
    crosspond(&chain, Comes::Whole { request: 1 });
    assert_eq!(state(&chain), State::Held);
    let newer = released(STABLE, chat(OTHER, Params::Kept));
    let host = chain.host(PROGRAM);
    host.borrow_mut().next_message = NUMBERS_NO_MESSAGE_OF_THE_CHAIN_HAS;
    arrive(host, &peer(THEIRS), newer).unwrap();
    host.take_emitted();
    what_was_booked_runs(&chain);
    assert_eq!(state(&chain), State::Superseded);
    assert_eq!(WAITING.get(), None);
}

#[test]
fn a_release_that_cannot_be_judged_once_its_bytes_are_here_ends_with_the_reason_told() {
    let chain = withdrawn(NEW);
    go(&chain);
    PROGRAMS_ANSWERS.set(false);
    received(&chain, 1);
    let why = "programs answers nothing".to_owned();
    let says = format!("It could not be applied: {why}");
    ends(&chain, State::SetRefused { why }, says);
    PROGRAMS_ANSWERS.set(true);
    go(&chain);
    what_was_booked_runs(&chain);
    is_scheduled(&chain);
}

#[test]
fn a_reviewed_release_told_go_is_scheduled_or_says_why_programs_refused_it() {
    let review = || {
        let chain = withdrawn(BREAKS);
        go(&chain);
        received(&chain, 1);
        assert!(matches!(state(&chain), State::Review { .. }));
        chain
    };
    let taken = review();
    go(&taken);
    what_was_booked_runs(&taken);
    is_scheduled(&taken);
    let refused = review();
    LIVE_CODE.set(OTHER);
    go(&refused);
    what_was_booked_runs(&refused);
    let why = "another code runs".to_owned();
    let says = format!("It could not be applied: {why}");
    ends(&refused, State::SetRefused { why }, says);
}

#[test]
fn each_notice_of_a_release_ends_the_one_before_it() {
    let chain = withdrawn(BREAKS);
    go(&chain);
    received(&chain, 1);
    let State::Review { why, over } = state(&chain) else {
        panic!("{:?}", state(&chain));
    };
    let says = format!("It waits for your review. {why}");
    ends(&chain, State::Review { why, over }, says);
    go(&chain);
    what_was_booked_runs(&chain);
    is_scheduled(&chain);
    the_set_ends(&chain, None);
    ends(&chain, State::Landed, "It runs now".to_owned());
}

fn the_set_ends(chain: &MockChain, unlanded: Option<Why>) {
    let (at, code, _) = WAITING.replace(None).expect("a Set programs took");
    let subscriptions = Origin::Program(SUBSCRIPTIONS.into());
    let ended = chat_ended((at, code), unlanded);
    chain.submit(subscriptions, PROGRAM, &ended).unwrap();
    what_was_booked_runs(chain);
}

#[test]
fn a_set_that_did_not_land_is_told_though_the_channel_was_put_by_hand_meanwhile() {
    let chain = withdrawn(NEW);
    go(&chain);
    received(&chain, 1);
    is_scheduled(&chain);
    let channel = (LINK, STABLE.to_owned());
    crate::state::AUTO.remove(&rows_of(&chain, PROGRAM), &channel);
    the_set_ends(&chain, Some(trapped()));
    let why = "its init trapped".to_owned();
    let says = format!("It was scheduled and did not land: {why}");
    ends(&chain, State::NotLanded { why }, says);
}

#[test]
fn a_request_crosspond_refuses_fails_the_arrival() {
    let chain = withdrawn(NEW);
    LINK_CLOSED.put(&rows_of(&chain, CROSSPOND), &true);
    go(&chain);
    what_was_booked_runs(&chain);
    let why = "crosspond refused the request: the link is closed".to_owned();
    fails(&chain, why);
}

#[test]
fn a_failed_fetch_fails_the_arrival_and_a_go_fetches_it_again() {
    let chain = withdrawn(NEW);
    go(&chain);
    let why = "the other network holds it no more".to_owned();
    let failed = Comes::Not {
        request: 1,
        why: why.clone(),
    };
    crosspond(&chain, failed);
    what_was_booked_runs(&chain);
    fails(&chain, why);
    go(&chain);
    received(&chain, 2);
    is_scheduled(&chain);
}

#[test]
fn an_arrival_that_never_heard_its_request_end_is_withdrawn_and_told_go_again() {
    let chain = withdrawn(NEW);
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
