//! What links a conversation's messages from outside it: each program that registered answers for
//! its own links to the messages asked about, and one that does not answer hides no other's.
use super::posts_watched::{asked_at_home, at_home};
use super::rooms::linking_tags;
use super::*;
use crate::{Between, Linking};

const VOICE: &str = "ducktape-industries/voice";
const VOICE_PROGRAM: Principal = Principal::Account(903);
const BOT_PROGRAM: Principal = Principal::Account(902);
const EVERY: Between = Between {
    from: 0,
    before: None,
};

fn general() -> Address {
    at(GENERAL, None)
}

fn registers(talk: &mut Talk, program: &Principal) {
    let linking = linking_tags();
    talk.ok(program, Op::RegisterLinking { linking });
}

fn keeps(talk: &mut Talk, at: Address, root: u64, link: &str) {
    let (seq, link) = (root, link.to_owned());
    talk.rooms_do(RoomsOp::Link(at, Linking { root, seq, link }));
}

fn kept_by(program: &str, thing: &str) -> String {
    ducklink::mint("net-725bcad1", program, &[thing]).unwrap()
}

fn page(
    talk: &Talk,
    at: Address,
    between: &[Between],
    page: PageRequest,
) -> (Vec<Linking>, Option<Vec<u8>>) {
    let between = between.to_vec();
    let asked = Query::Linking { at, between, page };
    let Reply::Linking(page) = asked_at_home(talk, asked) else {
        panic!("Linking answers what links the messages asked about");
    };
    let read = page.items.iter().map(|linking| linking.read().unwrap());
    (read.collect(), page.next)
}

fn linking(talk: &Talk, at: Address, between: &[Between]) -> Vec<(u64, String)> {
    let (every, next) = page(talk, at, between, PageRequest::every());
    assert_eq!(next, None);
    let rows = every.into_iter();
    rows.map(|linking| (linking.root, linking.link)).collect()
}

#[test]
fn a_program_answers_for_its_own_links_to_the_messages_asked_about() {
    let mut talk = Talk::with_room(Posting::Anyone);
    at_home(&talk);
    let task = kept_by(ROOMS, "seven");
    keeps(&mut talk, general(), 1, &task);
    keeps(&mut talk, general(), 2, &kept_by(VOICE, "call"));
    keeps(&mut talk, general(), 3, "duck://net-00000000/rooms/seven");
    keeps(&mut talk, general(), 4, &task);
    assert!(
        linking(&talk, general(), &[EVERY]).is_empty(),
        "no program registered yet"
    );
    registers(&mut talk, &ROOM_PROGRAM);
    let both = [(1, task.clone()), (4, task.clone())];
    assert_eq!(linking(&talk, general(), &[EVERY]), both);
    let first = [Between {
        from: 0,
        before: Some(4),
    }];
    assert_eq!(linking(&talk, general(), &first), both[..1]);
    let each = [Between::one(4), Between::one(3)];
    assert_eq!(linking(&talk, general(), &each), both[1..]);
    assert!(linking(&talk, general(), &[]).is_empty());
}

#[test]
fn a_thread_is_named_by_the_message_it_opened_on_and_not_as_the_place() {
    let talk = Talk::with_room(Posting::Anyone);
    let in_its_thread = Query::Linking {
        at: at(GENERAL, Some(1)),
        between: vec![EVERY],
        page: PageRequest::every(),
    };
    let refused = crate::Conversations::query(&talk.reads(), in_its_thread);
    assert_eq!(refused.unwrap_err().code, code::INVALID_INPUT);
}

#[test]
fn a_program_that_does_not_answer_is_left_out_and_a_signer_registers_none() {
    let mut talk = Talk::with_room(Posting::Anyone);
    at_home(&talk);
    let task = kept_by(ROOMS, "seven");
    keeps(&mut talk, general(), 1, &task);
    let linking_tags = linking_tags();
    let by_a_signer = Op::RegisterLinking {
        linking: linking_tags,
    };
    assert_eq!(talk.refused(&ADA, by_a_signer), code::UNAUTHORIZED);
    registers(&mut talk, &BOT_PROGRAM);
    registers(&mut talk, &ROOM_PROGRAM);
    assert_eq!(linking(&talk, general(), &[EVERY]), [(1, task)]);
}

#[test]
fn a_page_resumes_in_the_program_it_ended_in_and_goes_on_to_the_next() {
    let mut talk = Talk::with_room(Posting::Anyone);
    at_home(&talk);
    talk.store.sibling::<Rooms>(VOICE, &talk.rooms);
    registers(&mut talk, &VOICE_PROGRAM);
    registers(&mut talk, &ROOM_PROGRAM);
    let mut every = Vec::new();
    for program in [VOICE, ROOMS] {
        for root in 1..=3 {
            let link = kept_by(program, &format!("thing-{root}"));
            keeps(&mut talk, general(), root, &link);
            every.push((root, link));
        }
    }
    assert_eq!(linking(&talk, general(), &[EVERY]), every);
    for limit in 1..=6 {
        let mut read = Vec::new();
        let mut after = None;
        loop {
            let asked = PageRequest::resume(after, limit);
            let (rows, next) = page(&talk, general(), &[EVERY], asked);
            assert!(rows.len() as u64 <= limit);
            read.extend(rows.into_iter().map(|one| (one.root, one.link)));
            after = next;
            if after.is_none() {
                break;
            }
        }
        assert_eq!(read, every, "{limit} a page");
    }
}

#[test]
fn a_renamed_program_is_asked_as_it_is_named_now_whichever_name_the_reader_uses() {
    const RENAMED: &str = "o/rooms";
    let mut talk = Talk::with_room(Posting::Anyone);
    at_home(&talk);
    registers(&mut talk, &ROOM_PROGRAM);
    talk.store.sibling::<Rooms>(RENAMED, &talk.rooms);
    let ctx = talk.next(&ADA);
    <crate::Conversations as Program>::renamed(&ctx, ROOMS, RENAMED).unwrap();
    let now = Address::of(Resource::new(RENAMED, KIND, GENERAL));
    let task = kept_by(RENAMED, "seven");
    keeps(&mut talk, now.clone(), 1, &task);
    for asked in [general(), now] {
        assert_eq!(linking(&talk, asked, &[EVERY]), [(1, task.clone())]);
    }
}
