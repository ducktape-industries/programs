//! Preview batches preserve reader boundaries and page through references.
use super::*;

#[test]
fn link_previews_are_reader_scoped_and_bounded() {
    let mut chat = Chat::default();
    chat.store.identity(identity_contract::mock::Roster {
        keys: (1u64..=7).map(|n| (n.to_be_bytes().to_vec(), n)).collect(),
        profiles: roster().into_iter().map(|p| (p.number, p)).collect(),
    });
    chat.ok(
        &ADA,
        Op::CreateDmChannel {
            counterpart: 2,
            name: "private".into(),
        },
    );
    chat.ok(&ADA, create("general", PostPolicy::Open));
    chat.ok(&ADA, post("dm-1-2", "private", "secret", None));
    chat.ok(
        &ADA,
        post("general", "public", "public text\nmore text", None),
    );
    let paths = vec![
        vec!["dm-1-2".into(), "1".into()],
        vec!["general".into(), "1".into()],
    ];
    let read = |who: &Principal, page| {
        let ctx = chat.store.query(chat.env(signer(who), None));
        let Reply::LinkPreviews(page) = crate::Chat::query(
            &ctx,
            Query::LinkPreviews {
                paths: paths.clone(),
                page,
            },
        )
        .unwrap() else {
            panic!("previews")
        };
        page
    };
    let first = read(&CY, PageRequest::default());
    assert_eq!(first.items.len(), 1);
    assert!(first.items[0].1.is_none());
    let second = read(&CY, PageRequest::resume(first.next, 1));
    assert!(second.items[0].1.as_ref().unwrap().contains("public text"));
    assert!(!second.items[0].1.as_ref().unwrap().contains("more text"));
    assert!(second.next.is_none());
    let peer = read(&BO, PageRequest::first(2));
    assert!(peer.items[0].1.as_ref().unwrap().contains("secret"));
}

#[test]
fn a_link_preview_shows_a_readable_message_by_its_first_lines_and_nothing_else() {
    use ::program::preview::PreviewBody;
    let mut chat = Chat::default();
    chat.store.identity(identity_contract::mock::Roster {
        keys: (1u64..=7).map(|n| (n.to_be_bytes().to_vec(), n)).collect(),
        profiles: roster().into_iter().map(|p| (p.number, p)).collect(),
    });
    chat.ok(
        &ADA,
        Op::CreateDmChannel {
            counterpart: 2,
            name: "private".into(),
        },
    );
    chat.ok(&ADA, create("general", PostPolicy::Open));
    chat.ok(&ADA, post("dm-1-2", "private", "secret", None));
    chat.ok(&ADA, post("general", "public", "one\ntwo\nthree", None));
    let preview = |who: &Principal, path: &[&str]| {
        let ctx = chat.store.query(chat.env(signer(who), None));
        let path = path.iter().map(|segment| segment.to_string()).collect();
        let Reply::LinkPreview(preview) =
            crate::Chat::query(&ctx, Query::LinkPreview { path, lines: 2 }).unwrap()
        else {
            panic!("preview")
        };
        preview
    };
    let message = preview(&CY, &["general", "1"]).unwrap();
    assert_eq!(message.body, PreviewBody::Words("one\ntwo".into()));
    assert!(message.title.starts_with("#general"));
    let room = preview(&CY, &["general"]).unwrap();
    assert_eq!(room.body, PreviewBody::Nothing);
    assert!(preview(&CY, &["dm-1-2", "1"]).is_none());
    assert!(preview(&CY, &["general", "9"]).is_none());
    assert!(preview(&BO, &["dm-1-2", "1"]).is_some());
}
