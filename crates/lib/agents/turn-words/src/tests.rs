use model_wire::{
    Block, Class, Event, Failure, Lane, Message, Reply, Request, Shown, Stop, Summarized,
    SummaryEvent, Usage, UserBlock,
};

use super::{Kind, UNSAID, of_event, of_request, of_summary, of_whole};

fn marked(text: &str) -> String {
    format!("<{text}>")
}

fn told_apart(kind: Kind, text: &str) -> String {
    match kind {
        Kind::Said => format!("<said {text}>"),
        Kind::Beside => marked(text),
    }
}

fn reply() -> Reply {
    Reply {
        model: "m".into(),
        lane: Lane::of("anthropic", "m"),
        said: vec![
            Block::Reasoning {
                text: "why".into(),
                sealed: Some("signature".into()),
            },
            Block::Text {
                text: "words".into(),
                citations: vec!["quoted".into()],
            },
            Block::ToolUse {
                id: "t1".into(),
                name: "notes".into(),
                input: r#"{"text":"the 3rd"}"#.into(),
            },
            Block::Image {
                media: "image/png".into(),
                data: "aGk=".into(),
                revised_prompt: "a map to the clinic".into(),
            },
        ],
        stop: Stop::Refusal,
        usage: Usage::default(),
        prompt: None,
        context: None,
        stop_details: Some("you said: words".into()),
    }
}

#[test]
fn an_answers_words_and_what_its_provider_issued_change_and_what_it_is_made_of_stays() {
    let Some(Event::Reply(changed)) = of_event(Event::Reply(reply()), &[], &mut told_apart) else {
        panic!("a reply stays a reply");
    };
    let expected = vec![
        Block::Reasoning {
            text: "<why>".into(),
            sealed: Some("<signature>".into()),
        },
        Block::Text {
            text: "<said words>".into(),
            citations: vec!["<quoted>".into()],
        },
        Block::ToolUse {
            id: "t1".into(),
            name: "notes".into(),
            input: r#"<{"text":"the 3rd"}>"#.into(),
        },
        Block::Undrawn {
            class: Class::Refused,
            message: super::UNDRAWN.into(),
        },
    ];
    assert_eq!(changed.said, expected);
    assert_eq!(changed.stop, Stop::Refusal);
    assert_eq!(changed.stop_details.as_deref(), Some(UNSAID));
}

#[test]
fn what_an_open_tool_is_called_with_stays_as_it_is_and_no_other_word_does() {
    let open = ["notes".to_owned()];
    let changed = of_event(Event::Reply(reply()), &open, &mut told_apart);
    let Some(Event::Reply(changed)) = changed else {
        panic!("a reply stays a reply");
    };
    let texts: Vec<&str> = (changed.said.iter())
        .filter_map(|said| match said {
            Block::Reasoning { text, .. } | Block::Text { text, .. } => Some(text.as_str()),
            Block::ToolUse { input, .. } => Some(input.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["<why>", "<said words>", r#"{"text":"the 3rd"}"#]);
}

#[test]
fn an_answer_goes_on_only_once_it_ended() {
    let opened = Event::Block {
        index: 0,
        block: Block::Text {
            text: String::new(),
            citations: Vec::new(),
        },
    };
    let grew = Event::Delta {
        index: 0,
        text: "Fri".into(),
    };
    for piece in [opened, grew, Event::End { index: 0 }] {
        assert_eq!(of_event(piece, &[], &mut told_apart), None);
    }
}

#[test]
fn a_failure_says_its_class_and_none_of_the_providers_words() {
    let failure = Failure {
        reset: Some(7),
        ..Failure::new(Class::Provider, "bad message: I am ill")
    };
    let expected = Failure {
        message: UNSAID.into(),
        ..failure.clone()
    };
    let failed = of_event(Event::Failed(failure.clone()), &[], &mut told_apart);
    assert_eq!(failed, Some(Event::Failed(expected.clone())));
    let failed = of_summary(SummaryEvent::Failed(failure.clone()), &mut told_apart);
    assert_eq!(failed, SummaryEvent::Failed(expected.clone()));
    let whole = serde_json::to_vec(&failure).expect("a failure is JSON");
    assert_eq!(of_whole(&whole), expected);
    let unread = of_whole(b"<html>I am ill</html>");
    assert_eq!(unread, Failure::new(Class::Wire, UNSAID));
}

#[test]
fn a_summarys_words_change() {
    let summarized = |text: &str, block: &str| Summarized {
        text: text.into(),
        sealed: Some(block.into()),
        lane: Lane::of("anthropic", "m"),
        tokens: 3,
        model: None,
        usage: None,
    };
    let said = SummaryEvent::Summary(summarized("so far", "its block"));
    let expected = SummaryEvent::Summary(summarized("<so far>", "<its block>"));
    assert_eq!(of_summary(said, &mut told_apart), expected);
}

#[test]
fn a_requests_messages_change_wherever_someone_wrote_or_read_and_nothing_else_of_it_does() {
    let mut request = Request {
        system: vec!["be kind".into()],
        messages: vec![
            Message::User {
                blocks: vec![
                    UserBlock::Text { text: "hi".into() },
                    UserBlock::Result {
                        call: "t1".into(),
                        failed: false,
                        content: vec![Shown::Text {
                            text: "kept".into(),
                        }],
                    },
                ],
            },
            Message::Assistant {
                lane: Lane::of("anthropic", "m"),
                blocks: reply().said,
            },
        ],
        ..Request::default()
    };
    of_request(&mut request, &mut marked);
    let written = serde_json::to_string(&request).expect("a request is JSON");
    for text in ["<hi>", "<kept>", "<why>", "<words>"] {
        assert!(written.contains(text), "{text} is not in {written}");
    }
    assert_eq!(request.system, ["be kind"]);
    assert!(written.contains("\"signature\""), "{written}");
}
