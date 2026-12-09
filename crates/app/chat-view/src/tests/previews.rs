//! Destination labels preserve the original target in both chat shells.
use super::*;
use view::methods::{BlobSection, NamedChanges, NamedQuery, Sectioned};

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
        let schemas = [chat_schema, file_schema];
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
        cx.host().handle::<BlobSection>(move |ask| {
            let section = Some(schemas[usize::from(ask.id.contains("2a2a"))].clone());
            Ok(Some(Sectioned { section }))
        });
        cx.host().handle::<Ask<files::Files>>(|query| {
            let files::Query::LinkPreviews(ask) = query else {
                panic!("file previews")
            };
            let paths = ask.paths;
            Ok(files::Reply::LinkPreviews(files::PageResponse {
                height: 1,
                items: paths
                    .into_iter()
                    .map(|path| (path, Some("files supplied this label".into())))
                    .collect(),
                next: None,
            }))
        });
        answer_both(
            &cx.host(),
            rooms_alone(|query| {
                Ok(match query {
                    Asked::Chat(Query::LinkPreviews(ask)) => {
                        let paths = ask.paths;
                        Answer::Chat(Reply::LinkPreviews(page(
                            paths
                                .into_iter()
                                .map(|path| (path, Some("chat supplied this label".into())))
                                .collect(),
                        )))
                    }
                    other => chat_reply(other),
                })
            }),
        );
        let generation = std::rc::Rc::new(std::cell::Cell::new(0));
        let current = generation.clone();
        let malformed = std::rc::Rc::new(std::cell::Cell::new(0));
        let mode = malformed.clone();
        let counts = std::rc::Rc::new(std::cell::RefCell::new(std::collections::BTreeMap::<
            String,
            usize,
        >::new()));
        let calls = counts.clone();
        let answer = move |call: view::methods::Call| {
            let Query::LinkPreviews(ask) = abi::decode(&call.body).unwrap() else {
                panic!("destination preview")
            };
            let paths = ask.paths;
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
        };
        cx.host().handle::<NamedQuery>(answer.clone());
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
            message.author = Principal::Account(chat::FOREIGN | 18);
            message.blocks = conversations::parse_message(&body);
            chat.room.as_mut().unwrap().messages = super::ready(vec![message]);
            chat.settle(crate::settle::Moved::ALL, cx);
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
        cx.host().never::<NamedQuery>();
        changes.send(block(2, vec![b"unrelated".to_vec()]));
        cx.run_until_parked();
        assert!(
            !cx.reports().iter().any(|tick| tick.rendered),
            "a write starts its read without drawing the view"
        );
        assert!(
            cx.texts()
                .iter()
                .any(|text| text.contains("forge supplied this label 0")),
            "refresh must retain the resolved label"
        );
        let added = "duck://testnet-0a1b2c3d/forge/added";
        cx.update(&view, |chat, _, cx| {
            let mut rows = chat
                .room
                .as_ref()
                .unwrap()
                .messages
                .ready()
                .unwrap()
                .clone();
            let mut message = row(2, 7, added);
            message.blocks = conversations::parse_message(added);
            rows.push(message);
            chat.room.as_mut().unwrap().messages = Loadable::Ready(rows);
            chat.settle(crate::settle::Moved::ALL, cx);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(
            cx.texts()
                .iter()
                .any(|text| text.contains("forge supplied this label 0")),
            "adding a reference must retain common labels"
        );
        assert!(cx.texts().iter().any(|text| text.contains(added)));
        generation.set(1);
        changes.send(block(3, vec![b"unrelated-again".to_vec()]));
        cx.run_until_parked();
        cx.host().handle::<NamedQuery>(answer.clone());
        cx.host().answer_held::<NamedQuery>();
        cx.host().never::<NamedQuery>();
        cx.run_until_parked();
        assert!(
            cx.texts()
                .iter()
                .any(|text| text.contains("forge supplied this label 1")),
            "a write during a read must not starve its answer"
        );
        cx.host().handle::<NamedQuery>(answer.clone());
        cx.host().answer_held::<NamedQuery>();
        changes.send(None);
        cx.run_until_parked();
        assert!(
            !cx.reports().iter().any(|tick| tick.rendered),
            "labels read back unchanged draw nothing"
        );
        assert!(
            cx.texts()
                .iter()
                .any(|text| text.contains("forge supplied this label 1"))
        );
        let requests = cx.host().requests::<NamedQuery>().len();
        cx.update(&view, |_, _, cx| cx.notify());
        cx.run_until_parked();
        assert_eq!(
            cx.host().requests::<NamedQuery>().len(),
            requests,
            "redraws must not request labels"
        );
        cx.host().never::<NamedQuery>();
        cx.update(&view, |chat, _, cx| {
            let room = chat.room.as_mut().unwrap();
            room.messages = super::ready(vec![room.messages.ready().unwrap()[0].clone()]);
            chat.settle(crate::settle::Moved::ALL, cx);
            cx.notify();
        });
        cx.run_until_parked();
        view.read(|chat| {
            let labels = chat.preview_labels();
            assert!(!labels.contains_key(added));
            assert!(labels.contains_key(&links[1]));
        });
        cx.host().handle::<NamedQuery>(answer.clone());
        cx.host().answer_held::<NamedQuery>();
        cx.run_until_parked();
        view.read(|chat| {
            let original = &chat.room.as_ref().unwrap().messages.ready().unwrap()[0];
            assert_eq!(original.text, body);
            let shown = chat.rooms().blocks(original.blocks.clone());
            let conversations::Block::Paragraph(spans) = &shown[0] else {
                panic!("paragraph")
            };
            assert_eq!(
                spans[0].marks,
                vec![conversations::Mark::Link(links[0].clone())]
            );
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
        cx.host().handle::<NamedQuery>(answer.clone());
        changes.send(None);
        cx.run_until_parked();
        view.read(|chat| assert!(chat.preview_labels().contains_key(&links[1])));
        cx.host().never::<NamedQuery>();
        changes.send(None);
        cx.run_until_parked();
        cx.update(&view, |chat, _, cx| {
            let mut next = chat.session.clone();
            next.connected = false;
            next.account = Some(8);
            chat.session_changed(next, cx);
            assert!(chat.preview_labels().is_empty());
        });
    }
}
