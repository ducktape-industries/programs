use super::*;

fn posted(world: &World, thread: u64, call: &str) -> ::conversations::MsgRow {
    let query = ::conversations::Query::MessageById {
        message_id: format!("harness-{thread}-{call}"),
    };
    let ::conversations::Reply::Message(Some(row)) =
        world.chain.query(::conversations::PROGRAM, &query).unwrap()
    else {
        panic!("{call} was not posted")
    };
    row
}

#[test]
fn agent_posts_and_edits_go_up_whatever_their_citation_form_or_code_length() {
    let world = schedule::schemed();
    world.post(ADA, "general", "human", "msg 224");
    let thread = world.opened("request", "cite the request", Some(WINDOW));
    let long = format!("```rust\n{}```", "let x = 1;\n".repeat(11));
    let raw = |text: &str, id: &str| {
        json!({"post": {"at": {"resource": {"program": chat::PROGRAM, "kind": "room", "id": "general"}, "anchor": []}, "message_id": id,
            "blocks": ::conversations::parse_message(text), "in_timeline": false}})
    };
    let room = "duck://example-0a1b2c3d/@ducktape-industries/chat/pond";
    let calls = [
        (
            "linked",
            "post",
            json!({"at": room_at("general"), "text": format!("see [the answer]({room}@3/76)")}),
        ),
        (
            "bare",
            "post",
            json!({"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}}, "text":"per msg 224"}),
        ),
        (
            "code",
            "post",
            json!({"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}}, "text":long}),
        ),
        (
            "raw",
            "network_call",
            json!({"program": ::conversations::PROGRAM, "op": raw("general224", "raw")}),
        ),
        (
            "book",
            "schedule_run",
            json!({"blocks": 1, "program": ::conversations::PROGRAM, "op": raw("j-635:12", "book")}),
        ),
    ];
    schedule::turn(&world, 3, &calls);
    for call in ["linked", "bare", "code", "raw", "book"] {
        schedule::succeeded(&world.chain, thread, call);
    }
    let linked = posted(&world, thread, "linked");
    let links: Vec<&str> = ::conversations::duck_links(&linked.blocks).collect();
    assert_eq!(links, [format!("{room}%403/76")]);
    let bare = posted(&world, thread, "bare");
    assert!(bare.text.contains("msg 224"), "{}", bare.text);
    let code = posted(&world, thread, "code");
    assert_eq!(code.text.matches("let x = 1;").count(), 11, "{}", code.text);
    let edit = json!({"edit": {"resource": {"program": chat::PROGRAM, "kind": "room", "id": crate::timelines::room(&message_of(&bare))}, "seq": bare.seq,
        "blocks": ::conversations::parse_message("now message 224"), "base_rev": null}});
    schedule::turn(
        &world,
        6,
        &[(
            "edit",
            "network_call",
            json!({"program": ::conversations::PROGRAM, "op": edit}),
        )],
    );
    schedule::succeeded(&world.chain, thread, "edit");
    let edited = posted(&world, thread, "bare");
    assert!(edited.text.contains("now message 224"), "{}", edited.text);
}

#[test]
fn a_post_carries_explicit_source_data_into_the_message_block() {
    let world = schedule::schemed();
    let thread = world.opened("request", "post the recorded source", Some(WINDOW));
    let citation = ::conversations::Citation {
        reference: "recorded".into(),
        source: Some(::conversations::CitationSource {
            title: "Recorded source".into(),
            url: "https://docs.example/source".into(),
        }),
    };
    schedule::turn(
        &world,
        3,
        &[(
            "sourced",
            "post",
            json!({
                "at": { "resource": { "program": chat::PROGRAM, "kind": "room", "id": "general" } }, "text": "Literal [^] then answer [^recorded].",
                "citations": [citation]
            }),
        )],
    );
    schedule::succeeded(&world.chain, thread, "sourced");
    let row = posted(&world, thread, "sourced");
    assert_eq!(
        ::conversations::citations::sources(&row.blocks),
        vec![citation.clone()]
    );
    assert!(!row.text.contains("[^recorded]"));
    assert!(row.text.contains("https://docs.example/source"));
    assert_eq!(row.author, chat::Principal::Account(world.agent));
    world.mention("more", "now edit it");
    for (height, call, text, expected) in [
        (6, "keep-source", "Edited [^recorded].", vec![citation]),
        (9, "remove-source", "No reference now.", Vec::new()),
    ] {
        let edit = json!({"edit": {
            "resource": {"program": chat::PROGRAM, "kind": "room", "id": crate::timelines::room(&message_of(&row))}, "seq": row.seq,
            "blocks": ::conversations::parse_message(text), "base_rev": null
        }});
        schedule::turn(
            &world,
            height,
            &[(
                call,
                "network_call",
                json!({"program": ::conversations::PROGRAM, "op": edit}),
            )],
        );
        schedule::succeeded(&world.chain, thread, call);
        let edited = posted(&world, thread, "sourced");
        assert_eq!(
            ::conversations::citations::sources(&edited.blocks),
            expected
        );
    }
}
