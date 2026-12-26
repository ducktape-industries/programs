//! A card shows one message of a room, beside something else: what it opens on, what the room does
//! after, and what can be done on it. The host lays the card out whole, as tall as its rows, and
//! tells it as each comes into view.
use super::older::{a_reader_of, answers, room, routes, sensed_in, talk_of};
use super::*;
use conversations::Query;
use conversations::frame::{Given, SHOWN};
use view::methods::{
    FrameAsk, FrameLayout, FrameTell, Framing, FramingGiven, LinkPlace, LinkVisit, StoreSet,
    TellShown,
};
use view::wire::Node;

const IN_THE_CARD: u64 = 10;
const SAID: &str = "please approve the export";
const INTRO: &str = "This is the start of #harbor";

fn a_room_of(roots: u64) -> Talk {
    let talk = talk_of(roots, 0);
    says(&talk, IN_THE_CARD);
    talk
}

fn says(talk: &Talk, seq: u64) {
    let mut rows = talk.rows.borrow_mut();
    let mut replies = talk.replies.borrow_mut();
    let said = rows.iter_mut().chain(replies.iter_mut());
    let said = said.into_iter().find(|row| row.seq == seq);
    let said = said.expect("the message is there");
    *said = MsgRow {
        thread: said.thread,
        ..row(seq, 7, SAID)
    };
}

fn unfolds(talk: &Talk, seq: u64) -> (TestAppContext, Entity<Conversation>) {
    unfolds_on(talk, seq, |_| {})
}

fn unfolds_on(
    talk: &Talk,
    seq: u64,
    prepare: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Entity<Conversation>) {
    let given = Given {
        inline: true,
        entry: Some(1),
        intro: Some(INTRO.to_owned()),
        ..Given::default()
    };
    framed_on(talk, seq, given, prepare)
}

fn framed_on(
    talk: &Talk,
    seq: u64,
    given: Given,
    prepare: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Entity<Conversation>) {
    let mut cx = TestAppContext::new();
    a_reader_of(&mut cx, talk);
    cx.simulate_resize(700., 260.);
    prepare(&mut cx);
    let view = cx.open::<Conversation>();
    cx.host().stream::<HostSession>().send(session());
    cx.host().stream::<HostVisible>().send(true);
    cx.host().stream::<FramingGiven>().send(Framing {
        given: conversations::frame::encode(&given),
        hears: true,
        layout: FrameLayout::Flow,
    });
    routes(&mut cx, &room(), Some(seq));
    cx.run_until_parked();
    (cx, view)
}

fn is_laid_out(cx: &mut TestAppContext) {
    cx.simulate_viewport(1_000);
    cx.run_until_parked();
    if let Some((last, _)) = sensed_in(cx.root(), "chat-last-row-") {
        cx.simulate_bounds(&last, (0., 10.), (700., 40.));
        cx.run_until_parked();
    }
}

fn listed(view: &Entity<Conversation>) -> Vec<u64> {
    view.read(|chat| {
        let shown = chat.shown(Pane::Timeline);
        shown.rows().map(|row| row.seq).collect()
    })
}

#[test]
fn a_card_shows_its_message_however_often_it_is_laid_out_and_whatever_the_room_does() {
    for (roots, seq) in [(60, IN_THE_CARD), (60, 59), (60, 60), (60, 1), (1, 1)] {
        let talk = talk_of(roots, 0);
        says(&talk, seq);
        let (mut cx, view) = unfolds(&talk, seq);
        for block in 0..40 {
            is_laid_out(&mut cx);
            let newest = roots + 1 + block;
            talk.rows.borrow_mut().push(row(newest, 8, "one since"));
            moved(&mut cx);
            assert_eq!(listed(&view), [seq], "{seq} of {roots}, {block} blocks on");
            assert!(cx.has_text(SAID), "{:?}", cx.texts());
        }
        assert!(!cx.has_text("a root") & !cx.has_text("one since"));
        for of_the_room in ["chat-jump-latest-button", "chat-show-older"] {
            assert!(cx.find(of_the_room).is_none(), "{of_the_room}");
        }
        assert!(!cx.has_text(INTRO) & !cx.has_text(crate::words::NEW_MESSAGES));
    }
}

#[test]
fn a_reaction_on_a_cards_message_shows_there() {
    let talk = a_room_of(60);
    let (mut cx, view) = unfolds(&talk, IN_THE_CARD);
    is_laid_out(&mut cx);
    talk.rows.borrow_mut()[IN_THE_CARD as usize - 1].reactions = vec![conversations::Reaction {
        emoji: "👍".to_owned(),
        count: 1,
        reacted_by_me: true,
    }];
    moved(&mut cx);
    is_laid_out(&mut cx);
    assert_eq!(listed(&view), [IN_THE_CARD]);
    assert!(cx.find("chat-message-m10-reaction-👍").is_some());
}

#[test]
fn a_card_leaves_the_room_where_its_reader_left_it() {
    let talk = a_room_of(60);
    let (mut cx, _view) = unfolds_on(&talk, IN_THE_CARD, |cx| {
        cx.host().handle::<FrameTell>(|_| Ok(()));
    });
    is_laid_out(&mut cx);
    if let Some((seen, _)) = sensed_in(cx.root(), "chat-shown-") {
        cx.simulate_bounds(&seen, (0., 0.), (700., 40.));
    }
    super::threads::list_shows(&mut cx, 0..1);
    cx.run_until_parked();
    let host = cx.host();
    assert_eq!(host.requests::<TellShown>().len(), 0, "read up to it");
    let told = host.requests::<FrameTell>();
    assert!(told.iter().all(|told| told.kind != SHOWN));
    let kept = host.requests::<StoreSet>();
    let mut stood = kept.iter().filter(|(key, _)| key.starts_with("scroll/"));
    assert_eq!(stood.next(), None, "stands at it");
}

fn shapes(node: &Node) -> usize {
    let within = node.children().iter().map(shapes);
    1 + within.sum::<usize>()
}

#[test]
fn a_card_takes_no_room_until_all_it_opens_with_is_read() {
    for touch in [false, true] {
        let talk = talk_of(20, 3);
        let root = 1 + 4 * 4;
        says(&talk, root);
        let answers_replies = Rc::new(std::cell::Cell::new(false));
        let (mut cx, _view) = unfolds_on(&talk, root, |cx| {
            cx.simulate_touch(touch);
            let (talk, answers_replies) = (talk.clone(), answers_replies.clone());
            cx.host()
                .handle_or_hold::<Ask<::conversations::Conversations>>(move |query| {
                    let of_replies = matches!(
                        query,
                        Query::Reread {
                            read: conversations::Rows::Replies { .. }
                                | conversations::Rows::RepliesFrom { .. }
                                | conversations::Rows::Thread { .. },
                            ..
                        }
                    );
                    let answered = !of_replies || answers_replies.get();
                    answered.then(|| Ok(answers(&talk, query)))
                });
        });
        let reading = cx.node("chat-messages-loading");
        assert_eq!(shapes(reading), 2, "its region, and nothing in it");
        assert!(!cx.has_text(SAID), "its replies are still to come");
        answers_replies.set(true);
        cx.host()
            .answer_held::<Ask<::conversations::Conversations>>();
        cx.run_until_parked();
        is_laid_out(&mut cx);
        assert!(cx.has_text(SAID), "{:?}", cx.texts());
        assert!(cx.has_text("a reply"), "{:?}", cx.texts());
        assert!(cx.find("chat-messages-loading").is_none());
    }
}

#[test]
fn a_card_of_a_reply_shows_it_under_the_message_it_answers() {
    let talk = talk_of(20, 3);
    let (root, reply) = (17, 19);
    says(&talk, reply);
    let (mut cx, view) = unfolds(&talk, reply);
    is_laid_out(&mut cx);
    moved(&mut cx);
    assert_eq!(listed(&view), [root]);
    assert!(
        cx.has_text("a root") & cx.has_text(SAID),
        "{:?}",
        cx.texts()
    );
    let asked = cx.host().requests::<FrameAsk>();
    assert!(asked.is_empty(), "a card opens its thread itself");
}

fn is_liked(talk: &Talk, seq: u64) {
    let mut rows = talk.rows.borrow_mut();
    let said = rows.iter_mut().find(|row| row.seq == seq);
    said.expect("the message is there").reactions = vec![conversations::Reaction {
        emoji: "👍".to_owned(),
        count: 1,
        reacted_by_me: false,
    }];
}

fn no_menu_is_over(view: &Entity<Conversation>) {
    view.read(|chat| {
        assert!(chat.menu.is_none());
        assert!(chat.enlarged.is_none());
    });
}

fn opened_in_its_room(cx: &TestAppContext, seq: u64) {
    let link = crate::links::conversation_link(&session().chain_id, &room(), Some(seq));
    let link = link.expect("the session names a chain");
    assert_eq!(cx.host().visited(LinkPlace::Here), [link]);
}

/// The host cuts a card off at its own edge, whatever is drawn over it.
#[test]
fn a_card_offers_only_what_it_has_the_room_for() {
    for (touch, replies) in [(false, 0), (false, 3), (true, 0), (true, 3)] {
        let talk = talk_of(20, replies);
        let root = 1 + 4 * (replies + 1);
        says(&talk, root);
        is_liked(&talk, root);
        let (mut cx, view) = unfolds_on(&talk, root, |cx| cx.simulate_touch(touch));
        is_laid_out(&mut cx);
        let of_it = |part: &str| format!("chat-message-m{root}-{part}");
        for opens in ["react", "more", "reaction-add", "thread"] {
            assert!(cx.find(&of_it(opens)).is_none(), "{opens}, touch {touch}");
        }
        let row = cx.interactivity(&of_it("row"));
        assert!(row.on_aux_click.is_none() & row.on_mouse_down.is_none());
        if !touch {
            assert!(cx.find(&of_it("thumbs-up")).is_some());
        }
        cx.simulate_click(&of_it("reaction-👍"));
        cx.run_until_parked();
        no_menu_is_over(&view);
        assert!(cx.host().visited(LinkPlace::Here).is_empty());
    }
}

#[test]
fn a_press_on_a_card_that_would_open_over_it_opens_its_message_in_the_room() {
    type Press = fn(&mut TestAppContext);
    let presses: [(bool, Press); 4] = [
        (false, |cx| cx.simulate_click("chat-message-m10-avatar")),
        (true, |cx| cx.simulate_click("chat-message-m10-avatar")),
        (true, |cx| {
            cx.simulate_aux_click("chat-message-m10-reaction-👍")
        }),
        (false, |cx| {
            cx.simulate_focus("chat-message-list");
            cx.simulate_key_down("chat-message-list", "shift-f10");
        }),
    ];
    for (touch, press) in presses {
        let talk = a_room_of(20);
        is_liked(&talk, IN_THE_CARD);
        let (mut cx, view) = unfolds_on(&talk, IN_THE_CARD, |cx| cx.simulate_touch(touch));
        cx.host().handle::<LinkVisit>(|_| Ok(()));
        is_laid_out(&mut cx);
        press(&mut cx);
        cx.run_until_parked();
        no_menu_is_over(&view);
        opened_in_its_room(&cx, IN_THE_CARD);
    }
}

/// A task or a page a card unfolds is cut off there with the whole conversation it embeds.
#[test]
fn a_conversation_embedded_by_what_a_card_shows_is_whole_and_opens_nothing_over_itself() {
    for touch in [false, true] {
        let talk = a_room_of(20);
        is_liked(&talk, IN_THE_CARD);
        let given = Given {
            in_a_card: true,
            ..Given::default()
        };
        let (mut cx, view) = framed_on(&talk, IN_THE_CARD, given, |cx| cx.simulate_touch(touch));
        cx.host().handle::<LinkVisit>(|_| Ok(()));
        is_laid_out(&mut cx);
        assert_eq!(listed(&view).len(), 20, "touch {touch}");
        for opens in ["react", "more", "reaction-add"] {
            let part = format!("chat-message-m{IN_THE_CARD}-{opens}");
            assert!(cx.find(&part).is_none(), "{opens}, touch {touch}");
        }
        cx.simulate_click("chat-message-m1-avatar");
        cx.run_until_parked();
        no_menu_is_over(&view);
        opened_in_its_room(&cx, 1);
    }
}

#[test]
fn a_cards_picture_is_seen_whole_at_the_message_that_holds_it() {
    let (root, reply) = (17, 19);
    for holds in [root, reply] {
        let talk = talk_of(20, 3);
        let picture = super::attachments::picture_at("/shared/harbor.png".to_owned());
        says(&talk, holds);
        for row in talk
            .rows
            .borrow_mut()
            .iter_mut()
            .chain(talk.replies.borrow_mut().iter_mut())
        {
            if row.seq == holds {
                row.blocks = vec![conversations::Block::Attachment(picture.clone())];
            }
        }
        let (mut cx, view) = unfolds_on(&talk, root, super::attachments::files_host);
        cx.host().handle::<LinkVisit>(|_| Ok(()));
        is_laid_out(&mut cx);
        cx.simulate_click(&format!("chat-message-m{holds}-block-0"));
        cx.run_until_parked();
        no_menu_is_over(&view);
        opened_in_its_room(&cx, holds);
    }
}

#[test]
fn a_card_of_a_message_since_deleted_says_so() {
    for touch in [false, true] {
        let talk = a_room_of(20);
        talk.rows.borrow_mut()[IN_THE_CARD as usize - 1].deleted = true;
        let (cx, _view) = unfolds_on(&talk, IN_THE_CARD, |cx| cx.simulate_touch(touch));
        assert!(
            cx.has_text(crate::words::MESSAGE_DELETED),
            "{:?}",
            cx.texts()
        );
        assert!(!cx.has_text(INTRO));
    }
}
