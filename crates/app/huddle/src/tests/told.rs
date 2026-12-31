//! What huddle tells the notifications role as it asks, retells and ends: read back as the notices
//! attribution, seated at the role, holds for each account, and against a role that stops taking
//! reports while a call stands.
use ::program::{Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx, invalid};
use attribution::Notice;
use notifications_trait::Strength;
use notifier_trait::{Object, Reason};

use super::things::{GIFT, ORDERS, Orders, WINTER_TYRES, breaks_down, opens, start_at, the};
use super::{ADA, BO, CALL, CY, DEE};
use crate::told::{KNOCK, LET_IN, RING};
use crate::{Call, Huddle, Op, PROGRAM, Query, RING_MS, Reply};

const SEAT: &str = "notices";

fn seating<M: Program>() -> MockChain {
    let roles = MockHost::roles_with(notifications_trait::NAME, SEAT);
    let mut chain = MockChain::founded(roles);
    chain.seat::<M>(SEAT);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.seat::<Huddle>(PROGRAM);
    chain.register(SEAT, 901);
    chain.register(PROGRAM, 902);
    for account in [ADA, BO, CY, DEE] {
        chain.hold(account.to_be_bytes(), account);
    }
    identity_role::mock::answer_identity(&chain);
    chain
}

fn attributing() -> MockChain {
    seating::<attribution::Attribution>()
}

fn send(chain: &MockChain, who: u64, op: Op) -> Result<(), Error> {
    let signed = Origin::Signed(who.to_be_bytes().to_vec());
    chain.submit(signed, PROGRAM, &op).map(drop)
}

fn start(call: &str, invited: &[u64]) -> Op {
    Op::Start {
        call: call.into(),
        invited: invited.to_vec(),
    }
}

fn knock() -> Op {
    Op::Knock { call: CALL.into() }
}

fn join() -> Op {
    Op::Join { call: CALL.into() }
}

fn leave() -> Op {
    Op::Leave { call: CALL.into() }
}

fn decline() -> Op {
    Op::Decline { call: CALL.into() }
}

fn end() -> Op {
    Op::End { call: CALL.into() }
}

fn notices(chain: &MockChain, account: u64) -> Vec<Notice> {
    let asked = attribution::Query::LiveNotices {
        recipient: account,
        page: attribution::PageRequest::first(8),
    };
    let attribution::Reply::Notices(page) = chain.query(SEAT, &asked).unwrap() else {
        panic!("LiveNotices answers Notices");
    };
    page.items
}

fn told(chain: &MockChain, account: u64) -> Vec<(String, Reason, Strength)> {
    let shown = |notice: Notice| {
        let change = notice.change;
        (
            change.source.object.id().to_owned(),
            change.reason,
            notice.strength,
        )
    };
    notices(chain, account).into_iter().map(shown).collect()
}

fn asked(of: u64, reason: &str, strength: Strength) -> Vec<(String, Reason, Strength)> {
    let reason = Reason::Defined(reason.into());
    vec![(format!("{CALL}:{of}"), reason, strength)]
}

#[test]
fn a_ring_is_told_to_each_one_rung_until_they_decline_join_or_it_runs_out() {
    let chain = attributing();
    send(&chain, ADA, start(CALL, &[BO])).unwrap();
    let invite = Op::Invite {
        call: CALL.into(),
        accounts: vec![CY, DEE],
    };
    send(&chain, ADA, invite).unwrap();
    for rung in [BO, CY, DEE] {
        assert_eq!(told(&chain, rung), asked(rung, RING, Strength::Ring));
    }
    assert!(told(&chain, ADA).is_empty(), "the caller is asked nothing");
    send(&chain, BO, decline()).unwrap();
    assert!(told(&chain, BO).is_empty(), "declined");
    send(&chain, CY, join()).unwrap();
    assert!(told(&chain, CY).is_empty(), "joined");
    chain.at(500, RING_MS - 1);
    assert_eq!(told(&chain, DEE), asked(DEE, RING, Strength::Ring));
    chain.at(501, RING_MS);
    chain.at(502, RING_MS);
    assert!(told(&chain, DEE).is_empty(), "ran out");
}

#[test]
fn a_knock_is_told_to_everyone_in_the_call_and_the_letting_in_to_the_one_let_in() {
    let chain = attributing();
    send(&chain, ADA, start(CALL, &[BO])).unwrap();
    send(&chain, CY, knock()).unwrap();
    let knocked = asked(CY, KNOCK, Strength::Alert);
    assert_eq!(told(&chain, ADA), knocked);
    send(&chain, BO, join()).unwrap();
    assert_eq!(told(&chain, BO), knocked, "told as they come in");
    send(&chain, BO, leave()).unwrap();
    assert!(told(&chain, BO).is_empty(), "and no more once they leave");
    let admit = Op::Admit {
        call: CALL.into(),
        account: CY,
    };
    send(&chain, ADA, admit).unwrap();
    assert!(told(&chain, ADA).is_empty(), "answered");
    assert_eq!(told(&chain, CY), asked(CY, LET_IN, Strength::Alert));
    send(&chain, CY, join()).unwrap();
    assert!(told(&chain, CY).is_empty(), "joined");
}

fn named(chain: &MockChain, object: &Object) -> Option<messaging_trait::Label> {
    let asked = Query::Label {
        kind: object.kind().into(),
        id: object.id().into(),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Label(named) => named,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_object_of_a_notice_is_named_for_conversations_while_its_ask_stands() {
    let chain = attributing();
    send(&chain, ADA, start(CALL, &[BO])).unwrap();
    let [notice] = notices(&chain, BO).try_into().expect("one ring");
    let rung = notice.change.source.object;
    let ring = named(&chain, &rung).expect("a ring that stands is named");
    assert_eq!(ring.title, "Huddle with 2 people");
    assert_eq!(ring.path, ["call", CALL]);
    send(&chain, BO, decline()).unwrap();
    assert_eq!(named(&chain, &rung), None);
    let nobody = Object::new(rung.kind(), format!("{CALL}:x")).unwrap();
    assert_eq!(named(&chain, &nobody), None);
}

const REFUSES_REPORTS: u64 = 2;

struct StopsTaking;

impl Program for StopsTaking {
    const NAME: &'static str = SEAT;
    type Op = ();
    type Query = ();
    type Reply = ();
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(StopsTaking: notifications_trait));

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl notifications_trait::Notifications for StopsTaking {
    fn report(ctx: &ExecCtx, _: Vec<notifications_trait::Report>) -> Result<(), Error> {
        match ctx.env().height < REFUSES_REPORTS {
            true => Ok(()),
            false => Err(invalid("takes no more reports")),
        }
    }

    notifications_trait::tells_no_one!();
}

fn call(chain: &MockChain) -> Call {
    let asked = Query::Call { id: CALL.into() };
    let Reply::Call(Some(call)) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("a call answers its call");
    };
    call
}

#[test]
fn a_role_that_refuses_keeps_an_ask_from_being_asked_and_no_one_in_a_call() {
    let chain = seating::<StopsTaking>();
    send(&chain, ADA, start(CALL, &[BO, CY])).unwrap();
    send(&chain, DEE, knock()).unwrap();
    chain.at(REFUSES_REPORTS, 0);
    assert!(send(&chain, ADA, start("call-2", &[BO])).is_err());
    send(&chain, CY, decline()).unwrap();
    send(&chain, BO, join()).unwrap();
    assert_eq!(call(&chain).joined, [ADA, BO]);
    send(&chain, BO, leave()).unwrap();
    assert_eq!(call(&chain).joined, [ADA]);
    send(&chain, ADA, end()).unwrap();
    assert!(call(&chain).ended.is_some());
}

#[test]
fn a_ring_no_one_can_be_told_the_end_of_still_runs_out() {
    let chain = seating::<StopsTaking>();
    send(&chain, ADA, start(CALL, &[BO])).unwrap();
    chain.at(2, RING_MS);
    chain.at(3, RING_MS);
    let asked = Query::Ringing { account: BO };
    let Reply::Calls(ringing) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Ringing answers Calls");
    };
    assert!(ringing.is_empty());
}

#[test]
fn a_network_that_seats_no_program_at_the_role_is_told_nothing() {
    use identity_role::mock::{HostIdentity as _, Roster};
    let host = MockHost::default();
    host.identity(Roster::users([ADA, BO]));
    let signed = MockHost::env(PROGRAM).signed(ADA.to_be_bytes(), Some(ADA));
    Huddle::execute(&host.exec(signed), start(CALL, &[BO])).unwrap();
    let told = host.take_emissions();
    assert!(told.iter().all(|message| message.target != SEAT));
}

fn worded(chain: &MockChain, account: u64) -> notifier_trait::Words {
    let seq = notices(chain, account)[0].change.seq;
    let asked = attribution::Query::Worded { seq };
    let read = chain.query(SEAT, &asked).unwrap();
    let attribution::Reply::Worded(Some(worded)) = read else {
        panic!("Worded answers the notice");
    };
    worded.words.expect("huddle words what it asks")
}

#[test]
fn a_ring_reads_as_its_caller_and_carries_what_answers_and_what_leaves_the_call() {
    let chain = attributing();
    send(&chain, ADA, start(CALL, &[BO])).unwrap();
    let ring = worded(&chain, BO);
    assert_eq!(ring.title, format!("account {ADA} is calling"));
    let filed = ring.filed.expect("a call is an item of huddle's");
    assert_eq!((ring.body.as_str(), filed.title.as_str()), ("", "Huddle"));
    assert_eq!(ring.link, ducklink::path(PROGRAM, &["call", CALL]));
    assert_eq!(
        ring.leave,
        ducklink::path(PROGRAM, &["call", CALL, "leave"])
    );
    let invite = Op::Invite {
        call: CALL.into(),
        accounts: vec![DEE],
    };
    send(&chain, ADA, invite).unwrap();
    assert_eq!(worded(&chain, BO).body, "Huddle with 3 people");
}

#[test]
fn a_knock_reads_as_its_knocker_and_a_letting_in_as_the_call() {
    let chain = attributing();
    send(&chain, ADA, start(CALL, &[BO])).unwrap();
    send(&chain, CY, knock()).unwrap();
    let knocked = worded(&chain, ADA);
    assert_eq!(knocked.title, format!("account {CY} is asking to join"));
    assert_eq!(knocked.leave, None);
    let admit = Op::Admit {
        call: CALL.into(),
        account: CY,
    };
    send(&chain, ADA, admit).unwrap();
    let let_in = worded(&chain, CY);
    assert_eq!(
        let_in.title,
        format!("You were let into account {ADA}'s call")
    );
}

#[test]
fn a_ring_names_the_thing_the_call_is_held_at_to_who_reads_it() {
    opens();
    let mut chain = attributing();
    chain.seat::<Orders>(ORDERS);
    send(&chain, ADA, start_at(CALL, WINTER_TYRES, &[BO])).unwrap();
    assert_eq!(worded(&chain, BO).body, "Winter tyres");
    send(&chain, ADA, start_at("call-2", GIFT, &[CY, DEE])).unwrap();
    let ring = worded(&chain, CY);
    assert_eq!(ring.title, format!("account {ADA} is calling"));
    assert_eq!(
        ring.body, "Huddle with 3 people",
        "the gift is kept from CY"
    );
    let asked = Query::HeldOn { call: CALL.into() };
    let Reply::There(Some(there)) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("a call at a thing is held on it");
    };
    assert_eq!(there.at, the(WINTER_TYRES));
    breaks_down();
    let ring = worded(&chain, BO);
    assert_eq!(
        (ring.title, ring.body),
        (format!("account {ADA} is calling"), String::new()),
        "who calls is told whatever becomes of the thing's program"
    );
    assert!(ring.leave.is_some());
}
