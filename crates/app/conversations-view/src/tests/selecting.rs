//! Words of a message held on a phone are chosen in a field that is only read, opened with all of them
//! chosen. Copy and Quote take what is chosen, and a quote of a part shows that part alone, under the
//! name of who said it, wherever the message holds it.
use super::again::clicks;
use super::*;
use crate::composer::{Draft, Target};
use crate::quoting::Quoting;
use conversations::frame::{POST, PostAsk};
use conversations::{Block, Mark, Op, Span};
use view::methods::{ClipboardWrite, FrameAsk, HostMethods};
use view::wire::Node;

const SELECT: &str = "chat-actions-select";
const WORDS: &str = "chat-select-words";
const COPY: &str = "chat-select-copy";
const QUOTE: &str = "chat-select-quote";
const ASKED: &str = "Could you send the invoice by Friday?";
const THANKS: &str = "Thanks, @grace";

fn asked() -> MsgRow {
    MsgRow {
        blocks: vec![Block::paragraph(ASKED), Block::paragraph(THANKS)],
        ..row(4, 8, "")
    }
}

fn link_to(seq: u64) -> String {
    links::message_link(&session().chain_id, &place(), seq).expect("a message's link")
}

fn reference(seq: u64) -> Block {
    Block::Quote(vec![Span {
        text: "Quoted message".into(),
        marks: vec![Mark::Link(link_to(seq))],
    }])
}

fn line(words: &str) -> Block {
    Block::Quote(vec![Span::plain(words)])
}

fn on_a_phone(row: MsgRow) -> (TestAppContext, Entity<Conversation>, Talk) {
    let talk = Talk::new();
    talk.rows.borrow_mut().push(row);
    let (mut cx, view, talk) = open_on(talk, |_| {});
    attachments::on_a_phone(&mut cx);
    (cx, view, talk)
}

fn held(cx: &mut TestAppContext) {
    lifted::held(cx, "m4");
    lifted::laid(cx);
}

fn chosen_from() -> (TestAppContext, Entity<Conversation>, Talk) {
    let (mut cx, view, talk) = on_a_phone(asked());
    held(&mut cx);
    clicks(&mut cx, SELECT);
    (cx, view, talk)
}

fn chooses(cx: &mut TestAppContext, words: &str) {
    let all = cx.field_text(WORDS).expect("the words of the message");
    let at = all.find(words).expect("words the message has");
    cx.simulate_select(WORDS, at..at + words.len());
    cx.run_until_parked();
}

fn takes_a_press(cx: &TestAppContext, on: &str) -> bool {
    cx.interactivity(on).aria.disabled != Some(true)
}

fn draft_quotes(view: &Entity<Conversation>) -> Option<Quoting> {
    let target = Target::Post {
        channel: place(),
        thread: None,
    };
    view.read(|chat| chat.drafts.get(&target.key())?.quote.clone())
}

#[test]
fn the_words_open_all_chosen_and_copy_takes_the_ones_chosen_then() {
    let (mut cx, view, _) = chosen_from();
    assert_eq!(cx.field_text(WORDS), Some(format!("{ASKED}\n{THANKS}")));
    let Node::Field { options, .. } = cx.node(WORDS) else {
        panic!("the words are in a field");
    };
    assert!(
        options.caret_only,
        "the host draws no box around words only read"
    );
    view.read(|chat| {
        let field = chat.menu.as_ref().and_then(|menu| menu.words.as_ref());
        assert_eq!(
            field.expect("a field").selected(),
            format!("{ASKED}\n{THANKS}")
        );
    });
    chooses(&mut cx, "the invoice");
    clicks(&mut cx, COPY);
    assert_eq!(cx.host().requests::<ClipboardWrite>(), ["the invoice"]);
    assert!(cx.find(WORDS).is_none(), "the sheet is put away");
}

#[test]
fn words_chosen_are_quoted_alone_under_who_said_them() {
    let (mut cx, view, talk) = chosen_from();
    let part = format!("by Friday?\n{THANKS}");
    chooses(&mut cx, &part);
    clicks(&mut cx, QUOTE);
    assert!(cx.find(WORDS).is_none(), "the sheet is put away");
    let link = link_to(4);
    let words = part.clone();
    assert_eq!(draft_quotes(&view), Some(Quoting::Part { link, words }));
    let said = format!("ada · {part}");
    assert!(cx.has_text(&said), "{:?}", cx.texts());
    clicks(&mut cx, "send");
    let posted = talk.posted.borrow();
    let blocks = posted.iter().find_map(|op| match op {
        Op::Post { blocks, .. } => Some(blocks.clone()),
        _ => None,
    });
    let quote = vec![reference(4), line("by Friday?"), line(THANKS)];
    assert_eq!(blocks, Some(quote), "a name in it calls nobody");
}

#[test]
fn a_part_of_a_sealed_message_is_chosen_here_and_posted_through_its_embedder_alone() {
    let (mut cx, view, _) = sealed::on_a(true, sealed::sealed_talk(), sealed::opens);
    lifted::held(&mut cx, "m2");
    lifted::laid(&mut cx);
    clicks(&mut cx, SELECT);
    chooses(&mut cx, "words");
    clicks(&mut cx, QUOTE);
    let quote = Quoting::Part {
        link: link_to(2),
        words: "words".into(),
    };
    assert_eq!(draft_quotes(&view), Some(quote));
    assert!(cx.has_text("ada · words"), "{:?}", cx.texts());
    clicks(&mut cx, "send");
    let asked = cx.host().requests::<FrameAsk>();
    let mut posts = asked.iter().filter(|ask| ask.kind == POST);
    let post = posts.next().expect("the words go to be sealed");
    let post: PostAsk = borsh::from_slice(&post.body).expect("the post decodes");
    assert_eq!(post.blocks, [reference(2), line("words")]);
    assert!(posts.next().is_none());
    let read = cx.host().requests::<Ask<conversations::Conversations>>();
    assert!(
        !read
            .iter()
            .any(|ask| matches!(ask, conversations::Query::Quotes { .. }))
    );
    let sent = cx.host().requests::<Submit<conversations::Conversations>>();
    assert!(!sent.iter().any(|op| matches!(op, Op::Post { .. })));
}

#[test]
fn a_quote_of_all_the_words_is_a_quote_of_the_message() {
    let (mut cx, view, _) = chosen_from();
    clicks(&mut cx, QUOTE);
    assert_eq!(draft_quotes(&view), Some(Quoting::Whole(link_to(4))));
}

#[test]
fn the_quote_keeps_its_link_in_a_draft_and_only_a_part_adds_words_beside_it() {
    let whole = Quoting::Whole(link_to(4));
    let words = format!("by Friday?\n\n{THANKS}");
    let part = Quoting::Part {
        link: link_to(4),
        words: words.clone(),
    };
    for quote in [&whole, &part] {
        let draft = Draft {
            quote: Some(quote.clone()),
            ..Draft::default()
        };
        let kept = serde_json::to_value(&draft).unwrap();
        assert_eq!(kept["quote"], link_to(4));
        let chosen = kept.get("quoted_words").and_then(|words| words.as_str());
        assert_eq!(chosen, (quote == &part).then_some(words.as_str()));
        let read: Draft = serde_json::from_value(kept).unwrap();
        assert_eq!(read.quote, draft.quote);
    }
    let reference = format!("> [Quoted message]({})", link_to(4));
    assert_eq!(whole.typed(), reference);
    let lines = format!("{reference}\n> by Friday?\n> {THANKS}");
    assert_eq!(part.typed(), lines);
}

#[test]
fn nothing_is_taken_where_nothing_is_chosen() {
    let (mut cx, _view, _) = chosen_from();
    assert!(takes_a_press(&cx, COPY) & takes_a_press(&cx, QUOTE));
    cx.simulate_select(WORDS, 5..5);
    cx.run_until_parked();
    assert!(!takes_a_press(&cx, COPY) & !takes_a_press(&cx, QUOTE));
}

#[test]
fn back_and_a_drag_down_put_the_words_away_and_so_does_the_message_as_it_is_deleted() {
    let ways: [fn(&mut TestAppContext, &Talk); 3] = [
        |cx, _| cx.simulate_back(),
        |cx, _| cx.simulate_dismiss("chat-select-sheet"),
        |cx, talk| {
            talk.rows.borrow_mut()[3].deleted = true;
            moved(cx);
        },
    ];
    for leaves in ways {
        let (mut cx, view, talk) = chosen_from();
        assert!(cx.find(WORDS).is_some());
        leaves(&mut cx, &talk);
        cx.run_until_parked();
        assert!(cx.find(WORDS).is_none());
        view.read(|chat| assert!(chat.menu.is_none()));
    }
}

#[test]
fn the_words_stay_as_they_opened_while_the_message_is_edited() {
    let (mut cx, _view, talk) = chosen_from();
    talk.rows.borrow_mut()[3].blocks = vec![Block::paragraph("Never mind")];
    moved(&mut cx);
    assert_eq!(cx.field_text(WORDS), Some(format!("{ASKED}\n{THANKS}")));
}

#[test]
fn select_is_offered_for_words_alone_and_by_an_app_that_selects_them() {
    let picture = Block::Attachment(attachments::picture_at("/shared/a.png".into()));
    let offers = [
        (asked(), true),
        (
            MsgRow {
                blocks: vec![picture],
                ..asked()
            },
            false,
        ),
    ];
    for (row, is_offered) in offers {
        let (mut cx, _view, _) = on_a_phone(row);
        held(&mut cx);
        clicks(&mut cx, "chat-actions-more");
        assert_eq!(cx.find(SELECT).is_some(), is_offered, "{:?}", cx.texts());
    }
    let talk = Talk::new();
    talk.rows.borrow_mut().push(asked());
    let (mut cx, _view, _) = open_on(talk, |cx| {
        cx.host().handle::<HostMethods>(|()| {
            let kinds = view::methods::ALL.iter().map(|kind| (*kind).to_owned());
            Ok(view::methods::Hosted {
                level: view::wire::READ_SELECT_LEVEL - 1,
                kinds: kinds.collect(),
            })
        });
    });
    attachments::on_a_phone(&mut cx);
    held(&mut cx);
    clicks(&mut cx, "chat-actions-more");
    assert!(cx.find(SELECT).is_none(), "an older app lays no handles");
}

#[test]
fn select_stands_in_the_row_while_it_fits_there_and_else_first_under_more() {
    let (mut cx, _view, _) = on_a_phone(asked());
    held(&mut cx);
    assert!(menus::holds(cx.node("chat-actions-cells"), SELECT));
    cx.simulate_resize(180., 640.);
    cx.run_until_parked();
    cx.simulate_bounds("chat-lifted-row", (0., 300.), (180., 60.));
    cx.simulate_bounds("chat-lifted-room", (0., 100.), (180., 540.));
    cx.run_until_parked();
    assert!(cx.find(SELECT).is_none(), "it would open a line of its own");
    clicks(&mut cx, "chat-actions-more");
    assert!(menus::holds(cx.node("chat-lifted-rest"), SELECT));
    clicks(&mut cx, SELECT);
    assert!(cx.find(WORDS).is_some());
}

fn said(node: &Node) -> String {
    match node {
        Node::RichText { text, .. } => text.clone(),
        Node::Text(text) => text.content.clone(),
        _ => node.children().iter().map(said).collect(),
    }
}

fn drawn(blocks: Vec<Block>, touch: bool) -> (Vec<String>, Vec<String>) {
    let talk = Talk::new();
    talk.rows.borrow_mut().push(asked());
    talk.rows.borrow_mut().push(MsgRow {
        blocks,
        ..row(5, 7, "")
    });
    let (mut cx, _view, _) = open_on(talk, |_| {});
    cx.simulate_touch(touch);
    cx.run_until_parked();
    let source = crate::quoting::QUOTED_SOURCE;
    let says = |cx: &TestAppContext, at: &str| {
        let key = format!("chat-message-m5-block-{at}");
        cx.find(&key).map(said)
    };
    let card = |at| says(&cx, &format!("0{source}-block-{at}"));
    let under = |at: usize| says(&cx, &at.to_string());
    let card = (0..4).filter_map(card).collect();
    (card, (1..6).filter_map(under).collect())
}

#[test]
fn a_card_shows_the_words_quoted_where_its_message_holds_them_and_all_of_it_where_not() {
    let whole = [ASKED, THANKS].map(str::to_owned);
    for touch in [true, false] {
        let part = vec![reference(4), line("the invoice"), Block::paragraph("Yes")];
        let (card, under) = drawn(part, touch);
        assert_eq!(card, ["the invoice"], "touch: {touch}");
        assert_eq!(under, ["Yes"], "touch: {touch}");
        let lines = vec![reference(4), line("by Friday?"), line(THANKS)];
        assert_eq!(
            drawn(lines, touch),
            (vec!["by Friday?".into(), THANKS.into()], vec![])
        );
        let never_said = vec![reference(4), line("no hurry"), Block::paragraph("Yes")];
        let (card, under) = drawn(never_said, touch);
        assert_eq!(card, whole, "touch: {touch}: nobody is made to say it");
        assert_eq!(under, ["no hurry", "Yes"], "touch: {touch}");
        let own_line = vec![reference(4), line("the invoice"), line("which one?")];
        let (card, under) = drawn(own_line, touch);
        assert_eq!(
            (card, under),
            (vec!["the invoice".into()], vec!["which one?".into()])
        );
        let lines = vec![
            reference(4),
            line("by Friday?"),
            line(THANKS),
            line("Yes"),
            line(ASKED),
        ];
        let (card, under) = drawn(lines, touch);
        assert_eq!(card, ["by Friday?", THANKS]);
        assert_eq!(
            under,
            ["Yes", ASKED],
            "the first line not in the source ends the part"
        );
        let (card, under) = drawn(vec![reference(4), reference(99)], touch);
        assert_eq!(
            card, whole,
            "touch: {touch}: another quote is no part of it"
        );
        assert_eq!(under.len(), 1, "touch: {touch}");
    }
}
