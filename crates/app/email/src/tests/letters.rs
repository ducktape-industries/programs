//! A letter's way out: its carrier is told, takes it once per attempt and says what became of it,
//! and each way that can stop leaves a standing its writer can act on.
use ::program::code;

use super::hosted::*;
use crate::*;

fn standing(world: &World, letter: MailId) -> (u32, Standing) {
    match world.mail(letter).unwrap().way {
        Way::Out {
            attempt, standing, ..
        } => (attempt, standing),
        Way::In => panic!("a letter goes out"),
    }
}

fn took(mail: MailId, attempt: u32) -> Said {
    Said::Took { mail, attempt }
}

fn went(mail: MailId, attempt: u32, how: Outcome) -> Said {
    Said::Went { mail, attempt, how }
}

const SENT: Outcome = Outcome::Sent { own: Some([4; 16]) };

/// A letter eddy wrote, whose carrier was told of it.
fn told() -> (World, MailId) {
    let mut world = World::keyed();
    let letter = world.writes(EDDY, 1, None);
    assert_eq!(standing(&world, letter), (1, Standing::Waiting));
    assert_eq!(world.told(), []);
    world.blocks(2);
    let path = letter_path(letter, 1);
    assert_eq!(world.told(), [("example-mail".to_owned(), path)]);
    (world, letter)
}

#[test]
fn a_letter_goes_out_and_its_answer_comes_back_to_its_thread() {
    let (world, letter) = told();
    world.says(took(letter, 1)).unwrap();
    assert_eq!(standing(&world, letter), (1, Standing::Taken));
    world.says(went(letter, 1, SENT)).unwrap();
    world.egress(Carried::Answers);
    let (_, stands) = standing(&world, letter);
    assert!(matches!(stands, Standing::Sent { .. }), "{stands:?}");
    let answer = Place {
        thread: None,
        own: Some([5; 16]),
        refers: vec![[4; 16]],
    };
    world.comes(2, answer).unwrap();
    assert_eq!(world.threads(EDDY, false)[0].mails, 2);
}

#[test]
fn a_letter_is_taken_once_an_attempt() {
    let (world, letter) = told();
    world.says(took(letter, 1)).unwrap();
    let again = world.says(took(letter, 1)).unwrap_err();
    assert_eq!(again.code, code::WRONG_STATE, "{again:?}");
    let early = world.says(took(letter, 2)).unwrap_err();
    assert_eq!(early.code, code::STALE, "{early:?}");
}

#[test]
fn a_carrier_out_of_reach_leaves_a_letter_unsent_and_takes_it_no_more() {
    let (world, letter) = told();
    world.egress(Carried::IsOutOfReach);
    assert_eq!(standing(&world, letter), (1, Standing::NotTaken));
    let late = world.says(took(letter, 1)).unwrap_err();
    assert_eq!(late.code, code::WRONG_STATE, "{late:?}");
}

#[test]
fn a_carrier_lost_midway_leaves_it_unknown_until_it_says() {
    let (world, letter) = told();
    world.says(took(letter, 1)).unwrap();
    world.egress(Carried::Answers);
    assert_eq!(standing(&world, letter), (1, Standing::Unknown));
    world.says(went(letter, 1, SENT)).unwrap();
    let (_, stands) = standing(&world, letter);
    assert!(matches!(stands, Standing::Sent { .. }), "{stands:?}");
}

#[test]
fn a_refused_letter_says_why_and_is_sent_again_by_a_reader() {
    let (mut world, letter) = told();
    world.says(took(letter, 1)).unwrap();
    let refused = Outcome::Refused { why: vec![1, 2] };
    world.says(went(letter, 1, refused.clone())).unwrap();
    world.egress(Carried::Answers);
    let stands = Standing::Refused { why: vec![1, 2] };
    assert_eq!(standing(&world, letter), (1, stands));
    let again = Op::SendAgain {
        mail: letter,
        to_carrier: vec![6; 1168],
    };
    let stranger = world.send(KEVIN, again.clone()).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    world.send(ORTHORY, again.clone()).unwrap();
    assert_eq!(standing(&world, letter), (2, Standing::Waiting));
    world.blocks(2);
    assert_eq!(world.told()[0].1, letter_path(letter, 2));
    let replayed = world.says(went(letter, 1, refused)).unwrap_err();
    assert_eq!(replayed.code, code::STALE, "{replayed:?}");
    world.says(took(letter, 2)).unwrap();
    world.says(went(letter, 2, SENT)).unwrap();
    let after = world.send(EDDY, again).unwrap_err();
    assert_eq!(after.code, code::WRONG_STATE, "it went out: {after:?}");
}

#[test]
fn a_letter_the_carrier_cannot_open_has_not_gone_out() {
    let (world, letter) = told();
    world.says(took(letter, 1)).unwrap();
    world.says(went(letter, 1, Outcome::NotOpened)).unwrap();
    assert_eq!(standing(&world, letter), (1, Standing::NotTaken));
}

#[test]
fn new_code_tells_the_carrier_of_a_waiting_letter_again_and_of_no_taken_one() {
    let (mut world, waiting) = told();
    let taken = world.writes(EDDY, 2, None);
    world.blocks(2);
    world.says(took(taken, 1)).unwrap();
    world.upgraded();
    assert_eq!(standing(&world, taken), (1, Standing::Unknown));
    assert_eq!(standing(&world, waiting), (1, Standing::Waiting));
    world.blocks(2);
    let told = world.told();
    let path = letter_path(waiting, 1);
    assert_eq!(told.iter().filter(|(_, at)| *at == path).count(), 2);
}

#[test]
fn a_letter_is_a_readers_to_the_mailboxs_newest_key_and_once() {
    let world = World::keyed();
    let letter = |key: u32, thread: Option<u64>| Op::Send {
        mailbox: 1,
        thread,
        sealed: world.sealed(1, key),
        to_carrier: vec![1; 1168],
    };
    let stranger = world.send(KEVIN, letter(1, None)).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    let older = world.send(EDDY, letter(0, None)).unwrap_err();
    assert_eq!(older.code, encryption_contract::KEY_BEHIND, "{older:?}");
    let nowhere = world.send(EDDY, letter(1, Some(9))).unwrap_err();
    assert_eq!(nowhere.code, code::NOT_FOUND, "{nowhere:?}");
    let kept_as = |mailbox: MailboxId| {
        let id = world.sealed(1, 1).id;
        world.ask(Query::KeptAs { mailbox, id })
    };
    assert_eq!(kept_as(1), Reply::KeptAs(None));
    let sent = world.send(EDDY, letter(1, None)).unwrap();
    let number = abi::decode::<MailId>(&sent).unwrap();
    assert_eq!(kept_as(1), Reply::KeptAs(Some(number)));
    assert_eq!(kept_as(2), Reply::KeptAs(None), "there is no such mailbox");
    let twice = world.send(EDDY, letter(1, None)).unwrap();
    assert_eq!(twice, sent, "the letter kept already, by its number");
    assert_eq!(world.threads(EDDY, false).len(), 1);
}

#[test]
fn nobody_else_wakes_a_carrier() {
    let world = World::keyed();
    let letter = world.writes(EDDY, 1, None);
    let wake = Op::Wake {
        mail: letter,
        attempt: 1,
    };
    let refused = world.send(EDDY, wake).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}
