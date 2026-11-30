//! A pressed link previews in place: nothing opens until Open, the secondary modifier opens a
//! pane at once through the host, a mention opens its profile, and closing leaves the room.
use super::*;

pub(super) fn open_the_preview(cx: &mut TestAppContext) {
    cx.run_until_parked();
    cx.simulate_click("chat-peek-open");
    cx.run_until_parked();
}

fn linked(cx: &mut TestAppContext, view: &Entity<Chat>) -> &'static str {
    cx.update(view, |chat, _, cx| {
        let mut linked = parsed_row(3, 7, "read [the docs](https://docs.example/quinn) first");
        linked.message_id = "linked".into();
        let room = chat.room.as_mut().unwrap();
        room.messages.ready_mut().unwrap().push(linked);
        cx.notify();
    });
    cx.run_until_parked();
    "chat-message-linked-block-0"
}

#[test]
fn a_plain_press_previews_the_link_and_only_open_leaves_the_room() {
    let (mut cx, view) = opened();
    let key = linked(&mut cx, &view);
    cx.simulate_rich_click(key, 0);
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<view::methods::LinkPress>(),
        ["https://docs.example/quinn"]
    );
    assert!(cx.host().requests::<view::methods::LinkOpen>().is_empty());
    assert!(cx.has_text("docs.example"), "{:?}", cx.texts());
    assert!(cx.has_text("Open separately"));
    cx.simulate_click("chat-peek-open");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<view::methods::LinkOpen>(),
        ["https://docs.example/quinn"]
    );
    assert!(cx.find("chat-peek").is_none(), "opening closes the preview");
}

#[test]
fn the_preview_opens_its_link_in_a_new_pane_and_closes_on_back() {
    let (mut cx, view) = opened();
    let key = linked(&mut cx, &view);
    cx.simulate_rich_click(key, 0);
    cx.run_until_parked();
    cx.simulate_click("chat-peek-pane");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<view::methods::LinkPane>(),
        ["https://docs.example/quinn"]
    );
    cx.simulate_rich_click(key, 0);
    cx.run_until_parked();
    assert!(cx.find("chat-peek").is_some());
    cx.update(&view, |chat, _, cx| {
        chat.back(cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-peek").is_none());
    assert!(cx.host().requests::<view::methods::LinkOpen>().is_empty());
}

#[test]
fn a_press_the_host_opened_in_a_pane_shows_no_preview() {
    let (mut cx, view) = opened();
    let key = linked(&mut cx, &view);
    cx.host()
        .handle::<view::methods::LinkPress>(|_| Ok(view::methods::Pressed::Opened));
    cx.simulate_rich_click(key, 0);
    cx.run_until_parked();
    assert!(cx.find("chat-peek").is_none());
    assert!(cx.host().requests::<view::methods::LinkOpen>().is_empty());
}

#[test]
fn a_chat_message_previews_as_chat_draws_it_its_mentions_named_and_paragraphs_apart() {
    let (mut cx, view) = opened();
    let mention = conversations::Span {
        text: "<@8>".into(),
        marks: vec![conversations::Mark::Mention(Principal::Account(8))],
    };
    let greeting = conversations::Span {
        text: "hello ".into(),
        marks: Vec::new(),
    };
    let said = vec![
        conversations::Block::Paragraph(vec![greeting, mention]),
        conversations::Block::paragraph("second paragraph"),
    ];
    answer_both(
        &cx.host(),
        rooms_alone(move |query| {
            Ok(match query {
                Asked::Talk(conversations::Query::Quotes { sources, .. }) => {
                    Answer::Talk(conversations::Reply::Quoted(page(
                        sources
                            .into_iter()
                            .map(|source| {
                                let quoted = MsgRow {
                                    blocks: said.clone(),
                                    ..row(5, 7, "")
                                };
                                (source, Some(quoted))
                            })
                            .collect(),
                    )))
                }
                query => chat_reply(query),
            })
        }),
    );
    cx.update(&view, |chat, _, cx| {
        let text = "see [the message](duck://testnet-0a1b2c3d/chat/general/5)";
        let mut linked = parsed_row(3, 7, text);
        linked.message_id = "linked".into();
        let room = chat.room.as_mut().unwrap();
        room.messages.ready_mut().unwrap().push(linked);
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_rich_click("chat-message-linked-block-0", 0);
    cx.run_until_parked();
    let named = cx.update(&view, |chat, _, _| {
        let unnamed = conversations::view::Names::empty();
        let names = chat.names.ready().unwrap_or(&unnamed);
        names.mention(&Principal::Account(8)).to_string()
    });
    let texts = cx.texts();
    let greeted = format!("hello {named}");
    assert!(
        texts.iter().any(|text| text.contains(&greeted)),
        "{texts:?}"
    );
    assert!(texts.iter().all(|text| !text.contains("<@8>")), "{texts:?}");
    assert!(
        cx.find("chat-peek-said-1").is_some(),
        "each paragraph is its own block"
    );
}

#[test]
fn the_composer_keeps_the_keys_a_preview_handed_back() {
    let (mut cx, view) = opened();
    linked(&mut cx, &view);
    cx.update(&view, |chat, _, cx| {
        chat.press_link("https://docs.example/quinn".into(), cx)
    });
    cx.run_until_parked();
    assert!(cx.find("chat-peek").is_some());
    cx.simulate_focus("draft-general/editor");
    cx.update(&view, |chat, _, cx| {
        chat.close_peek();
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("chat-peek").is_none());
    assert_eq!(
        cx.focused().and_then(view::wire::Node::key),
        Some("draft-general/editor"),
        "the draft keeps the keys once the preview closes"
    );
}
