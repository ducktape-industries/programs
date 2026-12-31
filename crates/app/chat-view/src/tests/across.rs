//! A direct room with a person of another network: what stands over it while it cannot be sealed, and
//! a message that waits there, asks once for their keys and never goes out plain; and a direct room
//! here, which goes by the same answer of chat's.
use std::cell::{Cell, RefCell};

use ::chat::SealsAcross;
use abi::Refusal;
use chat_sealed::{Direct, Ended};
use conversation::frame::{
    self as talk, ACCESSORIES, ACCESSORY_ACT, Accessories, AccessoriesAsk, AccessoryAct, FilesHere,
    POST, Piece, PostAsk, Posted, Slot,
};
use conversations::{Across, KeysAsked, SealedFile};
use conversations_sealed::{Afar, PeerKeys};
use mls_view::mls_keys::{self, Call};
use view::methods::KeyMls;

use super::frame::{answered, asked, given, told};
use super::*;
use crate::frame::Waits;
use crate::sealing::{Entering, Read};
use crate::words;

const ROOM: &str = "dm-7-3@5";
const WITH_AN_AGENTS_FACE: &str = "dm-7-8";
const WITH_A_PERSONS_FACE: &str = "dm-7-10";
const BO: u64 = identity::FOREIGN + 1;
const KEPT: &str = "waiting/7/m1";

struct Network {
    crossing: Cell<SealsAcross>,
    keys: RefCell<Option<KeysAsked>>,
    a_person: Cell<bool>,
    is_sealed_there: Cell<bool>,
    enters: Cell<bool>,
}

impl Network {
    fn new() -> Rc<Network> {
        Rc::new(Network {
            crossing: Cell::new(SealsAcross::Untold),
            keys: RefCell::new(Some(KeysAsked::Untaken)),
            a_person: Cell::new(true),
            is_sealed_there: Cell::new(false),
            enters: Cell::new(false),
        })
    }

    /// The room before anything was sealed in it, and once the other network alone keeps a group of it.
    fn unsealed_and_sealed_there() -> [Rc<Network>; 2] {
        [false, true].map(|is_sealed_there| {
            let network = Network::new();
            network.is_sealed_there.set(is_sealed_there);
            network
        })
    }

    fn answer(&self, query: Asked) -> Answer {
        match query {
            Asked::Chat(Query::Rooms { .. }) => Answer::Rooms(page(vec![
                channel("general", "General", 3),
                channel(ROOM, "Bo", 0),
                channel(WITH_AN_AGENTS_FACE, "dm", 0),
                channel(WITH_A_PERSONS_FACE, "dm", 0),
                review_room(),
            ])),
            Asked::Chat(Query::SealedOnly { .. }) => {
                Answer::Chat(Reply::SealedOnly(self.a_person.get()))
            }
            Asked::Chat(Query::SealsAcross { .. }) => {
                Answer::Chat(Reply::SealsAcross(Some(self.crossing.get().into())))
            }
            Asked::Sealed(conversations::Query::Across { .. }) => {
                let across = Across {
                    ours: 7,
                    theirs: BO,
                    link: 5,
                    account: 3,
                    network: "tls".into(),
                    next_group: vec![1],
                    asked: self.keys.borrow().clone(),
                    refused: false,
                };
                Answer::Sealed(conversations::Reply::Across(Some(across.into())))
            }
            Asked::Talk(messaging_trait::Query::Message { .. }) => {
                Answer::Talk(messaging_trait::Reply::Message(None))
            }
            Asked::Sealed(conversations::Query::GroupThere { .. }) => {
                let group = conversations::Group {
                    group_id: vec![1],
                    epoch: 0,
                    leaves: Vec::new(),
                    behind: false,
                    seated: Vec::new(),
                };
                let there = self.is_sealed_there.get().then_some(group);
                Answer::Sealed(conversations::Reply::Group(there))
            }
            Asked::Sealed(conversations::Query::MlsSealed { .. }) => {
                Answer::Sealed(conversations::Reply::MlsSealed(Vec::new()))
            }
            Asked::Sealed(conversations::Query::LeafKeys { accounts, .. }) => {
                Answer::Sealed(conversations::Reply::LeafKeys(vec![None; accounts.len()]))
            }
            query => chat_reply(query),
        }
    }

    fn opened(self: &Rc<Self>) -> (TestAppContext, Entity<Chat>) {
        self.opened_at(ROOM)
    }

    fn opened_at(self: &Rc<Self>, room: &str) -> (TestAppContext, Entity<Chat>) {
        let (mut cx, view) = self.launched(|_| {});
        cx.update(&view, |chat, _, cx| {
            chat.seals.device = Entering::Within;
            chat.open(room.into(), cx);
        });
        cx.run_until_parked();
        (cx, view)
    }

    fn launched(
        self: &Rc<Self>,
        prepare: impl FnOnce(&mut TestAppContext),
    ) -> (TestAppContext, Entity<Chat>) {
        self.enters.set(false);
        let opened = opened_with(|cx| {
            prepare(cx);
            let bo = account(chat::Profile {
                kind: chat::Kind::Foreign {
                    link: 5,
                    account: 3,
                },
                ..person(BO, "Bo")
            });
            let accounts: Vec<identity::Account> = roster().into_iter().chain([bo]).collect();
            cx.host().handle::<Ask<Identity>>(move |query| match query {
                identity::Query::OfForeign { .. } => Ok(identity::Reply::Number(Some(BO))),
                query => known(&accounts, query),
            });
            let network = self.clone();
            answer_both(&cx.host(), move |query| Ok(network.answer(query)));
            let network = self.clone();
            cx.host()
                .handle::<Submit<::conversations::Conversations>>(move |op| {
                    if matches!(op, conversations::Op::AskKeys { .. }) {
                        network.keys.replace(Some(KeysAsked::Open));
                    }
                    Ok(view::testing::applied(Vec::new()))
                });
            let network = self.clone();
            cx.host()
                .handle::<KeyMls>(move |ask| match mls_keys::read(&ask.call)? {
                    call if network.enters.get() => in_no_group(call),
                    _ => Err(refused_key()),
                });
        });
        self.enters.set(true);
        opened
    }

    fn tells(&self, cx: &mut TestAppContext, crossing: SealsAcross) {
        self.crossing.set(crossing);
        cx.host().stand::<::chat::Chat>().moved();
        cx.host().stand::<messaging_trait::Asked>().moved();
        cx.host().stand::<::conversations::Conversations>().moved();
        cx.run_until_parked();
    }

    fn seats(&self, cx: &mut TestAppContext, session: Session) {
        self.enters.set(false);
        cx.host().stream::<HostSession>().send(session);
        cx.run_until_parked();
        self.enters.set(true);
    }
}

fn refused_key() -> view::host::Error {
    view::host::Error::new("wrong_state", "no other call")
}

/// What the member of a device answers that has a key and stands in no group.
fn in_no_group(call: Call) -> Result<Vec<u8>, view::host::Error> {
    let answer = match call {
        Call::SignatureKey {} => borsh::to_vec(&[9u8; 32]),
        Call::Leaf { .. } => borsh::to_vec(&None::<u32>),
        Call::Epoch { .. } => borsh::to_vec(&None::<u64>),
        Call::Cursor { .. } => borsh::to_vec(&0u64),
        Call::NameGroup { .. } | Call::Forget { .. } => borsh::to_vec(&()),
        _ => return Err(refused_key()),
    };
    Ok(answer.unwrap())
}

fn afar(keys: PeerKeys) -> Afar {
    Afar {
        network: "tls".into(),
        keys,
    }
}

fn post(blocks: Vec<Block>) -> PostAsk {
    PostAsk {
        at: crate::place::in_thread(ROOM, None),
        message_id: "m1".into(),
        blocks,
        in_timeline: false,
        files: Default::default(),
    }
}

fn hello() -> PostAsk {
    post(vec![Block::paragraph("hello")])
}

fn hello_in(room: &str) -> PostAsk {
    PostAsk {
        at: crate::place::in_thread(room, None),
        ..hello()
    }
}

fn asks_for_keys(op: &conversations::Op) -> bool {
    matches!(op, conversations::Op::AskKeys { .. })
}

fn waits(cx: &mut TestAppContext, view: &Entity<Chat>, ask: u64) {
    cx.update(view, |chat, _, _| {
        let waits = Waits {
            asks: vec![ask],
            post: hello(),
            awaits: Some(chat_sealed::Awaits::TheirDevice),
            is_pressed: false,
        };
        let line = chat.frames.posts.entry(ROOM.into()).or_default();
        line.posts.push_back(waits);
    });
}

fn waiting_line(why: &str) -> Vec<Piece> {
    let said = [why, words::DONT_SEND.said()];
    said.map(|said| Piece::Text(said.into())).into()
}

fn said_under_it(cx: &mut TestAppContext, ask: u64) -> Vec<Vec<Piece>> {
    let body = talk::encode(&AccessoriesAsk {
        at: crate::place::in_thread(ROOM, None),
        batch: ask,
        slots: vec![Slot::Under],
        messages: vec!["m1".into()],
    });
    let answer = asked(cx, ask, ACCESSORIES, body).expect("chat answers the accessories");
    let accessories = talk::decode::<Accessories>(&answer).expect("the accessories decode");
    (accessories.items.into_iter())
        .map(|item| item.pieces)
        .collect()
}

fn posted(cx: &TestAppContext, ask: u64) -> Option<Posted> {
    let answer = answered(cx, ask)?;
    talk::decode::<Posted>(&answer)
}

fn sent(cx: &TestAppContext, is_one: impl Fn(&conversations::Op) -> bool) -> usize {
    let sent = cx
        .host()
        .requests::<Submit<::conversations::Conversations>>();
    sent.iter().filter(|op| is_one(op)).count()
}

fn is_plain(op: &conversations::Op) -> bool {
    matches!(op, conversations::Op::Post { .. })
}

#[test]
fn the_room_says_over_it_what_sealing_waits_for_on_the_other_network() {
    let network = Network::new();
    let (mut cx, _view) = network.opened();
    let blocked = || KeysAsked::Refused(Refusal::new("unauthorized", "Bo takes nothing from you"));
    let untaken = || Some(KeysAsked::Untaken);
    let told = [
        (SealsAcross::Untold, untaken(), PeerKeys::Untaken),
        (SealsAcross::Untold, Some(KeysAsked::Open), PeerKeys::Asked),
        (SealsAcross::Untold, None, PeerKeys::Unasked),
        (SealsAcross::Closed, untaken(), PeerKeys::Closed),
        (SealsAcross::Ready, untaken(), PeerKeys::Unasked),
        (
            SealsAcross::Ready,
            Some(blocked()),
            PeerKeys::Refused("Bo takes nothing from you".into()),
        ),
    ];
    for (crossing, asked, keys) in told {
        network.keys.replace(asked);
        network.tells(&mut cx, crossing);
        match words::sealing_with(&afar(keys)) {
            Some(line) => assert!(cx.has_text(&line), "{line}: {:?}", cx.texts()),
            None => assert!(cx.find("chat-room-seal").is_none(), "{:?}", cx.texts()),
        }
    }
}

#[test]
fn a_message_that_waits_asks_for_their_keys_once_and_says_under_it_what_it_waits_for() {
    for network in Network::unsealed_and_sealed_there() {
        let (mut cx, view) = network.opened();
        view.read(|chat| assert_eq!(chat.sealed(ROOM), network.is_sealed_there.get()));
        cx.update(&view, |chat, _, cx| {
            chat.send_post(vec![40], hello(), false, cx);
        });
        cx.run_until_parked();
        let untaken = words::waits_for(&afar(PeerKeys::Untaken));
        assert_eq!(said_under_it(&mut cx, 41), [waiting_line(&untaken)]);
        assert_eq!(sent(&cx, asks_for_keys), 0, "that network refused it once");

        network.tells(&mut cx, SealsAcross::Ready);
        let asked_for = words::waits_for(&afar(PeerKeys::Asked));
        assert_eq!(said_under_it(&mut cx, 42), [waiting_line(&asked_for)]);
        assert_eq!(sent(&cx, asks_for_keys), 1);
        assert_eq!(posted(&cx, 40), None, "it waits yet");

        network.tells(&mut cx, SealsAcross::Closed);
        let closed = Posted::Refused(words::link_closed("tls"));
        assert_eq!(posted(&cx, 40), Some(closed));
        assert!(said_under_it(&mut cx, 43).is_empty());
        assert_eq!(sent(&cx, is_plain), 0);
    }
}

#[test]
fn a_message_asks_for_their_keys_whatever_is_known_of_the_other_network() {
    for network in Network::unsealed_and_sealed_there() {
        network.keys.replace(None);
        let (mut cx, view) = network.opened();
        cx.update(&view, |chat, _, cx| {
            chat.send_post(vec![40], hello(), false, cx);
        });
        cx.run_until_parked();
        assert_eq!(sent(&cx, asks_for_keys), 1);
        assert_eq!(posted(&cx, 40), None, "it waits for the answer");

        let why = "account 3 takes nothing from you";
        let refused = KeysAsked::Refused(Refusal::new("unauthorized", why));
        network.keys.replace(Some(refused));
        network.tells(&mut cx, SealsAcross::Ready);
        let refused = Posted::Refused(words::keys_refused("tls", why));
        assert_eq!(posted(&cx, 40), Some(refused));
        assert_eq!(sent(&cx, asks_for_keys), 1, "not asked again by itself");
    }
}

#[test]
fn a_message_that_waits_says_why_in_the_language_read_now() {
    let network = Network::new();
    let (mut cx, view) = network.opened();
    waits(&mut cx, &view, 40);
    let given = |chat: &Chat| chat.room.as_ref().map(|room| room.accessories);
    let before = view.read(given);
    super::korean::read_in(&mut cx, "ko-KR");
    assert!(
        view.read(given) > before,
        "the room asks what stands under it again"
    );
    let lines = said_under_it(&mut cx, 41);
    let stop = Piece::Text("보내지 않기".into());
    assert!(lines.iter().any(|line| line.contains(&stop)), "{lines:?}");
    assert_eq!(lines, [waiting_line(&words::PEER_CANT_SEAL)]);
}

#[test]
fn a_message_that_waits_is_stopped_by_its_line_and_never_goes() {
    let network = Network::new();
    let (mut cx, view) = network.opened();
    waits(&mut cx, &view, 40);
    let shown = 41;
    let line = said_under_it(&mut cx, shown);
    assert_eq!(line, [waiting_line(&words::PEER_CANT_SEAL)]);
    let press = talk::encode(&AccessoryAct {
        at: crate::place::in_thread(ROOM, None),
        batch: shown,
        message: "m1".into(),
        action: crate::frame::STOP.into(),
    });
    told(&mut cx, ACCESSORY_ACT, press);
    let stopped = Posted::Refused(words::STOPPED.into());
    assert_eq!(posted(&cx, 40), Some(stopped));
    assert!(said_under_it(&mut cx, 42).is_empty());
    network.tells(&mut cx, SealsAcross::Ready);
    assert_eq!(sent(&cx, asks_for_keys), 0);
}

#[test]
fn a_message_that_comes_to_wait_after_its_room_was_left_is_followed_all_the_same() {
    let network = Network::new();
    let (mut cx, view) = network.opened();
    cx.update(&view, |chat, _, cx| {
        chat.send_post(vec![40], hello(), false, cx);
        chat.open("general".into(), cx);
    });
    cx.run_until_parked();
    assert_eq!(posted(&cx, 40), None, "it waits");
    network.tells(&mut cx, SealsAcross::Ready);
    assert_eq!(sent(&cx, asks_for_keys), 1);
}

#[test]
fn a_message_left_waiting_as_the_app_closed_goes_on_whichever_room_is_open() {
    let network = Network::new();
    let (mut cx, view) = network.opened();
    waits(&mut cx, &view, 40);
    cx.update(&view, |chat, _, cx| chat.keep_waiting(hello(), cx));
    cx.run_until_parked();
    let kept = cx.host().kept::<Vec<u8>>(KEPT).expect("a record of it");
    assert!(!String::from_utf8_lossy(&kept).contains("hello"));

    let closed = cx.host();
    let (mut cx, view) = network.launched(|cx| cx.host().share_store(&closed));
    network.tells(&mut cx, SealsAcross::Ready);
    assert_eq!(sent(&cx, asks_for_keys), 0, "this device is not in yet");
    cx.update(&view, |chat, _, cx| {
        chat.device_kept(7, Ok(Ended::Within), cx)
    });
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.room.as_ref().unwrap().id, "general"));
    assert_eq!(sent(&cx, asks_for_keys), 1);
    assert!(cx.host().kept::<Vec<u8>>(KEPT).is_some(), "it waits yet");

    network.tells(&mut cx, SealsAcross::Closed);
    assert!(cx.host().kept::<Vec<u8>>(KEPT).is_none());
    assert_eq!(sent(&cx, is_plain), 0);
}

#[test]
fn a_message_that_waits_goes_as_its_writer_alone() {
    let network = Network::new();
    let (mut cx, view) = network.opened();
    waits(&mut cx, &view, 40);
    cx.update(&view, |chat, _, cx| chat.keep_waiting(hello(), cx));
    cx.run_until_parked();
    let somebody_else = Session {
        signer: "0a0b".into(),
        account: Some(10),
        ..session()
    };
    network.seats(&mut cx, somebody_else);
    view.read(|chat| assert!(chat.frames.posts.is_empty()));
    network.tells(&mut cx, SealsAcross::Ready);
    cx.update(&view, |chat, _, cx| {
        chat.device_kept(10, Ok(Ended::Within), cx)
    });
    cx.run_until_parked();
    assert_eq!(sent(&cx, asks_for_keys), 0);
    assert!(cx.host().kept::<Vec<u8>>(KEPT).is_some(), "it is kept");

    network.seats(&mut cx, session());
    cx.update(&view, |chat, _, cx| {
        chat.device_kept(7, Ok(Ended::Within), cx)
    });
    cx.run_until_parked();
    assert_eq!(sent(&cx, asks_for_keys), 1, "its writer is back");
}

#[test]
fn a_message_handed_again_as_it_waits_is_answered_with_the_one_it_joins() {
    let network = Network::new();
    let (mut cx, view) = network.opened();
    waits(&mut cx, &view, 40);
    assert_eq!(asked(&mut cx, 41, POST, talk::encode(&hello())), None);
    network.tells(&mut cx, SealsAcross::Closed);
    let closed = Posted::Refused(words::link_closed("tls"));
    assert_eq!(posted(&cx, 40), Some(closed.clone()));
    assert_eq!(posted(&cx, 41), Some(closed));
}

#[test]
fn a_message_that_waited_to_be_sealed_is_not_sent_plain_to_what_turned_out_an_agent() {
    let network = Network::new();
    let (mut cx, view) = network.opened();
    waits(&mut cx, &view, 40);
    network.a_person.set(false);
    network.tells(&mut cx, SealsAcross::Ready);
    let refused = Posted::Refused(words::NEVER_SEALED.into());
    assert_eq!(posted(&cx, 40), Some(refused));

    let again = talk::encode(&hello());
    let answer = asked(&mut cx, 41, POST, again).expect("answered");
    assert_eq!(talk::decode::<Posted>(&answer), Some(Posted::Yours));
}

#[test]
fn a_direct_room_here_goes_by_what_chat_answers_and_not_by_the_other_ones_face() {
    let network = Network::new();
    let (mut cx, view) = network.opened_at(WITH_AN_AGENTS_FACE);
    assert!(cx.find("chat-room-seal").is_none(), "{:?}", cx.texts());
    cx.update(&view, |chat, _, cx| {
        chat.send_post(vec![40], hello_in(WITH_AN_AGENTS_FACE), false, cx);
    });
    cx.run_until_parked();
    assert_eq!(posted(&cx, 40), None, "it waits");

    network.a_person.set(false);
    let (mut cx, _view) = network.opened_at(WITH_A_PERSONS_FACE);
    assert!(cx.has_text(&words::NOT_ENCRYPTED), "{:?}", cx.texts());
    let post = talk::encode(&hello_in(WITH_A_PERSONS_FACE));
    let answer = asked(&mut cx, 41, POST, post).expect("answered");
    assert_eq!(talk::decode::<Posted>(&answer), Some(Posted::Yours));
}

#[test]
fn a_direct_room_is_sealed_for_a_post_and_opening_it_sends_nothing() {
    let network = Network::new();
    let (mut cx, view) = network.opened_at(WITH_AN_AGENTS_FACE);
    let can_be_sealed = |chat: &mut Chat, cx: &mut Context<Chat>| {
        let read = Read::Open {
            sealable: true,
            peer_live: true,
            direct: Some(Direct {
                sealed_only: true,
                afar: None,
            }),
        };
        chat.seal_read(WITH_AN_AGENTS_FACE.into(), Ok(read), cx);
    };
    cx.update(&view, |chat, _, cx| can_be_sealed(chat, cx));
    cx.run_until_parked();
    view.read(|chat| assert_eq!(chat.notice, "", "nothing was sent to be refused"));

    cx.update(&view, |chat, _, cx| {
        chat.send_post(vec![40], hello_in(WITH_AN_AGENTS_FACE), false, cx);
    });
    cx.run_until_parked();
    let is_going = |chat: &Chat| chat.frames.posts[WITH_AN_AGENTS_FACE].is_going;
    view.read(|chat| assert!(!is_going(chat), "it waits"));
    cx.update(&view, |chat, _, cx| {
        can_be_sealed(chat, cx);
        assert!(is_going(chat), "it goes");
    });
}

#[test]
fn what_opens_a_file_never_goes_where_everyone_reads_it() {
    let network = Network::new();
    network.a_person.set(false);
    let (mut cx, _view) = network.opened_at(WITH_A_PERSONS_FACE);
    let file = SealedFile {
        key: [9; 32],
        chunks: vec![[1; 32]],
        meta: Default::default(),
    };
    let post = PostAsk {
        files: abi::open::Later(vec![file.into()]),
        ..hello_in(WITH_A_PERSONS_FACE)
    };
    let answer = asked(&mut cx, 41, POST, talk::encode(&post)).expect("answered");
    let refused = Posted::Refused(words::NEVER_SEALED.into());
    assert_eq!(talk::decode::<Posted>(&answer), Some(refused));
    assert_eq!(sent(&cx, is_plain), 0);
}

#[test]
fn a_file_goes_to_a_person_here_and_is_refused_to_one_of_another_network() {
    let network = Network::new();
    let (cx, _view) = network.opened();
    let refused = FilesHere::Refused(words::NO_FILES_ACROSS.into());
    assert_eq!(given(&cx).files, refused);
    let (cx, _view) = network.opened_at(WITH_AN_AGENTS_FACE);
    assert_eq!(given(&cx).files, FilesHere::Sent);
}
