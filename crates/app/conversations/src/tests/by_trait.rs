//! What another program does here by a trait: it posts, deletes and reads by `messaging`, and what
//! it says of its own things by `resource` is all conversations goes by, with nothing registered.
use abi::open::Open;
use messaging_trait::{
    Brought, Head, Level, Message, Messaging, News, Places, Post, ReadTo, Said, Within,
};
use resource_trait::{Described, Label, Resources, To, What};
use store::Map;
use written_trait::{Did, Hearer, Written};

use super::*;
use crate::{Conversations, Notices};

const GARDEN: &str = "garden";
const GARDENER: Principal = Principal::Account(906);
const BED: &str = "bed";
const BEDS: Map<String, resource_trait::Access> = Map::new("beds/");
const DIGGERS: Map<(String, u64), ()> = Map::new("diggers/");
const HEARD: Map<String, ()> = Map::new("heard/");

/// A program made after the traits, with garden beds people talk about.
struct Garden;

impl Program for Garden {
    const NAME: &'static str = GARDEN;
    type Op = ();
    type Query = ();
    type Reply = ();
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Garden: resource_trait, written_trait));

    fn execute(_: &ExecCtx, (): ()) -> Result<(), ::program::Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), ::program::Error> {
        Ok(())
    }
}

impl Hearer for Garden {
    fn hears(ctx: &QueryCtx, kind: &str, id: &str) -> Result<bool, ::program::Error> {
        Ok(kind == BED && HEARD.has(ctx, &id.to_owned()))
    }

    fn written(_: &ExecCtx, _: Written) -> Result<(), ::program::Error> {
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

fn heard(garden: &MockHost, id: &str) {
    HEARD.put(&garden.exec(MockHost::env(GARDEN)), &id.to_owned(), &());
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

fn told(talk: &Talk) -> Vec<Written> {
    let told = told_program(&talk.store, GARDEN).into_iter();
    let written = told.filter_map(|told| Called::opened::<written_trait::Op, _>(&told));
    written
        .map(|written_trait::Op::Written(written)| written)
        .collect()
}

#[test]
fn a_things_program_is_told_of_each_write_there_where_it_wants_to_hear_of_them() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let garden = beds(&talk);
    planted(&garden, "rose", resource_trait::Access::OPEN);
    planted(&garden, "weed", resource_trait::Access::OPEN);
    heard(&garden, "rose");
    for id in ["rose", "weed"] {
        let post = says(Address::of(bed(id)), id, None);
        posts(&mut talk, &ADA, post).unwrap();
    }
    let resource = || bed("rose");
    let edit = Op::Edit {
        resource: resource(),
        seq: 1,
        blocks: parse_message("hello again"),
        base_rev: None,
    };
    talk.ok(&ADA, edit);
    let react = Op::React {
        resource: resource(),
        seq: 1,
        emoji: "👍".into(),
        on: true,
    };
    talk.ok(&BO, react);
    let delete = Op::Delete {
        resource: resource(),
        seq: 1,
    };
    talk.ok(&ADA, delete);
    let written = |author, did| Written {
        resource: resource(),
        seq: 1,
        message_id: "rose".into(),
        author,
        did: Open::of(&did),
    };
    let posted = Did::Posted {
        thread: None,
        blocks: Open::of(&parse_message("hello")),
        notice: false,
        mentions: Vec::new(),
    };
    let edited = Did::Edited {
        blocks: Open::of(&parse_message("hello again")),
    };
    let reacted = Did::Reacted {
        emoji: "👍".into(),
        on: true,
    };
    let expected = [
        written(ADA, posted),
        written(ADA, edited),
        written(BO, reacted),
        written(ADA, Did::Deleted),
    ];
    assert_eq!(told(&talk), expected);
}

#[test]
fn a_program_that_stopped_hearing_is_told_nothing_and_its_things_are_written_at_as_before() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let garden = beds(&talk);
    planted(&garden, "rose", resource_trait::Access::OPEN);
    heard(&garden, "rose");
    let rose = || Address::of(bed("rose"));
    posts(&mut talk, &ADA, says(rose(), "before", None)).unwrap();
    assert_eq!(told(&talk).len(), 1);
    HEARD.remove(&garden.exec(MockHost::env(GARDEN)), &"rose".to_owned());
    posts(&mut talk, &ADA, says(rose(), "after", None)).unwrap();
    assert!(told(&talk).is_empty());
}

fn brings(
    talk: &mut Talk,
    program: &Principal,
    author: Principal,
    brought: Brought,
) -> Result<(), ::program::Error> {
    let ctx = talk.next(program);
    let bring = messaging_trait::Op::Bring {
        resource: bed("rose"),
        author,
        brought,
    };
    (talk.store).attempt(|| messaging_trait::take::<Conversations>(&ctx, bring))
}

#[test]
fn a_things_own_program_brings_there_what_somebody_did_elsewhere_and_no_other_program_does() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let garden = beds(&talk);
    planted(&garden, "rose", resource_trait::Access::OPEN);
    let root = says(Address::of(bed("rose")), "root", None);
    posts(&mut talk, &ADA, root).unwrap();
    let id = || "afar".to_owned();
    let post = Brought::Post {
        thread: Some("root".into()),
        message_id: id(),
        said: Said::typed("hello"),
    };
    let by_another = brings(&mut talk, &FORGE, CY, post.clone());
    assert_eq!(by_another.unwrap_err().code, code::UNAUTHORIZED);
    brings(&mut talk, &GARDENER, CY, post).unwrap();
    let here = message(&talk, "afar").unwrap();
    assert_eq!((&here.author, here.at.thread()), (&CY, Some(1)));

    let edit = || Brought::Edit {
        message_id: id(),
        blocks: parse_message("hello again"),
    };
    let anothers = brings(&mut talk, &GARDENER, BO, edit());
    assert_eq!(anothers.unwrap_err().code, code::UNAUTHORIZED);
    brings(&mut talk, &GARDENER, CY, edit()).unwrap();
    let edited = message(&talk, "afar").unwrap();
    assert_eq!(edited.blocks, parse_message("hello again"));

    let react = Brought::React {
        message_id: id(),
        emoji: "👍".into(),
        on: true,
    };
    brings(&mut talk, &GARDENER, BO, react).unwrap();
    let delete = || Brought::Delete { message_id: id() };
    let anothers = brings(&mut talk, &GARDENER, BO, delete());
    assert_eq!(anothers.unwrap_err().code, code::UNAUTHORIZED);
    brings(&mut talk, &GARDENER, CY, delete()).unwrap();
    assert!(message(&talk, "afar").unwrap().deleted);
}

#[test]
fn a_things_own_program_names_whom_it_reads_for_there_and_another_only_where_it_is_listed() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let garden = beds(&talk);
    let kept = resource_trait::Access {
        readers: Readers::Peers(vec![1]),
        posting: Posting::Asked,
        ..resource_trait::Access::OPEN
    };
    digs(&garden, "rose", 1);
    planted(&garden, "rose", kept);
    let rose = Address::of(bed("rose"));
    posts(&mut talk, &ADA, says(rose.clone(), "kept", None)).unwrap();
    let reads = |program: &Principal, reader| {
        let asked = messaging_trait::Query::Messages {
            at: rose.clone(),
            around: None,
            reader: Some(reader),
            page: PageRequest::every(),
        };
        let reading = talk.store.query(talk.env(signer(program), None));
        match messaging_trait::answer::<Conversations>(&reading, asked)? {
            messaging_trait::Reply::Messages(page) => Ok(page.items.len()),
            other => panic!("Messages answers Messages: {other:?}"),
        }
    };
    let unauthorized = |refused: Result<usize, ::program::Error>| {
        assert_eq!(refused.unwrap_err().code, code::UNAUTHORIZED);
    };
    assert_eq!(reads(&GARDENER, 1).unwrap(), 1);
    unauthorized(reads(&GARDENER, 2));
    unauthorized(reads(&FORGE, 1));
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
    let chosen = [
        (Level::All, None),
        (Level::Mentions, Some(Notices::Mentions)),
        (Level::Off, Some(Notices::Off)),
    ];
    for (level, notices) in chosen {
        let hear = messaging_trait::Op::Hear {
            accounts: vec![2, 4],
            resource: room(GENERAL),
            level,
        };
        let own = Op::ChooseForMany {
            accounts: vec![2, 4],
            resource: room(GENERAL),
            listening: level == Level::All,
            notices,
        };
        assert_eq!(told(&hear), Some(crate::describe(&own)));
    }
    let keeps = messaging_trait::Op::Delete {
        message_id: "under".into(),
    };
    assert!(
        told(&keeps).is_some(),
        "no op here does the same, and it is told still"
    );
}

type Spoke = Vec<(Principal, u64)>;

fn speakers(talk: &Talk, at: Address, page: PageRequest) -> (Spoke, Option<Vec<u8>>) {
    let asked = messaging_trait::Query::Speakers { at, page };
    match messaging_trait::answer::<Conversations>(&talk.reads(), asked).unwrap() {
        messaging_trait::Reply::Speakers(spoke) => {
            let read = spoke.items.iter().filter_map(|speaker| speaker.read());
            let who = read.map(|speaker| (speaker.who, speaker.first));
            (who.collect(), spoke.next)
        }
        other => panic!("Speakers answers Speakers: {other:?}"),
    }
}

fn who_replied(talk: &Talk, limit: u64) -> Vec<(Principal, u64)> {
    let mut repliers = Vec::new();
    let mut page = PageRequest::first(limit);
    loop {
        let (items, next) = speakers(talk, at(GENERAL, Some(1)), page);
        assert!(items.len() as u64 <= limit);
        repliers.extend(items);
        match next {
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
fn who_spoke_at_a_place_counts_its_threads_and_no_deleted_message_but_a_thread_counts_that_too() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&ADA, "root", "who knows?", None);
    talk.post(&BO, "under", "I do", Some(1));
    talk.post(&CY, "aside", "another matter", None);
    talk.ok(&BO, delete(2));
    talk.ok(&CY, delete(3));
    let who = |at| {
        let (mut spoke, _) = speakers(&talk, at, PageRequest::every());
        spoke.sort_by_key(|(_, first)| *first);
        spoke
    };
    assert_eq!(who(at(GENERAL, None)), [(ADA, 1)]);
    assert_eq!(who(at(GENERAL, Some(1))), [(BO, 2)]);
}

fn heads(talk: &Talk, who: &Principal, of: Places) -> Vec<Head> {
    let page = PageRequest::every();
    let asked = messaging_trait::Query::Heads { of, page };
    let reads = talk.store.query(talk.env(signer(who), None));
    match messaging_trait::answer::<Conversations>(&reads, asked).unwrap() {
        messaging_trait::Reply::Heads(heads) => {
            let heads = heads.items.iter();
            heads.filter_map(|head| head.read()).collect()
        }
        other => panic!("Heads answers Heads: {other:?}"),
    }
}

#[test]
fn a_place_is_told_of_with_its_newest_message_though_nobody_spoke_there() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let garden = beds(&talk);
    planted(&garden, "rose", resource_trait::Access::OPEN);
    let line = Address::at(bed("rose"), vec![messaging_trait::Part::new("row", "2")]);
    talk.post(&ADA, "root", "who knows?", None);
    talk.post(&BO, "under", "I do", Some(1));
    posts(&mut talk, &ADA, says(line.clone(), "on-a-row", None)).unwrap();
    let rose = Address::of(bed("rose"));
    let asked = vec![at(GENERAL, None), rose.clone(), line.clone()];
    let told = heads(&talk, &CY, Places::These(asked));
    let stands: Vec<_> = (told.iter())
        .map(|head| (&head.at, head.newest, head.shown, head.sealed))
        .collect();
    let open = Some(false);
    assert_eq!(
        stands,
        [
            (&at(GENERAL, None), Some(2), None, open),
            (&rose, Some(1), None, open),
            (&line, Some(1), Some(1), open),
        ]
    );
    let said_at: Vec<_> = told.iter().map(|head| head.said_at).collect();
    let when = |id| Some(message(&talk, id).unwrap().time);
    assert_eq!(said_at, [when("under"), when("on-a-row"), None]);
    let parts = heads(&talk, &CY, Places::PartsOf(bed("rose")));
    let parts: Vec<_> = parts.iter().map(|head| (&head.at, head.newest)).collect();
    assert_eq!(parts, [(&line, Some(1))]);
    planted(&garden, "empty", resource_trait::Access::OPEN);
    let empty = heads(&talk, &CY, Places::one(Address::of(bed("empty"))));
    assert_eq!((empty.len(), empty[0].newest), (1, None));
}

#[test]
fn a_place_somebody_hears_is_told_by_where_it_is_and_among_the_unread_until_they_read_it() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.store.identity(identity_role::mock::Roster {
        keys: (1u64..=2).map(|n| (n.to_be_bytes().to_vec(), n)).collect(),
        profiles: roster().into_iter().map(|p| (p.number, p)).collect(),
    });
    talk.seat(GENERAL, &BO, true);
    let general = Head::at(at(GENERAL, None));
    assert_eq!(
        heads(&talk, &BO, Places::HeardBy(2)),
        std::slice::from_ref(&general)
    );
    assert!(heads(&talk, &BO, Places::HeardBy(3)).is_empty());
    let through = |seq| {
        let read = ReadTo {
            since: seq,
            timeline: seq,
            ..ReadTo::default()
        };
        Places::Unread(vec![(at(GENERAL, None), read)])
    };
    talk.post(&ADA, "root", "who knows?", None);
    assert_eq!(heads(&talk, &BO, through(0)), [general]);
    assert!(heads(&talk, &BO, through(1)).is_empty());
    assert!(
        heads(&talk, &ADA, through(0)).is_empty(),
        "nobody else spoke"
    );
}

#[test]
fn of_many_places_those_where_somebody_spoke_are_told_with_when_alone() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.open_room("quiet", Posting::Anyone);
    talk.open_room("random", Posting::Anyone);
    talk.post(&ADA, "g1", "who knows?", None);
    talk.ok(&BO, post("random", "r1", "I do", None));
    let asked = ["general", "quiet", "random"].map(room);
    let told = heads(&talk, &CY, Places::Spoken(asked.to_vec()));
    let when = |id| Some(message(&talk, id).unwrap().time);
    let stands = |id: &str, said| Head {
        newest: Some(1),
        said_at: when(said),
        ..Head::at(at(id, None))
    };
    assert_eq!(told, [stands("general", "g1"), stands("random", "r1")]);
}

#[test]
fn what_was_said_is_found_everywhere_or_in_one_kind_of_place_and_by_its_tag_alone() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let garden = beds(&talk);
    planted(&garden, "rose", resource_trait::Access::OPEN);
    talk.post(&ADA, "g1", "hello #ship", None);
    talk.post(&ADA, "g2", "the ship says hello", None);
    let rose = Address::of(bed("rose"));
    posts(&mut talk, &BO, says(rose, "in-a-bed", None)).unwrap();
    let found = |text: &str, within: Within| {
        let page = PageRequest::every();
        let found = <Conversations as Messaging>::find(&talk.reads(), text.into(), within, page);
        let found = found.unwrap().items.into_iter();
        found.map(|one| one.message_id).collect::<Vec<_>>()
    };
    let beds = Within::Kind {
        program: GARDEN.into(),
        kind: BED.into(),
    };
    assert_eq!(found("hello", Within::Everywhere), ["in-a-bed", "g2", "g1"]);
    assert_eq!(found("hello", beds), ["in-a-bed"]);
    assert_eq!(found("ship", Within::Everywhere), ["g2", "g1"]);
    assert_eq!(found(" #Ship ", Within::Everywhere), ["g1"]);
}

#[test]
fn how_a_conversation_stands_is_refused_for_a_thread_of_it() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&ADA, "root", "who knows?", None);
    let asked = |at: Address| {
        [
            Places::one(at.clone()),
            Places::Unread(vec![(at, ReadTo::default())]),
        ]
    };
    let answers = |of| {
        let page = PageRequest::default();
        let query = messaging_trait::Query::Heads { of, page };
        messaging_trait::answer::<Conversations>(&talk.reads(), query)
    };
    for of in asked(at(GENERAL, None)) {
        assert!(answers(of).is_ok());
    }
    for of in asked(at(GENERAL, Some(1))) {
        let refused = answers(of).unwrap_err();
        assert_eq!(refused.code, ::program::code::INVALID_INPUT);
    }
}

#[test]
fn a_message_and_an_emoji_are_named_by_the_keys_their_owners_are_kept_under() {
    let mut talk = Talk::with_room(Posting::Anyone);
    posts(&mut talk, &FORGE, says(at(GENERAL, None), "first", None)).unwrap();
    let named = |key: Vec<u8>| {
        <Conversations as Resources>::describe(&talk.reads(), What::Item { key }).unwrap()
    };
    let first = named(crate::owned_key("first")).unwrap();
    assert_eq!((first.at, first.seq), (at(GENERAL, None), Some(1)));
    assert_eq!(named(crate::owned_key("absent")), None);
    let duck = named(crate::state::EMOJIS.key(&"duck".to_owned())).unwrap();
    let label = duck.label.unwrap();
    assert_eq!(label.title, ":duck:");
    assert!(label.path.is_empty(), "no link opens an emoji");
}
