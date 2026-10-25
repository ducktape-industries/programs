//! Quote batches page source references and never export another reader's private message.
use super::*;

fn read(
    chat: &Chat,
    who: &Principal,
    sources: Vec<(String, u64)>,
    page: PageRequest,
) -> crate::PageResponse<((String, u64), Option<crate::MsgRow>)> {
    let ctx = chat.store.query(chat.env(signer(who), None));
    let Reply::Quoted(rows) = crate::Chat::query(&ctx, Query::Quotes { sources, page }).unwrap()
    else {
        panic!("quote page");
    };
    rows
}

#[test]
fn quote_batch_respects_source_readership_and_default_pagination() {
    let mut chat = Chat::default();
    chat.store.identity(::program::Roster {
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
    chat.ok(&ADA, post("dm-1-2", "private", "do not disclose", None));
    chat.ok(&ADA, post("general", "public", "public text", None));
    let sources = vec![("dm-1-2".into(), 1), ("general".into(), 1)];
    let first = read(&chat, &CY, sources.clone(), PageRequest::default());
    assert_eq!(first.items.len(), 1);
    let next = first.next.expect("bounded default");
    let second = read(
        &chat,
        &CY,
        sources.clone(),
        PageRequest::resume(Some(next), 1),
    );
    assert!(second.next.is_none());
    let rows: std::collections::BTreeMap<_, _> =
        first.items.into_iter().chain(second.items).collect();
    assert!(rows[&("dm-1-2".into(), 1)].is_none());
    assert_eq!(
        rows[&("general".into(), 1)].as_ref().unwrap().text,
        "public text"
    );
    let peer = read(
        &chat,
        &BO,
        sources.clone(),
        PageRequest::first(sources.len() as u64),
    );
    assert_eq!(
        peer.items
            .iter()
            .find(|(source, _)| source.0 == "dm-1-2")
            .unwrap()
            .1
            .as_ref()
            .unwrap()
            .text,
        "do not disclose"
    );
}

#[test]
fn deleted_missing_and_duplicate_sources_do_not_borrow_text() {
    let mut chat = Chat::default();
    chat.store.identity(::program::Roster {
        keys: (1u64..=7).map(|n| (n.to_be_bytes().to_vec(), n)).collect(),
        profiles: roster().into_iter().map(|p| (p.number, p)).collect(),
    });
    chat.ok(&ADA, create("general", PostPolicy::Open));
    chat.post(&ADA, "one", "gone", None);
    chat.ok(
        &ADA,
        Op::DeleteMessage {
            channel_id: "general".into(),
            seq: 1,
        },
    );
    let sources = vec![
        ("general".into(), 1),
        ("general".into(), 2),
        ("general".into(), 1),
    ];
    let rows = read(
        &chat,
        &ADA,
        sources.clone(),
        PageRequest::first(sources.len() as u64),
    );
    assert_eq!(
        rows.items
            .iter()
            .map(|(source, _)| source)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        rows.items.len()
    );
    assert!(rows.items.iter().all(|(_, row)| row.is_none()));
}
