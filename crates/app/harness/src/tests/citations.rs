use super::*;

const LINK: &str = "duck://pond-12345678/chat/general/224";

fn post_op(text: &str, id: &str) -> Value {
    json!({"post_message": {"channel_id":"general", "message_id":id,
        "blocks":chat::parse_message(text), "thread":null}})
}

#[test]
fn citation_gate_refuses_agent_posts_and_edits_but_not_humans() {
    let world = schedule::schemed();
    world.post(ADA, "general", "human", "msg 224");
    let thread = world.opened("request", "cite the request", Some(WINDOW));
    let calls = [
        (
            "bad",
            "chat_post",
            json!({"channel":"general", "text":"msg 224"}),
        ),
        (
            "raw",
            "network_call",
            json!({"program":"chat", "op":post_op("general224", "raw")}),
        ),
        (
            "book",
            "schedule_run",
            json!({"in":1, "program":"chat", "op":post_op("j-635:12", "book")}),
        ),
        (
            "good",
            "chat_post",
            json!({"channel":"general", "text":format!("msg 224 {LINK}")}),
        ),
    ];
    schedule::turn(&world, 3, &calls);
    for call in ["bad", "raw", "book"] {
        let refusal = schedule::refused(&world.chain, thread, call);
        assert!(refusal.contains("duck://"), "{refusal}");
        assert!(refusal.contains("no lookup"), "{refusal}");
    }
    schedule::succeeded(&world.chain, thread, "good");
    let edit = json!({"edit_message": {"channel_id":"general", "seq":1,
        "blocks":chat::parse_message("message 224"), "base_rev":null}});
    schedule::turn(
        &world,
        6,
        &[("edit", "network_call", json!({"program":"chat", "op":edit}))],
    );
    assert!(schedule::refused(&world.chain, thread, "edit").contains("citation"));
}

#[test]
fn a_bare_citation_in_a_fold_or_its_summary_is_refused_too() {
    let world = schedule::schemed();
    world.post(ADA, "general", "human", "msg 224");
    let thread = world.opened("request", "cite the request", Some(WINDOW));
    let summary = "Done.\n<details>\n<summary>see msg 224</summary>\nwhy\n</details>";
    let folded = "Done.\n<details>\nper msg 224\n</details>";
    let calls = [
        (
            "summary",
            "chat_post",
            json!({"channel":"general", "text":summary}),
        ),
        (
            "folded",
            "chat_post",
            json!({"channel":"general", "text":folded}),
        ),
    ];
    schedule::turn(&world, 3, &calls);
    for call in ["summary", "folded"] {
        let refusal = schedule::refused(&world.chain, thread, call);
        assert!(refusal.contains("duck://"), "{call}: {refusal}");
    }
}

#[test]
fn citation_forms_are_checked_without_refusing_ordinary_numbers_or_literal_examples() {
    let world = schedule::schemed();
    world
        .chain
        .submit(
            signed(ADA),
            chat::PROGRAM,
            &chat::Op::CreateChannel {
                channel_id: "opaque-room".into(),
                name: "engineering".into(),
                post_policy: chat::PostPolicy::Open,
            },
        )
        .unwrap();
    let thread = world.opened("request", "cite the room", Some(WINDOW));
    let bare = [
        "engineering4030",
        "j-635:12",
        "msg 224",
        "message: 224",
        "#engineering/4030",
        "engineering:4030",
        "**msg** **224**",
        "[msg 224](https://example.com)",
    ];
    let calls: Vec<_> = bare
        .iter()
        .enumerate()
        .map(|(i, text)| {
            (
                format!("bad_{i}"),
                json!({"channel":"general", "text":text}),
            )
        })
        .collect();
    let borrowed: Vec<_> = calls
        .iter()
        .map(|(id, input)| (id.as_str(), "chat_post", input.clone()))
        .collect();
    schedule::turn(&world, 3, &borrowed);
    for (id, _) in &calls {
        assert!(schedule::refused(&world.chain, thread, id).contains("citation"));
    }
    let valid = [
        "sha256 utf8 model2026 J644 #770 2026-10-26 12:34",
        "`msg 224`",
        "```rust\nlet msg224 = 1;\n```",
        "ambiguous4030",
        "[engineering4030](duck://pond-12345678/chat/opaque-room/4030)",
        "engineering4030 duck://pond-12345678/chat/opaque-room/4030",
    ];
    let calls: Vec<_> = valid
        .iter()
        .enumerate()
        .map(|(i, text)| {
            (
                format!("good_{i}"),
                json!({"channel":"general", "text":text}),
            )
        })
        .collect();
    let borrowed: Vec<_> = calls
        .iter()
        .map(|(id, input)| (id.as_str(), "chat_post", input.clone()))
        .collect();
    schedule::turn(&world, 6, &borrowed);
    for (id, _) in &calls {
        schedule::succeeded(&world.chain, thread, id);
    }
}

#[test]
fn unrelated_or_malformed_links_do_not_cover_a_citation() {
    let world = schedule::schemed();
    let thread = world.opened("request", "cite the room", Some(WINDOW));
    let texts = [
        "msg 224 duck://pond-12345678/chat/general/225",
        "general224 duck://pond-12345678/chat/elsewhere/224",
        "msg 224 duck://pond-12345678/files/general/224",
        "[msg 224](duck://pond-12345678/chat/general/not-a-seq)",
        "msg 224 duck://invalid/chat/general/224",
    ];
    let calls: Vec<_> = texts
        .iter()
        .enumerate()
        .map(|(i, text)| {
            (
                format!("bad_{i}"),
                json!({"channel":"general", "text":text}),
            )
        })
        .collect();
    let borrowed: Vec<_> = calls
        .iter()
        .map(|(id, input)| (id.as_str(), "chat_post", input.clone()))
        .collect();
    schedule::turn(&world, 3, &borrowed);
    for (id, _) in &calls {
        assert!(schedule::refused(&world.chain, thread, id).contains("citation"));
    }
}

#[test]
fn linked_citations_span_paragraphs_and_quotes_but_keep_room_and_label_correspondence() {
    let world = schedule::schemed();
    let thread = world.opened("request", "cite the room", Some(WINDOW));
    let cases = [
        (
            "after",
            "general224\n\nduck://pond-12345678/chat/general/224",
            false,
        ),
        (
            "quote",
            "> general224\n\nduck://pond-12345678/chat/general/224",
            false,
        ),
        (
            "qualified",
            "j-295 msg 224 duck://pond-12345678/chat/general/224",
            true,
        ),
        (
            "label",
            "[general224](duck://pond-12345678/chat/elsewhere/224)",
            true,
        ),
        (
            "correct",
            "[general224](duck://pond-12345678/chat/general/224)",
            false,
        ),
        (
            "named",
            "general msg 224 duck://pond-12345678/chat/elsewhere/224",
            true,
        ),
        (
            "job",
            "j-295 msg 224 duck://pond-12345678/chat/j-295/224",
            false,
        ),
    ];
    let calls: Vec<_> = cases
        .iter()
        .map(|(id, text, _)| (*id, "chat_post", json!({"channel":"general","text":text})))
        .collect();
    schedule::turn(&world, 3, &calls);
    for (id, _, refuse) in cases {
        if refuse {
            assert!(schedule::refused(&world.chain, thread, id).contains("citation"));
        } else {
            schedule::succeeded(&world.chain, thread, id);
        }
    }
}

#[test]
fn a_chat_post_carries_explicit_source_data_into_the_message_block() {
    let world = schedule::schemed();
    let thread = world.opened("request", "post the recorded source", Some(WINDOW));
    let citation = chat::Citation {
        reference: "recorded".into(),
        source: Some(chat::CitationSource {
            title: "Recorded source".into(),
            url: "https://docs.example/source".into(),
        }),
    };
    schedule::turn(
        &world,
        3,
        &[(
            "sourced",
            "chat_post",
            json!({
                "channel": "general", "text": "Literal [^] then answer [^recorded].",
                "citations": [citation]
            }),
        )],
    );
    schedule::succeeded(&world.chain, thread, "sourced");
    let query = chat::Query::MessageById {
        message_id: format!("harness-{thread}-sourced"),
    };
    let chat::Reply::Message(Some(row)) = world.chain.query(chat::PROGRAM, &query).unwrap() else {
        panic!()
    };
    assert_eq!(
        chat::citations::sources(&row.blocks),
        vec![citation.clone()]
    );
    assert!(!row.text.contains("[^recorded]"));
    assert!(row.text.contains("https://docs.example/source"));
    assert_eq!(row.author, chat::Principal::Account(world.agent));
    for (height, call, text, expected) in [
        (6, "keep-source", "Edited [^recorded].", vec![citation]),
        (9, "remove-source", "No reference now.", Vec::new()),
    ] {
        let edit = json!({"edit_message": {
            "channel_id": row.channel_id, "seq": row.seq,
            "blocks": chat::parse_message(text), "base_rev": null
        }});
        schedule::turn(
            &world,
            height,
            &[(
                call,
                "network_call",
                json!({"program": chat::PROGRAM, "op": edit}),
            )],
        );
        schedule::succeeded(&world.chain, thread, call);
        let chat::Reply::Message(Some(edited)) = world.chain.query(chat::PROGRAM, &query).unwrap()
        else {
            panic!()
        };
        assert_eq!(chat::citations::sources(&edited.blocks), expected);
    }
}
