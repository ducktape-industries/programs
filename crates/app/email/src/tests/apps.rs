//! An app that has people outside mailed: only in words a person approved themselves, no more a day than
//! they said, each letter once, and none any more from the moment they take it back.
use ::program::within::Sealed as Asked;
use ::program::{MockHost, Origin, Program as _, code};
use ahead_trait::Ahead as _;
use approvals_trait::{Target, ToSign};
use awaits_role::{WorkEnd, WorkWent};
use confirming_trait::{Confirming as _, Sending, Sheet, Words, in_language, sheet_in_language};
use email_trait::{Allowed, Asking, DAY_IS_FULL, Letter, NOT_APPROVED, Query as OfTheTrait};
use identity_role::mock::{HostIdentity as _, Roster};

use super::hosted::*;
use crate::examples::wording;
use crate::*;

const DAY: u64 = 24 * 60 * 60;
const GOES: Outcome = Outcome::Sent { own: Some([4; 16]) };

fn allowed(words: Wording, a_day: u32) -> Op {
    Op::AllowApp {
        address: SUPPORT.into(),
        program: BOOKINGS.into(),
        words,
        a_day,
    }
}

fn stopped(words: Option<&str>) -> Op {
    Op::StopApp {
        address: SUPPORT.into(),
        program: BOOKINGS.into(),
        words: words.map(str::to_owned),
    }
}

/// A network where eddy let an app send one wording, 50 a day.
fn letting() -> World {
    let world = World::keyed();
    world.send(EDDY, allowed(wording(), 50)).unwrap();
    world
}

fn slip(id: u8) -> Slip {
    Slip {
        id: [id; ID],
        key: 1,
        content: vec![id; 73],
        to_carrier: vec![id; WRAPPED],
        filling: vec![id; 90],
    }
}

fn letter(slip: &Slip) -> Letter {
    Letter {
        from: SUPPORT.into(),
        words: wording().name,
        sealed: abi::encode(slip),
    }
}

fn asking(words: Wording) -> Asking {
    Asking {
        from: SUPPORT.into(),
        words,
        a_day: 50,
        why: "Bookings will email each guest once their table is booked.".into(),
    }
}

fn mails(world: &World, id: u8) -> Result<(), String> {
    let sent = world.app(Booked::Mails(letter(&slip(id))));
    sent.map(drop).map_err(|refused| refused.code)
}

fn wrote(world: &World, id: u8, how: Writing) -> Result<Vec<u8>, ::program::Error> {
    world.says(Said::Wrote {
        mailbox: 1,
        id: [id; ID],
        how,
    })
}

fn written(world: &World) -> Writing {
    let (body, size) = world.body(9);
    Writing::Written {
        envelope: vec![3; 40],
        body,
        size,
    }
}

fn waits_to_be_written(world: &World, id: u8) -> Option<ToWrite> {
    let asked = Query::ToWrite {
        mailbox: 1,
        id: [id; ID],
    };
    match world.ask(asked) {
        Reply::ToWrite(waits) => waits.map(|waits| waits.read().unwrap()),
        other => panic!("{other:?}"),
    }
}

/// The app's letter `id`, which its carrier has written, as the first mail kept.
fn on_its_way(world: &mut World, id: u8) -> MailId {
    mails(world, id).unwrap();
    world.blocks(2);
    wrote(world, id, written(world)).unwrap();
    world.egress(Carried::Answers);
    world.blocks(2);
    let asked = Query::KeptAs {
        mailbox: 1,
        id: [id; ID],
    };
    match world.ask(asked) {
        Reply::KeptAs(Some(mail)) => mail,
        other => panic!("{other:?}"),
    }
}

fn goes(world: &World, mail: MailId, attempt: u32) {
    world.says(Said::Took { mail, attempt }).unwrap();
    let how = GOES;
    world.says(Said::Went { mail, attempt, how }).unwrap();
    world.egress(Carried::Answers);
}

fn heard(world: &mut World) -> Vec<(WorkWent, String)> {
    world.blocks(2);
    let heard: Vec<WorkEnd> = world.chain.query(BOOKINGS, &()).unwrap();
    heard.into_iter().map(|end| (end.went, end.said)).collect()
}

fn stands(world: &World) -> Option<Allowed> {
    let asked = OfTheTrait::Allowed {
        program: BOOKINGS.into(),
        from: SUPPORT.into(),
        words: wording().name,
    };
    match world.by_the_trait(&asked) {
        email_trait::Reply::Allowed(allowed) => allowed,
        other => panic!("{other:?}"),
    }
}

fn changed() -> Wording {
    Wording {
        text: wording().text.replace("answer this email", "write to us"),
        ..wording()
    }
}

#[test]
fn an_app_mails_nobody_in_words_no_person_approved() {
    let world = World::keyed();
    assert_eq!(mails(&world, 1), Err(NOT_APPROVED.to_owned()));
    world.send(EDDY, allowed(wording(), 50)).unwrap();
    let mut other = letter(&slip(1));
    other.words = "Our newsletter".into();
    let refused = world.app(Booked::Mails(other)).unwrap_err();
    assert_eq!(refused.code, NOT_APPROVED, "{refused:?}");
    assert_eq!(world.told(), []);
    assert_eq!(mails(&world, 1), Ok(()));
}

#[test]
fn only_a_person_who_decides_about_the_address_lets_an_app_send_and_signs_it_themselves() {
    let world = World::keyed();
    for account in [KEVIN, TECH] {
        let refused = world.send(account, allowed(wording(), 50)).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{account}: {refused:?}");
    }
    assert_eq!(stands(&world), None);
    world.send(EDDY, allowed(wording(), 50)).unwrap();
    assert_eq!(stands(&world).map(|stands| stands.left_today), Some(50));
}

#[test]
fn a_yes_somebody_gave_ahead_approves_no_apps_words() {
    let host = MockHost::default();
    host.identity(Roster::users([EDDY, TECH]));
    let sent = host.sent_for(EDDY, TECH, MockHost::env(PROGRAM));
    let refused = apps::by_a_person(&host.exec(sent), SUPPORT).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{refused:?}");
    assert!(Email::in_person(EDDY, &allowed(wording(), 50)));
    assert!(!Email::in_person(EDDY, &stopped(None)));
}

#[test]
fn an_app_puts_the_same_words_before_the_people_who_decide_once() {
    let world = World::keyed();
    let asks = |words: Wording| -> Option<u64> {
        abi::decode(&world.app(Booked::Asks(asking(words))).unwrap()).unwrap()
    };
    assert_eq!(asks(wording()), Some(1));
    assert_eq!(asks(wording()), Some(1), "a no is not asked over");
    assert_eq!(asks(changed()), Some(2));
    let put: Vec<ToSign> = world.chain.query(Petitions::NAME, &()).unwrap();
    let ToSign {
        target,
        signers,
        from,
        ..
    } = &put[0];
    let Target::Op { program, op } = target else {
        panic!("one op of email's: {target:?}")
    };
    assert_eq!(program, PROGRAM);
    assert_eq!(abi::decode::<Op>(op).unwrap(), allowed(wording(), 50));
    assert_eq!(signers, &[ORTHORY, EDDY]);
    assert_eq!(from, "duck://net-11111111/@example/bookings");
    world.send(EDDY, allowed(changed(), 50)).unwrap();
    assert_eq!(asks(changed()), None, "it stands");
}

#[test]
fn an_app_has_no_more_words_put_to_people_than_they_may_approve() {
    let world = World::keyed();
    let named = |which: usize| Wording {
        name: format!("Letter {which}"),
        ..wording()
    };
    let asks = |which| {
        let asked = world.app(Booked::Asks(asking(named(which))));
        asked.map(drop).map_err(|refused| refused.code)
    };
    let approves = |which| {
        let sent = world.send(EDDY, allowed(named(which), 50));
        sent.map(drop).map_err(|refused| refused.code)
    };
    let one_too_many = Err("wrong_state".to_owned());
    approves(0).unwrap();
    (1..WORDINGS).for_each(|which| asks(which).unwrap());
    assert_eq!(asks(WORDINGS), one_too_many);
    assert_eq!(approves(WORDINGS), one_too_many);
    (1..WORDINGS).for_each(|which| approves(which).unwrap());
    assert_eq!(asks(WORDINGS), one_too_many);
    world.send(EDDY, stopped(Some("Letter 3"))).unwrap();
    asks(WORDINGS).unwrap();
}

#[test]
fn an_apps_letter_is_written_by_the_carrier_goes_out_as_any_other_and_the_app_hears_so() {
    let mut world = letting();
    mails(&world, 1).unwrap();
    world.blocks(2);
    let told = ("example-mail".to_owned(), asked_path(1, &[1; ID]));
    assert_eq!(world.told(), [told]);
    let waits = waits_to_be_written(&world, 1).unwrap();
    assert_eq!(
        (waits.apps, waits.address.as_str()),
        (vec![BOOKINGS.to_owned()], SUPPORT)
    );
    assert_eq!((waits.words, waits.slip), (wording(), slip(1)));
    wrote(&world, 1, written(&world)).unwrap();
    world.egress(Carried::Answers);
    assert_eq!(waits_to_be_written(&world, 1), None);
    let [thread] = world.threads(EDDY, true).try_into().unwrap();
    assert!(world.threads(EDDY, false).is_empty(), "it fills no inbox");
    assert!(world.noticed(EDDY).is_empty());
    let mail = thread.id;
    let of = Query::WrittenFor { mail };
    let Reply::WrittenFor(Some(of)) = world.ask(of) else {
        panic!("a letter written for an app")
    };
    let of = of.read().unwrap();
    assert_eq!((of.program, of.words), (BOOKINGS.into(), wording().name));
    world.blocks(2);
    assert_eq!(world.told()[0].1, letter_path(mail, 1));
    assert!(heard(&mut world).is_empty(), "it has not gone yet");
    goes(&world, mail, 1);
    let end = (WorkWent::Done, "The email went out.".to_owned());
    assert_eq!(heard(&mut world), [end]);
}

#[test]
fn a_letter_asked_for_again_goes_once() {
    let mut world = letting();
    mails(&world, 1).unwrap();
    mails(&world, 1).unwrap();
    world.blocks(2);
    assert_eq!(world.told().len(), 1);
    wrote(&world, 1, written(&world)).unwrap();
    world.egress(Carried::Answers);
    world.blocks(2);
    mails(&world, 1).unwrap();
    let again = wrote(&world, 1, written(&world)).unwrap_err();
    assert_eq!(again.code, code::WRONG_STATE, "{again:?}");
    let mail = world.threads(EDDY, true)[0].id;
    goes(&world, mail, 1);
    mails(&world, 1).unwrap();
    world.blocks(3);
    assert_eq!(world.told(), []);
    assert_eq!(world.threads(EDDY, true).len(), 1);
    assert_eq!(stands(&world).map(|stands| stands.left_today), Some(49));
}

#[test]
fn what_a_device_sealed_once_is_no_letter_in_other_words() {
    let mut world = letting();
    let day_before = Wording {
        name: "The day before".into(),
        ..wording()
    };
    world.send(EDDY, allowed(day_before, 50)).unwrap();
    let in_others = Letter {
        words: "The day before".into(),
        ..letter(&slip(1))
    };
    let refused = |world: &World| {
        let sent = world.app(Booked::Mails(in_others.clone()));
        sent.unwrap_err().code
    };
    let mail = on_its_way(&mut world, 1);
    assert_eq!(refused(&world), code::STALE, "it is kept");
    goes(&world, mail, 1);
    assert_eq!(refused(&world), code::STALE, "it went");
    mails(&world, 2).unwrap();
    let waits = Letter {
        sealed: abi::encode(&slip(2)),
        ..in_others.clone()
    };
    let waits = world.app(Booked::Mails(waits)).unwrap_err();
    assert_eq!(waits.code, code::STALE, "it waits to be written");
}

#[test]
fn a_letter_that_did_not_leave_is_sent_again_where_its_app_asks_for_it_again() {
    let mut world = letting();
    let mail = on_its_way(&mut world, 1);
    world.egress(Carried::IsOutOfReach);
    let [(went, why)] = heard(&mut world).try_into().unwrap();
    assert_eq!(went, WorkWent::Failed);
    assert!(why.contains("could not be reached"), "{why}");
    mails(&world, 1).unwrap();
    world.blocks(2);
    assert_eq!(world.told()[0].1, letter_path(mail, 2));
    goes(&world, mail, 2);
    assert_eq!(heard(&mut world)[1].0, WorkWent::Done);
}

#[test]
fn one_whose_carrier_was_lost_as_it_sent_is_not_sent_again_by_the_app() {
    let mut world = letting();
    let mail = on_its_way(&mut world, 1);
    world.says(Said::Took { mail, attempt: 1 }).unwrap();
    world.egress(Carried::Answers);
    let [(went, why)] = heard(&mut world).try_into().unwrap();
    assert_eq!(went, WorkWent::Failed);
    assert!(why.contains("may have gone"), "{why}");
    assert_eq!(mails(&world, 1), Err(code::WRONG_STATE.to_owned()));
}

#[test]
fn what_the_carrier_cannot_write_is_told_to_the_app_and_keeps_nothing() {
    let mut world = letting();
    mails(&world, 1).unwrap();
    world.blocks(2);
    let why = NotWritten::NotFilled {
        how: NotFilled::Lacks {
            blank: "day".into(),
        },
    };
    wrote(&world, 1, Writing::NotWritten { why }).unwrap();
    world.egress(Carried::Answers);
    let [(went, why)] = heard(&mut world).try_into().unwrap();
    assert_eq!(went, WorkWent::Failed);
    assert!(why.contains("\"day\" is left out"), "{why}");
    assert!(world.threads(EDDY, true).is_empty());
}

#[test]
fn a_carrier_that_cannot_be_reached_leaves_a_letter_unwritten() {
    let mut world = letting();
    mails(&world, 1).unwrap();
    world.blocks(2);
    world.egress(Carried::IsOutOfReach);
    assert_eq!(heard(&mut world)[0].0, WorkWent::Failed);
    assert_eq!(waits_to_be_written(&world, 1), None);
    mails(&world, 1).unwrap();
    assert!(waits_to_be_written(&world, 1).is_some());
}

#[test]
fn other_words_take_the_place_of_those_that_stand_only_once_a_person_approved_them() {
    let mut world = letting();
    world.app(Booked::Asks(asking(changed()))).unwrap();
    mails(&world, 1).unwrap();
    world.blocks(2);
    let waits = waits_to_be_written(&world, 1).unwrap();
    assert_eq!(waits.words, wording(), "until then the old ones go on");
    world.send(EDDY, allowed(changed(), 50)).unwrap();
    assert_eq!(waits_to_be_written(&world, 1), None);
    wrote(&world, 1, written(&world)).unwrap();
    assert!(world.threads(EDDY, true).is_empty());
    world.egress(Carried::Answers);
    let [(went, why)] = heard(&mut world).try_into().unwrap();
    assert_eq!(went, WorkWent::Failed);
    assert!(why.contains("changed or taken back"), "{why}");
    assert_eq!(
        mails(&world, 1),
        Err(code::STALE.to_owned()),
        "one key seals one text"
    );
    mails(&world, 2).unwrap();
    assert_eq!(waits_to_be_written(&world, 2).unwrap().words, changed());
}

#[test]
fn a_letter_waits_on_while_a_person_changes_only_how_many_go_a_day() {
    let mut world = letting();
    mails(&world, 1).unwrap();
    world.blocks(2);
    world.send(EDDY, allowed(wording(), 80)).unwrap();
    assert!(waits_to_be_written(&world, 1).is_some());
    wrote(&world, 1, written(&world)).unwrap();
    world.egress(Carried::Answers);
    world.blocks(2);
    world.send(EDDY, allowed(wording(), 90)).unwrap();
    goes(&world, world.threads(EDDY, true)[0].id, 1);
    assert_eq!(heard(&mut world)[0].0, WorkWent::Done);
    assert_eq!(stands(&world).map(|stands| stands.left_today), Some(89));
}

#[test]
fn a_letter_written_in_words_that_were_changed_since_goes_neither_first_nor_again() {
    let mut world = letting();
    let mail = on_its_way(&mut world, 1);
    world.send(EDDY, allowed(changed(), 50)).unwrap();
    let took = world.says(Said::Took { mail, attempt: 1 }).unwrap_err();
    assert_eq!(took.code, NOT_APPROVED, "{took:?}");
    world.egress(Carried::Answers);
    assert_eq!(heard(&mut world)[0].0, WorkWent::Failed);
    assert_eq!(mails(&world, 1), Err(code::STALE.to_owned()));
    world.blocks(2);
    assert_eq!(world.told(), []);
}

#[test]
fn a_letter_taken_back_before_it_left_does_not_go() {
    let mut world = letting();
    let mail = on_its_way(&mut world, 1);
    world.send(ORTHORY, stopped(None)).unwrap();
    let took = world.says(Said::Took { mail, attempt: 1 }).unwrap_err();
    assert_eq!(took.code, NOT_APPROVED, "{took:?}");
    world.egress(Carried::Answers);
    let [(went, why)] = heard(&mut world).try_into().unwrap();
    assert_eq!(went, WorkWent::Failed);
    assert!(why.contains("taken back"), "{why}");
    assert_eq!(mails(&world, 2), Err(NOT_APPROVED.to_owned()));
    let again = Op::SendAgain {
        mail,
        to_carrier: vec![6; WRAPPED],
    };
    world.send(EDDY, again).unwrap();
    world.blocks(2);
    goes(&world, mail, 2);
}

#[test]
fn one_wording_is_taken_back_and_the_others_go_on() {
    let world = letting();
    let day_before = Wording {
        name: "The day before".into(),
        ..wording()
    };
    world.send(EDDY, allowed(day_before, 50)).unwrap();
    let by_kevin = world.send(KEVIN, stopped(None)).unwrap_err();
    assert_eq!(by_kevin.code, code::UNAUTHORIZED);
    world.send(EDDY, stopped(Some("The day before"))).unwrap();
    assert!(stands(&world).is_some());
    let again = world.send(EDDY, stopped(Some("The day before")));
    assert_eq!(again.unwrap_err().code, code::NOT_FOUND);
    world.send(EDDY, stopped(None)).unwrap();
    let page = PageRequest::first(10);
    let left = world.ask(Query::Apps { mailbox: 1, page });
    let Reply::Apps(left) = left else {
        panic!("{left:?}")
    };
    assert_eq!(left.items, []);
}

#[test]
fn a_day_takes_no_more_letters_than_a_person_said_and_the_next_one_does() {
    let mut world = World::keyed();
    world.send(EDDY, allowed(wording(), 2)).unwrap();
    assert_eq!(mails(&world, 1), Ok(()));
    assert_eq!(mails(&world, 2), Ok(()));
    assert_eq!(mails(&world, 3), Err(DAY_IS_FULL.to_owned()));
    world.blocks(DAY);
    assert_eq!(mails(&world, 3), Ok(()));
    assert_eq!(stands(&world).map(|stands| stands.left_today), Some(1));
}

#[test]
fn all_apps_together_send_no_more_a_day_than_the_owners_said() {
    let world = letting();
    let by_kevin = world.send(KEVIN, Op::LimitApps { a_day: 9 }).unwrap_err();
    assert_eq!(by_kevin.code, code::UNAUTHORIZED);
    let much = world.send(EDDY, allowed(changed(), TOGETHER_A_DAY + 1));
    assert_eq!(much.unwrap_err().code, code::INVALID_INPUT);
    world.send(EDDY, Op::LimitApps { a_day: 1 }).unwrap();
    assert_eq!(mails(&world, 1), Ok(()));
    assert_eq!(mails(&world, 2), Err(DAY_IS_FULL.to_owned()));
    let Reply::Together(together) = world.ask(Query::Together) else {
        panic!("what all may send")
    };
    let together = together.read().unwrap();
    assert_eq!((together.a_day, together.sent_today), (1, 1));
}

#[test]
fn a_letter_sealed_before_the_address_had_its_newest_key_goes_and_one_of_no_key_does_not() {
    let world = letting();
    world.makes_a_key(1);
    assert_eq!(mails(&world, 1), Ok(()));
    for key in [0, 3] {
        let sealed = Slip { key, ..slip(2) };
        let refused = world.app(Booked::Mails(letter(&sealed))).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{key}: {refused:?}");
    }
}

#[test]
fn a_device_seals_with_the_newest_key_of_an_address_that_is_open() {
    let world = World::keyed();
    let sealing = |from: &str| {
        let from = from.to_owned();
        match world.by_the_trait(&OfTheTrait::Sealing { from }) {
            email_trait::Reply::Sealing(sealing) => sealing,
            other => panic!("{other:?}"),
        }
    };
    let with = sealing("Support@Example.org").unwrap();
    assert_eq!(with.form, LETTER_FORM);
    let with: SealedWith = abi::decode(&with.with).unwrap();
    assert_eq!((with.address.as_str(), with.mailbox), (SUPPORT, 1));
    assert_eq!((with.under.version, with.opens), (1, vec![5; 1216]));
    assert_eq!(sealing("nobody@example.org"), None);
}

#[test]
fn an_app_that_gets_another_name_goes_on_with_what_it_may_send() {
    let mut world = letting();
    let mail = on_its_way(&mut world, 1);
    world.chain.rename(BOOKINGS, "example/tables").unwrap();
    world.says(Said::Took { mail, attempt: 1 }).unwrap();
    let page = PageRequest::first(10);
    let Reply::Apps(apps) = world.ask(Query::Apps { mailbox: 1, page }) else {
        panic!("the apps of an address")
    };
    let app = apps.items[0].read().unwrap();
    assert_eq!((app.program.as_str(), app.a_day), ("example/tables", 50));
    assert_eq!(app.sent_today, 1);
    mails(&world, 2).unwrap();
    let waits = waits_to_be_written(&world, 2).unwrap();
    assert_eq!(
        waits.apps,
        [BOOKINGS, "example/tables"],
        "a device sealed for it under either"
    );
}

#[test]
fn new_code_has_the_carrier_told_again_of_a_letter_it_has_still_to_write() {
    let mut world = letting();
    mails(&world, 1).unwrap();
    world.blocks(2);
    world.upgraded();
    world.blocks(2);
    assert_eq!(world.told().len(), 2);
    wrote(&world, 1, written(&world)).unwrap();
    assert_eq!(world.threads(EDDY, true).len(), 1);
}

#[test]
fn nobody_else_has_a_carrier_told_of_a_letter_or_an_apps_letter_sent() {
    let world = letting();
    mails(&world, 1).unwrap();
    let wakes = Op::WakeAsked {
        mailbox: 1,
        id: [1; ID],
    };
    assert_eq!(
        world.send(EDDY, wakes).unwrap_err().code,
        code::UNAUTHORIZED
    );
    let by_eddy = Asked::of::<email_trait::Op>(&email_trait::Op::Send(letter(&slip(2))));
    let by_eddy = (world.chain).submit(Origin::Signed(key(EDDY)), PROGRAM, &by_eddy);
    assert_eq!(by_eddy.unwrap_err().code, code::UNAUTHORIZED);
}

fn before_it_goes(world: &World, op: &Op) -> (Words, Option<Sheet>) {
    let sending = || Sending {
        op: abi::encode(op),
        by: None,
        once_approved: true,
        block_time: None,
    };
    let ctx = world.rows();
    let (words, sheet) = (
        Email::words(&ctx, sending()).unwrap(),
        Email::sheet(&ctx, sending()).unwrap(),
    );
    let words = in_language(&words, "en").unwrap().clone();
    (words, sheet_in_language(&sheet, "en").cloned())
}

fn reads(runs: &[confirming_trait::Run]) -> String {
    let said = runs.iter().map(|run| match run.is_example {
        true => format!("[{}]", run.text),
        false => run.text.clone(),
    });
    said.collect()
}

#[test]
fn whoever_approves_reads_the_letter_as_it_arrives_and_what_stood_there_before() {
    let world = World::keyed();
    let (words, sheet) = before_it_goes(&world, &allowed(wording(), 50));
    assert_eq!(words.title, "Let bookings send this email");
    let names_it = |words: &Words| {
        let mut facts = words.facts.iter();
        facts.any(|fact| (fact.label == "The app's full name") & (fact.value == BOOKINGS))
    };
    assert!(names_it(&words), "a title is what an app gives itself");
    let sheet = sheet.unwrap();
    let heads: Vec<_> = (sheet.paper.heads.iter())
        .map(|head| (head.label.as_str(), reads(&head.said)))
        .collect();
    let of = |label, said: &str| (label, said.to_owned());
    assert_eq!(
        heads,
        [
            of("From", "Maru Kitchen <support@example.org>"),
            of("To", "the guest who booked"),
            of("Subject", "Your table on [Saturday 9 January] is booked"),
        ]
    );
    let text = reads(&sheet.paper.text);
    assert!(text.starts_with("Hello [Mina Park],\n\n"), "{text}");
    assert_eq!(sheet.instead_of, None);
    world.send(EDDY, allowed(wording(), 50)).unwrap();
    let (words, sheet) = before_it_goes(&world, &allowed(changed(), 80));
    assert_eq!(words.title, "Let bookings send this email instead");
    let a_day = words.facts.iter().find(|fact| fact.label == "In one day");
    assert!(a_day.unwrap().value.ends_with("Until now 50."));
    let before = sheet.unwrap().instead_of.unwrap();
    assert!(reads(&before.text).contains("answer this email"));
    let (words, sheet) = before_it_goes(&world, &stopped(None));
    assert_eq!(
        words.title,
        "bookings sends no more email from support@example.org"
    );
    assert!(names_it(&words));
    assert_eq!(sheet, None);
}
