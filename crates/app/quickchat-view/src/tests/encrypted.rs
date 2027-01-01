//! Quickchats with an agent that answers what is encrypted, on the page of a host that keeps no place for a
//! circle and in the circle, under a pointer and under a finger: a question on its way, what stands over
//! the talk and in place of it, what its frame asks for, its name, the history and its search, and what is
//! told of it outside.
use std::collections::BTreeMap;

use crate::readers::words as line;
use abi::open::Open;
use agents_trait::mock::Agents;
use conversation::frame::{
    FilesHere, Given, POST, PostAsk, Posted, SEALED_OPEN, SealedOpen, SealedOpened, decode, encode,
};
use conversations_sealed::frame::{HEARD_KEY, HeardKey, NEXT_POST, NextPost, NextPostAsk};
use conversations_sealed::talk::keys::TalkAnswers;
use conversations_sealed::talk::testing::{
    Device, answers_what_is_encrypted, items, opened_whole, sealed, text, token,
};
use encryption_role::device::Call;
use messaging_trait::{Address, Places};
use sealed_posts_trait::{AgentWords, EncryptedWord, Kept};
use sealed_talk_trait::{NotAnswered, SealedTalk};
use view::accounts::Principal;
use view::methods::{ConfirmDevice, FrameAnswer, PartRead, WaitDevice, WatchReadParts};
use view::testing::{TestAnswers, applied};
use view::wire::{Node, Style, StyleId, Styles};

use super::*;
use crate::seal::OfQuickchat;

const LOCK: &str = "quickchat-circle-lock";
const QUESTION: &str = "the biopsy is on Friday";
const NAME: &str = "Biopsy results";
const NINE: u64 = 9;

/// What the network keeps of the reader's quickchats with tech, each under a key that this device has.
struct Network {
    held: Held,
    names: RefCell<BTreeMap<u64, String>>,
    going: Cell<Option<u64>>,
    /// What was said, by its quickchat.
    said: RefCell<Vec<(u64, EncryptedWord)>>,
    /// Whether tech answers what is encrypted.
    answers: Cell<bool>,
    talk: RefCell<SealedTalk>,
    device: Rc<Device>,
}

impl Network {
    fn none() -> Rc<Self> {
        Rc::new(Network {
            held: Held::default(),
            names: RefCell::default(),
            going: Cell::new(None),
            said: RefCell::default(),
            answers: Cell::new(true),
            talk: RefCell::new(answers_what_is_encrypted(TECH)),
            device: Rc::default(),
        })
    }

    /// Two in which something was said, the first with a name, and one that was opened and never written in.
    fn some() -> Rc<Self> {
        let kept = Network::none();
        kept.held
            .replace([7, 8, NINE].map(|id| quickchat(id, None)).to_vec());
        let name = token(&text("21/name/1", NAME), 1);
        kept.names.borrow_mut().insert(7, name);
        kept.says((7, ORTHORY), "what does benign mean?");
        kept.says((8, ORTHORY), &format!("{QUESTION}\nwhat should I eat?"));
        kept
    }

    fn says(&self, (quickchat, author): (u64, u64), said: &str) {
        let version = self.device.key.get().unwrap();
        self.keeps((quickchat, author), |item| {
            Kept::Sealed(token(&text(item, said), version))
        });
    }

    fn keeps(&self, (quickchat, author): (u64, u64), words: impl FnOnce(&str) -> Kept) {
        let mut all = self.said.borrow_mut();
        let seq = 1 + all.iter().filter(|(of, _)| *of == quickchat).count() as u64;
        let item = format!("{author}/{quickchat}/{seq}");
        let word = EncryptedWord {
            seq,
            message_id: format!("m-{quickchat}-{seq}"),
            author: Principal::Account(author),
            words: words(&item),
        };
        all.push((quickchat, word));
    }

    fn said_in(&self, at: &messaging_trait::Resource) -> Vec<EncryptedWord> {
        let said = self.said.borrow().clone().into_iter();
        said.filter(|(quickchat, _)| quickchat.to_string() == at.id)
            .map(|(_, word)| word)
            .collect()
    }

    fn since(said: &[EncryptedWord]) -> Option<u64> {
        let first = said
            .iter()
            .find(|word| matches!(word.words, Kept::Sealed(_)))?;
        Some(first.seq - 1)
    }

    fn encrypted_in(
        &self,
        at: &messaging_trait::Resource,
        after: u64,
        limit: u32,
    ) -> Option<AgentWords> {
        let said = self.said_in(at);
        Some(AgentWords {
            person: ORTHORY,
            agent: TECH,
            since: Self::since(&said)?,
            said: (said.into_iter().filter(|word| word.seq > after))
                .take(limit as usize)
                .collect(),
        })
    }

    fn messages(&self, at: &Address) -> Vec<messaging_trait::Message> {
        let said = self.said_in(&at.resource);
        let place = messaging_trait::Place {
            label: None,
            closed: false,
            threads: false,
            sealed: Self::since(&said).is_some(),
        };
        said.into_iter()
            .rev()
            .map(|word| {
                let text = match &word.words {
                    Kept::Sealed(_) => "An encrypted message",
                    Kept::Clear(text) => text.as_str(),
                    Kept::Deleted => "A deleted message",
                };
                messaging_trait::Message {
                    at: at.clone(),
                    seq: word.seq,
                    place: Some(place.clone()),
                    blocks: messaging_trait::parse_message(text),
                    deleted: matches!(word.words, Kept::Deleted),
                    ..messaging_trait::Message::by(word.author)
                }
            })
            .collect()
    }

    fn serves(self: &Rc<Self>, host: &FakeHost) {
        host.fills(messaging_trait::NAME, Some(TALKS));
        host.stream::<WatchReadParts>()
            .hold(vec![PartRead::default()]);
        host.handle::<HostRandom>(|bytes| Ok(vec![1; bytes as usize]));
        host.handle::<FrameAnswer>(|_| Ok(()));
        let kept = self.clone();
        host.handle::<Asked<quickchat::Quickchat>>(move |query| match query {
            Query::Names { quickchats, page } => {
                let names = kept.names.borrow();
                let name = |id: u64| (id, names.get(&id).cloned());
                Ok(Reply::Names(
                    page_of(quickchats.into_iter().map(name).collect(), page).into(),
                ))
            }
            Query::Going { .. } => {
                let going = kept.going.get();
                Ok(Reply::Going(going.map(|id| quickchat(id, None))))
            }
            query => answer(&kept.held, query),
        });
        let kept = self.clone();
        host.handle::<Asked<sealed_talk_trait::Asked>>(move |query| {
            let sealed_talk_trait::Query::SealedTalk { agent, .. } = query;
            let talk =
                (agent == TECH && kept.answers.get()).then(|| Open::of(&*kept.talk.borrow()));
            Ok(sealed_talk_trait::Reply::SealedTalk(talk))
        });
        host.handle::<Asked<agents_trait::Asked>>(|query| {
            Ok(match &query {
                agents_trait::Query::Askable { .. } => {
                    agents_trait::Reply::Askable(askable(&[(TECH, "tech")]))
                }
                query => (Agents::default().answer(query))
                    .unwrap_or_else(|| panic!("unexpected question of agents: {query:?}")),
            })
        });
        host.handle::<Submit<sealed_talk_trait::Asked>>(|_| Ok(applied(Vec::new())));
        let kept = self.clone();
        host.handle::<Asked<SealedPosts>>(move |query| {
            let sealed_posts_trait::Query::AgentWords {
                resource,
                after,
                limit,
                ..
            } = query;
            Ok(sealed_posts_trait::Reply::AgentWords(
                kept.encrypted_in(&resource, after, limit),
            ))
        });
        let kept = self.clone();
        host.handle::<Asked<messaging_trait::Asked>>(move |query| {
            use messaging_trait::{Query, Reply};
            Ok(match query {
                Query::Heads {
                    of: Places::Spoken(asked),
                    ..
                } => spoken(asked.iter().filter(|at| !kept.said_in(at).is_empty())),
                Query::Messages { at, page, .. } => {
                    Reply::Messages(page_of(kept.messages(&at), page))
                }
                Query::Message { .. } => Reply::Message(None),
                query => panic!("unexpected conversations query: {query:?}"),
            })
        });
        host.handle::<Submit<sealed_posts_trait::Asked>>(|_| Ok(applied(Vec::new())));
        let kept = self.clone();
        host.handle::<Submit<quickchat::Quickchat>>(move |op| {
            match op {
                quickchat::Op::GoOn { agent: TECH } if kept.going.get().is_none() => {
                    let mut held = kept.held.borrow_mut();
                    let id = held.last().map_or(7, |last| last.id + 1);
                    held.push(quickchat(id, None));
                    kept.going.set(Some(id));
                }
                quickchat::Op::MakeKey { .. } => kept.device.is_to_be_made.set(true),
                quickchat::Op::Renew { quickchat } if kept.going.get() == Some(quickchat) => {
                    kept.going.set(None);
                }
                _ => {}
            }
            Ok(applied(Vec::new()))
        });
        self.device.keeps_keys(host);
    }

    fn shown(self: &Rc<Self>, place: Screen, route: &str) -> TestAppContext {
        self.on(TestAppContext::new(), place, route)
    }

    fn on(self: &Rc<Self>, mut cx: TestAppContext, place: Screen, route: &str) -> TestAppContext {
        if place.touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 780.);
        }
        let stands = match place.in_the_circle {
            true => OverAll::Here { calls: 0 },
            false => OverAll::Nowhere,
        };
        let mut cx = routed_where(stands, cx, &self.held, route, &[], |cx| {
            self.serves(&cx.host());
            cx.open::<Quickchats>();
        });
        let session = cx.host().stream::<HostSession>();
        session.hold(seated(Some(ORTHORY)));
        cx.run_until_parked();
        cx
    }

    /// Where the reader writes a question and no talk goes on.
    fn asked_in(self: &Rc<Self>, place: Screen) -> TestAppContext {
        let mut cx = self.shown(place, "");
        assert!(told_quickchat(&cx).is_empty(), "looking opens no talk");
        assert!(asks(&cx).is_empty());
        if place.in_the_circle {
            let called = OverAll::Here { calls: 1 };
            cx.host().stream::<WatchOverAll>().send(called);
            cx.run_until_parked();
        } else {
            presses(&mut cx, "quickchat-begin");
        }
        assert_eq!(told_quickchat(&cx), [quickchat::Op::GoOn { agent: TECH }]);
        assert!(asks(&cx).is_empty());
        cx
    }
}

#[derive(Clone, Copy, Debug)]
struct Screen {
    in_the_circle: bool,
    touch: bool,
}

impl Screen {
    fn everywhere() -> [Screen; 4] {
        let all = [(false, false), (false, true), (true, false), (true, true)];
        all.map(|(in_the_circle, touch)| Screen {
            in_the_circle,
            touch,
        })
    }

    fn on_the_page() -> [Screen; 2] {
        [false, true].map(|touch| Screen {
            in_the_circle: false,
            touch,
        })
    }

    fn in_the_circle() -> [Screen; 2] {
        [false, true].map(|touch| Screen {
            in_the_circle: true,
            touch,
        })
    }

    fn frame(self) -> &'static str {
        match self.in_the_circle {
            true => "quickchat-circle-talk-7",
            false => "quickchat-talk",
        }
    }

    fn who_reads(self) -> &'static str {
        match self.in_the_circle {
            true => "quickchat-circle-who-reads",
            false => "quickchat-who-reads",
        }
    }
}

fn seven() -> messaging_trait::Resource {
    quickchat::resource(quickchat::PROGRAM, 7)
}

fn a_block(cx: &mut TestAppContext) {
    cx.host().stand::<agents_trait::Asked>().moved();
    cx.host().stand::<messaging_trait::Asked>().moved();
    cx.host().stand::<SealedPosts>().moved();
    cx.host().stand::<sealed_talk_trait::Asked>().moved();
    block(cx);
}

fn presses(cx: &mut TestAppContext, what: &str) {
    cx.simulate_click(what);
    cx.run_until_parked();
}

#[derive(Debug, PartialEq, Eq)]
struct PostSealed {
    resource: messaging_trait::Resource,
    message_id: String,
    words: String,
    files: Vec<sealed_posts_trait::PostedFile>,
}

/// What went to the conversations, each of it encrypted.
fn posts(cx: &TestAppContext) -> Vec<PostSealed> {
    assert!(
        cx.host()
            .requests::<Submit<messaging_trait::Asked>>()
            .is_empty()
    );
    let ops = cx.host().requests::<Submit<sealed_posts_trait::Asked>>();
    ops.into_iter()
        .map(|op| {
            let sealed_posts_trait::Op::Post {
                at,
                message_id,
                words,
                files,
            } = op;
            PostSealed {
                resource: at,
                message_id,
                words,
                files,
            }
        })
        .collect()
}

fn told_agents(cx: &TestAppContext) -> Vec<sealed_talk_trait::Op> {
    cx.host().requests::<Submit<sealed_talk_trait::Asked>>()
}

fn given(cx: &TestAppContext, place: Screen) -> Given {
    let talk = cx.node(place.frame());
    let view::wire::Node::Embed { given, .. } = talk else {
        panic!("the conversation is no embed: {talk:?}");
    };
    decode(given).expect("the conversation is handed a given")
}

fn next_post(cx: &mut TestAppContext, place: Screen, ask: u64) -> Option<NextPost> {
    let body = encode(&NextPostAsk { place: seven() });
    decode(&asked_by_the_frame(cx, (place, ask), (NEXT_POST, body))?)
}

/// What the frame of quickchat 7 is answered.
fn asked_by_the_frame(
    cx: &mut TestAppContext,
    (place, ask): (Screen, u64),
    (kind, body): (&str, Vec<u8>),
) -> Option<Vec<u8>> {
    cx.simulate_frame_ask(place.frame(), Some(ask), kind, body);
    cx.run_until_parked();
    answered(cx, ask)
}

fn answered(cx: &TestAppContext, ask: u64) -> Option<Vec<u8>> {
    let answers = cx.host().requests::<FrameAnswer>().into_iter();
    let mut answers = answers.filter(|answer| answer.ask == ask);
    answers.next().map(|answer| answer.body)
}

fn written_in_the_frame() -> (&'static str, Vec<u8>) {
    let post = PostAsk {
        at: Address::of(seven()),
        message_id: "m-new".into(),
        blocks: messaging_trait::parse_message(QUESTION),
        in_timeline: false,
        files: Default::default(),
    };
    (POST, encode(&post))
}

#[track_caller]
fn is_the_question(post: &PostSealed, quickchat: u64) {
    let at = quickchat::resource(quickchat::PROGRAM, quickchat);
    assert_eq!(post.resource, at);
    assert_eq!(
        items(&post.words),
        [format!("{ORTHORY}/{}", post.message_id)]
    );
    assert_eq!(opened_whole(&post.words), QUESTION);
}

#[test]
fn the_first_file_and_its_name_go_under_the_same_seal_as_the_question() {
    for place in Screen::everywhere() {
        for question in [Some(QUESTION), None] {
            let kept = Network::none();
            let mut cx = kept.asked_in(place);
            let handed = given(&cx, place);
            assert_eq!(handed.files, FilesHere::Sent);
            assert_eq!(
                next_post(&mut cx, place, 39),
                Some(NextPost::ToAnAgent { agent: TECH })
            );
            assert!(handed.posts);
            let file = conversation::SealedFile {
                key: [5; 32],
                chunks: vec![[11; 32]],
                meta: BTreeMap::new(),
            };
            let attached = file.attached("plan.md".into(), 3, "text/markdown".into());
            let mut blocks = question
                .map(messaging_trait::parse_message)
                .unwrap_or_default();
            blocks.push(messaging_trait::Block::Attachment(attached));
            let post = PostAsk {
                at: Address::of(seven()),
                message_id: "m-new".into(),
                blocks: blocks.clone(),
                in_timeline: false,
                files: abi::open::Later(vec![file.clone().into()]),
            };
            let sent = asked_by_the_frame(&mut cx, (place, 40), (POST, encode(&post)));
            assert_eq!(decode(&sent.expect("answered")), Some(Posted::Taken));
            assert!(asks(&cx).is_empty());
            let posts = posts(&cx);
            let [post] = &posts[..] else {
                panic!("{place:?}: one post: {posts:?}")
            };
            assert_eq!(post.resource, seven());
            assert_eq!(items(&post.words), ["15/m-new", "15/m-new/files"]);
            assert!(!post.words.contains(QUESTION));
            assert!(!post.words.contains("plan.md"));
            assert_eq!(
                post.files,
                [sealed_posts_trait::PostedFile {
                    chunks: file.chunks.clone(),
                    kept_as: None
                }]
            );
            kept.keeps((7, ORTHORY), |_| Kept::Sealed(post.words.clone()));
            cx.host().stand::<SealedPosts>().moved();
            cx.host().stand::<messaging_trait::Asked>().moved();
            cx.run_until_parked();
            let title = question.unwrap_or("plan.md");
            if !place.in_the_circle {
                assert!(cx.has_text(title), "open: {place:?}: {:?}", cx.texts());
            }
            let mut list = kept.shown(
                Screen {
                    in_the_circle: false,
                    touch: place.touch,
                },
                "",
            );
            assert!(list.has_text(title), "list: {place:?}: {:?}", list.texts());
            list.simulate_input("quickchat-search", "plan");
            list.run_until_parked();
            assert!(list.find("quickchat-row-7").is_some(), "{:?}", list.texts());
            let open = SealedOpen {
                at: Address::of(seven()),
                seqs: vec![1],
            };
            let opened = asked_by_the_frame(&mut cx, (place, 41), (SEALED_OPEN, encode(&open)));
            let opened: SealedOpened = decode(&opened.expect("answered")).unwrap();
            assert_eq!(opened.rows, [(1, Some(blocks))]);
            assert_eq!(opened.files.0, [file]);
        }
    }
}

#[test]
fn a_question_waits_for_the_key_of_its_talk_and_goes_once_when_it_arrives() {
    for place in Screen::everywhere() {
        let kept = Network::none();
        kept.device.key.set(None);
        kept.device.is_to_be_made.set(true);
        let mut cx = kept.asked_in(place);
        let sent = asked_by_the_frame(&mut cx, (place, 40), written_in_the_frame());
        assert!(sent.is_none());
        assert!(cx.has_text(&line::KEY_NOT_MADE), "{:?}", cx.texts());
        assert!(posts(&cx).is_empty());
        assert_eq!(told_quickchat(&cx), [quickchat::Op::GoOn { agent: TECH }]);
        kept.device.key.set(Some(1));
        cx.host().answer_held::<WaitDevice>();
        cx.run_until_parked();
        let sent = answered(&cx, 40).expect("answered");
        assert_eq!(decode(&sent), Some(Posted::Taken));
        assert!(!cx.has_text(&line::KEY_NOT_MADE), "{:?}", cx.texts());
        let posts = posts(&cx);
        let [post] = &posts[..] else {
            panic!("{place:?}: one post: {posts:?}")
        };
        is_the_question(post, 7);
    }
}

#[test]
fn an_answer_still_being_written_opens_only_on_a_device_that_has_its_key() {
    let key = [6u8; 32];
    let item = "21/812/answer-5/heard".to_owned();
    let begun = sealed_words::feed::Begun {
        key: encryption_role::Sealed {
            version: 1,
            bytes: encode(&(item.clone(), key.to_vec())),
        },
        item,
    };
    let heard = HeardKey {
        at: Address::of(seven()),
        begun: encode(&begun),
    };
    for place in Screen::everywhere() {
        let kept = Network::some();
        let mut cx = kept.shown(place, "7");
        let ask = |cx: &mut TestAppContext, n| {
            let answer =
                asked_by_the_frame(cx, (place, n), (HEARD_KEY, encode(&heard))).expect("answered");
            decode::<Option<[u8; 32]>>(&answer)
        };
        assert_eq!(ask(&mut cx, 40), Some(Some(key)));
        kept.device.lacks.borrow_mut().insert(1);
        assert_eq!(ask(&mut cx, 41), Some(None));
    }
}

#[test]
fn a_question_waiting_for_its_key_cannot_leave_as_another_reader_or_on_another_network() {
    let mut network = seated(Some(ORTHORY));
    network.chain_id = "another#11223344".into();
    let mut other = seated(Some(ORTHORY));
    other.runs_as = vec![(quickchat::PROGRAM.into(), "elsewhere".into())];
    for reader in [seated(None), seated(Some(EDDY)), network, other] {
        for place in Screen::everywhere() {
            let kept = Network::none();
            kept.device.key.set(None);
            kept.device.is_to_be_made.set(true);
            let mut cx = kept.asked_in(place);
            let sent = asked_by_the_frame(&mut cx, (place, 40), written_in_the_frame());
            assert!(sent.is_none());
            assert!(cx.has_text(&line::KEY_NOT_MADE));
            cx.host().never::<Asked<quickchat::Quickchat>>();
            cx.host().stream::<HostSession>().send(reader.clone());
            cx.run_until_parked();
            let refusal = answered(&cx, 40).expect("the frame can keep the question as unsent");
            assert_eq!(
                decode(&refusal),
                Some(Posted::Refused(say!(session_changed).to_owned()))
            );
            kept.device.key.set(Some(1));
            cx.host().answer_held::<WaitDevice>();
            cx.run_until_parked();
            assert!(posts(&cx).is_empty());
        }
    }
}

#[test]
fn a_new_program_under_the_same_name_has_its_own_history_and_keys() {
    for place in Screen::on_the_page() {
        let mut cx = Network::some().shown(place, "");
        cx.simulate_input("quickchat-search", "benign");
        cx.run_until_parked();
        assert!(cx.find("quickchat-row-7").is_some());
        cx.host().never::<Asked<quickchat::Quickchat>>();
        let mut other = seated(Some(ORTHORY));
        other.runs_as = vec![(quickchat::PROGRAM.into(), "elsewhere".into())];
        cx.host().stream::<HostSession>().send(other);
        cx.run_until_parked();
        assert_eq!(cx.field_text("quickchat-search").as_deref(), Some(""));
        assert!(cx.find("quickchat-row-7").is_none());
        assert!(!cx.has_text(NAME));
    }
}

#[test]
fn a_lock_stands_by_the_name_from_before_the_first_word_where_nobody_else_reads_it() {
    for place in Screen::in_the_circle() {
        for answers in [true, false] {
            let kept = Network::none();
            kept.answers.set(answers);
            let mut cx = kept.asked_in(place);
            assert_eq!(cx.find(LOCK).is_some(), answers, "{place:?}");
            assert!(given(&cx, place).posts);
            assert_eq!(
                next_post(&mut cx, place, 39),
                Some(if answers {
                    NextPost::ToAnAgent { agent: TECH }
                } else {
                    NextPost::AsItStands
                })
            );
            assert!(posts(&cx).is_empty());
        }
    }
}

#[test]
fn a_talk_with_an_agent_that_answers_nothing_encrypted_says_it_is_open_before_the_first_word() {
    let said = line::not_encrypted("tech");
    for place in Screen::everywhere() {
        for answers in [true, false] {
            let kept = Network::none();
            kept.answers.set(answers);
            let cx = kept.asked_in(place);
            assert_eq!(cx.has_text(&said), !answers, "{place:?} {:?}", cx.texts());
            assert!(posts(&cx).is_empty());
        }
    }
}

#[test]
fn who_can_read_stands_in_place_of_the_words_until_the_reader_is_back_at_them() {
    for place in Screen::everywhere() {
        let kept = Network::some();
        let notes = r#"{"text":"Likes short answers"}"#;
        let notes = token(&text("21/7/notes", notes), 1);
        kept.talk.borrow_mut().notes = Some(notes);
        let mut cx = kept.shown(place, "7");
        let (shows, back) = match place.in_the_circle {
            true => (LOCK, "quickchat-circle-back-to-words"),
            false => ("quickchat-who-can-read", "quickchat-who-can-read"),
        };
        assert!(cx.find(place.who_reads()).is_none());
        presses(&mut cx, shows);
        let says = [
            line::YOU_READ,
            line::COMPUTER_THAT_ANSWERS,
            line::EVERYONE_ELSE_SEES,
            line::NOTES,
        ];
        for said in says.map(|said| said.said()) {
            assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
        }
        for said in ["Anthropic", "Likes short answers"] {
            assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
        }
        given(&cx, place);
        if place.in_the_circle {
            let drawn = format!("{:?}", cx.root());
            let [talk, field] = ["quickchat-circle-talk-7", back].map(|id| drawn.find(id));
            assert!(
                talk.is_some() & (talk < field),
                "the talk is under the field"
            );
        }
        presses(&mut cx, "quickchat-clear-notes");
        let resource = seven();
        assert_eq!(
            told_agents(&cx),
            [sealed_talk_trait::Op::ClearNotes { resource }]
        );
        presses(&mut cx, back);
        assert!(cx.find(place.who_reads()).is_none(), "{place:?}");
    }
}

#[test]
fn a_refusal_to_clear_notes_belongs_to_the_talk_that_asked() {
    for place in Screen::on_the_page() {
        let kept = Network::some();
        let note = text("21/7/notes", r#"{"text":"Likes short answers"}"#);
        kept.talk.borrow_mut().notes = Some(token(&note, 1));
        let mut cx = kept.shown(place, "7");
        cx.host().never::<Submit<sealed_talk_trait::Asked>>();
        presses(&mut cx, "quickchat-who-can-read");
        presses(&mut cx, "quickchat-clear-notes");
        assert_eq!(told_agents(&cx).len(), 1);
        cx.host().stream::<HostRoute>().send("8".to_owned());
        cx.run_until_parked();
        cx.host().handle::<Submit<sealed_talk_trait::Asked>>(|_| {
            Ok(view::testing::refused(
                "invalid_input",
                "Cannot clear the notes of the first talk.",
            ))
        });
        cx.host().answer_held::<Submit<sealed_talk_trait::Asked>>();
        cx.run_until_parked();
        super::stands_under(&cx, QUESTION);
        assert!(!cx.has_text("Cannot clear the notes of the first talk."));
    }
}

#[test]
fn a_reason_and_notes_wait_for_their_own_keys_even_if_every_message_opens() {
    for place in Screen::everywhere() {
        let kept = Network::some();
        kept.device.lacks.borrow_mut().extend([2, 3]);
        let note = text("21/7/notes", r#"{"text":"Likes short answers"}"#);
        kept.talk.borrow_mut().notes = Some(token(&note, 2));
        let why = "No account is left.";
        let stopped = token(&text("21/7/answer-1", why), 3);
        kept.talk.borrow_mut().stopped = Some(NotAnswered::Failed(stopped.clone()));
        let mut cx = kept.shown(place, "7");
        let failed = |s: &str| line::has_no_answer("tech", &NotAnswered::Failed(s.to_owned()));
        assert!(cx.has_text(&failed("")), "{:?}", cx.texts());
        assert!(!cx.has_text(&failed(&stopped)));
        assert!(cx.find("quickchat-ask-again").is_some());

        kept.device.lacks.borrow_mut().clear();
        cx.host().answer_held::<WaitDevice>();
        cx.run_until_parked();
        assert!(cx.has_text(&failed(why)), "{:?}", cx.texts());
        assert!(cx.find("quickchat-ask-again").is_some());
    }
}

#[test]
fn a_key_for_notes_alone_brings_them_to_the_reader_without_another_message() {
    for place in Screen::everywhere() {
        let kept = Network::some();
        kept.device.lacks.borrow_mut().insert(2);
        let note = text("21/7/notes", r#"{"text":"Likes short answers"}"#);
        kept.talk.borrow_mut().notes = Some(token(&note, 2));
        let mut cx = kept.shown(place, "7");
        assert!(cx.has_text(&line::KEY_NOT_HERE), "{:?}", cx.texts());

        kept.device.lacks.borrow_mut().clear();
        cx.host().answer_held::<WaitDevice>();
        cx.run_until_parked();
        assert!(!cx.has_text(&line::KEY_NOT_HERE), "{:?}", cx.texts());
        let shows = if place.in_the_circle {
            LOCK
        } else {
            "quickchat-who-can-read"
        };
        presses(&mut cx, shows);
        assert!(cx.has_text("Likes short answers"), "{:?}", cx.texts());
    }
}

#[test]
fn a_question_with_no_answer_says_why_over_the_talk_and_is_asked_again_at_a_press() {
    for place in Screen::everywhere() {
        let kept = Network::some();
        let why = "its provider was too busy.";
        let stopped = token(&text("21/7/answer-1", why), 1);
        kept.talk.borrow_mut().stopped = Some(NotAnswered::Failed(stopped));
        let mut cx = kept.shown(place, "7");
        let said = line::has_no_answer("tech", &NotAnswered::Failed(why.to_owned()));
        assert!(cx.has_text(&said), "{:?}", cx.texts());
        presses(&mut cx, "quickchat-ask-again");
        let resource = seven();
        assert_eq!(
            told_agents(&cx),
            [sealed_talk_trait::Op::AskAgain { resource }]
        );

        kept.talk.borrow_mut().stopped = Some(NotAnswered::Paused);
        let cx = kept.shown(place, "7");
        let said = line::has_no_answer("tech", &NotAnswered::Paused);
        assert!(cx.has_text(&said), "{:?}", cx.texts());
        assert!(
            cx.find("quickchat-ask-again").is_none(),
            "it changes nothing"
        );
    }
}

#[test]
fn the_frame_of_a_talk_has_its_words_opened_and_what_is_written_in_it_goes_encrypted() {
    for place in Screen::everywhere() {
        let mut cx = Network::some().shown(place, "7");
        let handed = given(&cx, place);
        let next = next_post(&mut cx, place, 39);
        assert_eq!(next, Some(NextPost::ToAnAgent { agent: TECH }));
        assert!(handed.posts, "it posts nothing itself");

        let open = SealedOpen {
            at: Address::of(seven()),
            seqs: vec![1],
        };
        let open = (SEALED_OPEN, encode(&open));
        let opened = asked_by_the_frame(&mut cx, (place, 40), open);
        let opened: SealedOpened = decode(&opened.expect("answered")).expect("it reads");
        let said = messaging_trait::parse_message("what does benign mean?");
        assert_eq!(opened.rows, [(1, Some(said))]);

        let posted = asked_by_the_frame(&mut cx, (place, 41), written_in_the_frame());
        assert_eq!(decode(&posted.expect("answered")), Some(Posted::Taken));
        let posts = posts(&cx);
        let [post] = &posts[..] else {
            panic!("{place:?}: one message goes out: {posts:?}");
        };
        is_the_question(post, 7);
    }
}

#[test]
fn a_talk_everybody_reads_says_so_and_goes_on_encrypted_under_a_key_made_for_its_next_message() {
    for place in Screen::everywhere() {
        let kept = Network::none();
        let older = quickchat(7, Some("Slow release build"));
        kept.held.borrow_mut().push(older);
        kept.keeps((7, ORTHORY), |_| {
            Kept::Clear("How long does it take?".into())
        });
        kept.device.key.set(None);
        let mut cx = kept.shown(place, "7");
        match place.in_the_circle {
            true => assert!(cx.find(LOCK).is_none(), "all there is so far stands open"),
            false => {
                assert!(cx.has_text(&line::NEXT_IS_SEALED), "{:?}", cx.texts());
                assert_eq!(
                    cx.interactivity("quickchat-title").aria.disabled,
                    Some(true)
                );
            }
        }
        let posted = asked_by_the_frame(&mut cx, (place, 40), written_in_the_frame());
        assert_eq!(posted, None, "the frame holds the words");
        assert!(cx.has_text(&line::KEY_NOT_MADE), "{:?}", cx.texts());
        let made = quickchat::Op::MakeKey { quickchat: 7 };
        assert_eq!(told_quickchat(&cx), [made]);
        assert_eq!(posts(&cx), []);

        kept.device.key.set(Some(1));
        cx.host().answer_held::<WaitDevice>();
        cx.run_until_parked();
        let posted = answered(&cx, 40).expect("answered");
        assert_eq!(decode(&posted), Some(Posted::Taken));
        assert_eq!(posts(&cx).len(), 1, "{place:?}");
        assert!(!cx.has_text(&line::KEY_NOT_MADE), "{:?}", cx.texts());
    }
}

#[test]
fn an_older_talk_waits_only_where_a_device_was_actually_asked_to_make_a_key() {
    for place in Screen::everywhere() {
        for in_doubt in [true, false] {
            let kept = Network::none();
            kept.held
                .borrow_mut()
                .push(quickchat(7, Some("Before encryption")));
            kept.keeps((7, ORTHORY), |_| Kept::Clear("Older question".into()));
            kept.device.key.set(None);
            let mut cx = kept.shown(place, "7");
            cx.host().handle::<Submit<quickchat::Quickchat>>(move |op| {
                assert_eq!(op, quickchat::Op::MakeKey { quickchat: 7 });
                Ok(match in_doubt {
                    true => Submitted::InDoubt {
                        frame: [0; 32],
                        until: 0,
                    },
                    false => applied(Vec::new()),
                })
            });
            let posted = asked_by_the_frame(&mut cx, (place, 40), written_in_the_frame());
            assert!(matches!(
                decode(&posted.expect("answered")),
                Some(Posted::Refused(_))
            ));
            assert!(cx.host().requests::<WaitDevice>().is_empty());
            assert!(posts(&cx).is_empty());
            assert!(!cx.has_text(&line::KEY_NOT_MADE));
        }
    }
}

#[test]
fn a_frame_gets_its_post_back_when_the_agent_no_longer_answers() {
    for place in Screen::everywhere() {
        let kept = Network::some();
        let mut cx = kept.shown(place, "7");
        let before = given(&cx, place);
        assert_eq!(
            next_post(&mut cx, place, 36),
            Some(NextPost::ToAnAgent { agent: TECH })
        );
        kept.answers.set(false);
        a_block(&mut cx);
        let after = given(&cx, place);
        assert!(after.posts);
        assert_ne!(before.seal, after.seal);
        assert_eq!(next_post(&mut cx, place, 37), Some(NextPost::AsItStands));
        let posted = asked_by_the_frame(&mut cx, (place, 40), written_in_the_frame());
        let posted = decode(&posted.expect("answered"));
        assert_eq!(posted, Some(Posted::Yours));
        assert_eq!(posts(&cx), []);
    }
}

#[test]
fn losing_the_agent_during_a_key_wait_never_turns_the_first_sealed_post_into_a_public_one() {
    for place in Screen::everywhere() {
        let kept = Network::none();
        kept.held
            .borrow_mut()
            .push(quickchat(7, Some("Before encryption")));
        kept.keeps((7, ORTHORY), |_| Kept::Clear("Older question".into()));
        kept.device.key.set(None);
        let mut cx = kept.shown(place, "7");
        assert!(cx.find(LOCK).is_none());
        let next = next_post(&mut cx, place, 39);
        assert_eq!(next, Some(NextPost::ToAnAgent { agent: TECH }));
        let sent = asked_by_the_frame(&mut cx, (place, 40), written_in_the_frame());
        assert!(sent.is_none());
        kept.answers.set(false);
        kept.device.key.set(Some(1));
        cx.host().answer_held::<WaitDevice>();
        cx.run_until_parked();
        assert_eq!(
            decode(&answered(&cx, 40).expect("answered")),
            Some(Posted::Yours)
        );
        assert!(posts(&cx).is_empty());
    }
}

#[test]
fn a_name_goes_out_encrypted_once_something_was_said_there() {
    for place in Screen::on_the_page() {
        let kept = Network::some();
        let mut cx = kept.shown(place, "7");
        presses(&mut cx, "quickchat-title");
        assert_eq!(cx.field_text("quickchat-name").as_deref(), Some(NAME));
        cx.simulate_input("quickchat-name", "Friday");
        cx.simulate_submit("quickchat-name");
        cx.run_until_parked();
        let told = told_quickchat(&cx);
        let [
            quickchat::Op::Name {
                quickchat: 7,
                words,
            },
        ] = &told[..]
        else {
            panic!("a name that nobody else reads: {told:?}");
        };
        assert_eq!(opened_whole(words), "Friday");
        assert_eq!(items(words), [format!("{ORTHORY}/name/{}", "01".repeat(8))]);

        let cx = kept.shown(place, "9");
        let renames = cx.interactivity("quickchat-title").aria.disabled;
        assert_eq!(renames, Some(true), "nothing was said there yet");
    }
}

#[test]
fn leaving_during_a_rename_never_gives_the_name_to_the_next_reader() {
    let mut network = seated(Some(ORTHORY));
    network.chain_id = "another#11223344".into();
    let mut other = seated(Some(ORTHORY));
    other.runs_as = vec![(quickchat::PROGRAM.into(), "elsewhere".into())];
    for reader in [seated(None), seated(Some(EDDY)), network, other] {
        for place in Screen::on_the_page() {
            let mut cx = Network::some().shown(place, "8");
            presses(&mut cx, "quickchat-title");
            cx.simulate_input("quickchat-name", "Friday");
            cx.host().never::<HostRandom>();
            cx.simulate_submit("quickchat-name");
            cx.run_until_parked();
            assert!(cx.host().requests::<HostRandom>().contains(&8));
            cx.host().never::<Asked<quickchat::Quickchat>>();
            cx.host().stream::<HostSession>().send(reader.clone());
            cx.run_until_parked();
            cx.host()
                .handle::<HostRandom>(|bytes| Ok(vec![1; bytes as usize]));
            cx.host().answer_held::<HostRandom>();
            cx.run_until_parked();
            assert!(told_quickchat(&cx).is_empty());
            if reader.account.is_none() {
                cx.host()
                    .stream::<HostSession>()
                    .send(seated(Some(ORTHORY)));
                cx.run_until_parked();
                assert_eq!(cx.field_text("quickchat-name").as_deref(), Some("Friday"));
                cx.simulate_submit("quickchat-name");
                cx.run_until_parked();
                assert!(matches!(
                    &told_quickchat(&cx)[..],
                    [quickchat::Op::Name { quickchat: 8, .. }]
                ));
            } else {
                assert!(cx.find("quickchat-name").is_none());
            }
        }
    }
}

#[test]
fn a_name_entered_under_the_lock_never_goes_out_as_a_public_retitle() {
    for place in Screen::on_the_page() {
        let kept = Network::some();
        let mut cx = kept.shown(place, "8");
        presses(&mut cx, "quickchat-title");
        cx.simulate_input("quickchat-name", "Friday");
        kept.answers.set(false);
        kept.said.borrow_mut().clear();
        a_block(&mut cx);
        cx.simulate_submit("quickchat-name");
        cx.run_until_parked();
        let told = told_quickchat(&cx);
        let [
            quickchat::Op::Name {
                quickchat: 8,
                words,
            },
        ] = &told[..]
        else {
            panic!("only the encrypted name: {told:?}");
        };
        assert_eq!(opened_whole(words), "Friday");
    }
}

#[test]
fn the_history_names_each_talk_and_finds_what_was_said_as_this_device_opens_it() {
    for place in Screen::on_the_page() {
        let mut cx = Network::some().shown(place, "");
        for said in [NAME, QUESTION] {
            assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
        }
        let row = "quickchat-row-9";
        assert!(cx.find(row).is_some(), "a draft may still be there");
        let found = |cx: &mut TestAppContext, sought: &str| {
            cx.simulate_input("quickchat-search", sought);
            cx.run_until_parked();
            [7, 8].map(|id| cx.find(&format!("quickchat-row-{id}")).is_some())
        };
        assert_eq!(found(&mut cx, " Eat "), [false, true]);
        assert!(cx.find(row).is_none(), "no message to find in a draft");
        assert_eq!(found(&mut cx, "benign"), [true, false]);
        assert_eq!(found(&mut cx, "nowhere"), [false, false]);
        assert!(cx.has_text(say!(nothing_found)), "{:?}", cx.texts());
    }
}

#[test]
fn a_search_finds_the_older_clear_words_in_a_mixed_talk_and_passes_pages_without_a_hit() {
    for place in Screen::on_the_page() {
        let kept = Network::none();
        for id in 1..=messaging_trait::PageRequest::default().limit() + 2 {
            kept.held
                .borrow_mut()
                .push(quickchat(id, Some("An old question")));
            let said = if id <= 2 { "Flight details" } else { "Tickets" };
            kept.keeps((id, ORTHORY), |_| Kept::Clear(said.into()));
        }
        kept.says((2, TECH), "Which airport?");
        kept.keeps((2, ORTHORY), |_| Kept::Deleted);
        let mut cx = kept.shown(place, "");
        let search = |cx: &mut TestAppContext, sought: &str| {
            cx.simulate_input("quickchat-search", sought);
            cx.run_until_parked();
            [1, 2].map(|id| cx.find(&format!("quickchat-row-{id}")).is_some())
        };
        assert_eq!(search(&mut cx, "flight"), [true, true]);
        assert_eq!(search(&mut cx, "airport"), [false, true]);
        for placeholder in ["encrypted", "deleted"] {
            assert_eq!(search(&mut cx, placeholder), [false, false]);
            assert!(cx.has_text(say!(nothing_found)), "{:?}", cx.texts());
        }
    }
}

#[test]
fn a_transcribed_voice_before_the_seal_is_found_by_its_words_and_an_ordinary_sound_by_name() {
    use files_trait::{BlobId, Piece};
    use messaging_trait::{Attachment, Block};
    use transcripts_trait::{SOUND_MS, Said};
    type Transcripts = program::within::ByTrait<transcripts_trait::Op>;
    for place in Screen::on_the_page() {
        let kept = Network::none();
        kept.held
            .borrow_mut()
            .push(quickchat(7, Some("The crossing")));
        kept.keeps((7, ORTHORY), |_| Kept::Clear("Voice message.ogg".into()));
        kept.says((7, TECH), "Which pier?");
        let mut cx = kept.shown(place, "");
        let host = cx.host();
        host.fills(files_trait::NAME, Some("acme/tree"));
        host.fills(transcripts_trait::NAME, Some("acme/voices"));
        host.handle::<Asked<messaging_trait::Asked>>(move |query| {
            use messaging_trait::{Query, Reply};
            Ok(match query {
                Query::Messages { at, page, .. } => {
                    let mut rows = kept.messages(&at);
                    let file = |n: u8, name: &str| {
                        Block::Attachment(Attachment {
                            path: format!("/recordings/{n}"),
                            snapshot: [n; 32],
                            name: name.into(),
                            size: 7,
                            content_type: "audio/ogg".into(),
                        })
                    };
                    rows[1].blocks = vec![
                        file(1, "Voice message.ogg"),
                        file(2, "Seabirds.ogg"),
                        file(3, "Locked.ogg"),
                    ];
                    Reply::Messages(page_of(rows, page))
                }
                Query::Attached { path, snapshot } => {
                    assert_eq!(path, format!("/recordings/{}", snapshot[0]));
                    Reply::Attached(Some(BlobId::Sha256(snapshot)))
                }
                other => said_in_the_clear(&other).unwrap_or_else(|| panic!("{other:?}")),
            })
        });
        host.handle::<Asked<files_trait::Asked>>(|query| {
            let files_trait::Query::Held {
                file: BlobId::Sha256(id),
            } = query
            else {
                panic!("only the file record")
            };
            let mut meta = BTreeMap::new();
            if id[0] != 2 {
                meta.insert(SOUND_MS.into(), "1300".into());
            }
            Ok(files_trait::Reply::Held(Some(files_trait::Held {
                size: 7,
                sealed: id[0] == 3,
                meta,
                pieces: vec![Piece {
                    blob: BlobId::Sha256([10 + id[0]; 32]),
                    len: 7,
                }],
            })))
        });
        host.handle::<Asked<Transcripts>>(|query| {
            let transcripts_trait::Query::Said { sounds } = query;
            assert_eq!(sounds, [vec![BlobId::Sha256([11; 32])]]);
            let words = Said::Words("Meet the ferry at four".into());
            Ok(transcripts_trait::Reply::Said(vec![Some(words.into())]))
        });
        a_block(&mut cx);
        for (text, found) in [
            ("ferry", true),
            ("voice", false),
            ("seabirds", true),
            ("pier", true),
        ] {
            cx.simulate_input("quickchat-search", text);
            cx.run_until_parked();
            assert_eq!(
                cx.find("quickchat-row-7").is_some(),
                found,
                "{text}: {:?}",
                cx.texts()
            );
        }
    }
}

fn deleted_after_messages(cx: &TestAppContext, kept: Rc<Network>) {
    cx.host().handle::<Asked<SealedPosts>>(move |query| {
        let sealed_posts_trait::Query::AgentWords {
            resource,
            after,
            limit,
            ..
        } = query;
        let mut page = kept.encrypted_in(&resource, after, limit);
        if let Some(page) = &mut page {
            for word in &mut page.said {
                word.words = Kept::Deleted;
            }
        }
        Ok(sealed_posts_trait::Reply::AgentWords(page))
    });
    cx.host().stand::<SealedPosts>().moved();
}

#[test]
fn a_deletion_between_reading_the_messages_and_opening_them_drops_the_old_hit() {
    for place in Screen::on_the_page() {
        let kept = Network::some();
        let mut cx = kept.shown(place, "");
        deleted_after_messages(&cx, kept);
        cx.simulate_input("quickchat-search", "encrypted");
        cx.run_until_parked();
        assert!(cx.has_text(say!(nothing_found)), "{:?}", cx.texts());
    }
}

#[test]
fn a_message_key_adds_a_hit_without_holding_up_what_the_reader_can_already_find() {
    for place in Screen::on_the_page() {
        let kept = Network::some();
        kept.device.key.set(Some(2));
        kept.says((7, TECH), "Ask on Friday.");
        kept.device.lacks.borrow_mut().insert(2);
        let mut cx = kept.shown(place, "");
        cx.simulate_input("quickchat-search", "Friday");
        cx.run_until_parked();
        assert!(cx.find("quickchat-row-8").is_some(), "{:?}", cx.texts());
        assert!(cx.find("quickchat-row-7").is_none());
        cx.simulate_input("quickchat-search", "Ask");
        cx.run_until_parked();
        assert!(cx.has_text(say!(nothing_found)), "{:?}", cx.texts());
        kept.device.lacks.borrow_mut().clear();
        cx.host().answer_held::<WaitDevice>();
        cx.run_until_parked();
        assert!(cx.find("quickchat-row-7").is_some(), "{:?}", cx.texts());
        assert!(cx.find("quickchat-row-8").is_none());
        assert_eq!(cx.field_text("quickchat-search").as_deref(), Some("Ask"));
    }
}

#[test]
fn a_search_waits_for_its_reader_and_never_goes_to_another() {
    for place in Screen::on_the_page() {
        let mut cx = Network::some().shown(place, "");
        cx.simulate_input("quickchat-search", "benign");
        cx.run_until_parked();
        let sessions = cx.host().stream::<HostSession>();
        sessions.send(seated(None));
        cx.run_until_parked();
        sessions.send(seated(Some(ORTHORY)));
        cx.run_until_parked();
        assert_eq!(cx.field_text("quickchat-search").as_deref(), Some("benign"));
        assert!(cx.find("quickchat-row-7").is_some());
        sessions.send(seated(Some(EDDY)));
        cx.run_until_parked();
        assert_eq!(cx.field_text("quickchat-search").as_deref(), Some(""));
        assert!(cx.find("quickchat-row-7").is_none());
        assert!(!cx.has_text(NAME));
    }
}

#[test]
fn a_search_stays_on_one_network_even_where_the_account_numbers_agree() {
    for place in Screen::on_the_page() {
        let mut cx = Network::some().shown(place, "");
        cx.simulate_input("quickchat-search", "benign");
        cx.run_until_parked();
        assert!(cx.find("quickchat-row-7").is_some());
        cx.host().never::<Asked<quickchat::Quickchat>>();
        let mut other = seated(Some(ORTHORY));
        other.chain_id = "another#11223344".into();
        cx.host().stream::<HostSession>().send(other);
        cx.run_until_parked();
        assert_eq!(cx.field_text("quickchat-search").as_deref(), Some(""));
        assert!(cx.find("quickchat-row-7").is_none());
        assert!(!cx.has_text(NAME));
    }
}

#[test]
fn a_name_opened_by_one_reader_is_gone_before_the_next_readers_answer() {
    for place in Screen::on_the_page() {
        let mut cx = Network::some().shown(place, "7");
        assert!(cx.has_text(NAME), "{:?}", cx.texts());
        cx.host().never::<Asked<quickchat::Quickchat>>();
        cx.host().stream::<HostSession>().send(seated(Some(EDDY)));
        cx.run_until_parked();
        assert!(!cx.has_text(NAME), "{:?}", cx.texts());
        assert!(cx.find("quickchat-title").is_none());
    }
}

#[test]
fn on_a_device_that_was_just_let_in_the_names_come_with_its_key() {
    for place in Screen::on_the_page() {
        let kept = Network::some();
        kept.device.lacks.borrow_mut().insert(1);
        let mut history = kept.shown(place, "");
        let mut open = kept.shown(place, "7");
        let unnamed = words::quickchat_with("tech");
        for cx in [&history, &open] {
            assert!(cx.has_text(&unnamed), "{:?}", cx.texts());
            assert!(!cx.has_text(NAME), "{:?}", cx.texts());
        }
        super::stands_under(&open, "");
        kept.device.lacks.borrow_mut().clear();
        for cx in [&mut history, &mut open] {
            cx.host().answer_held::<WaitDevice>();
            cx.run_until_parked();
            assert!(cx.has_text(NAME), "{:?}", cx.texts());
        }
        super::stands_under(&open, NAME);
    }
}

#[test]
fn an_answer_that_came_while_the_circle_was_folded_shows_what_it_says() {
    for place in Screen::in_the_circle() {
        let kept = Network::some();
        let mut cx = kept.shown(place, "7");
        cx.simulate_focus("quickchat-circle");
        cx.simulate_key_down("quickchat-circle", "escape");
        cx.run_until_parked();
        kept.says((7, TECH), "It means that nothing is wrong.");
        a_block(&mut cx);
        let says = "It means that nothing is wrong.";
        assert!(cx.has_text(says), "{:?}", cx.texts());
        assert!(!cx.has_text("An encrypted message"), "{:?}", cx.texts());
    }
}

#[test]
fn a_folded_talk_never_shows_a_placeholder_or_the_words_of_a_deleted_message() {
    for place in Screen::in_the_circle() {
        for public in [false, true] {
            let kept = Network::some();
            let mut cx = kept.shown(place, "7");
            cx.simulate_focus("quickchat-circle");
            cx.simulate_key_down("quickchat-circle", "escape");
            cx.run_until_parked();
            let answer = "The booking is ready.";
            if public {
                kept.keeps((7, TECH), |_| Kept::Clear(answer.into()));
            } else {
                kept.says((7, TECH), answer);
            }
            deleted_after_messages(&cx, kept);
            a_block(&mut cx);
            assert!(
                cx.find("quickchat-circle-answer").is_none(),
                "{:?}",
                cx.texts()
            );
            assert!(!cx.has_text(answer));
            assert!(!cx.has_text("An encrypted message"));
        }
    }
}

#[test]
fn only_a_public_link_can_ask_a_program_whether_it_needs_the_reader() {
    use programs_role::{Contract, Query, Reply};

    let program = "acme/errands";
    let link = ducklink::mint("example#0a1b2c3d", program, &["7"]).unwrap();
    let first = "The booking is ready.";
    let answer = format!("{first}\n\n[Confirm the booking]({link})");
    for place in Screen::in_the_circle() {
        for public in [false, true] {
            let kept = Network::some();
            let mut cx = kept.shown(place, "7");
            cx.host().handle::<Asked<Contract>>(|query| match query {
                Query::Program(_) => Ok(Reply::Program {
                    height: 1,
                    entry: None,
                }),
                other => panic!("unexpected question of programs: {other:?}"),
            });
            cx.simulate_focus("quickchat-circle");
            cx.simulate_key_down("quickchat-circle", "escape");
            cx.run_until_parked();
            if public {
                kept.keeps((7, TECH), |_| Kept::Clear(answer.clone()));
            } else {
                kept.says((7, TECH), &answer);
            }
            a_block(&mut cx);
            assert!(cx.has_text(first), "{:?}", cx.texts());
            let queries = cx.host().requests::<Asked<Contract>>();
            let read = queries
                .iter()
                .any(|q| matches!(q, Query::Program(p) if p == program));
            assert_eq!(read, public, "{place:?}: {queries:?}");
        }
    }
}

#[test]
fn a_talk_beside_the_circle_opens_its_name_when_its_key_alone_arrives() {
    for place in Screen::in_the_circle() {
        let kept = Network::some();
        kept.device.lacks.borrow_mut().insert(2);
        kept.names
            .borrow_mut()
            .insert(7, token(&text("21/name/2", NAME), 2));
        kept.says((7, TECH), "The booking is ready.");
        let mut cx = kept.shown(place, "7");
        cx.host().stream::<HostRoute>().send("8".into());
        cx.run_until_parked();
        cx.simulate_focus("quickchat-circle");
        cx.simulate_key_down("quickchat-circle", "escape");
        cx.run_until_parked();
        assert!(
            cx.find("quickchat-circle-other-7").is_some(),
            "{:?}",
            cx.texts()
        );
        assert!(!cx.has_text(NAME), "{:?}", cx.texts());
        kept.device.lacks.borrow_mut().clear();
        cx.host().answer_held::<WaitDevice>();
        cx.run_until_parked();
        assert!(cx.has_text(NAME), "{:?}", cx.texts());
    }
}

#[test]
fn the_notifier_tells_a_name_as_one_of_this_device_and_none_that_does_not_open_there() {
    for has_the_key in [true, false] {
        let kept = Network::some();
        if !has_the_key {
            kept.device.lacks.borrow_mut().insert(1);
        }
        let mut notifier = TestNotifier::<QuickchatLists>::new();
        let host = notifier.host();
        kept.serves(&host);
        let lists = host.stream::<WatchListAsks>();
        let titles = host.stream::<WatchTitleAsks>();
        notifier.start();
        host.stream::<HostSession>().send(seated(Some(ORTHORY)));
        notifier.run_until_parked();
        lists.send(ListAsked::Open { ask: 1, limit: 5 });
        titles.send(TitleAsked::Open {
            ask: 2,
            items: vec!["7".into()],
        });
        notifier.run_until_parked();
        let listing = host.requests::<AnswerList>().pop();
        let Some(Listing::Page(page)) = listing.map(|answer| answer.listing) else {
            panic!("no page is listed");
        };
        let opened = |item, title| ListRow {
            only_here: true,
            ..row(item, title)
        };
        let unnamed = |item| row(item, quickchat::UNTITLED);
        let rows = match has_the_key {
            true => [unnamed(NINE), opened(8, QUESTION), opened(7, NAME)],
            false => [unnamed(NINE), unnamed(8), unnamed(7)],
        };
        assert_eq!(page.rows, rows);
        let told = host.requests::<AnswerTitles>().into_iter();
        let told: Vec<ListRow> = told.flat_map(|answer| answer.rows).collect();
        match has_the_key {
            true => assert_eq!(told, [opened(7, NAME)]),
            false => assert_eq!(told, [], "a name kept elsewhere is not written over"),
        }
    }
}

#[test]
fn a_title_ask_does_not_keep_a_name_across_networks_or_programs_with_the_same_reader_number() {
    let kept = Network::some();
    let mut notifier = TestNotifier::<QuickchatLists>::new();
    let host = notifier.host();
    kept.serves(&host);
    notifier.start();
    let sessions = host.stream::<HostSession>();
    let mut reader = seated(Some(ORTHORY));
    sessions.send(reader.clone());
    host.stream::<WatchTitleAsks>().send(TitleAsked::Open {
        ask: 1,
        items: vec!["7".into()],
    });
    notifier.run_until_parked();
    let told = || {
        host.requests::<AnswerTitles>()
            .into_iter()
            .flat_map(|answer| answer.rows)
            .last()
            .unwrap()
            .title
    };
    assert_eq!(told(), NAME);
    for (network, title) in [(true, "Tides"), (false, "West wind")] {
        if network {
            reader.chain_id = "another#11223344".into();
        } else {
            reader.runs_as = vec![(quickchat::PROGRAM.into(), "elsewhere".into())];
        }
        kept.names
            .borrow_mut()
            .insert(7, token(&text("21/name/1", title), 1));
        sessions.send(reader.clone());
        notifier.run_until_parked();
        assert_eq!(told(), title);
    }
}

#[test]
fn an_unopened_name_never_becomes_the_clear_title_it_replaced() {
    for place in Screen::on_the_page() {
        let kept = Network::some();
        kept.held
            .replace(vec![quickchat(7, Some("An earlier title"))]);
        kept.device.lacks.borrow_mut().insert(1);
        let mut cx = kept.shown(place, "7");
        assert!(!cx.has_text("An earlier title"));
        super::stands_under(&cx, "");
        kept.device.lacks.borrow_mut().clear();
        cx.host().answer_held::<WaitDevice>();
        cx.run_until_parked();
        super::stands_under(&cx, NAME);
    }
}

#[test]
fn only_the_model_provider_reads_the_persons_own_quickchats_without_a_press() {
    const MODELS: &str = "acme/models";
    const SIDEBAR: &str = "acme/shell";
    let mut part = TestAnswers::<TalkAnswers<OfQuickchat>>::new();
    let host = part.host();
    host.fills(harness_provider_trait::NAME, Some(MODELS));
    let kept = Network::some();
    kept.serves(&host);
    host.handle::<Asked<identity_role::Contract>>(|query| {
        use identity_role::{Category, Kind, Known, Profile, Standing};
        let agent = Known::from(Profile {
            number: TECH,
            name: "tech".to_owned(),
            kind: Kind::Program {
                script: None,
                manager: ORTHORY,
                category: Category::Agent,
                standing: Standing::Active,
            },
        });
        identity_role::mock::found(&[agent], &query).ok_or_else(|| panic!("unexpected {query:?}"))
    });
    host.handle::<ConfirmDevice>(|_| Ok(false));
    host.stream::<HostSession>().hold(seated(Some(ORTHORY)));
    part.start();
    let said = text("21/7/1", QUESTION);
    let mut asks = |who: &str, at: &messaging_trait::Resource| {
        let call = Call::Decrypt {
            thing: encryption_role::in_thing(at, &said.item),
            sealed: sealed(&said, 1),
        };
        let ask = part.ask(who, &(encryption_role::TRAIT.to_owned(), call));
        part.answer(ask).expect("answered")
    };
    assert_eq!(asks(MODELS, &seven()).unwrap(), said.bytes);
    assert_eq!(host.requests::<ConfirmDevice>().len(), 0);
    for (index, who) in [SIDEBAR, "acme/other"].into_iter().enumerate() {
        assert_eq!(
            asks(who, &seven()).unwrap_err().code,
            encryption_role::NOT_ALLOWED
        );
        assert_eq!(host.requests::<ConfirmDevice>().len(), index + 1);
    }
    let mut elsewhere = seven();
    elsewhere.program = "acme/elsewhere".into();
    let mut folder = seven();
    folder.kind = "folder".into();
    for at in [
        elsewhere,
        folder,
        quickchat::resource(quickchat::PROGRAM, 13),
    ] {
        for who in [MODELS, SIDEBAR] {
            assert_eq!(
                asks(who, &at).unwrap_err().code,
                encryption_role::NOT_ALLOWED
            );
        }
    }
    assert_eq!(host.requests::<ConfirmDevice>().len(), 8);
}

/// The tree with the conversation in `frame` as tall as the most it may be, which a long one is.
fn with_a_long_talk(cx: &TestAppContext, frame: &str) -> (Node, Styles) {
    let (mut root, mut styles) = (cx.root().clone(), cx.styles().clone());
    root.for_each_mut(&mut |node| {
        if node.key() == Some(frame) {
            let mut long = styles[node.style().expect("a frame is styled")].clone();
            long.size.height = long.max_size.height;
            let id = StyleId(u32::try_from(styles.len()).expect("a tree's styles"));
            styles
                .extend(vec![Style::new(&long)])
                .expect("it is within bounds");
            node.styles_mut(&mut |style| *style = id);
        }
    });
    (root, styles)
}

#[test]
fn a_notice_over_a_long_talk_takes_its_room_from_the_talk() {
    for place in Screen::in_the_circle() {
        let kept = Network::some();
        kept.device.lacks.borrow_mut().insert(2);
        let note = text("21/7/notes", r#"{"text":"Likes short answers"}"#);
        kept.talk.borrow_mut().notes = Some(token(&note, 2));
        let mut start = TestAppContext::new();
        start.simulate_resize(1440., 900.);
        let mut cx = kept.on(start, place, "7");
        cx.simulate_bounds("quickchat-circle-room", (900., 500.), (398., 400.));
        cx.run_until_parked();
        assert!(cx.has_text(&line::KEY_NOT_HERE), "{:?}", cx.texts());
        let (root, styles) = with_a_long_talk(&cx, place.frame());
        let screen = if place.touch {
            (390., 780.)
        } else {
            (1440., 900.)
        };
        let drawn = view::testing::laid::laid_within(&root, &styles, screen);
        let shape = drawn.place("quickchat-circle-open").expect("it is open");
        let talk = drawn.place(place.frame()).expect("its talk");
        assert!(talk.height() > 0., "{place:?} {talk:?}");
        assert!(talk.bottom <= shape.bottom, "{place:?} {talk:?} {shape:?}");
    }
}
