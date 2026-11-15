//! image_generate asks the openai route's first service for one turn whose only tool draws with
//! gpt-image-2, as harness, and commits the PNG its reply carries to files as the agent.
use super::*;
use model_wire::{Block, Class, Event, Failure, Lane, Stop, codex};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot really a picture";

fn routed_to_codex(world: &World) {
    let route = Op::SetRoute {
        provider: codex::PROVIDER.into(),
        services: vec![RouteService {
            service: SERVICE.into(),
            wire: Wire::Harness,
        }],
    };
    world.chain.submit(signed(ADA), PROGRAM, &route).unwrap();
}

fn asked_to_draw(world: &World, call: &str) -> (u64, Called) {
    let chain = &world.chain;
    routed_to_codex(world);
    let thread = world.opened("draw", "draw a duck", Some(WINDOW));
    chain.at(3, 0);
    let input = json!({ "prompt": "a duck", "size": "1024x1024" });
    model_says(
        chain,
        json!([tool_use(call, "image_generate", input)]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, call);
    let drawing = |row: &Called| row.delivery == model::Delivery::Whole;
    let open: Vec<Called> = called(chain).into_iter().filter(drawing).collect();
    let Ok([row]) = <[Called; 1]>::try_from(open) else {
        let frames = frames(chain, thread);
        panic!("one drawing turn open, but the conversation holds {frames:?}")
    };
    chain.at(5, 0);
    (thread, row)
}

fn streamed(events: &[Event]) -> Vec<u8> {
    let body: String = events.iter().map(model_wire::sse).collect();
    abi::encode(&http::Response {
        status: 200,
        headers: Vec::new(),
        body: body.into_bytes(),
    })
}

fn drawn(said: Vec<Block>) -> Event {
    Event::Reply(model_wire::Reply {
        model: "gpt-test".into(),
        lane: Lane::of(codex::PROVIDER, "gpt-test"),
        said,
        stop: Stop::EndTurn,
        usage: model_wire::Usage::default(),
        prompt: None,
        context: None,
        stop_details: None,
    })
}

fn content_of(chain: &MockChain, path: &str) -> Vec<u8> {
    let asked = files::Query::Read {
        path: path.into(),
        at: None,
        offset: 0,
        len: u64::MAX,
    };
    let files::Reply::Contents(contents) = chain.query(files::PROGRAM, &asked).unwrap() else {
        panic!("files reads {path}")
    };
    contents.bytes
}

#[test]
fn the_png_a_drawing_turn_answers_is_committed_as_the_agent() {
    let world = world();
    let chain = &world.chain;
    let (thread, row) = asked_to_draw(&world, "draw");
    assert_eq!(row.ask.provider, SERVICE);
    assert_eq!(row.ask.head.target, model_wire::TURN);
    let turn: model_wire::Request = serde_json::from_value(body(chain, &row)).unwrap();
    let image = model_wire::Image {
        model: "gpt-image-2".into(),
        size: Some("1024x1024".into()),
        ..model_wire::Image::default()
    };
    assert_eq!(
        turn.server_tools,
        vec![model_wire::ServerTool::ImageGeneration(image)]
    );
    assert!(turn.tools.is_empty(), "{:?}", turn.tools);
    let asked = model_wire::Message::User {
        blocks: vec![model_wire::UserBlock::Text {
            text: "a duck".into(),
        }],
    };
    assert_eq!(turn.messages, vec![asked]);
    let image = Block::Image {
        media: "image/png".into(),
        data: base64::Engine::encode(&base64::engine::general_purpose::STANDARD, PNG),
        revised_prompt: "a small duck".into(),
    };
    let opened = Event::Block {
        index: 0,
        block: Block::Image {
            media: "image/png".into(),
            data: String::new(),
            revised_prompt: String::new(),
        },
    };
    let events = [opened, Event::End { index: 0 }, drawn(vec![image])];
    answer_raw(chain, &row, Answer::Output(streamed(&events)));
    let (text, failed) = result_of(chain, thread, "draw");
    assert!(!failed, "{text}");
    let result: Value = serde_json::from_str(&text).unwrap();
    let path = result["path"].as_str().unwrap();
    let name = result["name"].as_str().unwrap();
    assert_eq!(path, format!("/shared/images/1970-01-01/{name}"));
    assert_eq!(name.len(), "0123456789abcdef.png".len(), "{name}");
    assert_eq!(result["size"], PNG.len());
    assert_eq!(result["content_type"], "image/png");
    assert_eq!(result["revised_prompt"], "a small duck");
    assert_eq!(result["model"], "gpt-image-2");
    assert!(result["snapshot"].is_string(), "{result}");
    assert_eq!(content_of(chain, path), PNG);
    let owner = files::Query::Owner { path: path.into() };
    let files::Reply::Owner(owner) = chain.query(files::PROGRAM, &owner).unwrap() else {
        panic!("files names {path}'s owner")
    };
    assert_eq!(owner, Some(files::Party::Account(world.agent)));
}

#[test]
fn a_drawing_turn_that_fails_or_draws_nothing_fails_the_call_with_why() {
    let failed = Event::Failed(Failure::new(Class::Limited, "the Codex quota ran out"));
    let words = drawn(vec![Block::Text {
        text: "I can't draw that".into(),
        citations: Vec::new(),
    }]);
    for (event, why) in [
        (failed, "the Codex quota ran out"),
        (words, "I can't draw that"),
    ] {
        let world = world();
        let chain = &world.chain;
        let (thread, row) = asked_to_draw(&world, "draw");
        answer_raw(chain, &row, Answer::Output(streamed(&[event])));
        let (text, failed) = result_of(chain, thread, "draw");
        assert!(failed, "{text}");
        assert!(text.contains(why), "{text}");
    }
}

#[test]
fn a_drawing_turn_an_update_cut_off_fails_past_its_wait_and_says_why() {
    let world = world();
    let chain = &world.chain;
    let (thread, row) = asked_to_draw(&world, "draw");
    chain.cancel_parked(PROGRAM);
    let deadline = row.made + crate::TURN_WAIT;
    chain.at(deadline + 2, 0);
    let (text, failed) = result_of(chain, thread, "draw");
    assert!(failed, "{text}");
    let why = format!(
        "harness heard no answer by block {deadline}, the deadline of what this call sent at block {}",
        row.made
    );
    assert!(text.starts_with(&why), "{text}");
}
