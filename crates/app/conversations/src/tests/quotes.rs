//! Quote batches page source references and never export another reader's private message.
use super::*;

fn read(
    chat: &Talk,
    who: &Principal,
    sources: Vec<(Resource, u64)>,
    page: PageRequest,
) -> crate::PageResponse<((Resource, u64), Option<crate::MsgRow>)> {
    let ctx = chat.store.query(chat.env(signer(who), None));
    let Reply::Quoted(rows) =
        crate::Conversations::query(&ctx, Query::Quotes { sources, page }).unwrap()
    else {
        panic!("quote page");
    };
    rows
}

#[test]
fn quote_batch_respects_source_readership_and_default_pagination() {
    let mut chat = Talk::default();
    chat.store.identity(identity_contract::mock::Roster {
        keys: (1u64..=7).map(|n| (n.to_be_bytes().to_vec(), n)).collect(),
        profiles: roster().into_iter().map(|p| (p.number, p)).collect(),
    });
    chat.open_dm(1, 2);
    chat.open_room("general", Posting::Anyone);
    chat.ok(&ADA, post("dm-1-2", "private", "do not disclose", None));
    chat.ok(&ADA, post("general", "public", "public text", None));
    let sources = vec![(room("dm-1-2"), 1), (room("general"), 1)];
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
    assert!(rows[&(room("dm-1-2"), 1)].is_none());
    assert_eq!(
        rows[&(room("general"), 1)].as_ref().unwrap().text,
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
            .find(|(source, _)| source.0 == room("dm-1-2"))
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
    let mut chat = Talk::default();
    chat.store.identity(identity_contract::mock::Roster {
        keys: (1u64..=7).map(|n| (n.to_be_bytes().to_vec(), n)).collect(),
        profiles: roster().into_iter().map(|p| (p.number, p)).collect(),
    });
    chat.open_room("general", Posting::Anyone);
    chat.post(&ADA, "one", "gone", None);
    chat.ok(
        &ADA,
        Op::Delete {
            resource: room("general"),
            seq: 1,
        },
    );
    let sources = vec![
        (room("general"), 1),
        (room("general"), 2),
        (room("general"), 1),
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

fn roots_text(chat: &Talk, who: &Principal) -> Vec<String> {
    let env = Env {
        roles: MockHost::roles_with(abi::role::CROSSPOND, "crosspond"),
        ..chat.env(signer(who), None)
    };
    let ctx = chat.store.query(env);
    let asked = Query::Roots {
        at: Address::of(room("general")),
        viewer: vec![],
        page: PageRequest::every(),
    };
    let Reply::Roots(page) = crate::Conversations::query(&ctx, asked).unwrap() else {
        panic!("roots page");
    };
    page.items.into_iter().map(|row| row.text).collect()
}

#[test]
fn a_quote_reads_as_its_sources_author_and_text_for_a_reader_of_its_room() {
    let mut chat = Talk::default();
    chat.store.identity(identity_contract::mock::Roster {
        keys: (1u64..=7).map(|n| (n.to_be_bytes().to_vec(), n)).collect(),
        profiles: roster().into_iter().map(|p| (p.number, p)).collect(),
    });
    let mut genesis = [0u8; 32];
    genesis[..4].copy_from_slice(&[0x72, 0x5b, 0xca, 0xd1]);
    chat.store.borrow_mut().siblings.insert(
        "crosspond".into(),
        Box::new(
            move |_: Env, _: &[u8]| -> Result<Vec<u8>, ::program::Error> {
                Ok(abi::encode(&crosspond_trait::Reply::Here(
                    crosspond_trait::mock::home(genesis),
                )))
            },
        ),
    );
    chat.open_dm(1, 2);
    chat.open_room("general", Posting::Anyone);
    chat.ok(&ADA, post("dm-1-2", "private", "do not disclose", None));
    chat.post(&ADA, "public", "public text\n\nsecond paragraph", None);
    let public = "duck://net-725bcad1/rooms/general/1";
    let private = "duck://net-725bcad1/rooms/dm-1-2/1";
    let elsewhere = "duck://net-00000000/rooms/general/1";
    let quoting = format!(
        "> [Quoted message]({public})\n\n> [Quoted message]({private})\n\n> [Quoted message]({elsewhere})\n\nlook"
    );
    chat.post(&ADA, "quoting", &quoting, None);
    let quoting_row = |who: &Principal| {
        roots_text(&chat, who)
            .into_iter()
            .find(|text| text.ends_with("look"))
            .expect("the quoting message")
    };
    let outsider = quoting_row(&CY);
    assert!(
        outsider.ends_with("), unavailable Quoted message look"),
        "{outsider}"
    );
    assert!(!outsider.contains("second paragraph"), "{outsider}");
    assert!(
        outsider.contains(&format!("({public}): public text")),
        "{outsider}"
    );
    assert!(outsider.contains("Quoted message from "), "{outsider}");
    assert!(
        outsider.contains(&format!("Quoted message ({private}), unavailable")),
        "{outsider}"
    );
    assert!(!outsider.contains("do not disclose"), "{outsider}");
    assert!(outsider.contains(" look"), "{outsider}");
    let peer = roots_text(&chat, &BO).join("\n");
    assert!(
        peer.contains(&format!("({private}): do not disclose")),
        "{peer}"
    );
}
