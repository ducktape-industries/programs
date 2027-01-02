//! A sealed conversation as its people see it: words and never the network's own line for a sealed
//! message, a lock by what the reader just sent, and what the network holds of a message.
use super::seals::{Embedder, TO_ADA, ada_answers_sealed, left_and_reopened, takes_posts};
use super::*;
use conversations::frame::{Given, POST, Posted, SEALED_OPEN, SealedOpen, SealedOpened};
use conversations_sealed::frame::{NEXT_POST, NextPost};
use view::methods::refusal::UNHEARD;
use view::methods::{ClipboardWrite, FrameAsk, Framing, FramingGiven};

use crate::attach::handed_in::NEXT_TEXT;

const SAID: &str = "the offer is 40";
const HASH_OF_THE_BYTES: &str =
    "bfca652f 5e96a3de 2157627a 800b350e 7798ded3 67fb74a7 eb52ef0a a35d9cfb";

pub(super) fn sealed(seq: u64, author: u64) -> MsgRow {
    row(seq, author, conversations::SEALED)
}

pub(super) fn sealed_talk() -> Talk {
    let talk = Talk::new();
    talk.sealing.borrow_mut().push(at().resource);
    *talk.rows.borrow_mut() = vec![sealed(1, 7), sealed(2, 8)];
    talk
}

fn the_dm() -> Address {
    Address::of(chat::room("dm"))
}

fn dm_talk(rows: Vec<MsgRow>) -> Talk {
    let talk = Talk::new();
    talk.sealing.borrow_mut().push(the_dm().resource);
    *talk.rows.borrow_mut() = rows.into_iter().map(in_the_dm).collect();
    talk
}

fn in_the_dm(row: MsgRow) -> MsgRow {
    MsgRow {
        root_key: the_dm().root_key(),
        ..row
    }
}

fn dm_opens(cx: &mut TestAppContext, at: Option<u64>) {
    let route = conversations::link::path(&the_dm(), at).join("/");
    cx.host().stream::<HostRoute>().send(route);
    cx.run_until_parked();
}

fn saying(rows: Vec<(u64, Option<Vec<conversations::Block>>)>) -> SealedOpened {
    SealedOpened {
        rows,
        files: Default::default(),
    }
}

pub(super) fn words_of(seq: u64) -> String {
    format!("words {seq}")
}

pub(super) fn opens(cx: &mut TestAppContext) {
    cx.host()
        .handle::<FrameAsk>(|asking| match asking.kind.as_str() {
            SEALED_OPEN => {
                let open: SealedOpen = borsh::from_slice(&asking.body).expect("an open decodes");
                let opened = |seq: &u64| {
                    let words = conversations::Block::paragraph(words_of(*seq));
                    (*seq, Some(vec![words]))
                };
                let rows = open.seqs.iter().map(opened).collect();
                Ok(borsh::to_vec(&saying(rows)).expect("rows encode"))
            }
            POST => Ok(borsh::to_vec(&Posted::Taken).expect("an answer encodes")),
            _ => Err(view::host::Error::new("unsupported", "not asked here")),
        });
}

pub(super) fn answers_held(cx: &mut TestAppContext) {
    opens(cx);
    cx.host().answer_held::<FrameAsk>();
    cx.run_until_parked();
}

fn embedded_at(seal: u64) -> Framing {
    let given = Given {
        seal,
        ..Given::default()
    };
    Framing {
        given: borsh::to_vec(&given).expect("a given encodes"),
        hears: true,
        ..Framing::default()
    }
}

fn seal_moves_to(cx: &mut TestAppContext, seal: u64) {
    let framing = cx.host().stream::<FramingGiven>();
    framing.send(embedded_at(seal));
    cx.run_until_parked();
}

pub(super) fn on_a(
    touch: bool,
    talk: Talk,
    embedder: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Entity<Conversation>, Talk) {
    let (mut cx, view, talk) = open_on(talk, |cx| {
        embedder(cx);
        cx.host().stream::<FramingGiven>().hold(embedded_at(1));
    });
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 640.);
    }
    cx.run_until_parked();
    (cx, view, talk)
}

fn lands_sealed(cx: &mut TestAppContext, talk: &Talk, row: MsgRow) {
    talk.rows.borrow_mut().push(row);
    moved(cx);
}

pub(super) fn never_says_sealed(cx: &TestAppContext) {
    let texts = cx.texts();
    assert!(!cx.has_text(conversations::SEALED), "{texts:?}");
}

#[test]
fn a_message_arriving_sealed_is_drawn_once_its_words_are_here() {
    for touch in [false, true] {
        let (mut cx, _, talk) = on_a(touch, sealed_talk(), opens);
        assert!(cx.has_text(&words_of(2)), "{:?}", cx.texts());
        cx.host().never::<FrameAsk>();
        lands_sealed(&mut cx, &talk, sealed(3, 8));
        never_says_sealed(&cx);
        assert!(cx.find("chat-message-m3-row").is_none());
        assert!(cx.has_text(&words_of(2)), "what is open stays");
        answers_held(&mut cx);
        assert!(cx.has_text(&words_of(3)), "{:?}", cx.texts());
    }
}

#[test]
fn a_sealed_conversation_opens_with_all_its_words_at_once() {
    for touch in [false, true] {
        let still_opening = |cx: &mut TestAppContext| cx.host().never::<FrameAsk>();
        let (mut cx, _, _) = on_a(touch, sealed_talk(), still_opening);
        never_says_sealed(&cx);
        assert!(cx.find("chat-message-m1-row").is_none());
        assert!(!cx.has_text(&words::NO_MESSAGES), "{:?}", cx.texts());
        answers_held(&mut cx);
        assert!(cx.has_text(&words_of(1)), "{:?}", cx.texts());
        assert!(cx.has_text(&words_of(2)));
    }
}

#[test]
fn a_conversation_come_back_to_has_its_words_before_anything_opens_them_again() {
    let (mut cx, _, _) = on_a(false, sealed_talk(), opens);
    cx.host().never::<FrameAsk>();
    left_and_reopened(&mut cx);
    assert!(cx.has_text(&words_of(1)), "{:?}", cx.texts());
    assert!(cx.has_text(&words_of(2)));
}

#[test]
fn a_message_this_device_cannot_open_says_so_and_stays_while_it_is_asked_again() {
    let refused = |cx: &mut TestAppContext| {
        cx.host()
            .refuse::<FrameAsk>("not_found", "the embedder is gone");
    };
    let answered_none = |cx: &mut TestAppContext| {
        cx.host().handle::<FrameAsk>(|asking| {
            let open: SealedOpen = borsh::from_slice(&asking.body).expect("an open decodes");
            let rows = open.seqs.iter().map(|seq| (*seq, None)).collect();
            Ok(borsh::to_vec(&saying(rows)).expect("rows encode"))
        });
    };
    let embedders: [fn(&mut TestAppContext); 2] = [refused, answered_none];
    for does_not_open in embedders {
        let (mut cx, view, _) = on_a(false, sealed_talk(), does_not_open);
        never_says_sealed(&cx);
        assert!(cx.has_text(&words::DOES_NOT_OPEN), "{:?}", cx.texts());
        view.read(|chat| {
            assert!(
                !chat.holds_words(2),
                "that line is not what its author wrote"
            )
        });
        cx.host().never::<FrameAsk>();
        left_and_reopened(&mut cx);
        assert!(cx.has_text(&words::DOES_NOT_OPEN), "{:?}", cx.texts());
        seal_moves_to(&mut cx, 2);
        assert!(cx.has_text(&words::DOES_NOT_OPEN), "{:?}", cx.texts());
        answers_held(&mut cx);
        assert!(!cx.has_text(&words::DOES_NOT_OPEN), "{:?}", cx.texts());
        assert!(cx.has_text(&words_of(2)));
    }
}

#[test]
fn older_sealed_messages_are_read_no_further_until_the_oldest_held_is_open() {
    let talk = sealed_talk();
    *talk.rows.borrow_mut() = vec![sealed(5, 7), sealed(6, 8)];
    let (mut cx, view, _) = on_a(false, talk, opens);
    cx.host().never::<FrameAsk>();
    cx.update(&view, |chat, _, cx| {
        let room = chat.room.as_mut().expect("a room is open");
        room.has_older = true;
        if let Loadable::Ready(rows) = &mut room.messages {
            rows.insert(0, sealed(4, 8));
        }
        cx.notify();
    });
    cx.run_until_parked();
    let first_row = view.read(|chat| crate::listing::first_row(chat, Pane::Timeline));
    assert!(
        cx.find(&first_row).is_none(),
        "it would page on without end"
    );
    never_says_sealed(&cx);
    answers_held(&mut cx);
    assert!(cx.find(&first_row).is_some());
}

fn own_sent(cx: &mut TestAppContext, view: &Entity<Conversation>) -> String {
    let send = format!("draft-{}/send", place());
    own_sent_by(cx, view, &send)
}

pub(super) fn own_sent_by(
    cx: &mut TestAppContext,
    view: &Entity<Conversation>,
    send: &str,
) -> String {
    cx.simulate_input(&format!("draft-{}/editor", place()), SAID);
    cx.simulate_click(send);
    cx.run_until_parked();
    let messages = view.read(|chat| chat.messages(Pane::Timeline));
    messages.last().expect("the post is drawn").id.clone()
}

#[test]
fn a_post_wears_an_open_lock_on_its_way_and_a_closed_one_once_held_which_stays_as_others_follow() {
    let (mut cx, view, talk) = on_a(false, sealed_talk(), opens);
    cx.host().never::<FrameAsk>();
    let id = own_sent(&mut cx, &view);
    let lock = format!("chat-message-{id}-lock");
    assert!(cx.has_text(SAID), "{:?}", cx.texts());
    assert!(cx.find(&lock).is_some());
    assert!(cx.find(&format!("delivery-{id}-sending")).is_none());
    assert!(!cx.has_text(&words::SENT_ENCRYPTED));
    answers_held(&mut cx);
    assert!(cx.has_text(&words::SENT_ENCRYPTED), "{:?}", cx.texts());
    cx.host().never::<FrameAsk>();
    let landed = MsgRow {
        message_id: id.clone(),
        ..sealed(3, 7)
    };
    lands_sealed(&mut cx, &talk, landed);
    never_says_sealed(&cx);
    assert!(cx.has_text(SAID), "the reader's own words stay");
    assert!(cx.has_text(&words::SENT_ENCRYPTED), "{:?}", cx.texts());
    answers_held(&mut cx);
    assert!(cx.has_text(SAID), "{:?}", cx.texts());
    lands_sealed(&mut cx, &talk, sealed(4, 8));
    assert!(cx.has_text(&words_of(4)), "{:?}", cx.texts());
    assert!(!cx.has_text(&words::SENT_ENCRYPTED));
    assert!(cx.find(&lock).is_some());
    assert!(cx.find("chat-message-m4-lock").is_some());
}

#[test]
fn a_sealed_post_counts_as_sent_while_the_network_holds_it_though_nothing_lists_it_yet() {
    for touch in [false, true] {
        let (mut cx, view, talk) = on_a(touch, sealed_talk(), opens);
        cx.host().never::<FrameAsk>();
        let send = match touch {
            true => "send".to_owned(),
            false => format!("draft-{}/send", place()),
        };
        let id = own_sent_by(&mut cx, &view, &send);
        let reads_as_sent = |cx: &TestAppContext| {
            let messages = view.read(|chat| chat.messages(Pane::Timeline));
            let post = messages.iter().find(|message| message.id == id);
            let is_grey = post.expect("the post is drawn").unconfirmed();
            let is_locked = cx.has_text(&words::SENT_ENCRYPTED);
            assert_eq!(is_locked, !is_grey, "the lock and the words say one thing");
            assert!(cx.has_text(SAID), "{:?}", cx.texts());
            is_locked
        };
        assert!(!reads_as_sent(&cx));
        let held = MsgRow {
            message_id: id.clone(),
            ..sealed(3, 7)
        };
        *talk.held_unlisted.borrow_mut() = vec![held];
        moved(&mut cx);
        assert!(reads_as_sent(&cx), "before the embedder answered");
        let held = std::mem::take(&mut *talk.held_unlisted.borrow_mut());
        moved(&mut cx);
        assert!(!reads_as_sent(&cx), "the node took it back");
        *talk.held_unlisted.borrow_mut() = held;
        moved(&mut cx);
        assert!(reads_as_sent(&cx));
        cx.host()
            .handle::<FrameAsk>(|asking| match asking.kind.as_str() {
                POST => {
                    let refused = Posted::Refused("The conversation is archived".into());
                    Ok(borsh::to_vec(&refused).expect("an answer encodes"))
                }
                _ => Err(view::host::Error::new("unsupported", "not asked here")),
            });
        cx.host().answer_held::<FrameAsk>();
        cx.run_until_parked();
        assert!(!reads_as_sent(&cx));
        assert!(cx.has_text(&words::NOT_SENT), "{:?}", cx.texts());
    }
}

#[test]
fn a_post_its_embedder_has_nothing_to_seal_in_goes_out_from_here() {
    let (mut cx, view, _) = open_on(Talk::new(), |cx| {
        cx.host().stream::<FramingGiven>().hold(takes_posts(0, 0));
        hands_posts_back(cx, NextPost::AsItStands);
    });
    let id = own_sent(&mut cx, &view);
    let sent = cx
        .host()
        .requests::<Submit<::conversations::Conversations>>();
    let went_out = sent.iter().any(|op| {
        matches!(op, conversations::Op::Post { message_id, at: there, .. }
            if *message_id == id && *there == at())
    });
    assert!(went_out, "{sent:?}");
}

/// The embedder says `next` of how a post leaves, and has nothing to seal in one that it is handed.
fn hands_posts_back(cx: &TestAppContext, next: NextPost) {
    let says = Embedder::says(next);
    Embedder {
        posted: Some(Posted::Yours),
        ..says
    }
    .answers(cx);
}

fn went_open(cx: &TestAppContext) -> bool {
    let sent = cx
        .host()
        .requests::<Submit<::conversations::Conversations>>();
    (sent.iter()).any(|op| matches!(op, conversations::Op::Post { .. }))
}

/// Neither the draft's record on this device nor the view's snapshot has its words.
fn lies_sealed(cx: &mut TestAppContext, view: &Entity<Conversation>) {
    let record = super::kept_drafts::record(view);
    let kept = cx.host().kept::<Vec<u8>>(&record).expect("its record");
    let left = cx.snapshot().expect("a snapshot");
    for bytes in [kept, left] {
        assert!(!String::from_utf8_lossy(&bytes).contains(SAID));
    }
}

/// `NOT_SEALED_NOW` stands by the post, which only its writer's Send again sends open.
fn goes_open_only_when_sent_again(
    mut cx: TestAppContext,
    view: &Entity<Conversation>,
    start: u64,
    id: &str,
) {
    assert!(!went_open(&cx));
    assert!(cx.has_text(&words::NOT_SEALED_NOW), "{:?}", cx.texts());
    hands_posts_back(&cx, NextPost::AsItStands);
    let framing = cx.host().stream::<FramingGiven>();
    framing.send(takes_posts(start, 1));
    cx.run_until_parked();
    assert!(!went_open(&cx));
    lies_sealed(&mut cx, view);
    super::again::clicks(&mut cx, &format!("delivery-{id}-retry"));
    assert!(went_open(&cx));
}

#[test]
fn a_post_sent_to_go_sealed_stays_where_its_embedder_seals_nothing_there_any_more() {
    let (mut cx, view, _) = open_on(Talk::new(), |cx| {
        cx.host().stream::<FramingGiven>().hold(takes_posts(1, 0));
        hands_posts_back(cx, TO_ADA);
        ada_answers_sealed(cx, None);
    });
    let id = own_sent(&mut cx, &view);
    goes_open_only_when_sent_again(cx, &view, 1, &id);
}

#[test]
fn a_post_sent_to_go_sealed_stays_where_the_embedder_that_comes_after_seals_nothing_there() {
    let (mut cx, view, _) = open_on(Talk::new(), |cx| {
        cx.host().stream::<FramingGiven>().hold(takes_posts(1, 0));
        ada_answers_sealed(cx, None);
        cx.host()
            .handle::<FrameAsk>(|asking| match asking.kind.as_str() {
                NEXT_POST => Ok(borsh::to_vec(&TO_ADA).expect("an answer encodes")),
                _ => Err(view::host::Error::new(UNHEARD, "it ended")),
            });
    });
    let id = own_sent(&mut cx, &view);
    hands_posts_back(&cx, NextPost::AsItStands);
    let framing = cx.host().stream::<FramingGiven>();
    framing.send(takes_posts(2, 0));
    cx.run_until_parked();
    goes_open_only_when_sent_again(cx, &view, 2, &id);
}

#[test]
fn nothing_leaves_an_open_place_before_its_embedder_said_how_the_next_post_goes() {
    let (mut cx, view, _) = open_on(Talk::new(), |cx| {
        cx.host().stream::<FramingGiven>().hold(takes_posts(1, 0));
        cx.host().never::<FrameAsk>();
    });
    own_sent(&mut cx, &view);
    let asked = |cx: &TestAppContext| {
        let asked = cx.host().requests::<FrameAsk>().into_iter();
        let of_posts = asked.filter(|asked| asked.kind != NEXT_TEXT);
        of_posts.map(|asked| asked.kind).collect::<Vec<String>>()
    };
    assert_eq!(asked(&cx), [NEXT_POST]);
    assert!(!went_open(&cx));
    hands_posts_back(&cx, NextPost::AsItStands);
    cx.host().answer_held::<FrameAsk>();
    cx.run_until_parked();
    assert_eq!(asked(&cx), [NEXT_POST, POST]);
    assert!(went_open(&cx));
}

#[test]
fn a_post_to_an_open_conversation_wears_no_lock() {
    let (mut cx, view, _) = opened();
    let id = own_sent(&mut cx, &view);
    assert!(cx.has_text(SAID), "{:?}", cx.texts());
    assert!(cx.find(&format!("chat-message-{id}-lock")).is_none());
    assert!(!cx.has_text(&words::SENT_ENCRYPTED));
}

/// The network's own of the talk: `eddy` and `ada` in its group, and the bytes of the messages it holds.
fn holds(talk: &Talk, message: Option<Vec<u8>>) {
    let leaf = |account: u8| conversations::Leaf {
        device: vec![account],
        account: account.into(),
        mls_signature_key: [account; 32],
        added: 1,
        rejoining: false,
    };
    *talk.leaves.borrow_mut() = [7, 8].map(leaf).to_vec();
    let row = |seq| {
        Some(conversations::MlsRow {
            seq,
            message_id: format!("m{seq}"),
            author: conversations::Principal::Account(7),
            epoch: 1,
            message: message.clone()?,
        })
    };
    *talk.held_sealed.borrow_mut() = [2, 3].into_iter().filter_map(row).collect();
}

fn shows_the_encrypted_message(cx: &mut TestAppContext, whose: &str, said: &str) {
    let texts = cx.texts();
    for shown in [
        whose,
        said,
        words::ENCRYPTED_MESSAGE.said(),
        "100 bytes",
        "eddy",
        "ada",
    ] {
        assert!(cx.has_text(shown), "{shown}: {texts:?}");
    }
    let bytes = format!("{} …", ["ab"; 64].join(" "));
    assert!(cx.has_text(&bytes), "{texts:?}");
    assert!(cx.has_text("0808 0808 0808 … 0808"), "{texts:?}");
    assert!(cx.has_text(HASH_OF_THE_BYTES), "{texts:?}");
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    cx.simulate_click("chat-proof-hash");
    cx.simulate_click("chat-proof-key-1");
    cx.run_until_parked();
    let copied = [HASH_OF_THE_BYTES.replace(' ', ""), "08".repeat(32)];
    assert_eq!(cx.host().requests::<ClipboardWrite>(), copied);
    assert_eq!(cx.answers(), [(1, "Copied"), (2, "Copied")]);
    assert!(!cx.has_text("Explorer"), "it names no block: {texts:?}");
}

#[test]
fn any_sealed_messages_menu_shows_its_encrypted_message() {
    for touch in [false, true] {
        let talk = sealed_talk();
        holds(&talk, Some(vec![0xab; 100]));
        let (mut cx, _, _) = on_a(touch, talk, opens);
        match touch {
            true => {
                lifted::held(&mut cx, "m2");
                lifted::laid(&mut cx);
                cx.simulate_click("chat-actions-more");
                cx.run_until_parked();
                cx.simulate_click("chat-actions-encryption");
            }
            false => {
                cx.simulate_focus("chat-message-list");
                cx.simulate_key_down("chat-message-list", "shift-f10");
                cx.run_until_parked();
                cx.simulate_click("chat-menu-encryption");
            }
        }
        cx.run_until_parked();
        shows_the_encrypted_message(&mut cx, &words::wrote("ada"), &words_of(2));
    }
}

#[test]
fn the_lock_by_any_message_shows_its_encrypted_message() {
    for touch in [false, true] {
        let talk = sealed_talk();
        talk.rows.borrow_mut().push(sealed(3, 7));
        holds(&talk, Some(vec![0xab; 100]));
        let (mut cx, _, _) = on_a(touch, talk, opens);
        cx.simulate_click("chat-message-m3-lock");
        cx.run_until_parked();
        shows_the_encrypted_message(&mut cx, words::YOU_WROTE.said(), &words_of(3));
        let talk = sealed_talk();
        holds(&talk, Some(vec![0xab; 100]));
        let (mut cx, _, _) = on_a(touch, talk, opens);
        cx.simulate_click("chat-message-m2-lock");
        cx.run_until_parked();
        shows_the_encrypted_message(&mut cx, &words::wrote("ada"), &words_of(2));
    }
}

/// Account 7's talk with the agent 8, whose message each is one part encrypted as `bytes`.
fn holds_for_an_agent(cx: &TestAppContext, talk: &Talk, bytes: &[u8]) {
    let of_a_part = |seq: u64| {
        let text = sealed_words::Text::new(&format!("8/m{seq}"), [0; 32], b"words");
        let part = sealed_words::Part::blank(sealed_words::Holds::Words, &text, true);
        let kept = |bytes: &[u8]| encryption_role::Sealed {
            version: 1,
            bytes: bytes.to_vec(),
        };
        let part = sealed_words::Part {
            sealed: Some(kept(bytes)),
            notice: Some(Some(kept(b"the notice"))),
            ..part.expect("a salted text is a part")
        };
        conversations::EncryptedWord {
            seq,
            message_id: format!("m{seq}"),
            author: conversations::Principal::Account(7),
            words: conversations::Kept::Sealed(part.token()),
        }
    };
    *talk.agent_words.borrow_mut() = [1, 2].map(of_a_part).to_vec();
    cx.host()
        .handle::<Ask<encryption_role::Contract>>(|asked| match asked {
            encryption_role::Query::Openers { thing, .. } if thing == at().resource => {
                let opener = encryption_role::Opener {
                    account: 7,
                    state: encryption_role::CopyState::Opens,
                };
                Ok(encryption_role::Reply::Openers(Some(
                    encryption_role::PageRows {
                        items: vec![opener],
                        next: None,
                    },
                )))
            }
            asked => panic!("{asked:?}"),
        });
    cx.host()
        .handle::<Ask<mls_role::Contract>>(|asked| match asked {
            mls_role::Query::Keys { accounts } if accounts == [7] => {
                let key = mls_role::AccountKey {
                    version: 1,
                    scheme: "x".to_owned(),
                    public: vec![7; 32],
                };
                Ok(mls_role::Reply::Keys(vec![Some(key)]))
            }
            asked => panic!("{asked:?}"),
        });
}

#[test]
fn the_card_of_a_message_with_an_agent_shows_its_bytes_and_the_persons_key_alone() {
    for (touch, of) in [(false, 1), (false, 2), (true, 1), (true, 2)] {
        let talk = sealed_talk();
        talk.sealed_since.set(Some(0));
        let (mut cx, _, talk) = on_a(touch, talk, opens);
        holds_for_an_agent(&cx, &talk, &[0xab; 100]);
        cx.simulate_click(&format!("chat-message-m{of}-lock"));
        cx.run_until_parked();
        let texts = cx.texts();
        assert!(cx.has_text("100 bytes"), "{texts:?}");
        assert!(cx.has_text(HASH_OF_THE_BYTES), "{texts:?}");
        assert!(cx.has_text("0707 0707 0707 … 0707"), "{texts:?}");
        assert!(cx.find("chat-proof-key-1").is_none(), "{texts:?}");
    }
}

#[test]
fn the_card_says_so_where_the_encrypted_message_is_not_found() {
    for touch in [false, true] {
        let talk = sealed_talk();
        talk.rows.borrow_mut().push(sealed(3, 7));
        holds(&talk, None);
        let (mut cx, _, _) = on_a(touch, talk, opens);
        cx.simulate_click("chat-message-m3-lock");
        cx.run_until_parked();
        assert!(cx.has_text(&words::ENCRYPTED_NOT_FOUND), "{:?}", cx.texts());
        assert!(cx.has_text("0808 0808 0808 … 0808"), "{:?}", cx.texts());
    }
}

#[test]
fn a_message_the_network_holds_open_offers_no_encryption_details() {
    let (mut cx, _, _) = opened();
    cx.simulate_focus("chat-message-list");
    cx.simulate_key_down("chat-message-list", "shift-f10");
    cx.run_until_parked();
    assert!(cx.find("chat-menu-copy-text").is_some(), "{:?}", cx.texts());
    assert!(cx.find("chat-menu-encryption").is_none());
}

fn a_page_around(talk: &Talk, query: conversations::Query) -> conversations::Reply {
    let conversations::Query::MessagesAroundAt { seq, page, .. } = &query else {
        return talk.answer(query);
    };
    let limit = page.limit.expect("a page of rows has a limit");
    let first = seq.saturating_sub(limit / 2);
    let mut rows = talk.roots();
    rows.retain(|row| row.seq >= first);
    rows.truncate(limit as usize);
    conversations::Reply::Messages(rows)
}

fn answers_in_pages(talk: &Talk) -> impl FnOnce(&mut TestAppContext) + use<> {
    let answering = talk.clone();
    move |cx: &mut TestAppContext| {
        opens(cx);
        cx.host()
            .handle::<Ask<conversations::Conversations>>(move |query| {
                Ok(match query {
                    conversations::Query::Reread { read, held } => {
                        let whole = a_page_around(&answering, read.into());
                        conversations::reread::against(whole, &held)
                    }
                    query => a_page_around(&answering, query),
                })
            });
    }
}

#[test]
fn a_jump_to_the_newest_from_far_back_never_says_the_conversation_is_just_beginning() {
    for touch in [false, true] {
        let talk = dm_talk((1..=400).map(|seq| sealed(seq, 8)).collect());
        let in_pages = answers_in_pages(&talk);
        let (mut cx, view, _) = on_a(touch, talk, in_pages);
        let intro = "This is the very beginning";
        cx.update(&view, |chat, _, cx| {
            chat.intro = Some(intro.into());
            cx.notify();
        });
        dm_opens(&mut cx, Some(5));
        assert!(cx.has_text(intro), "{:?}", cx.texts());
        assert!(cx.has_text(&words_of(5)), "{:?}", cx.texts());
        super::threads::list_shows(&mut cx, 0..1);
        cx.host().never::<FrameAsk>();
        cx.simulate_click("chat-jump-latest-button");
        cx.run_until_parked();
        view.read(|chat| assert!(chat.opens_first(crate::Pane::Timeline)));
        assert!(!cx.has_text(intro), "{:?}", cx.texts());
        never_says_sealed(&cx);
        answers_held(&mut cx);
        assert!(cx.has_text(&words_of(400)), "{:?}", cx.texts());
    }
}

#[test]
fn a_sealed_direct_reply_leaves_no_empty_work_row() {
    use super::working::{THE_END, answering_as_it_goes, at_end};

    for touch in [false, true] {
        let writing = agents_trait::mock::Mark {
            agent: 8,
            conversation: 42,
            at: the_dm(),
            state: agents_trait::ActivityState::Answering,
        };
        let marks = Rc::new(RefCell::new(vec![writing.clone()]));
        let talk = dm_talk(vec![sealed(1, 7)]);
        let (mut cx, _view, talk) = on_a(touch, talk, |cx| {
            opens(cx);
            answering_as_it_goes(marks.clone(), Vec::new())(cx);
        });
        dm_opens(&mut cx, None);
        assert!(cx.find(&at_end(&writing)).is_some(), "touch {touch}");
        lands_sealed(&mut cx, &talk, in_the_dm(sealed(2, 8)));
        marks.borrow_mut().clear();
        cx.host().stand::<agents_trait::Asked>().moved();
        cx.run_until_parked();
        assert!(cx.has_text(&words_of(2)), "touch {touch}");
        assert!(cx.find(THE_END).is_none(), "touch {touch}");
    }
}

#[test]
fn a_first_message_arriving_leaves_the_empty_conversation_as_it_is_until_its_words_are_here() {
    for touch in [false, true] {
        let (mut cx, view, talk) = on_a(touch, dm_talk(Vec::new()), opens);
        dm_opens(&mut cx, None);
        assert!(cx.has_text(&words::NO_MESSAGES), "{:?}", cx.texts());
        cx.host().never::<FrameAsk>();
        lands_sealed(&mut cx, &talk, in_the_dm(sealed(1, 8)));
        view.read(|chat| assert!(!chat.opens_first(crate::Pane::Timeline)));
        assert!(cx.has_text(&words::NO_MESSAGES), "{:?}", cx.texts());
        never_says_sealed(&cx);
        answers_held(&mut cx);
        assert!(cx.has_text(&words_of(1)), "{:?}", cx.texts());
        assert!(!cx.has_text(&words::NO_MESSAGES), "{:?}", cx.texts());
    }
}

#[test]
fn a_link_in_a_sealed_conversation_asks_nobody_and_reads_as_its_address() {
    let link = ducklink::mint(&session().chain_id, "ducktape-industries/task", &["56"]).unwrap();
    let written = conversations::Block::Paragraph(vec![conversations::Span {
        text: link.clone(),
        marks: vec![conversations::Mark::Link(link)],
    }]);
    let (mut cx, view, _) = on_a(false, sealed_talk(), |cx| {
        cx.host().handle::<FrameAsk>(move |asking| {
            let open: SealedOpen = borsh::from_slice(&asking.body).expect("an open decodes");
            let opened = |seq: &u64| (*seq, Some(vec![written.clone()]));
            let rows = open.seqs.iter().map(opened).collect();
            Ok(borsh::to_vec(&saying(rows)).expect("rows encode"))
        });
    });
    cx.update(&view, |chat, _, cx| {
        chat.host_draws_embeds = true;
        cx.notify();
    });
    cx.run_until_parked();
    let card = "chat-message-m2-block-0-embed-0";
    assert!(
        cx.find(&format!("{card}-open")).is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find(&format!("{card}-naming")).is_none());
    assert!(
        cx.has_text("Task") && cx.has_text("56") && cx.has_text("Task · 56"),
        "{:?}",
        cx.texts()
    );
}
