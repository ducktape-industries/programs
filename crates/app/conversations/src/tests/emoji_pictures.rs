//! A custom emoji's picture: held while the emoji stands, held by an upgrade for the emoji added
//! before it, and refused while the network holds no such blob.
use ::program::{BlobId, HashKind, MockHost, code};

use super::attachments::held;
use super::{ADA, Talk};
use crate::custom_emoji::hold_page;
use crate::state::{EMOJIS, HANDING};
use crate::{Emoji, Op};

const NOWHERE: BlobId = BlobId::Sha256([9; 32]);

fn with_no_history_to_come() -> Talk {
    let mut chat = Talk::default();
    HANDING.remove(&chat.next(&ADA), &super::rooms::ROOMS.to_owned());
    chat
}

fn upload_line(name: &str) -> Vec<u8> {
    format!("upload/{name}/").into_bytes()
}

fn uploaded(chat: &Talk, name: &str) -> BlobId {
    chat.store
        .exec(MockHost::env("upload"))
        .blob_put_on(
            HashKind::Sha256,
            "emoji",
            name.as_bytes(),
            upload_line(name),
        )
        .unwrap()
}

fn the_upload_lets_go(chat: &Talk, name: &str) {
    chat.store
        .exec(MockHost::env("upload"))
        .blob_release_lines(upload_line(name));
}

fn add(name: &str, image: BlobId) -> Op {
    Op::AddEmoji {
        name: name.into(),
        image,
    }
}

fn remove(name: &str) -> Op {
    Op::RemoveEmoji { name: name.into() }
}

#[test]
fn an_emoji_keeps_its_picture_until_it_is_removed() {
    let mut chat = with_no_history_to_come();
    let duck = uploaded(&chat, "duck");
    let ducky = uploaded(&chat, "ducky");
    chat.ok(&ADA, add("duck", duck));
    chat.ok(&ADA, add("ducky", ducky));
    the_upload_lets_go(&chat, "duck");
    the_upload_lets_go(&chat, "ducky");
    assert!(held(&chat, &duck), "the emoji holds it past its upload");
    chat.ok(&ADA, remove("duck"));
    assert!(!held(&chat, &duck), "gone with the emoji");
    assert!(held(&chat, &ducky), "a name that begins another is not it");
}

#[test]
fn an_emoji_names_no_blob_the_network_lacks() {
    let mut chat = with_no_history_to_come();
    assert_eq!(chat.refused(&ADA, add("ghost", NOWHERE)), code::NOT_FOUND);
    assert!(!EMOJIS.has(&chat.next(&ADA), &"ghost".to_owned()));
}

#[test]
fn an_upgrade_holds_the_pictures_added_before_it_and_passes_over_a_lost_one() {
    let mut chat = with_no_history_to_come();
    let duck = uploaded(&chat, "duck");
    let goose = uploaded(&chat, "goose");
    for (name, image) in [("duck", duck), ("ghost", NOWHERE), ("goose", goose)] {
        let emoji = Emoji {
            name: name.into(),
            image,
            added_by: ADA,
            added_at: 0,
        };
        EMOJIS.put(&chat.next(&ADA), &emoji.name, &emoji);
    }
    let mut after = None;
    loop {
        after = hold_page(&chat.next(&ADA), after, 1).unwrap();
        if after.is_none() {
            break;
        }
    }
    the_upload_lets_go(&chat, "duck");
    the_upload_lets_go(&chat, "goose");
    assert!(held(&chat, &duck));
    assert!(held(&chat, &goose));
    assert!(EMOJIS.has(&chat.next(&ADA), &"ghost".to_owned()));
}
