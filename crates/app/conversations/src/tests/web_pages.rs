//! What a web page a message links says of itself: shown by the message's author, read by its seq, and
//! kept with its picture for as long as the message writes that link.
use ::program::{BlobId, HashKind, MockHost, code};
use abi::open::Open;

use super::attachments::held;
use super::*;
use crate::{LinkedPage, PagePicture, WEB_PICTURE, WebPage};

const PAGE: &str = "https://example.com/post";
const OTHER: &str = "https://b.example/";

fn titled(title: &str) -> WebPage {
    WebPage {
        title: title.into(),
        description: None,
        picture: None,
    }
}

fn pictured(title: &str, blob: BlobId) -> WebPage {
    let picture = PagePicture {
        blob,
        width: 720,
        height: 378,
    };
    WebPage {
        picture: Some(picture),
        ..titled(title)
    }
}

fn upload_line(bytes: &[u8]) -> Vec<u8> {
    [b"upload/", bytes, b"/"].concat()
}

fn uploaded(chat: &Talk, bytes: &[u8]) -> BlobId {
    chat.store
        .exec(MockHost::env("upload"))
        .blob_put_on(HashKind::Sha256, WEB_PICTURE, bytes, upload_line(bytes))
        .unwrap()
}

fn the_upload_lets_go(chat: &Talk, bytes: &[u8]) {
    chat.store
        .exec(MockHost::env("upload"))
        .blob_release_lines(upload_line(bytes));
}

fn show(seq: u64, address: &str, page: Option<WebPage>) -> Op {
    Op::ShowWebPage {
        resource: room(GENERAL),
        seq,
        address: address.into(),
        page: page.map(Open::from),
    }
}

fn edit(seq: u64, text: &str) -> Op {
    Op::Edit {
        resource: room(GENERAL),
        seq,
        blocks: parse_message(text),
        base_rev: None,
    }
}

fn pages(chat: &mut Talk, seqs: &[u64]) -> Vec<(u64, String, WebPage)> {
    let asked = Query::WebPages {
        resource: room(GENERAL),
        seqs: seqs.to_vec(),
    };
    let Reply::WebPages(pages) = chat.ask(asked) else {
        panic!("WebPages answers WebPages");
    };
    let read = pages.iter().map(|page| page.read().unwrap());
    read.map(|LinkedPage { seq, address, page }| (seq, address, page))
        .collect()
}

#[test]
fn a_linked_page_is_shown_beside_its_message_replaced_and_taken_off() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&ADA, "m1", &format!("read {PAGE} and {OTHER}"), None);
    chat.post(&BO, "m2", "hello", None);
    assert!(pages(&mut chat, &[1, 2]).is_empty());
    chat.ok(&ADA, show(1, PAGE, Some(titled("A post"))));
    chat.ok(&ADA, show(1, OTHER, Some(titled("Another"))));
    let both = [
        (1, PAGE.to_owned(), titled("A post")),
        (1, OTHER.to_owned(), titled("Another")),
    ];
    assert_eq!(pages(&mut chat, &[1, 2]), both);
    chat.ok(&ADA, show(1, PAGE, Some(titled("The post, retitled"))));
    chat.ok(&ADA, show(1, OTHER, None));
    let one = [(1, PAGE.to_owned(), titled("The post, retitled"))];
    assert_eq!(pages(&mut chat, &[1]), one);
    chat.ok(&ADA, show(1, OTHER, None));
}

#[test]
fn a_page_is_shown_only_under_a_message_that_writes_its_address_as_a_link() {
    let mut chat = Talk::with_room(Posting::Anyone);
    let written = "the [post](https://example.com/post), `https://b.example/`, http://c.example/";
    chat.post(&ADA, "m1", written, None);
    let addresses = [
        PAGE,
        OTHER,
        "http://c.example/",
        "https://example.com/unsaid",
    ];
    for address in addresses {
        let shown = show(1, address, Some(titled("Unsaid")));
        assert_eq!(chat.refused(&ADA, shown), code::INVALID_INPUT, "{address}");
    }
    let nowhere = show(9, PAGE, Some(titled("Nowhere")));
    assert_eq!(chat.refused(&ADA, nowhere), code::NOT_FOUND);
}

#[test]
fn a_picture_is_held_while_its_page_is_shown() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&ADA, "m1", PAGE, None);
    let (first, second) = (uploaded(&chat, b"first"), uploaded(&chat, b"second"));
    chat.ok(&ADA, show(1, PAGE, Some(pictured("A post", first))));
    the_upload_lets_go(&chat, b"first");
    chat.ok(&ADA, show(1, PAGE, Some(pictured("Retitled", first))));
    assert!(held(&chat, &first), "the page holds it past its upload");
    chat.ok(&ADA, show(1, PAGE, Some(pictured("Redrawn", second))));
    the_upload_lets_go(&chat, b"second");
    assert!(!held(&chat, &first), "another picture took its place");
    assert!(held(&chat, &second));
    chat.ok(&ADA, show(1, PAGE, None));
    assert!(!held(&chat, &second), "gone with the page");
    let lost = pictured("Lost", BlobId::Sha256([9; 32]));
    assert_eq!(
        chat.refused(&ADA, show(1, PAGE, Some(lost))),
        code::NOT_FOUND
    );
}

#[test]
fn an_edit_keeps_the_pages_it_still_links_and_a_delete_keeps_none() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.post(&ADA, "m1", &format!("{PAGE} {OTHER}"), None);
    let kept = uploaded(&chat, b"kept");
    let dropped = uploaded(&chat, b"dropped");
    chat.ok(&ADA, show(1, PAGE, Some(pictured("Kept", kept))));
    chat.ok(&ADA, show(1, OTHER, Some(pictured("Dropped", dropped))));
    the_upload_lets_go(&chat, b"kept");
    the_upload_lets_go(&chat, b"dropped");
    chat.ok(&BO, react(1, "👍", true));
    chat.ok(&ADA, edit(1, &format!("only {PAGE} now")));
    let left = [(1, PAGE.to_owned(), pictured("Kept", kept))];
    assert_eq!(pages(&mut chat, &[1]), left);
    assert!(!held(&chat, &dropped));
    chat.ok(&ADA, edit(1, &format!("{PAGE} {OTHER} again")));
    assert_eq!(
        pages(&mut chat, &[1]),
        left,
        "a page said before is read anew"
    );
    chat.ok(&ADA, delete(1));
    assert!(pages(&mut chat, &[1]).is_empty());
    assert!(!held(&chat, &kept));
    let late = show(1, PAGE, Some(titled("Late")));
    assert_eq!(chat.refused(&ADA, late), code::WRONG_STATE);
}
