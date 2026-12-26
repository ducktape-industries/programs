//! image_generate asks the openai pool for its models, then the account that listed them for one
//! turn on the one its catalog ranks highest, whose only tool draws, and commits the kept chunks.
use super::*;
use base64::Engine;
use model_wire::{Block, Class, Event, Failure, Lane, Stop, UserBlock, codex};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot really a picture";
const JPEG: &[u8] = b"\xFF\xD8\xFFnot really a picture either";
const SERVICE: &str = codex::PROVIDER;

fn a_duck() -> Value {
    json!({ "prompt": "a duck", "size": "1024x1024" })
}

fn base64_of(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn codex_held(world: &World) {
    holds_account(&world.chain, SERVICE, ACCOUNT, false);
}

fn the_open_ask(chain: &MockChain, thread: u64) -> Called {
    let whole = |row: &Called| row.delivery.whole();
    let open: Vec<Called> = called(chain).into_iter().filter(whole).collect();
    let Ok([row]) = <[Called; 1]>::try_from(open) else {
        let frames = frames(chain, thread);
        panic!("one ask of the drawing service open, but the conversation holds {frames:?}")
    };
    row
}

fn called_with(world: &World, call: &str, input: Value) -> u64 {
    codex_held(world);
    called_holding(world, call, input)
}

fn called_holding(world: &World, call: &str, input: Value) -> u64 {
    let chain = &world.chain;
    let thread = world.opened("draw", "draw a duck", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use(call, "image_generate", input)]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, call);
    thread
}

fn asked_for_models(world: &World, call: &str, input: Value) -> (u64, Called) {
    let chain = &world.chain;
    let thread = called_with(world, call, input);
    let row = the_open_ask(chain, thread);
    assert_eq!(row.ask.provider, SERVICE);
    assert_eq!(row.ask.head.target, model_wire::LISTED);
    chain.at(5, 0);
    (thread, row)
}

fn asked_to_draw(world: &World, call: &str, input: Value) -> (u64, Called) {
    let chain = &world.chain;
    let (thread, listing) = asked_for_models(world, call, input);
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
fn the_image_tool_schema_lists_each_drawing_provider_and_its_default_model() {
    let world = world();
    world.opened("draw", "draw a duck", Some(WINDOW));
    let (row, _) = open_request(&world.chain);
    let request = provider_body(&world.chain, &row);
    let tool = request["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "image_generate")
        .unwrap();
    let props = &tool["input_schema"]["properties"];
    let provider_desc = props["provider"]["description"].as_str().unwrap();
    let model_desc = props["model"]["description"].as_str().unwrap();
    assert!(props["aspect_ratio"].is_object());
    for provider in model_wire::adapt::Provider::ALL {
        let Some(default_model) = provider.default_image_model() else {
            continue;
        };
        assert!(provider_desc.contains(provider.word()), "{provider_desc}");
        assert!(model_desc.contains(default_model), "{model_desc}");
    }
}

#[test]
fn the_png_a_drawing_turn_answers_is_committed_as_the_agent() {
    let world = world();
    let chain = &world.chain;
    let (thread, row) = asked_to_draw(&world, "draw", a_duck());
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
        vec![model_wire::ServerTool::ImageGeneration(Box::new(image))]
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

fn openai_streams(events: &[Value]) -> Vec<Event> {
    let mut fold = codex::Fold::new("gpt-test");
    let mut heard: Vec<Event> = events
        .iter()
        .flat_map(|event| fold.event(&event.to_string()))
        .collect();
    heard.extend(fold.end());
    heard
}

fn openai_replies(items: &[Value]) -> Vec<Event> {
    let mut events = Vec::new();
    for (index, item) in items.iter().enumerate() {
        for kind in ["response.output_item.added", "response.output_item.done"] {
            events.push(json!({ "type": kind, "output_index": index, "item": item }));
        }
    }
    events.push(json!({ "type": "response.completed", "response": { "model": "gpt-test" } }));
    openai_streams(&events)
}

fn an_undrawn_call(error: Value) -> Value {
    json!({ "type": "image_generation_call", "id": "ig_1", "status": "failed", "result": null, "error": error })
}

fn the_model_says(text: &str) -> Value {
    json!({ "type": "message", "content": [{ "type": "output_text", "text": text }] })
}

fn why_undrawn(answer: Answer) -> String {
    let world = world();
    let (thread, drawing) = asked_to_draw(&world, "draw", a_duck());
    failed_on(&world, thread, &drawing, answer)
}

fn why_unlisted(answer: Answer) -> String {
    let world = world();
    let (thread, listing) = asked_for_models(&world, "draw", a_duck());
    failed_on(&world, thread, &listing, answer)
}

fn failed_on(world: &World, thread: u64, ask: &Called, answer: Answer) -> String {
    answer_raw(&world.chain, ask, answer);
    let (text, failed) = result_of(&world.chain, thread, "draw");
    assert!(failed, "{text}");
    text
}

#[test]
fn a_drawing_that_comes_to_nothing_says_which_way_in_the_providers_words_then_the_models() {
    let stopped = json!({
        "type": "image_generation_user_error",
        "code": "moderation_blocked",
        "message": "Your request was rejected by the safety system.",
    });
    let broken = json!({ "type": "server_error", "code": null, "message": "try later" });
    let words = the_model_says("The image tool refused the request.");
    let mut googles = drawn(Vec::new());
    if let Event::Reply(reply) = &mut googles {
        reply.stop = Stop::Refusal;
        reply.stop_details = Some("IMAGE_SAFETY: Unable to show the generated image.".into());
    }
    let cut = json!({ "type": "response.created", "response": { "model": "gpt-test" } });
    let failed = json!({ "type": "response.failed", "response": { "error": stopped } });
    let limited = Event::Failed(Failure::new(Class::Limited, "the Codex quota ran out"));
    let emptied = drawn(vec![Block::Kept {
        media: "image/png".into(),
        chunks: Vec::new(),
        size: 0,
        revised_prompt: String::new(),
    }]);
    let inline = drawn(vec![Block::Image {
        media: "image/png".into(),
        data: "iVBORw0KGgo=".into(),
        revised_prompt: String::new(),
    }]);
    for (events, why) in [
        (
            openai_replies(&[an_undrawn_call(Value::Null), words.clone()]),
            "wrong_state: no image was drawn: openai failed to draw it: the image call's status is failed, with no reason given; the model said \"The image tool refused the request.\"",
        ),
        (
            openai_replies(&[an_undrawn_call(stopped.clone()), words.clone()]),
            "invalid_input: no image was drawn: openai refused the request: moderation_blocked: Your request was rejected by the safety system.; the model said \"The image tool refused the request.\"",
        ),
        (
            openai_replies(&[an_undrawn_call(broken)]),
            "wrong_state: no image was drawn: openai failed to draw it: server_error: try later",
        ),
        (
            openai_streams(&[failed]),
            "invalid_input: no image was drawn: openai refused the request: the model's reply failed as it streamed, moderation_blocked: Your request was rejected by the safety system.",
        ),
        (
            vec![googles],
            "invalid_input: no image was drawn: openai refused the request: IMAGE_SAFETY: Unable to show the generated image.",
        ),
        (
            openai_replies(&[words]),
            "invalid_input: no image was drawn: the model answered without drawing: the model said \"The image tool refused the request.\"",
        ),
        (
            openai_replies(&[]),
            "invalid_input: no image was drawn: the model answered without drawing: it gave no reason",
        ),
        (
            openai_streams(&[cut]),
            "wrong_state: no image was drawn: the connection to openai broke off: the model's reply ended after 1 events, before the model finished it",
        ),
        (
            vec![limited],
            "wrong_state: no image was drawn: openai failed to draw it: the Codex quota ran out",
        ),
        (
            vec![emptied],
            "wrong_state: no image was drawn: openai failed to draw it: the image came back empty, with no reason given",
        ),
        (
            vec![inline],
            "invalid_input: no image was drawn: the model node answered the image's bytes, not the chunks it keeps",
        ),
    ] {
        assert_eq!(why_undrawn(Answer::Output(streamed(&events))), why);
    }
}

#[test]
fn an_error_to_either_ask_says_whether_the_request_the_account_or_the_provider_is_why() {
    let refused = "invalid_input: no image was drawn: openai refused the request: ";
    let account = "wrong_state: no image was drawn: openai turned the account away: ";
    let failed = "wrong_state: no image was drawn: openai failed to draw it: ";
    for (status, class, why) in [
        (400, "provider", refused),
        (403, "provider", account),
        (408, "provider", failed),
        (503, "overloaded", failed),
    ] {
        let message = format!("the model answered {status}");
        let failure = json!({ "class": class, "message": message });
        let answer = || Answer::Output(response(status, failure.clone()));
        let said = format!("{why}{message}");
        assert_eq!(why_unlisted(answer()), said);
        assert_eq!(why_undrawn(answer()), said);
    }
}

#[test]
fn a_drawing_no_answer_came_back_for_says_the_connection_or_the_accounts_are_why() {
    let text = why_undrawn(Answer::Failed("the connection closed".into()));
    let unanswered = "no image was drawn: no answer came back from openai: ";
    assert!(text.contains(unanswered), "{text}");
    assert!(text.ends_with("the connection closed"), "{text}");
    let world = world();
    let input = json!({ "prompt": "a duck", "provider": SERVICE });
    let thread = called_holding(&world, "draw", input);
    let (text, failed) = result_of(&world.chain, thread, "draw");
    assert!(failed, "{text}");
    assert_eq!(
        text,
        format!(
            "not_found: {unanswered}no ready openai account supports image generation on a node model is placed on"
        )
    );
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
    for answer in [empty, unranked] {
        let text = why_unlisted(Answer::Output(answer));
        let why = format!("{SERVICE} ranks none of its models to draw with");
        assert!(text.contains(&why), "{text}");
    }
}

#[test]
fn every_option_asked_reaches_the_drawing_turn_with_the_references_ahead_of_the_prompt() {
    let world = world();
    let chain = &world.chain;
    commit_bytes(chain, ADA, "/shared/art/duck.png", PNG);
    commit_bytes(chain, ADA, "/shared/art/pond.jpg", JPEG);
    commit_bytes(chain, ADA, "/shared/art/mask.png", PNG);
    let input = json!({
        "prompt": "a duck",
        "size": "1024x1536",
        "quality": "high",
        "background": "opaque",
        "action": "edit",
        "model": "gpt-image-test",
        "moderation": "low",
        "input_fidelity": "high",
        "output_format": "jpeg",
        "output_compression": 80,
        "references": ["/shared/art/duck.png", "/shared/art/pond.jpg"],
        "mask": "/shared/art/mask.png",
    });
    let (_, row) = asked_to_draw(&world, "draw", input);
    let turn: model_wire::Request = serde_json::from_value(body(chain, &row)).unwrap();
    assert_eq!(turn.model, "gpt-test");
    let image = model_wire::Image {
        size: Some("1024x1536".into()),
        quality: Some("high".into()),
        background: Some("opaque".into()),
        action: Some("edit".into()),
        model: Some("gpt-image-test".into()),
        moderation: Some("low".into()),
        input_fidelity: Some("high".into()),
        output_format: Some("jpeg".into()),
        output_compression: Some(80),
        input_image_mask: Some(model_wire::ImageMask {
            media: "image/png".into(),
            data: base64_of(PNG),
        }),
        ..model_wire::Image::default()
    };
    assert_eq!(
        turn.server_tools,
        vec![model_wire::ServerTool::ImageGeneration(Box::new(image))]
    );
    let asked = model_wire::Message::User {
        blocks: vec![
            UserBlock::Image {
                media: "image/png".into(),
                data: base64_of(PNG),
            },
            UserBlock::Image {
                media: "image/jpeg".into(),
                data: base64_of(JPEG),
            },
            UserBlock::Text {
                text: "a duck".into(),
            },
        ],
    };
    assert_eq!(turn.messages, vec![asked]);
}

#[test]
fn the_image_is_named_and_typed_by_the_format_its_reply_says() {
    let world = world();
    let chain = &world.chain;
    let input = json!({ "prompt": "a duck", "output_format": "jpeg" });
    let (thread, row) = asked_to_draw(&world, "draw", input);
    let chunk = chain.put_blob(files::CHUNK, JPEG.to_vec()).unwrap();
    let image = Block::Kept {
        media: "image/jpeg".into(),
        chunks: vec![abi::hex(chunk.digest())],
        size: JPEG.len() as u64,
        revised_prompt: String::new(),
    };
    answer_raw(chain, &row, Answer::Output(streamed(&[drawn(vec![image])])));
    let (text, failed) = result_of(chain, thread, "draw");
    assert!(!failed, "{text}");
    let result: Value = serde_json::from_str(&text).unwrap();
    let name = format!("{}.jpeg", &abi::hex(chunk.digest())[..16]);
    assert_eq!(result["name"], name);
    assert_eq!(result["content_type"], "image/jpeg");
    assert_eq!(content_of(chain, result["path"].as_str().unwrap()), JPEG);
}

#[test]
fn a_reference_or_mask_that_is_no_image_fails_the_call_naming_it() {
    for (field, named) in [
        ("references", json!(["/shared/art/notes.txt"])),
        ("mask", json!("/shared/art/notes.txt")),
    ] {
        let world = world();
        let chain = &world.chain;
        commit(chain, ADA, "/shared/art/notes.txt", "a duck, in words");
        let mut input = a_duck();
        input[field] = named;
        let thread = called_with(&world, "draw", input);
        let (text, failed) = result_of(chain, thread, "draw");
        assert!(failed, "{text}");
        let why = "/shared/art/notes.txt is not a png, jpeg, gif or webp image";
        assert!(text.contains(why), "{field}: {text}");
    }
}

#[test]
fn the_drawing_asks_the_account_whose_catalog_named_its_model() {
    let world = world();
    let chain = &world.chain;
    holds_account(chain, SERVICE, "another", false);
    let (thread, listing) = asked_for_models(&world, "draw", a_duck());
    let lister = listing.ask.account.clone();
    let models = json!([{ "id": "gpt-test", "name": "GPT test", "priority": 1 }]);
    let listed = abi::encode(&http::Response {
        status: 200,
        headers: vec![(model_wire::budget::ACCOUNT.to_owned(), lister.clone())],
        body: models.to_string().into_bytes(),
    });
    answer_raw(chain, &listing, Answer::Output(listed));
    let drawing = the_open_ask(chain, thread);
    assert_eq!(drawing.ask.head.target, model_wire::TURN);
    assert_eq!(
        drawing.ask.account, lister,
        "the drawing asks the account that listed its model, not the one used longest ago"
    );
}

#[test]
fn google_provider_picks_nano_banana_3_and_commits_the_kept_image() {
    let world = world();
    let chain = &world.chain;
    holds_account(chain, model_wire::google::PROVIDER, "ultra-1", false);
    let thread = world.opened("draw", "draw with google", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use(
            "draw-g",
            "image_generate",
            json!({ "prompt": "a duck", "provider": "google", "aspect_ratio": "1:1" })
        )]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "draw-g");
    let listing = the_open_ask(chain, thread);
    assert_eq!(listing.ask.provider, model_wire::google::PROVIDER);
    assert_eq!(listing.ask.head.target, model_wire::LISTED);
    chain.at(5, 0);
    let models = json!([
        { "id": "gemini-4-neon", "name": "Gemini Neon" },
        { "id": "gemini-nano-banana-3", "name": "Gemini Nano Banana 3", "draws": true },
    ]);
    answer_raw(chain, &listing, Answer::Output(response(200, models)));
    let drawing = the_open_ask(chain, thread);
    assert_eq!(drawing.ask.provider, model_wire::google::PROVIDER);
    assert_eq!(drawing.ask.head.target, model_wire::TURN);
    let turn: model_wire::Request = serde_json::from_value(body(chain, &drawing)).unwrap();
    assert_eq!(turn.model, model_wire::google::DEFAULT_IMAGE_MODEL);

    let chunk = chain.put_blob(files::CHUNK, PNG.to_vec()).unwrap();
    let kept = Block::Kept {
        media: "image/png".into(),
        chunks: vec![abi::hex(chunk.digest())],
        size: PNG.len() as u64,
        revised_prompt: String::new(),
    };
    let reply = Event::Reply(model_wire::Reply {
        model: model_wire::google::DEFAULT_IMAGE_MODEL.into(),
        lane: Lane::of(
            model_wire::google::PROVIDER,
            model_wire::google::DEFAULT_IMAGE_MODEL,
        ),
        said: vec![kept],
        stop: Stop::EndTurn,
        usage: model_wire::Usage::default(),
        prompt: None,
        context: None,
        stop_details: None,
    });
    chain.at(6, 0);
    answer_raw(chain, &drawing, Answer::Output(streamed(&[reply])));
    let (text, failed) = result_of(chain, thread, "draw-g");
    assert!(!failed, "{text}");
    let result: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(result["provider"], model_wire::google::PROVIDER);
    assert_eq!(result["model"], model_wire::google::DEFAULT_IMAGE_MODEL);
    assert_eq!(content_of(chain, result["path"].as_str().unwrap()), PNG);
}

#[test]
fn an_unsupported_image_provider_fails_explicitly() {
    let world = world();
    let chain = &world.chain;
    let thread = called_with(
        &world,
        "draw-bad",
        json!({ "prompt": "a duck", "provider": "anthropic" }),
    );
    let (text, failed) = result_of(chain, thread, "draw-bad");
    assert!(failed, "{text}");
    assert!(
        text.contains("provider anthropic does not support image generation"),
        "{text}"
    );
}

fn holds_grant_account(chain: &MockChain, provider: &str, name: &str) {
    let op = model::Op::Add {
        node: NODE.to_vec(),
        name: name.into(),
        base: base_of(provider).into(),
        kind: model::Kind::Grant,
        sealed: b"sealed".to_vec(),
    };
    chain.submit(signed(ADA), model::PROGRAM, &op).unwrap();
    let ctx = chain.host(model::PROGRAM).query(chain.env(model::PROGRAM));
    let key = (provider.to_string(), name.to_string());
    let generation = model::NUMBER.get(&ctx, &key).unwrap().unwrap();
    let id = model::registered(&key, Some(generation.number));
    let ready = model::Op::Checked(vec![(id, model::State::Ready)]);
    chain.submit(signed(&NODE), model::PROGRAM, &ready).unwrap();
}

#[test]
fn omitting_provider_picks_the_available_drawing_provider_when_only_google_key_is_held() {
    let world = world();
    let chain = &world.chain;
    holds_account(chain, model_wire::google::PROVIDER, "google-key", false);
    let thread = world.opened("draw", "draw with auto provider", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use(
            "draw-auto",
            "image_generate",
            json!({ "prompt": "a duck" })
        )]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "draw-auto");
    let listing = the_open_ask(chain, thread);
    assert_eq!(listing.ask.provider, model_wire::google::PROVIDER);
    assert_eq!(listing.ask.account, "google-key");
    assert_eq!(listing.ask.head.target, model_wire::LISTED);
}

#[test]
fn omitting_provider_skips_google_login_only_and_picks_openai() {
    let world = world();
    let chain = &world.chain;
    holds_grant_account(chain, model_wire::google::PROVIDER, "google-ultra");
    holds_grant_account(chain, SERVICE, "chatgpt-1");
    let thread = world.opened("draw", "draw skipping google login", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use(
            "draw-skip",
            "image_generate",
            json!({ "prompt": "a duck" })
        )]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "draw-skip");
    let listing = the_open_ask(chain, thread);
    assert_eq!(listing.ask.provider, SERVICE);
    assert_eq!(listing.ask.account, "chatgpt-1");
    assert_eq!(listing.ask.head.target, model_wire::LISTED);
}

#[test]
fn google_image_generate_routes_to_api_key_when_login_is_first_in_pool() {
    let world = world();
    let chain = &world.chain;
    holds_grant_account(chain, model_wire::google::PROVIDER, "google-ultra");
    holds_account(chain, model_wire::google::PROVIDER, "google-key", false);
    let thread = world.opened("draw", "draw with google key", Some(WINDOW));
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use(
            "draw-key",
            "image_generate",
            json!({ "prompt": "a duck", "provider": "google" })
        )]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "draw-key");
    let listing = the_open_ask(chain, thread);
    assert_eq!(listing.ask.provider, model_wire::google::PROVIDER);
    assert_eq!(listing.ask.account, "google-key");
    assert_eq!(listing.ask.head.target, model_wire::LISTED);
}
