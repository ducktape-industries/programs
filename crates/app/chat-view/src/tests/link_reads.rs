//! A bare link's content, read with `link.read`, shows under its message where no embed draws it.
use super::*;
use crate::previews::LinkShown;
use view::methods::{LinkContent, LinkRead, NamedChanges};

const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x03, 0x08, 0x06, 0x00, 0x00, 0x00,
];

const LINK: &str = "duck://testnet-0a1b2c3d/egress/fs/a.png";

fn answered(
    content_type: &'static str,
    bytes: &'static [u8],
) -> impl Fn(view::methods::LinkAsk) -> Result<LinkContent, view::host::Error> {
    move |ask| {
        assert_eq!(ask.link, LINK);
        let end = usize::try_from(ask.limit)
            .unwrap_or(usize::MAX)
            .min(bytes.len());
        Ok(LinkContent {
            status: 206,
            content_type: Some(content_type.to_owned()),
            total: Some(bytes.len() as u64),
            body: bytes[..end].to_vec(),
            next: (end < bytes.len()).then_some(end as u64),
        })
    }
}

fn linked(chat: &mut Chat, host_draws_embeds: bool) {
    chat.host_draws_embeds = host_draws_embeds;
    let mut message = row(1, 7, LINK);
    message.message_id = "linked".into();
    message.blocks = conversations::parse_message(LINK);
    chat.room.as_mut().unwrap().messages = super::ready(vec![message]);
}

#[test]
fn a_bare_links_picture_is_read_whole_and_shown() {
    let (mut cx, view) = opened();
    cx.host().handle::<LinkRead>(answered("image/png", PNG));
    let _changes = cx.host().stream::<NamedChanges>();
    cx.update(&view, |chat, _, cx| {
        linked(chat, false);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<LinkRead>().len(),
        1,
        "a picture inside the first read is read once"
    );
    view.read(|chat| {
        let shown = chat.link_shown(LINK);
        assert!(matches!(
            shown,
            Some(LinkShown::Picture { size: (2, 3), .. })
        ));
    });
    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<LinkRead>().len(),
        1,
        "a redraw reads nothing again"
    );
}

#[test]
fn a_bare_link_an_embed_draws_is_neither_read_nor_carded() {
    let (mut cx, view) = opened();
    cx.host().handle::<LinkRead>(answered("image/png", PNG));
    let _changes = cx.host().stream::<NamedChanges>();
    cx.update(&view, |chat, _, cx| {
        linked(chat, true);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        cx.host().requests::<LinkRead>().is_empty(),
        "the embed owns what is drawn under the link"
    );
    view.read(|chat| assert!(chat.link_shown(LINK).is_none()));
    assert_eq!(
        unfolded(&mut cx, "chat-message-linked-block-0-embed-0").as_deref(),
        Some(LINK)
    );
}

#[test]
fn a_refused_read_is_asked_again_once_the_session_changes() {
    let (mut cx, view) = opened();
    cx.host().handle::<LinkRead>(|_| {
        Err(view::host::Error::new(
            view::methods::refusal::SESSION_LOCKED,
            "locked",
        ))
    });
    let _changes = cx.host().stream::<NamedChanges>();
    cx.update(&view, |chat, _, cx| {
        linked(chat, false);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<LinkRead>().len(), 1);
    cx.host()
        .handle::<LinkRead>(answered("text/plain", b"read once unlocked"));
    cx.update(&view, |chat, _, cx| {
        let mut next = chat.session.clone();
        next.connected = !next.connected;
        chat.session_changed(next, cx);
    });
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<LinkRead>().len(), 2);
    view.read(|chat| {
        assert!(matches!(
            chat.link_shown(LINK),
            Some(LinkShown::Text(said)) if said == "read once unlocked"
        ));
    });
}

#[test]
fn a_bare_links_text_shows_under_its_message() {
    let (mut cx, view) = opened();
    cx.host()
        .handle::<LinkRead>(answered("text/plain", b"hello from a shared folder"));
    let _changes = cx.host().stream::<NamedChanges>();
    cx.update(&view, |chat, _, cx| {
        linked(chat, false);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.contains("hello from a shared folder")),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_link_nothing_reads_shows_nothing_more() {
    let (mut cx, view) = opened();
    let _changes = cx.host().stream::<NamedChanges>();
    cx.update(&view, |chat, _, cx| {
        linked(chat, false);
        chat.settle(crate::settle::Moved::ALL, cx);
        cx.notify();
    });
    cx.run_until_parked();
    view.read(|chat| assert!(chat.link_shown(LINK).is_none()));
    assert_eq!(cx.host().requests::<LinkRead>().len(), 1);
}
