//! A card shows one message of a room, beside something else: what it opens on, what the room does
//! after, and what can be done on it. The host lays the card out whole, as tall as its rows, and
//! tells it as each comes into view.
use super::linked::{Works, linking, task, waits_on};
use super::older::{a_reader_of, answers, room, routes, sensed_in, talk_of};
use super::*;
use conversations::frame::{Given, SHOWN};
use conversations::{Block, LinkedPage, Linking, Mark, Query, Span, WebPage};
use view::methods::{
    FrameAsk, FrameLayout, FrameTell, Framing, FramingGiven, LinkPlace, LinkVisit, StoreGet,
    StoreSet, TellShown,
};
use view::testing::drawn_px;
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

pub(super) fn unfolds_on(
    talk: &Talk,
    seq: u64,
    prepare: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Entity<Conversation>) {
    let (mut cx, view) = unfolding_on(talk, seq, prepare);
    cx.run_until_parked();
    (cx, view)
}

/// The card as its frame is told what it shows, before it reads any of it.
fn unfolding_on(
    talk: &Talk,
    seq: u64,
    prepare: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Entity<Conversation>) {
    framing_on(talk, seq, a_links_card(), prepare)
}

pub(super) fn a_links_card() -> Given {
    Given {
        inline: true,
        entry: Some(1),
        intro: Some(INTRO.to_owned()),
        ..Given::default()
    }
}

/// The whole conversation, embedded by what a card shows where `in_a_card`.
fn embedded_on(
    talk: &Talk,
    seq: u64,
    in_a_card: bool,
    prepare: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Entity<Conversation>) {
    let given = Given {
        in_a_card,
        ..Given::default()
    };
    let (mut cx, view) = framing_on(talk, seq, given, prepare);
    cx.run_until_parked();
    (cx, view)
}

pub(super) fn framing_on(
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
    hears(&cx, &given);
    routes(&mut cx, &room(), Some(seq));
    (cx, view)
}

fn hears(cx: &TestAppContext, given: &Given) {
    cx.host().stream::<HostSession>().send(session());
    cx.host().stream::<HostVisible>().send(true);
    cx.host().stream::<FramingGiven>().send(Framing {
        given: conversations::frame::encode(given),
        hears: true,
        layout: FrameLayout::Flow,
    });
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
        assert!(!cx.has_text(INTRO) & !cx.has_text(&crate::words::NEW_MESSAGES));
    }
}

#[test]
fn a_card_shows_its_message_alone_from_the_first_picture_of_new_code() {
    let (mut cx, _view) = unfolds(&a_room_of(60), IN_THE_CARD);
    is_laid_out(&mut cx);
    let state = cx.snapshot().expect("the card's state");
    let view = (cx.restore::<Conversation>(&state)).expect("new code takes the state");
    let shows_it_alone = |cx: &TestAppContext| {
        assert_eq!(listed(&view), [IN_THE_CARD]);
        assert!(cx.has_text(SAID) & !cx.has_text(INTRO), "{:?}", cx.texts());
    };
    shows_it_alone(&cx);
    hears(&cx, &a_links_card());
    is_laid_out(&mut cx);
    shows_it_alone(&cx);
}

#[test]
fn a_whole_conversation_in_a_card_stands_from_the_first_picture_of_new_code() {
    for touch in [false, true] {
        let (mut cx, _view) = unfolds_by_its_own_link(&talk_of(20, 3), None, touch);
        assert!(cx.has_text("a root"), "{:?}", cx.texts());
        let state = cx.snapshot().expect("the card's state");
        let _view = (cx.restore::<Conversation>(&state)).expect("new code takes the state");
        assert!(cx.has_text("a root"), "touch {touch}: {:?}", cx.texts());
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

fn shows_a_picture(talk: &Talk, seq: u64) {
    let picture = super::attachments::picture_at("/shared/harbor.png".to_owned());
    let mut rows = talk.rows.borrow_mut();
    let mut replies = talk.replies.borrow_mut();
    let said = (rows.iter_mut().chain(replies.iter_mut())).find(|row| row.seq == seq);
    said.expect("the message is there").blocks = vec![conversations::Block::Attachment(picture)];
}

type FilesAsk = Ask<files_trait::Asked>;

/// A picture is as tall as its file says, and one that can't be read is a line that says why.
#[test]
fn a_card_takes_no_room_until_the_pictures_it_opens_with_are_read() {
    let (root, reply) = (17, 19);
    for (touch, holds) in [(false, root), (true, root), (false, reply), (true, reply)] {
        for is_read in [true, false] {
            let talk = talk_of(20, 3);
            says(&talk, if holds == root { reply } else { root });
            shows_a_picture(&talk, holds);
            let (mut cx, _view) = unfolds_on(&talk, root, |cx| {
                cx.simulate_touch(touch);
                super::attachments::files_host(cx);
                cx.host().handle_or_hold::<FilesAsk>(|_| None);
            });
            let reading = cx.node("chat-messages-loading");
            assert_eq!(shapes(reading), 2, "its region, and nothing in it");
            assert!(!cx.has_text(SAID), "its picture is still to come");
            match is_read {
                true => super::attachments::files_host(&mut cx),
                false => cx
                    .host()
                    .refuse::<FilesAsk>("unavailable", "nobody holds it"),
            }
            cx.host().answer_held::<FilesAsk>();
            cx.run_until_parked();
            is_laid_out(&mut cx);
            assert!(cx.has_text(SAID), "{:?}", cx.texts());
            let picture = cx.find(&format!("chat-message-m{holds}-block-0/picture"));
            assert_eq!(picture.is_some(), is_read, "{:?}", cx.texts());
            assert_eq!(cx.has_text(&crate::words::FILE_FAILED), !is_read);
        }
    }
}

const PAGE: &str = "https://example.com/harbor";
const PAGE_TITLE: &str = "The harbor plan";

/// What a message can bring with it, each read once the message is: a thing it links that waits for
/// the reader, a thing that links it, a message it quotes, a page of the web and a picture.
fn brings_everything(talk: &Talk, seq: u64) -> Works {
    let links = |text: &str, link: &str| {
        vec![Span {
            text: text.to_owned(),
            marks: vec![Mark::Link(link.to_owned())],
        }]
    };
    let quoted = conversations::link::path(&room(), Some(5));
    let quoted: Vec<&str> = quoted.iter().map(String::as_str).collect();
    let quoted = ducklink::mint(&session().chain_id, conversations::PROGRAM, &quoted);
    let quoted = quoted.expect("a message's link");
    let picture = super::attachments::picture_at("/shared/harbor.png".to_owned());
    let mut rows = talk.rows.borrow_mut();
    let said = rows.iter_mut().find(|row| row.seq == seq);
    said.expect("the message is there").blocks = vec![
        Block::Quote(links("Quoted message", &quoted)),
        Block::Paragraph(vec![Span {
            text: SAID.to_owned(),
            marks: Vec::new(),
        }]),
        Block::Paragraph(links(&task(7), &task(7))),
        Block::Paragraph(links(PAGE, PAGE)),
        Block::Attachment(picture),
    ];
    talk.linking.replace(vec![Linking {
        root: seq,
        seq,
        link: task(8),
    }]);
    talk.web_pages.replace(vec![LinkedPage {
        seq,
        address: PAGE.to_owned(),
        page: WebPage {
            title: PAGE_TITLE.to_owned(),
            description: None,
            picture: None,
        },
    }]);
    let works = Works::default();
    works.offers.replace(vec![7]);
    let standings = vec![(7, waits_on(7)), (8, waits_on(8))];
    works.standings.replace(standings);
    works
}

fn frames_a_thing(node: &Node) -> bool {
    matches!(node, Node::Embed { .. }) || node.children().iter().any(frames_a_thing)
}

#[test]
fn a_card_opens_once_whatever_its_message_brings_and_in_whatever_order_that_lands() {
    let root = 17;
    for (touch, is_last_first) in [(false, false), (false, true), (true, false), (true, true)] {
        let talk = talk_of(20, 3);
        let works = brings_everything(&talk, root);
        let (mut cx, _view) = unfolding_on(&talk, root, |cx| {
            cx.simulate_touch(touch);
            works.serve(cx);
            super::attachments::files_host(cx);
        });
        cx.opens_in_one_move(is_last_first);
        let texts = cx.texts();
        for brought in [SAID, "a root", "Task 7", "Task 8", PAGE_TITLE, "a reply"] {
            assert!(cx.has_text(brought), "{brought}: {texts:?}");
        }
        assert!(!frames_a_thing(cx.root()), "{texts:?}");
    }
}

#[test]
fn a_card_of_a_sealed_message_opens_once_with_all_its_words() {
    let root = 17;
    for is_last_first in [false, true] {
        let talk = talk_of(20, 3);
        talk.sealing.borrow_mut().push(room().resource);
        let (mut rows, mut replies) = (talk.rows.borrow_mut(), talk.replies.borrow_mut());
        for held in rows.iter_mut().chain(replies.iter_mut()) {
            *held = MsgRow {
                thread: held.thread,
                ..row(held.seq, 8, conversations::SEALED)
            };
        }
        drop((rows, replies));
        let (mut cx, _view) = unfolding_on(&talk, root, super::sealed::opens);
        cx.opens_in_one_move(is_last_first);
        for seq in root..root + 4 {
            let words = format!("words {seq}");
            assert!(cx.has_text(&words), "{words}: {:?}", cx.texts());
        }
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

/// A card frames every view alike and says only that it does: a link in this view's own form is told
/// no more than that.
fn by_its_own_link() -> Framing {
    let given = view::Given {
        inline: true,
        titled: true,
        ..view::Given::default()
    };
    Framing {
        given: given.to_bytes(),
        ..Framing::default()
    }
}

fn unfolds_by_its_own_link(
    talk: &Talk,
    seq: Option<u64>,
    touch: bool,
) -> (TestAppContext, Entity<Conversation>) {
    unfolds_as(by_its_own_link(), talk, seq, touch, |_| {})
}

fn unfolds_as(
    framing: Framing,
    talk: &Talk,
    seq: Option<u64>,
    touch: bool,
    prepare: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Entity<Conversation>) {
    let (mut cx, view) = unfolding_as(framing, talk, seq, touch, prepare);
    cx.run_until_parked();
    is_laid_out(&mut cx);
    (cx, view)
}

pub(super) fn unfolding_as(
    framing: Framing,
    talk: &Talk,
    seq: Option<u64>,
    touch: bool,
    prepare: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Entity<Conversation>) {
    let mut cx = TestAppContext::new();
    a_reader_of(&mut cx, talk);
    prepare(&mut cx);
    cx.simulate_touch(touch);
    let (width, height) = match touch {
        true => (342., 281.),
        false => (760., 300.),
    };
    cx.simulate_resize(width, height);
    let view = cx.open::<Conversation>();
    cx.host().stream::<HostSession>().send(session());
    cx.host().stream::<HostVisible>().send(true);
    cx.host().stream::<FramingGiven>().send(framing);
    routes(&mut cx, &room(), seq);
    (cx, view)
}

#[test]
fn a_whole_conversation_in_a_card_opens_once_in_whatever_order_its_answers_land() {
    for (touch, is_last_first) in [(false, false), (false, true), (true, false), (true, true)] {
        let talk = talk_of(20, 3);
        let works = brings_everything(&talk, 17);
        let framing = by_its_own_link();
        let (mut cx, _view) = unfolding_as(framing, &talk, None, touch, |cx| {
            works.serve(cx);
            super::attachments::files_host(cx);
        });
        cx.opens_in_one_move(is_last_first);
        assert!(cx.has_text("a root"), "{:?}", cx.texts());
    }
}

#[test]
fn a_card_reads_as_far_as_it_lists_before_it_opens_however_long_the_story_it_frames_is() {
    let given = Given {
        inline: true,
        rows: Some(1),
        ..Given::default()
    };
    for touch in [false, true] {
        let asks = [100, 800].map(|count| {
            let framing = Framing {
                given: conversations::frame::encode(&given),
                hears: true,
                layout: FrameLayout::Fit,
            };
            let talk = super::older::talk_among(10, count);
            let mut asked = None;
            let (mut cx, _view) = unfolding_as(framing, &talk, None, touch, |cx| {
                asked = Some(super::older::supplies(cx, count));
            });
            cx.opens_in_one_move(false);
            asked.expect("its rows are supplied").borrow().len()
        });
        assert_eq!(asks[0], asks[1], "of 100 rows and of 800, touch {touch}");
        assert!(asks[1] <= 2, "a screenful, and one above it: {asks:?}");
    }
}

#[test]
fn a_card_of_a_conversation_nobody_spoke_in_says_so() {
    for touch in [false, true] {
        let talk = talk_of(1, 0);
        talk.rows.borrow_mut().clear();
        let (mut cx, _view) = unfolding_as(by_its_own_link(), &talk, None, touch, |_| {});
        cx.run_until_parked();
        assert_eq!(cx.texts(), [crate::words::NO_MESSAGES], "touch {touch}");
    }
}

#[test]
fn a_link_in_this_views_own_form_shows_its_message_alone_as_tall_as_it_is() {
    for touch in [false, true] {
        let talk = a_room_of(20);
        let (cx, view) = unfolds_by_its_own_link(&talk, Some(IN_THE_CARD), touch);
        assert_eq!(listed(&view), [IN_THE_CARD]);
        assert!(cx.has_text(SAID), "{:?}", cx.texts());
        assert!(!cx.has_text("a root"), "{:?}", cx.texts());
        let frame = cx.style("chat-frame");
        assert_eq!(frame.size.height, None, "touch {touch}");
        assert_eq!(frame.max_size.height, None, "the card scrolls the rest");
    }
}

fn field(cx: &TestAppContext, touch: bool) -> bool {
    let place = room().place_key();
    let post = crate::composer::Target::Post {
        channel: place,
        thread: None,
    };
    match touch {
        true => cx.find(&format!("{}/drop", post.key())).is_some(),
        false => cx.find("chat-room-compose").is_some(),
    }
}

#[test]
fn a_whole_conversation_in_a_card_stands_at_its_newest_with_no_field() {
    use crate::threads_open::ListFit;
    for touch in [false, true] {
        let newest = 20;
        let talk = a_room_of(newest);
        let (cx, view) = unfolds_by_its_own_link(&talk, None, touch);
        assert_eq!(listed(&view).last(), Some(&newest));
        let fit = view.read(|chat| chat.list_fit(Pane::Timeline));
        assert_eq!(fit, ListFit::Shrinks, "in what the card gives it");
        assert!(!field(&cx, touch), "touch {touch}");
        for a_part_of_what_a_card_shows in [true, false] {
            let (cx, _view) = embedded_on(&talk, IN_THE_CARD, a_part_of_what_a_card_shows, |cx| {
                cx.simulate_touch(touch)
            });
            assert!(field(&cx, touch), "a page's comments are written in");
        }
    }
}

#[test]
fn a_card_of_a_whole_conversation_opens_at_its_newest_and_leaves_the_reader_where_they_stood() {
    let as_chat_frames_a_room = || Framing {
        given: conversations::frame::encode(&Given {
            inline: true,
            ..Given::default()
        }),
        hears: true,
        layout: FrameLayout::Fit,
    };
    let newest = 60;
    for touch in [false, true] {
        for framing in [as_chat_frames_a_room(), by_its_own_link()] {
            let talk = a_room_of(newest);
            let (mut cx, view) = unfolds_as(framing, &talk, None, touch, |cx| {
                cx.host().handle::<StoreGet>(|key| {
                    let stood = view::scroll::Anchor {
                        id: "m1".to_owned(),
                        seq: 1,
                        offset: 0.,
                    };
                    let is_asked = key.starts_with("scroll/");
                    Ok(is_asked.then(|| view::methods::encode(&stood)))
                });
            });
            assert_eq!(listed(&view).last(), Some(&newest), "touch {touch}");
            let landed = view.read(|chat| chat.room.as_ref().map(|room| room.landed));
            assert_eq!(landed, Some(false), "touch {touch}");
            let rows = listed(&view).len();
            super::threads::list_shows(&mut cx, 0..1);
            super::threads::list_rests_at_its_end(&mut cx, "chat-timeline", 0..rows);
            cx.run_until_parked();
            let kept = cx.host().requests::<StoreSet>();
            let mut stood = kept.iter().filter(|(key, _)| key.starts_with("scroll/"));
            assert_eq!(stood.next(), None, "touch {touch}");
        }
    }
}

#[test]
fn a_cards_one_message_is_not_marked_as_the_linked_one_and_a_reply_among_others_is() {
    let (root, reply) = (17, 19);
    let marked = |cx: &TestAppContext, seq: u64| {
        let row = format!("chat-message-m{seq}-row");
        cx.interactivity(&row).aria.description.is_some()
    };
    for touch in [false, true] {
        let talk = talk_of(20, 3);
        for named in [root, reply] {
            let (mut cx, _view) = unfolds_on(&talk, named, |cx| cx.simulate_touch(touch));
            is_laid_out(&mut cx);
            assert!(!marked(&cx, root), "a link to {named}, touch {touch}");
            assert_eq!(marked(&cx, reply), named == reply, "touch {touch}");
        }
        let (mut cx, _view) = embedded_on(&talk, root, false, |cx| cx.simulate_touch(touch));
        is_laid_out(&mut cx);
        assert!(marked(&cx, root), "in its room, touch {touch}");
    }
}

#[test]
fn the_replies_of_a_cards_message_stand_in_a_box_of_their_own() {
    use crate::threads_open::{ListFit, Tallest};
    let root = 17;
    for touch in [false, true] {
        let talk = talk_of(20, 3);
        let (mut cx, view) = unfolds_on(&talk, root, |cx| cx.simulate_touch(touch));
        is_laid_out(&mut cx);
        view.read(|chat| {
            assert_eq!(chat.list_fit(Pane::Timeline), ListFit::Whole);
            let replies = chat.list_fit(Pane::Thread(root));
            assert_eq!(replies, ListFit::Capped(Tallest::AThirdOfThePane));
        });
        let past_the_card = drawn_px(cx.style("chat-flush").margin.right).expect("how far out");
        let hung = cx.style(&format!("chat-thread-below-{root}-hung"));
        let set_in = drawn_px(hung.padding.right.map(Into::into));
        assert_eq!(
            set_in,
            Some(-past_the_card),
            "its ground ends where the words do"
        );
    }
}

/// A task or a page a card unfolds is cut off there with the whole conversation it embeds.
#[test]
fn a_conversation_embedded_by_what_a_card_shows_is_whole_and_opens_nothing_over_itself() {
    for touch in [false, true] {
        let talk = a_room_of(20);
        is_liked(&talk, IN_THE_CARD);
        let (mut cx, view) = embedded_on(&talk, IN_THE_CARD, true, |cx| cx.simulate_touch(touch));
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

/// The task a request came from holds the request's own link: opened by itself there, it would offer
/// the same answer beside the first.
#[test]
fn a_linked_thing_that_waits_for_the_reader_stays_folded_in_what_a_card_shows() {
    for in_a_card in [false, true] {
        let talk = a_room_of(20);
        let works = Works::default();
        works.offers.replace(vec![7]);
        works.standings.replace(vec![(7, waits_on(7))]);
        let mut rows = talk.rows.borrow_mut();
        let said = rows.iter_mut().find(|row| row.seq == IN_THE_CARD);
        *said.expect("the message is there") = linking(row(IN_THE_CARD, 8, ""), &task(7));
        drop(rows);
        let (mut cx, _view) = embedded_on(&talk, IN_THE_CARD, in_a_card, |cx| works.serve(cx));
        is_laid_out(&mut cx);
        assert!(cx.has_text("Task 7"), "{:?}", cx.texts());
        assert_eq!(frames_a_thing(cx.root()), !in_a_card, "{:?}", cx.texts());
    }
}

#[test]
fn a_cards_picture_is_seen_whole_at_the_message_that_holds_it() {
    let (root, reply) = (17, 19);
    for holds in [root, reply] {
        let talk = talk_of(20, 3);
        shows_a_picture(&talk, holds);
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
            cx.has_text(&crate::words::MESSAGE_DELETED),
            "{:?}",
            cx.texts()
        );
        assert!(!cx.has_text(INTRO));
    }
}
