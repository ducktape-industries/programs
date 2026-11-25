//! image_generate asks the openai route's first service for its models, then for one turn on the
//! one its catalog ranks highest, whose only tool draws, as harness, and commits the chunks the model node kept.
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

fn the_open_ask(chain: &MockChain, thread: u64) -> Called {
    let whole = |row: &Called| row.delivery == model::Delivery::Whole;
    let open: Vec<Called> = called(chain).into_iter().filter(whole).collect();
    let Ok([row]) = <[Called; 1]>::try_from(open) else {
        let frames = frames(chain, thread);
        panic!("one ask of the drawing service open, but the conversation holds {frames:?}")
    };
    row
}

fn asked_for_models(world: &World, call: &str) -> (u64, Called) {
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
    let row = the_open_ask(chain, thread);
    assert_eq!(row.ask.provider, SERVICE);
    assert_eq!(row.ask.head.target, model_wire::LISTED);
    chain.at(5, 0);
    (thread, row)
}

fn asked_to_draw(world: &World, call: &str) -> (u64, Called) {
    let chain = &world.chain;
    let (thread, listing) = asked_for_models(world, call);
    let models = json!([
        { "id": "gpt-test", "name": "GPT test", "priority": 1 },
        { "id": "gpt-other", "name": "GPT other", "priority": 2 },
    ]);
    answer_raw(chain, &listing, Answer::Output(response(200, models)));
    let row = the_open_ask(chain, thread);
    chain.at(6, 0);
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
    assert_eq!(turn.model, "gpt-test");
    let image = model_wire::Image {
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
    let chunk = chain.put_blob(files::CHUNK, PNG.to_vec()).unwrap();
    let image = Block::Kept {
        media: "image/png".into(),
        chunks: vec![abi::hex(chunk.digest())],
        size: PNG.len() as u64,
        revised_prompt: "a small duck".into(),
    };
    let opened = Event::Block {
        index: 0,
        block: Block::Kept {
            media: "image/png".into(),
            chunks: Vec::new(),
            size: 0,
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
    assert_eq!(name, format!("{}.png", &abi::hex(chunk.digest())[..16]));
    assert_eq!(result["size"], PNG.len());
    assert_eq!(result["content_type"], "image/png");
    assert_eq!(result["revised_prompt"], "a small duck");
    assert_eq!(result["model"], "gpt-test");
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
    let inline = drawn(vec![Block::Image {
        media: "image/png".into(),
        data: "iVBORw0KGgo=".into(),
        revised_prompt: String::new(),
    }]);
    for (event, why) in [
        (failed, "the Codex quota ran out"),
        (words, "I can't draw that"),
        (inline, "not the chunks it keeps"),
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
fn a_drawing_service_that_ranks_no_model_fails_the_call_naming_it() {
    let empty = response(200, json!([]));
    let unranked = response(
        200,
        json!([
            { "id": "text-embedding-3-small", "name": "text-embedding-3-small" },
            { "id": "gpt-4o", "name": "gpt-4o" },
        ]),
    );
    let refused = response(503, json!({ "error": "down" }));
    let unchosen = format!("{SERVICE} ranks none of its models to draw with");
    for (answer, why) in [
        (empty, unchosen.clone()),
        (unranked, unchosen),
        (
            refused,
            format!("{SERVICE} answered its models with status 503"),
        ),
    ] {
        let world = world();
        let chain = &world.chain;
        let (thread, listing) = asked_for_models(&world, "draw");
        answer_raw(chain, &listing, Answer::Output(answer));
        let (text, failed) = result_of(chain, thread, "draw");
        assert!(failed, "{text}");
        assert!(text.contains(&why), "{text}");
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
