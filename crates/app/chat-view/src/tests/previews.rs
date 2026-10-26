//! Destination labels preserve the original target in both chat shells.
use super::*;
use view::methods::{BlobGet, NamedChanges, NamedQuery};

#[test]
fn previews_read_destination_labels_keep_targets_and_fall_back() {
    for touch in [false, true] {
        let (mut cx, view) = opened();
        cx.simulate_touch(touch);
        if touch {
            cx.simulate_resize(390., 844.);
        }
        let chat_schema = borsh::to_vec(&::program::schema::interface::<::chat::Chat>()).unwrap();
        let file_schema = borsh::to_vec(&::program::schema::interface::<files::Files>()).unwrap();
        let modules = [chat_schema, file_schema]
            .map(|schema| widget::module_with(::program::schema::SECTION, &schema));
        cx.host().handle::<Ask<programs::Programs>>(|query| {
            let programs::Query::Program(name) = query else {
                panic!("program lookup")
            };
            Ok(programs::Reply::Program {
                height: 1,
                entry: (name != "unknown").then(|| programs::Entry {
                    code: abi::BlobId::Sha256([if name == "files" { 42 } else { 41 }; 32]),
                    program: name,
                    params: vec![],
                }),
            })
        });
        cx.host().handle::<BlobGet>(move |id| {
            Ok(Some(modules[usize::from(id.contains("2a2a"))].clone()))
        });
        cx.host().handle::<Ask<files::Files>>(|query| {
            let files::Query::LinkPreviews { paths, .. } = query else {
                panic!("file previews")
            };
            Ok(files::Reply::LinkPreviews(files::PageResponse {
                height: 1,
                items: paths
                    .into_iter()
                    .map(|path| (path, Some("files supplied this label".into())))
                    .collect(),
                next: None,
            }))
        });
        cx.host().handle::<Ask<::chat::Chat>>(rooms_alone(|query| {
            Ok(match query {
                Query::LinkPreviews { paths, .. } => Reply::LinkPreviews(page(
                    paths
                        .into_iter()
                        .map(|path| (path, Some("chat supplied this label".into())))
                        .collect(),
                )),
                other => chat_reply(other),
            })
        }));
        let generation = std::rc::Rc::new(std::cell::Cell::new(0));
        let current = generation.clone();
        let malformed = std::rc::Rc::new(std::cell::Cell::new(0));
        let mode = malformed.clone();
        let counts = std::rc::Rc::new(std::cell::RefCell::new(std::collections::BTreeMap::<
            String,
            usize,
        >::new()));
        let calls = counts.clone();
        cx.host().handle::<NamedQuery>(move |call| {
            let Query::LinkPreviews { paths, .. } = abi::decode(&call.body).unwrap() else {
                panic!("destination preview")
            };
            let count = {
                let mut calls = calls.borrow_mut();
                let count = calls.entry(call.target.clone()).or_default();
                *count += 1;
                *count
            };
            let next = match mode.get() {
                1 => Some(vec![1]),
                2 => Some(vec![(count % 2) as u8]),
                _ => None,
            };
            assert!(
                count <= 3 || mode.get() == 0,
                "cyclic cursor must terminate"
            );
            let mut response = page(
                paths
                    .into_iter()
                    .map(|path| {
                        let label =
                            format!("{} supplied this label {}", call.target, current.get());
                        (path, Some(label))
                    })
                    .collect(),
            );
            response.next = next;
            Ok(abi::encode(&Reply::LinkPreviews(response)))
        });
        let changes = cx.host().stream::<NamedChanges>();
        let links: Vec<_> = ["chat", "forge", "files", "board", "unknown"]
            .into_iter()
            .map(|program| format!("duck://testnet-0a1b2c3d/{program}/demo"))
            .collect();
        let body = format!(
            "{}\n[My label](duck://testnet-0a1b2c3d/forge/custom)\nduck://testnet-0a1b2c3e/forge/remote",
            links.join("\n")
        );
        cx.update(&view, |chat, _, cx| {
            let mut message = row(1, 7, &body);
            message.author = Principal::Foreign(chat::Foreign {
                network: [0x22; 32],
                account: 18,
            });
            message.blocks = chat::parse_message(&body);
            chat.room.as_mut().unwrap().messages = Loadable::Ready(vec![message]);
            cx.notify();
        });
        cx.run_until_parked();
        for program in ["chat", "forge", "files", "board"] {
            assert!(
                cx.texts()
                    .iter()
                    .any(|text| text.contains(&format!("{program} supplied this label"))),
                "{program}: {:?}",
                cx.texts()
            );
        }
        assert!(
            cx.texts()
                .iter()
                .any(|text| text.contains("duck://testnet-0a1b2c3d/unknown/demo"))
        );
        assert!(cx.texts().iter().any(|text| text.contains("My label")));
        assert!(
            cx.texts()
                .iter()
                .any(|text| text.contains("duck://testnet-0a1b2c3e/forge/remote"))
        );
        generation.set(1);
        changes.send(None);
        cx.run_until_parked();
        assert!(
            cx.texts()
                .iter()
                .any(|text| text.contains("forge supplied this label 1"))
        );
        view.read(|chat| {
            let original = &chat.room.as_ref().unwrap().messages.ready().unwrap()[0];
            assert_eq!(original.text, body);
            let shown = chat.rooms().blocks(original.blocks.clone());
            let chat::Block::Paragraph(spans) = &shown[0] else {
                panic!("paragraph")
            };
            assert_eq!(spans[0].marks, vec![chat::Mark::Link(links[0].clone())]);
        });
        for mode in [1, 2] {
            malformed.set(mode);
            counts.borrow_mut().clear();
            changes.send(None);
            cx.run_until_parked();
            assert!(cx.texts().iter().any(|text| text.contains(&links[1])));
            view.read(|chat| assert!(!chat.preview_labels().contains_key(&links[1])));
            assert_eq!(counts.borrow()["forge"], if mode == 1 { 2 } else { 3 });
        }
        malformed.set(0);
        changes.send(None);
        cx.run_until_parked();
        assert!(
            cx.texts()
                .iter()
                .any(|text| text.contains("forge supplied this label 1"))
        );
        cx.host()
            .refuse::<NamedQuery>("unavailable", "Destination unavailable");
        changes.send(None);
        cx.run_until_parked();
        assert!(cx.texts().iter().any(|text| text.contains(&links[1])));
        view.read(|chat| assert!(!chat.preview_labels().contains_key(&links[1])));
        cx.update(&view, |chat, _, cx| {
            let mut next = chat.session.clone();
            next.connected = false;
            next.account = Some(8);
            chat.session_changed(next, cx);
            assert!(chat.preview_labels().is_empty());
        });
    }
}
