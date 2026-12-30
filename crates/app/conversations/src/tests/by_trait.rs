//! What another program does here by a trait: it posts, deletes and reads by `messaging`, and what
//! it says of its own things by `resource` is all conversations goes by, with nothing registered.
use messaging_trait::{Message, Messaging, News, Post, Said};
use resource_trait::{Described, Label, Resources, To, What};
use store::Map;

use super::*;
use crate::Conversations;

const GARDEN: &str = "garden";
const GARDENER: Principal = Principal::Account(906);
const BED: &str = "bed";
const BEDS: Map<String, resource_trait::Access> = Map::new("beds/");
const DIGGERS: Map<(String, u64), ()> = Map::new("diggers/");

/// A program made after the traits, with garden beds people talk about.
struct Garden;

impl Program for Garden {
    const NAME: &'static str = GARDEN;
    type Op = ();
    type Query = ();
    type Reply = ();
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Garden: resource_trait));

    fn execute(_: &ExecCtx, (): ()) -> Result<(), ::program::Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), ::program::Error> {
        Ok(())
    }
}

impl Resources for Garden {
    fn access(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
    ) -> Result<Option<resource_trait::Access>, ::program::Error> {
        match kind {
            BED => BEDS.get(ctx, &id.to_owned()),
            _ => Ok(None),
        }
    }

    fn admits(
        ctx: &QueryCtx,
        _: &str,
        id: &str,
        _: To,
        who: Vec<Principal>,
    ) -> Result<Vec<Principal>, ::program::Error> {
        let digs = |who: &Principal| {
            (who.account()).is_some_and(|account| DIGGERS.has(ctx, &(id.to_owned(), account)))
        };
        Ok(who.into_iter().filter(digs).collect())
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, ::program::Error> {
        let id = match what {
            What::Object { kind, id, .. } if kind == BED => id,
            _ => return Ok(None),
        };
        Ok(BEDS.has(ctx, &id).then(|| Described {
            at: Address::of(bed(&id)),
            seq: None,
            label: Some(Label {
                title: format!("The {id} bed"),
                path: vec![id],
            }),
        }))
    }
}

fn bed(id: &str) -> Resource {
    Resource::new(GARDEN, BED, id)
}

fn beds(talk: &Talk) -> MockHost {
    let garden = MockHost::default();
    talk.store.sibling::<Garden>(GARDEN, &garden);
    garden
}

fn planted(garden: &MockHost, id: &str, access: resource_trait::Access) {
    BEDS.put(&garden.exec(MockHost::env(GARDEN)), &id.to_owned(), &access);
}

fn digs(garden: &MockHost, id: &str, account: u64) {
    let digger = (id.to_owned(), account);
    DIGGERS.put(&garden.exec(MockHost::env(GARDEN)), &digger, &());
}

fn says(at: Address, message_id: &str, author: Option<Principal>) -> Post {
    Post {
        at,
        message_id: message_id.into(),
        said: Said::typed("hello"),
        author,
    }
}

fn posts(talk: &mut Talk, who: &Principal, post: Post) -> Result<(), ::program::Error> {
    let ctx = talk.next(who);
    <Conversations as Messaging>::post(&ctx, post)
}

fn message(talk: &Talk, message_id: &str) -> Option<Message> {
    <Conversations as Messaging>::message(&talk.reads(), message_id.into(), None).unwrap()
}

fn said(talk: &Talk, at: Address) -> Vec<String> {
    let page = PageRequest::every();
    let said = <Conversations as Messaging>::messages(&talk.reads(), at, None, None, page);
    let messages = said.unwrap().items.into_iter();
    messages.map(|message| message.message_id).collect()
}

#[test]
fn a_program_posts_and_deletes_by_id_and_reads_a_message_where_it_stands() {
    let mut talk = Talk::with_room(Posting::Anyone);
    posts(&mut talk, &FORGE, says(at(GENERAL, None), "first", None)).unwrap();
    posts(&mut talk, &FORGE, says(at(GENERAL, Some(1)), "under", None)).unwrap();
    let first = message(&talk, "first").unwrap();
    assert_eq!(
        (&first.at, first.seq, &first.author, first.replies),
        (&at(GENERAL, None), 1, &FORGE, 1)
    );
    let place = first.place.unwrap();
    assert!(place.threads && !place.closed && !place.sealed);
    assert_eq!(message(&talk, "under").unwrap().at, at(GENERAL, Some(1)));
    assert_eq!(said(&talk, at(GENERAL, None)), ["first"]);
    assert_eq!(said(&talk, at(GENERAL, Some(1))), ["under"]);
    let ctx = talk.next(&FORGE);
    <Conversations as Messaging>::delete(&ctx, "first".into()).unwrap();
    assert!(message(&talk, "first").unwrap().deleted);
    assert_eq!(message(&talk, "absent"), None);
}

#[test]
fn only_a_resources_own_program_posts_there_for_another() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let garden = beds(&talk);
    planted(&garden, "rose", resource_trait::Access::OPEN);
    let rose = Address::of(bed("rose"));
    let carried = says(rose.clone(), "carried", Some(CY));
    posts(&mut talk, &GARDENER, carried).unwrap();
    assert_eq!(message(&talk, "carried").unwrap().author, CY);
    let not_its_own = says(rose, "not-its-own", Some(CY));
    let refused = posts(&mut talk, &FORGE, not_its_own).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}

#[test]
fn a_thing_whose_program_registered_nothing_is_talked_about_as_the_program_says_of_it() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let garden = beds(&talk);
    let asked = resource_trait::Access {
        posting: Posting::Asked,
        threads: false,
        ..resource_trait::Access::OPEN
    };
    planted(&garden, "rose", asked);
    digs(&garden, "rose", 1);
    let rose = Address::of(bed("rose"));
    posts(&mut talk, &ADA, says(rose.clone(), "by-ada", None)).unwrap();
    let refused = posts(&mut talk, &BO, says(rose.clone(), "by-bo", None)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let stands = message(&talk, "by-ada").unwrap();
    assert_eq!(stands.at, rose);
    let place = stands.place.unwrap();
    assert_eq!(place.label.unwrap().title, "The rose bed");
    assert!(!place.threads);
    let absent = says(Address::of(bed("absent")), "nowhere", None);
    let refused = posts(&mut talk, &ADA, absent).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
}

#[test]
fn a_thing_kept_to_some_is_theirs_once_its_program_says_so() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let garden = beds(&talk);
    planted(&garden, "rose", resource_trait::Access::OPEN);
    let rose = Address::of(bed("rose"));
    posts(&mut talk, &BO, says(rose.clone(), "before", None)).unwrap();
    let kept = resource_trait::Access {
        readers: Readers::Peers(vec![1]),
        posting: Posting::Asked,
        ..resource_trait::Access::OPEN
    };
    digs(&garden, "rose", 1);
    planted(&garden, "rose", kept);
    let ctx = talk.next(&FORGE);
    let refused = <Conversations as Messaging>::changed(&ctx, bed("rose"), News::Access);
    assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
    let ctx = talk.next(&GARDENER);
    <Conversations as Messaging>::changed(&ctx, bed("rose"), News::Access).unwrap();
    posts(&mut talk, &ADA, says(rose.clone(), "after", None)).unwrap();
    assert!(posts(&mut talk, &BO, says(rose, "shut-out", None)).is_err());
}

#[test]
fn what_is_sent_by_the_trait_reads_as_this_programs_own_op_does() {
    let told = |op: &messaging_trait::Op| {
        let sealed = ::program::within::Sealed::of::<messaging_trait::Op>(op);
        crate::describe_by_trait(&sealed.bytes())
    };
    let post = messaging_trait::Op::Post(says(at(GENERAL, Some(1)), "under", None));
    let own = Op::Post {
        at: at(GENERAL, Some(1)),
        message_id: "under".into(),
        blocks: vec![messaging_trait::Block::paragraph("hello")],
        in_timeline: false,
    };
    assert_eq!(told(&post), Some(crate::describe(&own)));
    let note = Some("spam".to_owned());
    let report = messaging_trait::Op::Report {
        resource: bed("roses"),
        seq: Some(1),
        note: note.clone(),
    };
    let own = Op::Report {
        resource: bed("roses"),
        seq: Some(1),
        note,
    };
    assert_eq!(told(&report), Some(crate::describe(&own)));
    let keeps = messaging_trait::Op::Delete {
        message_id: "under".into(),
    };
    assert!(
        told(&keeps).is_some(),
        "no op here does the same, and it is told still"
    );
}

fn who_replied(talk: &Talk, limit: u64) -> Vec<(Principal, u64)> {
    let mut repliers = Vec::new();
    let mut page = PageRequest::first(limit);
    loop {
        let asked = messaging_trait::Query::Repliers {
            at: at(GENERAL, Some(1)),
            page,
        };
        let answered = messaging_trait::answer::<Conversations>(&talk.reads(), asked).unwrap();
        let messaging_trait::Reply::Repliers(replied) = answered else {
            panic!("Repliers answers Repliers");
        };
        assert!(replied.items.len() as u64 <= limit);
        repliers.extend((replied.items.into_iter()).map(|replier| (replier.who, replier.first)));
        match replied.next {
            Some(next) => page = PageRequest::resume(Some(next), limit),
            None => return repliers,
        }
    }
}

#[test]
fn who_replied_in_a_thread_is_nobody_who_only_spoke_elsewhere_in_its_place() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&ADA, "root", "who knows?", None);
    talk.post(&CY, "aside", "another matter", None);
    talk.post(&BO, "b1", "I do", Some(1));
    talk.post(&ADA, "a1", "tell me", Some(1));
    talk.post(&BO, "b2", "well", Some(1));
    talk.post(&CY, "c1", "elsewhere", Some(2));
    let expected = [(ADA, 4), (BO, 3)];
    assert_eq!(who_replied(&talk, 10), expected, "read from the thread");
    assert_eq!(who_replied(&talk, 1), expected, "a page at a time");
    let ctx = talk.store.exec(MockHost::env(crate::PROGRAM));
    while !crate::repliers::note_page(&ctx, 2).unwrap() {}
    assert_eq!(who_replied(&talk, 10), expected, "read from the rows");
    assert_eq!(who_replied(&talk, 1), expected, "a page at a time");
}

#[test]
fn a_question_of_a_whole_place_is_refused_for_a_thread_of_it_and_one_of_a_thread_for_a_place() {
    use messaging_trait::{Places, Query, ReadTo};
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&ADA, "root", "who knows?", None);
    let asked = |at: Address| {
        let page = PageRequest::default;
        [
            Query::Speakers {
                at: at.clone(),
                page: page(),
            },
            Query::Begun {
                at: at.clone(),
                before: None,
                limit: 1,
            },
            Query::Heads {
                of: Places::These(vec![at.clone()]),
                page: page(),
            },
            Query::Unread {
                read: vec![(at, ReadTo::default())],
            },
        ]
    };
    let answers = |query| messaging_trait::answer::<Conversations>(&talk.reads(), query);
    for query in asked(at(GENERAL, None)) {
        assert!(answers(query).is_ok());
    }
    for query in asked(at(GENERAL, Some(1))) {
        assert_eq!(
            answers(query).unwrap_err().code,
            ::program::code::INVALID_INPUT
        );
    }
    let of_a_place = Query::Repliers {
        at: at(GENERAL, None),
        page: PageRequest::default(),
    };
    assert_eq!(
        answers(of_a_place).unwrap_err().code,
        ::program::code::INVALID_INPUT
    );
}
