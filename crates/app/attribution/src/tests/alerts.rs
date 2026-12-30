//! What an account asks to be alerted of: raised in its own notices alone, once an act, and followed
//! through a program's rename.
use ::program::within::Sealed;

use super::*;

const ANSWER: &str = "answer";
const POST: &str = "post";
const BEN: AccountNumber = 2;

fn defined(name: &str) -> Reason {
    Reason::Defined(name.into())
}

fn alert_me_of(chain: &MockChain, program: &str, reasons: &[&str]) -> Result<(), Error> {
    let op = Op::AlertMeOf {
        program: program.into(),
        reasons: reasons.iter().map(|reason| defined(reason)).collect(),
    };
    chain.submit(signed(ADA), PROGRAM, &op).map(|_| ())
}

fn quiet(recipient: AccountNumber, reason: &str) -> Noted {
    Noted {
        reason: defined(reason),
        ..noted(recipient, Some(Strength::Quiet))
    }
}

fn said(id: &str, relations: Vec<Noted>) -> crate::Report {
    telling(id, 1, Actor::Account(9), relations)
}

fn strengths(chain: &MockChain, recipient: AccountNumber) -> Vec<(String, Reason, Strength)> {
    let told = notices_after(chain, recipient, 0).into_iter();
    told.map(|notice| {
        let change = notice.change;
        let id = change.source.object.id().to_owned();
        (id, change.reason, notice.strength)
    })
    .collect()
}

fn asked(chain: &MockChain, origin: Origin) -> Result<Vec<(String, Reason)>, Error> {
    let query = Query::Alerts {
        account: 1,
        page: PageRequest::default(),
    };
    let Reply::Alerts(page) = asked_by(chain, origin, query)? else {
        panic!("Alerts answers what an account asked for")
    };
    let each = page.items.into_iter();
    Ok(each.map(|asked| (asked.program, asked.reason)).collect())
}

#[test]
fn a_notice_alerts_whoever_asked_for_its_reason_and_stays_quiet_for_everyone_else() {
    let chain = chain();
    alert_me_of(&chain, REPORTER, &[ANSWER]).unwrap();
    let relations = vec![quiet(1, ANSWER), quiet(BEN, ANSWER)];
    tell(&chain, said("m1", relations));
    tell(&chain, said("m2", vec![quiet(1, POST)]));
    assert_eq!(
        strengths(&chain, 1),
        [
            ("m1".into(), defined(ANSWER), Strength::Alert),
            ("m2".into(), defined(POST), Strength::Quiet),
        ]
    );
    assert_eq!(
        strengths(&chain, BEN),
        [("m1".into(), defined(ANSWER), Strength::Quiet)]
    );
}

#[test]
fn the_newest_list_stands_alone_and_an_empty_one_puts_the_programs_own_word_back() {
    let chain = chain();
    let both = || vec![quiet(1, POST), quiet(1, ANSWER)];
    alert_me_of(&chain, REPORTER, &[ANSWER, POST, ANSWER]).unwrap();
    assert_eq!(
        asked(&chain, signed(ADA)).unwrap(),
        [
            (REPORTER.into(), defined(POST)),
            (REPORTER.into(), defined(ANSWER)),
        ]
    );
    alert_me_of(&chain, REPORTER, &[POST]).unwrap();
    tell(&chain, said("m1", both()));
    alert_me_of(&chain, REPORTER, &[]).unwrap();
    tell(&chain, said("m2", both()));
    assert_eq!(
        strengths(&chain, 1),
        [
            ("m1".into(), defined(ANSWER), Strength::Quiet),
            ("m1".into(), defined(POST), Strength::Alert),
            ("m2".into(), defined(ANSWER), Strength::Quiet),
            ("m2".into(), defined(POST), Strength::Quiet),
        ]
    );
    assert_eq!(asked(&chain, signed(ADA)).unwrap(), []);
}

#[test]
fn one_act_alerts_an_account_once_however_many_of_its_relations_would() {
    let chain = chain();
    alert_me_of(&chain, REPORTER, &[ANSWER, POST]).unwrap();
    let mention = noted(1, Some(Strength::Alert));
    let tagged_too = vec![mention, quiet(1, ANSWER)];
    tell(&chain, said("tagged", tagged_too));
    let asked_twice = vec![quiet(1, POST), quiet(1, ANSWER)];
    tell(&chain, said("both", asked_twice));
    let here = Noted {
        strength: Some(Strength::Present),
        ..quiet(1, "here")
    };
    tell(&chain, said("called", vec![here, quiet(1, ANSWER)]));
    let told = strengths(&chain, 1);
    for object in ["tagged", "both", "called"] {
        let of_it: Vec<Strength> = (told.iter())
            .filter(|(id, ..)| id == object)
            .map(|(.., strength)| *strength)
            .collect();
        let alerts = of_it.iter().filter(|told| **told == Strength::Alert);
        assert_eq!(alerts.count(), 1, "{object}: {told:?}");
        assert!(!of_it.contains(&Strength::Present), "{object}: {told:?}");
    }
}

#[test]
fn what_is_no_notice_to_an_account_is_none_when_it_asks_to_be_alerted_of_it() {
    let chain = chain();
    chain.block(1, 9);
    alert_me_of(&chain, REPORTER, &[ANSWER]).unwrap();
    tell(&chain, said("by one it blocks", vec![quiet(1, ANSWER)]));
    let its_own = telling("its own", 1, Actor::Account(1), vec![quiet(1, ANSWER)]);
    tell(&chain, its_own);
    let untold = Noted {
        strength: None,
        ..quiet(1, ANSWER)
    };
    tell(
        &chain,
        telling("no notice", 1, Actor::Account(8), vec![untold]),
    );
    assert_eq!(strengths(&chain, 1), []);
}

#[test]
fn a_renamed_programs_notices_alert_as_they_were_asked_for_under_the_name_it_had() {
    let mut chain = chain();
    alert_me_of(&chain, REPORTER, &[ANSWER]).unwrap();
    chain.seat::<Reporter>("o/reporter");
    chain.register("o/reporter", 905);
    chain.rename(REPORTER, "o/reporter").unwrap();
    chain.host(PROGRAM).renamed(REPORTER, "o/reporter");
    let send = |id: &str| {
        let op = Op::Report(said(id, vec![quiet(1, ANSWER)]));
        let sent = chain.submit(signed(ADA), "o/reporter", &super::Report::Send(op));
        sent.unwrap();
    };
    send("m1");
    assert_eq!(
        asked(&chain, signed(ADA)).unwrap(),
        [("o/reporter".into(), defined(ANSWER))]
    );
    alert_me_of(&chain, "o/reporter", &[]).unwrap();
    send("m2");
    assert_eq!(
        strengths(&chain, 1),
        [
            ("m1".into(), defined(ANSWER), Strength::Alert),
            ("m2".into(), defined(ANSWER), Strength::Quiet),
        ],
        "taking it back takes back what was kept under the old name"
    );
}

#[test]
fn an_account_asks_for_itself_and_reads_its_own_list_alone() {
    let chain = chain();
    alert_me_of(&chain, REPORTER, &[ANSWER]).unwrap();
    let of_a_program = report(
        &chain,
        Op::AlertMeOf {
            program: REPORTER.into(),
            reasons: vec![defined(ANSWER)],
        },
    );
    of_a_program.unwrap();
    assert_eq!(asked(&chain, signed(ADA)).unwrap().len(), 1);
    for origin in [
        signed(b"a key of no account"),
        Origin::Program(OTHER.into()),
    ] {
        let refused = asked(&chain, origin).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
    }
    let unnamed = alert_me_of(&chain, REPORTER, &[""]).unwrap_err();
    assert_eq!(unnamed.code, code::INVALID_INPUT);
}

struct NothingRuns;

impl Program for NothingRuns {
    const NAME: &'static str = "programs";
    type Op = ();
    type Query = ::program::roster::Read;
    type Reply = ::program::roster::Reply;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, _: Self::Query) -> Result<Self::Reply, Error> {
        Ok(::program::roster::Reply::Program {
            height: 1,
            entry: None,
        })
    }
}

#[test]
fn a_program_that_does_not_run_is_refused_and_one_that_is_gone_is_taken_back() {
    let mut chain = chain();
    alert_me_of(&chain, REPORTER, &[ANSWER]).unwrap();
    chain.seat::<NothingRuns>("programs");
    let refused = alert_me_of(&chain, "reportr", &[ANSWER]).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
    assert_eq!(asked(&chain, signed(ADA)).unwrap().len(), 1);
    alert_me_of(&chain, REPORTER, &[]).unwrap();
    assert_eq!(asked(&chain, signed(ADA)).unwrap(), []);
}

#[test]
fn what_an_account_chose_and_received_goes_by_the_trait_as_by_its_own_ops() {
    use notifications_trait::{Op as Asked, Query as Question, Reply as Answer};
    let chain = chain();
    tell(&chain, telling("t", 1, Actor::System, vec![quiet(1, POST)]));
    let sends = |origin: Origin, op: &Asked| {
        let sent = chain.submit(origin, PROGRAM, &Sealed::of::<Asked>(op));
        sent.map(drop).map_err(|refusal| refusal.code)
    };
    let alert_me_of = Asked::AlertMeOf {
        program: REPORTER.into(),
        reasons: vec![defined(ANSWER)],
    };
    sends(signed(ADA), &alert_me_of).unwrap();
    sends(signed(ADA), &Asked::Received { through: 1 }).unwrap();
    assert_eq!(
        asked(&chain, signed(ADA)).unwrap(),
        [(REPORTER.to_owned(), defined(ANSWER))]
    );
    let answer = |origin: Origin, question: &Question| {
        chain.query_as::<_, Answer>(origin, PROGRAM, &Sealed::of::<Asked>(question))
    };
    let received = Question::Received { account: 1 };
    assert_eq!(
        answer(signed(ADA), &received).unwrap(),
        Answer::Received(Some(1))
    );
    let alerts = Question::Alerts {
        account: 1,
        page: PageRequest::default(),
    };
    let Answer::Alerts(alerts_of) = answer(signed(ADA), &alerts).unwrap() else {
        panic!("Alerts answers what an account asked for")
    };
    assert_eq!(alerts_of.items.len(), 1);
    for question in [&received, &alerts] {
        let refused = answer(signed(b"nobody"), question).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
    }
    let own = crate::describe(&Op::Received { through: 1 });
    let said = Sealed::of::<Asked>(&Asked::Received { through: 1 }).bytes();
    assert_eq!(crate::describe_by_trait(&said), Some(own));
}
