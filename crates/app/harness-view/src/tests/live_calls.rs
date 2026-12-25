use super::*;

fn posting() -> Partial {
    Partial {
        said: vec![
            Said::Text("On it.".into()),
            Said::ToolUse {
                id: "toolu_03".into(),
                name: "chat_post".into(),
                input: r#"{"channel":"general","text":"The deploy"#.into(),
            },
        ],
        forming: Forming::Kept { index: 1 },
        ..streaming()
    }
}

fn call(state: CallState) -> CallRow {
    CallRow {
        thread: 7,
        id: "toolu_03".into(),
        tool: "chat_post".into(),
        input: r#"{"channel":"general","text":"The deploy"#.into(),
        made: 8970,
        state,
    }
}

#[test]
fn a_streaming_call_does_not_borrow_later_call_state() {
    let mut net = Net {
        partials: vec![(7, posting())],
        ..Net::default()
    };
    net.calls.push(call(CallState::Showing));
    let (mut cx, shared) = seated(net, EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    opens_the_conversation(&mut cx);
    assert!(!cx.has_text("Showing"), "{:?}", cx.texts());
    assert!(!cx.has_text("Forming"), "{:?}", cx.texts());
    let steps = [
        (CallState::Relaying, "Relaying"),
        (CallState::Writing, "Writing"),
        (
            CallState::Done {
                height: 8972,
                failed: false,
            },
            "Done",
        ),
        (CallState::Voided { height: 8973 }, "Taken back"),
    ];
    for (state, words) in steps {
        let formed = Partial {
            forming: Forming::Nothing,
            ..posting()
        };
        {
            let mut net = shared.borrow_mut();
            net.partials = vec![(7, formed)];
            net.calls.retain(|row| row.id != "toolu_03");
            net.calls.push(call(state));
        }
        changes.moved();
        cx.run_until_parked();
        assert!(!cx.has_text(words), "{words}: {:?}", cx.texts());
        assert!(!cx.has_text("Formed"), "{words}: {:?}", cx.texts());
    }
}

#[test]
fn a_call_taken_back_says_so_as_it_is_unfolded() {
    let mut net = Net::default();
    net.calls.push(call(CallState::Voided { height: 8973 }));
    let tool_use = Said::ToolUse {
        id: "toolu_03".into(),
        name: "chat_post".into(),
        input: r#"{"channel":"general","text":"The deploy"}"#.into(),
    };
    let (_, turn) = net
        .frames
        .iter_mut()
        .find(|(thread, frame)| *thread == 7 && matches!(frame.body, Body::Turn { .. }))
        .unwrap();
    let Body::Turn { said, .. } = &mut turn.body else {
        panic!()
    };
    said.push(tool_use);
    let (mut cx, _) = seated(net, EDDY);
    opens_the_conversation(&mut cx);
    let row = written(&cx, "step-2-2");
    assert!(row.contains(&"chat post".to_owned()), "{row:?}");
    presses(&mut cx, &["step-2-2-press"]);
    let row = written(&cx, "step-2-2");
    let back = "Taken back before it ran".to_owned();
    assert!(row.contains(&back), "{row:?}");
}
