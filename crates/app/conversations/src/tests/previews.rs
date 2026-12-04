//! Link previews of a conversation's messages, by the path [program, kind, id, seq], are reader
//! scoped and page through the paths they are asked.
use super::*;

fn private_and_public() -> Talk {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.store.identity(identity_contract::mock::Roster {
        keys: (1u64..=7).map(|n| (n.to_be_bytes().to_vec(), n)).collect(),
        profiles: roster().into_iter().map(|p| (p.number, p)).collect(),
    });
    let dm = talk.open_dm(1, 2);
    talk.ok(&ADA, post(&dm, "private", "secret", None));
    talk.ok(&ADA, post(GENERAL, "public", "one\ntwo\nthree", None));
    talk
}

fn path(id: &str, seq: Option<&str>) -> Vec<String> {
    let mut path = vec![ROOMS.to_owned(), KIND.to_owned(), id.to_owned()];
    path.extend(seq.map(str::to_owned));
    path
}

#[test]
fn link_previews_are_reader_scoped_and_bounded() {
    let talk = private_and_public();
    let private = path("dm-1-2", Some("1"));
    let public = path(GENERAL, Some("1"));
    let paths = vec![private.clone(), public.clone()];
    let labels = |who: &Principal| -> std::collections::BTreeMap<_, _> {
        let reader = talk.env(signer(who), None);
        conformance::labels::read::<crate::Conversations>(&talk.store, reader, &paths, 1)
            .into_iter()
            .collect()
    };
    let outsider = labels(&CY);
    assert!(outsider[&private].is_none());
    let shown = outsider[&public].as_deref().unwrap();
    assert!(shown.contains("one"));
    assert!(!shown.contains("two"));
    assert!(labels(&BO)[&private].as_deref().unwrap().contains("secret"));
}

#[test]
fn a_link_preview_shows_a_readable_message_by_its_first_lines_and_nothing_else() {
    use ::program::preview::PreviewBody;
    let talk = private_and_public();
    let preview = |who: &Principal, path: Vec<String>| {
        let ctx = talk.store.query(talk.env(signer(who), None));
        let Reply::LinkPreview(preview) =
            crate::Conversations::query(&ctx, Query::LinkPreview { path, lines: 2 }).unwrap()
        else {
            panic!("preview")
        };
        preview
    };
    let message = preview(&CY, path(GENERAL, Some("1"))).unwrap();
    assert_eq!(message.body, PreviewBody::Words("one\ntwo".into()));
    assert!(message.title.starts_with("Room general · "));
    let conversation = preview(&CY, path(GENERAL, None)).unwrap();
    assert_eq!(conversation.body, PreviewBody::Nothing);
    assert!(preview(&CY, path("dm-1-2", Some("1"))).is_none());
    assert!(preview(&CY, path(GENERAL, Some("9"))).is_none());
    assert!(preview(&BO, path("dm-1-2", Some("1"))).is_some());
}
