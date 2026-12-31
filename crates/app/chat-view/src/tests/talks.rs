//! A direct room with an agent, encrypted: what stands over it before and after its first message, who can
//! read it, what its person asks for there, a message on its way, and which other program's code has the
//! room's keys, on a desktop and a phone.
use std::cell::Cell;
use std::collections::BTreeSet;

use abi::open::Open;
use conversation::frame::{
    self as talk, POST, PostAsk, Posted, SEALED_OPEN, SealedOpen, SealedOpened,
};
use conversations::{Address, Op as Said};
use sealed_answers_trait::{AgentWords, EncryptedWord, Kept};
type SealedAnswers = program::within::ByTrait<sealed_answers_trait::Op>;
use conversations_sealed::frame::{HEARD_KEY, HeardKey, NEXT_POST, NextPost, NextPostAsk};
use encryption_role::device::Call;
use encryption_role::{Ask as KeysAsk, NO_KEY, Sealed, Until};
use sealed_talk_trait::{NotAnswered, SealedTalk};
use sealed_words::feed::Begun;
use sealed_words::{Holds, Part, Text};
use view::methods::{AskDevice, ConfirmDevice, DeviceAsk, WaitDevice, decode, encode};
use view::testing::TestAnswers;

use super::dms::{desk, dm_id, hand, three_dms};
use super::frame::{answered, asked, given};
use super::*;
use crate::answers::RoomAnswers;
use crate::sealing::Entering;
use crate::words;

mod embedded;

const KEEPS_KEYS: &str = "acme/keys";
const RUNS_AGENTS: &str = "acme/agents";
const AGENT: u64 = 8;
const LAPTOP: u64 = 12;
const SAID: u64 = 4;

/// How the agent stands in the room and what was said there, as the programs that keep it answer, and the
/// room's key on this device.
struct Told {
    talk: RefCell<Option<SealedTalk>>,
    has_words: Cell<bool>,
    since: Cell<Option<u64>>,
    said: RefCell<Vec<EncryptedWord>>,
    /// Whose the computer is, as halo lists it.
    owner: Cell<u64>,
    key: Cell<Option<u32>>,
    lacks: RefCell<BTreeSet<u32>>,
}

fn node() -> Vec<u8> {
    LAPTOP.to_be_bytes().to_vec()
}

fn text(item: &str, said: &str) -> Text {
    Text::new(item, [3; 32], said.as_bytes())
}

/// What the key's version `version` makes of a text of the room.
fn sealed(text: &Text, version: u32) -> Sealed {
    Sealed {
        version,
        bytes: encode(&(text.item.clone(), text.bytes.clone())),
    }
}

fn token(text: &Text, version: u32) -> String {
    let blank = Part::blank(Holds::Words, text, false).unwrap();
    let part = Part {
        sealed: Some(sealed(text, version)),
        ..blank
    };
    part.token()
}

fn refused<T>(code: &str) -> Result<T, view::host::Error> {
    Err(view::host::Error::new(code, "not on this device"))
}

impl Told {
    fn new() -> Rc<Told> {
        let talk = SealedTalk {
            agent: AGENT,
            provider: "Anthropic".into(),
            computers: vec![node()],
            notes: None,
            stopped: None,
            feed: None,
        };
        Rc::new(Told {
            talk: RefCell::new(Some(talk)),
            has_words: Cell::new(false),
            since: Cell::new(None),
            said: RefCell::default(),
            owner: Cell::new(10),
            key: Cell::new(Some(1)),
            lacks: RefCell::default(),
        })
    }

    fn encrypted() -> Rc<Told> {
        let told = Told::new();
        told.has_words.set(true);
        told.since.set(Some(3));
        told
    }

    fn stands(&self, change: impl FnOnce(&mut SealedTalk)) {
        change(self.talk.borrow_mut().as_mut().expect("the agent answers"));
    }

    fn says(&self, words: Kept) {
        self.said.borrow_mut().push(EncryptedWord {
            seq: SAID,
            message_id: "m-4".into(),
            author: Principal::Account(AGENT),
            words,
        });
    }

    fn words(&self, after: u64) -> Option<AgentWords> {
        let said = self.said.borrow().clone().into_iter();
        Some(AgentWords {
            person: 7,
            agent: AGENT,
            since: self.since.get()?,
            said: said.filter(|word| word.seq > after).collect(),
        })
    }

    fn opens(&self, ask: KeysAsk) -> Option<Result<Vec<u8>, view::host::Error>> {
        let is_here = |version: &u32| !self.lacks.borrow().contains(version);
        Some(match ask {
            KeysAsk::Encrypt { item, plain, .. } => match self.key.get() {
                Some(version) => Ok(encode(&Sealed {
                    version,
                    bytes: encode(&(item, plain)),
                })),
                None => refused(NO_KEY),
            },
            KeysAsk::Decrypt { sealed, .. } if !is_here(&sealed.version) => refused(NO_KEY),
            KeysAsk::Decrypt { item, sealed, .. } => {
                let (named, plain): (String, Vec<u8>) = decode(&sealed.bytes).unwrap();
                assert_eq!(named, item);
                Ok(plain)
            }
            KeysAsk::Wait { until, .. } => {
                let came = match until {
                    Until::Next { after } => self.key.get().filter(|now| Some(*now) > after),
                    Until::Opens { version } => Some(version).filter(is_here),
                };
                return came.map(|version| Ok(encode(&version)));
            }
            KeysAsk::Bring { .. } | KeysAsk::Brought { .. } => panic!("chat brings no key"),
        })
    }

    fn keeps_keys(self: &Rc<Self>, host: &view::testing::FakeHost) {
        host.fills(encryption_role::ROLE, Some(KEEPS_KEYS));
        let told = self.clone();
        host.handle::<AskDevice>(move |DeviceAsk { to, body }| {
            assert_eq!(to, encryption_role::ROLE);
            told.opens(decode(&body).unwrap())
                .expect("an answer at once")
        });
        let told = self.clone();
        host.handle_or_hold::<WaitDevice>(move |DeviceAsk { body, .. }| {
            told.opens(decode(&body).unwrap())
        });
    }

    fn serve(self: &Rc<Self>, cx: &TestAppContext) {
        let host = cx.host();
        let laptop = chat::Profile {
            kind: chat::Kind::Program {
                script: None,
                manager: 10,
                category: chat::Category::Agent,
                standing: chat::Standing::Active,
            },
            ..person(LAPTOP, "laptop")
        };
        knowing(cx, roster().into_iter().chain([account(laptop)]));
        let told = self.clone();
        answer_both(&host, move |query| {
            Ok(match query {
                Asked::Chat(Query::Rooms { .. }) => Answer::Rooms(page(three_dms())),
                Asked::Talk(messaging_trait::Query::Heads { of, .. }) => {
                    spoken(of, |_| told.has_words.get().then_some((SAID, 1)))
                }
                query => chat_reply(query),
            })
        });
        let told = self.clone();
        host.handle::<Ask<SealedAnswers>>(move |query| {
            let sealed_answers_trait::Query::AgentWords { after, .. } = query;
            Ok(sealed_answers_trait::Reply::AgentWords(told.words(after)))
        });
        host.fills("agents", Some(RUNS_AGENTS));
        let told = self.clone();
        host.handle::<Ask<sealed_talk_trait::Asked>>(move |asked| match asked {
            sealed_talk_trait::Query::SealedTalk { agent, resource } => {
                assert_eq!((agent, resource), (AGENT, Some(room())));
                let talk = told.talk.borrow().as_ref().map(Open::of);
                Ok(sealed_talk_trait::Reply::SealedTalk(talk))
            }
        });
        host.handle::<Submit<sealed_talk_trait::Asked>>(|_| Ok(view::testing::applied(Vec::new())));
        let told = self.clone();
        host.handle::<Ask<halo_role::Contract>>(move |asked| match asked {
            halo_role::Query::Node { key } => Ok(halo_role::Reply::Node(Some(halo_role::Node {
                key,
                owner: Some(told.owner.get()),
                asks: None,
                since: 1,
            }))),
            _ => panic!("unexpected halo question"),
        });
        let told = self.clone();
        host.handle::<Ask<encryption_role::Contract>>(move |asked| match asked {
            encryption_role::Query::Key { thing } => {
                assert_eq!(thing, room());
                let key = |version| encryption_role::Key {
                    version,
                    is_current: true,
                    bound_to: ::chat::PROGRAM.into(),
                    public: None,
                };
                Ok(encryption_role::Reply::Key(told.key.get().map(key)))
            }
            _ => panic!("unexpected question of the keys"),
        });
        self.keeps_keys(&host);
    }

    fn in_its_room(self: &Rc<Self>) -> [(TestAppContext, Entity<Chat>); 2] {
        let on_a_desktop = (desk(three_dms(), Vec::new()), "chat-sidebar");
        let on_a_phone = (hand(three_dms(), Vec::new()), "chat-rooms");
        [on_a_desktop, on_a_phone].map(|((mut cx, view), list)| {
            self.serve(&cx);
            cx.update(&view, |chat, _, _| chat.seals.device = Entering::Within);
            cx.simulate_click(&format!("{list}-dm-{AGENT}"));
            cx.run_until_parked();
            (cx, view)
        })
    }
}

fn room() -> conversations::Resource {
    ::chat::room(&dm_id(AGENT))
}

fn at() -> conversations::Address {
    crate::place::in_thread(&dm_id(AGENT), None)
}

/// How the next post leaves, as the room's frame is told in the ask `ask`.
fn next_post(cx: &mut TestAppContext, ask: u64) -> Option<NextPost> {
    let asked_of = NextPostAsk { place: room() };
    talk::decode(&asked(cx, ask, NEXT_POST, talk::encode(&asked_of))?)
}

fn moved(cx: &mut TestAppContext) {
    cx.host().stand::<sealed_talk_trait::Asked>().moved();
    cx.host().stand::<SealedAnswers>().moved();
    cx.host().stand::<messaging_trait::Asked>().moved();
    cx.run_until_parked();
}

fn opens_the_details(cx: &mut TestAppContext) {
    cx.simulate_click("chat-room-who");
    cx.run_until_parked();
}

#[track_caller]
fn says(cx: &TestAppContext, said: &str) {
    assert!(cx.has_text(said), "{said:?} is not in {:?}", cx.texts());
}

fn hello(root: Option<u64>) -> PostAsk {
    PostAsk {
        at: crate::place::in_thread(&dm_id(AGENT), root),
        message_id: "m-9".into(),
        blocks: vec![conversations::Block::paragraph("the biopsy is on Friday")],
        in_timeline: false,
        files: Default::default(),
    }
}

fn posted(cx: &TestAppContext, ask: u64) -> Option<Posted> {
    talk::decode(&answered(cx, ask)?)
}

/// What was sent of the message, in the words it was sent as.
fn sent(cx: &TestAppContext) -> Vec<String> {
    let ops = cx
        .host()
        .requests::<Submit<::conversations::Conversations>>();
    let words = ops.into_iter().map(|op| match op {
        Said::PostSealed { at, words, .. } => {
            assert_eq!(at, Address::of(room()));
            words
        }
        op => panic!("nothing else is sent: {op:?}"),
    });
    words.collect()
}

#[test]
fn an_agent_that_answers_nothing_encrypted_has_its_room_said_to_be_open() {
    let told = Told::new();
    told.talk.replace(None);
    for (mut cx, _view) in told.in_its_room() {
        says(&cx, &words::not_sealed("reviewer"));
        assert_eq!(next_post(&mut cx, 40), Some(NextPost::AsItStands));
    }
}

#[test]
fn a_rooms_frame_asks_again_how_its_next_post_leaves_once_that_is_another() {
    let told = Told::new();
    let (mut cx, _view) = told.in_its_room().into_iter().next().unwrap();
    let to_the_agent = NextPost::ToAnAgent { agent: AGENT };
    assert_eq!(next_post(&mut cx, 40), Some(to_the_agent));
    let before = given(&cx).seal;
    moved(&mut cx);
    assert_eq!(given(&cx).seal, before, "nothing is another");

    told.talk.replace(None);
    moved(&mut cx);
    assert_ne!(given(&cx).seal, before);
    assert_eq!(next_post(&mut cx, 41), Some(NextPost::AsItStands));
}

#[test]
fn an_agents_room_says_who_can_read_it_before_anything_is_said_there() {
    for (mut cx, _view) in Told::new().in_its_room() {
        says(&cx, &words::SEALED_TALK);
        let to_the_agent = NextPost::ToAnAgent { agent: AGENT };
        assert_eq!(next_post(&mut cx, 40), Some(to_the_agent));
        opens_the_details(&mut cx);
        says(&cx, &words::on_your_devices("reviewer"));
        says(&cx, &words::computer(Some("ada"), "laptop"));
        says(&cx, &words::READS_WHILE_IT_WORKS);
        says(&cx, "Anthropic");
        says(&cx, &words::everyone_still_reads("reviewer"));
    }
}

#[test]
fn an_agent_no_computer_answers_for_is_said_to_have_none_that_reads() {
    let told = Told::encrypted();
    told.stands(|talk| talk.computers.clear());
    for (mut cx, _view) in told.in_its_room() {
        opens_the_details(&mut cx);
        says(&cx, &words::NO_COMPUTER_ANSWERS);
        assert!(!cx.has_text(&words::READS_WHILE_IT_WORKS));
    }
}

#[test]
fn words_from_before_the_room_was_encrypted_are_said_to_stand_open() {
    let told = Told::new();
    told.has_words.set(true);
    for (mut cx, _view) in told.in_its_room() {
        told.since.set(None);
        moved(&mut cx);
        says(&cx, &words::NEXT_IS_SEALED);
        assert!(!cx.has_text(&words::SEALED_TALK));

        told.since.set(Some(3));
        moved(&mut cx);
        says(&cx, &words::SEALED_TALK);
        assert!(!cx.has_text(&words::NEXT_IS_SEALED));
    }
}

#[test]
fn a_computer_listed_as_its_own_is_told_as_the_one_its_manager_runs() {
    let told = Told::encrypted();
    told.owner.set(LAPTOP);
    for (mut cx, _view) in told.in_its_room() {
        opens_the_details(&mut cx);
        says(&cx, &words::computer(Some("ada"), "laptop"));
    }
}

#[test]
fn a_message_that_failed_says_why_and_is_asked_again_at_a_press() {
    let told = Told::encrypted();
    let why = token(&text("8/812/answer-3", "No account is left."), 1);
    told.stands(|talk| talk.stopped = Some(NotAnswered::Failed(why)));
    for (mut cx, _view) in told.in_its_room() {
        let failed = NotAnswered::Failed("No account is left.".into());
        says(&cx, &words::has_no_answer("reviewer", &failed));
        cx.simulate_click("chat-room-ask-again");
        cx.run_until_parked();
        let sent = cx.host().requests::<Submit<sealed_talk_trait::Asked>>();
        let again = sealed_talk_trait::Op::AskAgain { resource: room() };
        assert_eq!(sent, [again]);
    }
}

#[test]
fn a_message_that_gets_no_answer_whoever_asks_again_offers_no_press() {
    let told = Told::encrypted();
    for why in [
        NotAnswered::Refused,
        NotAnswered::Paused,
        NotAnswered::Unheard,
        NotAnswered::Silent,
    ] {
        told.stands(|talk| talk.stopped = Some(why.clone()));
        for (cx, _view) in told.in_its_room() {
            says(&cx, &words::has_no_answer("reviewer", &why));
            assert!(cx.find("chat-room-ask-again").is_none());
        }
    }
}

#[test]
fn what_the_agent_noted_is_shown_to_its_person_and_cleared_at_a_press() {
    let told = Told::encrypted();
    let noted = r#"{"text":"Hospital on Friday at 3\nLikes short answers"}"#;
    let noted = token(&text("8/812/notes", noted), 1);
    told.stands(|talk| talk.notes = Some(noted));
    for (mut cx, _view) in told.in_its_room() {
        opens_the_details(&mut cx);
        says(&cx, "Hospital on Friday at 3");
        says(&cx, "Likes short answers");
        cx.simulate_click("chat-details-clear-notes");
        cx.run_until_parked();
        let sent = cx.host().requests::<Submit<sealed_talk_trait::Asked>>();
        let cleared = sealed_talk_trait::Op::ClearNotes { resource: room() };
        assert_eq!(sent, [cleared]);
    }
}

#[test]
fn a_message_to_an_agent_goes_out_encrypted_and_in_no_other_way() {
    for (mut cx, _view) in Told::new().in_its_room() {
        let answer = asked(&mut cx, 40, POST, talk::encode(&hello(None)));
        let answer = answer.and_then(|answer| talk::decode(&answer));
        assert_eq!(answer, Some(Posted::Taken));
        let sent = sent(&cx);
        let [words] = sent.as_slice() else {
            panic!("one message was sent, not {}", sent.len());
        };
        assert!(!words.contains("biopsy"));
        let parts = sealed_words::parts(words);
        let items: Vec<&str> = parts.iter().map(|part| part.item.as_str()).collect();
        assert_eq!(items, ["7/m-9"]);
    }
}

#[test]
fn a_message_in_a_thread_of_an_agents_room_is_refused() {
    for (mut cx, _view) in Told::encrypted().in_its_room() {
        asked(&mut cx, 40, POST, talk::encode(&hello(Some(SAID))));
        let refused = Posted::Refused(words::TALK_NO_THREADS.to_owned());
        assert_eq!(posted(&cx, 40), Some(refused));
        assert_eq!(sent(&cx), [""; 0]);
    }
}

#[test]
fn a_message_waits_for_a_key_that_chat_is_asked_to_have_made() {
    for on in 0..2 {
        let told = Told::new();
        told.key.set(None);
        let (mut cx, view) = told.in_its_room().into_iter().nth(on).unwrap();
        assert_eq!(asked(&mut cx, 40, POST, talk::encode(&hello(None))), None);
        view.read(|chat| {
            let held = chat
                .frames
                .posts
                .keys()
                .filter_map(|id| chat.frames.awaits(id));
            let said: Vec<String> = held.map(words::awaits).collect();
            assert_eq!(said, [words::KEY_NOT_MADE.to_owned()]);
        });
        let opened = cx.host().requests::<Submit<::chat::Chat>>();
        let is_its = |op: &Op| matches!(op, Op::CreateDmChannel { .. });
        assert!(opened.iter().any(is_its), "{opened:?}");
        assert_eq!(sent(&cx), [""; 0]);

        told.key.set(Some(1));
        cx.host().answer_held::<WaitDevice>();
        cx.run_until_parked();
        assert_eq!(posted(&cx, 40), Some(Posted::Taken));
        assert_eq!(sent(&cx).len(), 1);
    }
}

#[test]
fn what_was_said_opens_here_once_this_device_has_the_key_it_is_under() {
    let told = Told::encrypted();
    told.says(Kept::Sealed(token(&text("8/m-4", "see you there"), 1)));
    told.lacks.borrow_mut().insert(1);
    let open = SealedOpen {
        at: at(),
        seqs: vec![SAID],
    };
    let opened = |answer: Option<Vec<u8>>| -> Vec<bool> {
        let answer = answer.expect("the rows are answered");
        let opened: SealedOpened = talk::decode(&answer).expect("they read");
        let rows = opened.rows.into_iter();
        rows.map(|(_, blocks)| blocks.is_some()).collect()
    };
    let (mut cx, _view) = told.in_its_room().into_iter().next().unwrap();
    let answer = asked(&mut cx, 40, SEALED_OPEN, talk::encode(&open));
    assert_eq!(opened(answer), [false]);
    says(&cx, &words::KEY_NOT_HERE);

    let before = given(&cx).seal;
    told.lacks.borrow_mut().clear();
    cx.host().answer_held::<WaitDevice>();
    cx.run_until_parked();
    assert!(!cx.has_text(&words::KEY_NOT_HERE), "{:?}", cx.texts());
    assert_ne!(given(&cx).seal, before, "its rows are asked for anew");
    let answer = asked(&mut cx, 41, SEALED_OPEN, talk::encode(&open));
    assert_eq!(opened(answer), [true]);
}

#[test]
fn notes_and_why_nothing_was_answered_show_once_this_device_has_the_keys_they_are_under() {
    let noted = r#"{"text":"Hospital on Friday at 3"}"#;
    let noted = token(&text("8/812/notes", noted), 1);
    let why = token(&text("8/812/answer-3", "No account is left."), 2);
    for on in 0..2 {
        let told = Told::encrypted();
        told.lacks.borrow_mut().extend([1, 2]);
        told.stands(|talk| {
            talk.notes = Some(noted.clone());
            talk.stopped = Some(NotAnswered::Failed(why.clone()));
        });
        let (mut cx, _view) = told.in_its_room().into_iter().nth(on).unwrap();
        let failed = |why: &str| {
            let why = NotAnswered::Failed(why.to_owned());
            words::has_no_answer("reviewer", &why)
        };
        says(&cx, &failed(""));
        assert!(cx.find("chat-room-ask-again").is_some());

        told.lacks.borrow_mut().clear();
        cx.host().answer_held::<WaitDevice>();
        cx.run_until_parked();
        says(&cx, &failed("No account is left."));

        told.stands(|talk| talk.stopped = None);
        moved(&mut cx);
        opens_the_details(&mut cx);
        says(&cx, "Hospital on Friday at 3");
    }
}

#[test]
fn notes_under_a_key_this_device_lacks_say_so_over_the_room() {
    for on in 0..2 {
        let told = Told::encrypted();
        told.lacks.borrow_mut().insert(1);
        let noted = token(&text("8/812/notes", r#"{"text":"Likes short answers"}"#), 1);
        told.stands(|talk| talk.notes = Some(noted));
        let (mut cx, _view) = told.in_its_room().into_iter().nth(on).unwrap();
        says(&cx, &words::KEY_NOT_HERE);

        told.lacks.borrow_mut().clear();
        cx.host().answer_held::<WaitDevice>();
        cx.run_until_parked();
        assert!(!cx.has_text(&words::KEY_NOT_HERE), "{:?}", cx.texts());
        opens_the_details(&mut cx);
        says(&cx, "Likes short answers");
    }
}

#[test]
fn the_key_an_answer_is_heard_by_opens_for_the_rooms_frame() {
    let key = [6u8; 32];
    let item = "8/812/answer-5/heard".to_owned();
    let begun = Begun {
        key: Sealed {
            version: 1,
            bytes: encode(&(item.clone(), key.to_vec())),
        },
        item,
    };
    let heard = HeardKey {
        at: at(),
        begun: talk::encode(&begun),
    };
    let told = Told::encrypted();
    let (mut cx, _view) = told.in_its_room().into_iter().next().unwrap();
    let answer = asked(&mut cx, 40, HEARD_KEY, talk::encode(&heard)).expect("answered");
    assert_eq!(talk::decode(&answer), Some(Some(key)));

    told.lacks.borrow_mut().insert(1);
    let answer = asked(&mut cx, 41, HEARD_KEY, talk::encode(&heard)).expect("answered");
    assert_eq!(talk::decode(&answer), Some(None::<[u8; 32]>));
}

#[test]
fn only_the_program_that_asks_the_models_has_what_is_said_with_no_press() {
    const MODELS: &str = "acme/models";
    let mut part = TestAnswers::<RoomAnswers>::new();
    let host = part.host();
    host.fills(harness_provider_trait::NAME, Some(MODELS));
    let accounts = roster();
    host.handle::<Ask<Identity>>(move |query| known(&accounts, query));
    host.handle::<ConfirmDevice>(|_| Ok(false));
    host.stream::<HostSession>().hold(Session {
        account: Some(7),
        ..Session::default()
    });
    Told::encrypted().keeps_keys(&host);
    part.start();
    let said = text("8/m-4", "see you there");
    let mut asks = |who: &str, place: &Resource| {
        let call = Call::Decrypt {
            thing: encryption_role::in_thing(place, &said.item),
            sealed: sealed(&said, 1),
        };
        let ask = part.ask(who, &(encryption_role::TRAIT.to_owned(), call));
        part.answer(ask).expect("answered")
    };
    assert_eq!(asks(MODELS, &room()).unwrap(), said.bytes);
    let cards = || {
        let cards = host.requests::<ConfirmDevice>().into_iter();
        cards.map(|card| card.what).collect::<Vec<String>>()
    };
    assert_eq!(cards(), [""; 0]);
    let refused = asks("acme/other", &room()).unwrap_err();
    assert_eq!(refused.code, encryption_role::NOT_ALLOWED);
    assert_eq!(cards(), ["a conversation with reviewer"]);
    let of_two_people = Resource::new(chat::PROGRAM, "room", "dm-7-10");
    let refused = asks(MODELS, &of_two_people).unwrap_err();
    assert_eq!(refused.code, encryption_role::NOT_ALLOWED);
    assert_eq!(cards().len(), 2, "the person is asked");
    for place in [
        Resource::new(chat::PROGRAM, "room", "dm-8-10"),
        Resource::new(chat::PROGRAM, "file", "dm-7-8"),
        Resource::new("acme/other", "room", "dm-7-8"),
    ] {
        assert_eq!(
            asks(MODELS, &place).unwrap_err().code,
            encryption_role::NOT_ALLOWED
        );
    }
    assert_eq!(cards().len(), 5);
}
