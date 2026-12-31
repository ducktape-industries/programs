//! A program an account turned off: told of quietly from then on and to that account alone, a call of it
//! too, listed with every program that ever told somebody aloud, and followed through a rename.
use notifications_trait::{Op as Asked, Query as Question, Reply as Answer};

use ::program::within::Sealed;

use super::*;

const BEN: AccountNumber = 2;

fn keep_quiet(chain: &MockChain, program: &str, quiet: bool) -> Result<(), Error> {
    let op = Op::KeepQuiet {
        program: program.into(),
        quiet,
    };
    chain.submit(signed(ADA), PROGRAM, &op).map(|_| ())
}

fn told(chain: &MockChain, id: &str, relations: Vec<Noted>) {
    tell(chain, telling(id, 1, Actor::System, relations));
}

fn aloud(recipient: AccountNumber, strength: Strength) -> Noted {
    noted(recipient, Some(strength))
}

fn strengths(chain: &MockChain, recipient: AccountNumber) -> Vec<(String, Strength)> {
    let told = notices_after(chain, recipient, 0).into_iter();
    told.map(|notice| {
        let id = notice.change.source.object.id().to_owned();
        (id, notice.strength)
    })
    .collect()
}

fn asked(chain: &MockChain, origin: Origin, page: PageRequest) -> Result<TellersPage, Error> {
    let query = Query::Tellers { account: 1, page };
    let Reply::Tellers(page) = asked_by(chain, origin, query)? else {
        panic!("Tellers answers who told somebody aloud")
    };
    let next = page.next;
    let tellers = page.items.into_iter().map(|teller| teller.read().unwrap());
    let tellers = tellers.map(|teller| (teller.program, teller.rings, teller.quiet));
    Ok((tellers.collect(), next))
}

type TellersPage = (Vec<(String, bool, bool)>, Option<Vec<u8>>);

fn tellers(chain: &MockChain) -> Vec<(String, bool, bool)> {
    let (tellers, _) = asked(chain, signed(ADA), PageRequest::default()).unwrap();
    tellers
}

fn shown_to(chain: &MockChain, account: AccountNumber) -> Vec<u64> {
    let question = Sealed::of::<Asked>(&Question::Told {
        account,
        after: Some(0),
        limit: None,
    });
    let origin = Origin::Program(PUSH.into());
    let Answer::Told(page) = chain.query_as(origin, PROGRAM, &question).unwrap() else {
        panic!("Told answers a page")
    };
    let told = page.items.iter().map(|told| told.read().unwrap());
    told.map(|told| told.notice.read().unwrap().change.seq)
        .collect()
}

fn woken(chain: &MockChain) -> Vec<(AccountNumber, Strength)> {
    let question = Sealed::of::<Asked>(&Question::ToCarry { after: 0, limit: 9 });
    let origin = Origin::Program(PUSH.into());
    let Answer::ToCarry(told) = chain.query_as(origin, PROGRAM, &question).unwrap() else {
        panic!("ToCarry answers what is to be carried")
    };
    let woken = told.items.iter().map(|woken| woken.read().unwrap());
    woken.map(|woken| (woken.account, woken.strength)).collect()
}

#[test]
fn a_program_turned_off_tells_that_account_nothing_aloud_and_everyone_else_as_before() {
    let chain = chain();
    keep_quiet(&chain, REPORTER, true).unwrap();
    for (id, strength) in [
        ("called", Strength::Ring),
        ("asked", Strength::Alert),
        ("here", Strength::Present),
    ] {
        told(&chain, id, vec![aloud(1, strength), aloud(BEN, strength)]);
    }
    let quiet = ["called", "asked", "here"].map(|id| (id.to_owned(), Strength::Quiet));
    assert_eq!(strengths(&chain, 1), quiet);
    assert_eq!(
        strengths(&chain, BEN),
        [
            ("called".into(), Strength::Ring),
            ("asked".into(), Strength::Alert),
            ("here".into(), Strength::Present),
        ]
    );
    assert_eq!(shown_to(&chain, 1), [0; 0]);
    assert_eq!(shown_to(&chain, BEN).len(), 3);
    assert_eq!(
        woken(&chain),
        [(BEN, Strength::Ring), (BEN, Strength::Alert)]
    );
}

#[test]
fn turned_on_again_it_tells_as_it_was_asked_to_before() {
    let chain = chain();
    let answer = || Reason::Defined("answer".into());
    let asks = Op::AlertMeOf {
        program: REPORTER.into(),
        reasons: vec![answer()],
    };
    chain.submit(signed(ADA), PROGRAM, &asks).unwrap();
    let answered = || Noted {
        reason: answer(),
        ..aloud(1, Strength::Quiet)
    };
    keep_quiet(&chain, REPORTER, true).unwrap();
    told(&chain, "off", vec![answered()]);
    keep_quiet(&chain, REPORTER, false).unwrap();
    told(&chain, "on", vec![answered()]);
    told(&chain, "called", vec![aloud(1, Strength::Ring)]);
    assert_eq!(
        strengths(&chain, 1),
        [
            ("off".into(), Strength::Quiet),
            ("on".into(), Strength::Alert),
            ("called".into(), Strength::Ring),
        ]
    );
}

#[test]
fn what_rang_before_it_was_turned_off_still_stops_ringing_as_it_is_taken_back() {
    let chain = chain();
    told(&chain, "call", vec![aloud(1, Strength::Ring)]);
    keep_quiet(&chain, REPORTER, true).unwrap();
    tell(&chain, telling("call", 2, Actor::System, Vec::new()));
    assert_eq!(woken(&chain), [(1, Strength::Ring), (1, Strength::Ring)]);
    told(&chain, "next", vec![aloud(1, Strength::Ring)]);
    tell(&chain, telling("next", 2, Actor::System, Vec::new()));
    assert_eq!(woken(&chain).len(), 2);
}

#[test]
fn a_program_is_listed_once_it_told_anybody_aloud_and_whether_it_rings() {
    let chain = chain();
    told(&chain, "quiet", vec![aloud(BEN, Strength::Quiet)]);
    assert_eq!(tellers(&chain), [], "there is nothing of it to turn off");
    told(&chain, "alert", vec![aloud(BEN, Strength::Alert)]);
    assert_eq!(tellers(&chain), [(REPORTER.into(), false, false)]);
    told(&chain, "ring", vec![aloud(BEN, Strength::Ring)]);
    told(&chain, "again", vec![aloud(BEN, Strength::Alert)]);
    assert_eq!(tellers(&chain), [(REPORTER.into(), true, false)]);
    keep_quiet(&chain, OTHER, true).unwrap();
    keep_quiet(&chain, REPORTER, true).unwrap();
    let both: [(String, bool, bool); 2] =
        [(OTHER.into(), false, true), (REPORTER.into(), true, true)];
    assert_eq!(tellers(&chain), both);
    let (first, next) = asked(&chain, signed(ADA), PageRequest::first(1)).unwrap();
    assert_eq!(first, both[..1]);
    let rest = PageRequest::resume(next, 1);
    let (last, none) = asked(&chain, signed(ADA), rest).unwrap();
    assert_eq!((last.as_slice(), none), (&both[1..], None));
    keep_quiet(&chain, OTHER, false).unwrap();
    assert_eq!(tellers(&chain), [(REPORTER.into(), true, true)]);
}

#[test]
fn a_program_every_account_it_tells_turned_off_stays_listed() {
    let chain = chain();
    keep_quiet(&chain, REPORTER, true).unwrap();
    told(&chain, "alert", vec![aloud(1, Strength::Alert)]);
    keep_quiet(&chain, REPORTER, false).unwrap();
    assert_eq!(tellers(&chain), [(REPORTER.into(), false, false)]);
}

#[test]
fn a_renamed_program_stays_off_and_is_listed_by_the_name_it_has() {
    let mut chain = chain();
    told(&chain, "ring", vec![aloud(BEN, Strength::Ring)]);
    keep_quiet(&chain, REPORTER, true).unwrap();
    chain.seat::<Reporter>("o/reporter");
    chain.register("o/reporter", 905);
    chain.rename(REPORTER, "o/reporter").unwrap();
    chain.host(PROGRAM).renamed(REPORTER, "o/reporter");
    assert_eq!(tellers(&chain), [("o/reporter".into(), true, true)]);
    let send = |id: &str| {
        let report = telling(id, 1, Actor::System, vec![aloud(1, Strength::Alert)]);
        let op = super::Report::Send(Op::Report(report));
        chain.submit(signed(ADA), "o/reporter", &op).unwrap();
    };
    send("m1");
    keep_quiet(&chain, "o/reporter", false).unwrap();
    send("m2");
    assert_eq!(
        strengths(&chain, 1),
        [
            ("m1".into(), Strength::Quiet),
            ("m2".into(), Strength::Alert),
        ]
    );
    assert_eq!(tellers(&chain), [("o/reporter".into(), true, false)]);
}

#[test]
fn an_account_turns_off_for_itself_and_reads_its_own_list_alone() {
    let chain = chain();
    let by_a_program = Op::KeepQuiet {
        program: REPORTER.into(),
        quiet: true,
    };
    report(&chain, by_a_program).unwrap();
    told(&chain, "alert", vec![aloud(1, Strength::Alert)]);
    assert_eq!(tellers(&chain), [(REPORTER.into(), false, false)]);
    for origin in [
        signed(b"a key of no account"),
        Origin::Program(OTHER.into()),
    ] {
        let refused = asked(&chain, origin, PageRequest::default()).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
    }
}

#[test]
fn a_program_that_does_not_run_is_refused_and_one_that_is_gone_is_left_out() {
    let mut chain = chain();
    told(&chain, "alert", vec![aloud(1, Strength::Alert)]);
    keep_quiet(&chain, REPORTER, true).unwrap();
    chain.seat::<super::alerts::NothingRuns>("programs");
    let refused = keep_quiet(&chain, "reportr", true).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
    assert_eq!(tellers(&chain), []);
    keep_quiet(&chain, REPORTER, false).unwrap();
}

#[test]
fn an_upgrade_lists_who_told_somebody_aloud_before_that_was_noted() {
    let chain = chain();
    told(&chain, "alert", vec![aloud(BEN, Strength::Alert)]);
    told(&chain, "ring", vec![aloud(BEN, Strength::Ring)]);
    told(&chain, "quiet", vec![aloud(1, Strength::Quiet)]);
    let run = || chain.host(PROGRAM).exec(chain.env(PROGRAM));
    crate::state::LOUD.remove(&run(), &REPORTER.to_owned());
    assert_eq!(tellers(&chain), []);
    let mut after = None;
    loop {
        after = crate::alerts::note_who_was_loud_before(&run(), after.as_deref(), 1).unwrap();
        if after.is_none() {
            break;
        }
    }
    assert_eq!(tellers(&chain), [(REPORTER.into(), true, false)]);
}
