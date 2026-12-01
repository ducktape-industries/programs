//! A conversation's link, made and read by `link`: the program in one segment or two, each part
//! as `kind:id`, a seq only when the link names a message, and chat's older forms around it.
use super::*;
use crate::link;

fn page_block(seq: Option<u64>) -> (Address, Vec<String>) {
    let page = Resource::new("ducktape-industries/pages", "page", "7");
    let at = Address::at(page, vec![Part::new("block", "5"), Part::new(MESSAGE, "2")]);
    let path = link::path(&at, seq);
    (at, path)
}

fn read(path: &[String]) -> Option<(Address, Option<u64>)> {
    link::of(&path.iter().map(String::as_str).collect::<Vec<_>>())
}

#[test]
fn a_link_reads_back_as_the_address_and_seq_it_was_made_from() {
    let (at, with_seq) = page_block(Some(3));
    assert_eq!(
        with_seq,
        [
            "@ducktape-industries",
            "pages",
            "page",
            "7",
            "block:5",
            "message:2",
            "3"
        ]
    );
    assert_eq!(read(&with_seq), Some((at.clone(), Some(3))));
    let (_, without_seq) = page_block(None);
    assert_eq!(read(&without_seq), Some((at, None)));
    let room = Address::of(room(GENERAL));
    assert_eq!(link::path(&room, None), [ROOMS, KIND, GENERAL]);
    assert_eq!(read(&link::path(&room, Some(4))), Some((room, Some(4))));
}

#[test]
fn a_path_that_names_no_valid_address_reads_as_none() {
    for path in [
        &[][..],
        &["rooms", "room"][..],
        &["@ducktape-industries", "pages", "page"][..],
        &["rooms", "Room", "general"][..],
        &["rooms", "room", "general", "block"][..],
        &["rooms", "room", "general", "block:5", "three"][..],
    ] {
        assert_eq!(link::of(path), None, "{path:?}");
    }
}

#[test]
fn chat_s_older_links_read_by_their_own_form_and_need_a_seq() {
    let (at, path) = page_block(Some(3));
    let embedded = link::chat_path(link::CHAT_EMBEDDED, &at, 3);
    assert_eq!(embedded[0], "embed");
    assert_eq!(embedded[1..], path[..]);
    let embedded: Vec<&str> = embedded.iter().map(String::as_str).collect();
    assert_eq!(
        link::of_chat(link::CHAT_EMBEDDED, &embedded),
        Some((at.clone(), 3))
    );
    assert_eq!(link::of_chat(link::CHAT_AT, &embedded), None);
    let at_form = link::chat_path(link::CHAT_AT, &at, 3);
    let at_form: Vec<&str> = at_form.iter().map(String::as_str).collect();
    assert_eq!(link::of_chat(link::CHAT_AT, &at_form), Some((at, 3)));
    let without_seq = ["at", "rooms", "room", "general"];
    assert_eq!(link::of_chat(link::CHAT_AT, &without_seq), None);
}
