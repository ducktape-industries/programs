//! A model asked in the harness wire (model-wire) through the model program, on the route and model
//! the conversation itself runs on: the library's request as one user message, the answer whole.
use ::program::{BlobId, Ctx, HashKind, QueryCtx};
use abi::role::egress::http;
use memory::llm::Request;
use model_wire::{Block, Event, Message, Target, Thinking, UserBlock};

pub(crate) struct Route {
    pub(crate) model: String,
    pub(crate) service: String,
    pub(crate) target: Target,
}

pub(crate) struct Answer {
    pub(crate) text: String,
}

pub(crate) fn route(ctx: &QueryCtx, thread: u64) -> Result<Route, String> {
    let card = ctx
        .query::<harness::Query, harness::Reply>(
            harness::PROGRAM,
            &harness::Query::ThreadCard { thread },
        )
        .map_err(|error| format!("harness answered no card: {error:?}"))?;
    let harness::Reply::Agent(Some(setup)) = card else {
        return Err(format!("harness keeps no conversation {thread}"));
    };
    let harness::Configured::Routed { config, route, .. } = setup.configured else {
        return Err(format!("conversation {thread}'s agent has no model route"));
    };
    let picked = ctx
        .query::<harness::Query, harness::Reply>(
            harness::PROGRAM,
            &harness::Query::Route { thread },
        )
        .map_err(|error| format!("harness answered no route: {error:?}"))?;
    let picked = match picked {
        harness::Reply::Route(picked) => picked,
        _ => None,
    };
    let (service, target) = match picked {
        Some(harness::Route {
            service,
            account: Some(account),
            ..
        }) => (service.clone(), Target::Pinned { service, account }),
        Some(harness::Route { service, .. }) => (service, Target::Unpinned),
        None => match route.first() {
            Some(first) => (first.service.clone(), Target::Unpinned),
            None => return Err(format!("conversation {thread}'s route names no service")),
        },
    };
    Ok(Route {
        model: config.model,
        service,
        target,
    })
}

pub(crate) fn prompt(request: &Request) -> String {
    match &request.output_schema {
        Some(schema) => format!(
            "# System\n{}\n\n# Output schema (reply with one JSON object matching it)\n{}\n\n# Input\n{}",
            request.system,
            serde_json::to_string_pretty(schema).expect("a schema is JSON"),
            request.prompt
        ),
        None => format!(
            "# System\n{}\n\n# Input\n{}",
            request.system, request.prompt
        ),
    }
}

pub(crate) fn turn(route: &Route, request: &Request) -> model_wire::Request {
    model_wire::Request {
        model: route.model.clone(),
        max_tokens: request.max_tokens,
        thinking: Some(Thinking::Low),
        system: Vec::new(),
        tools: Vec::new(),
        server_tools: Vec::new(),
        messages: vec![Message::User {
            blocks: vec![UserBlock::Text {
                text: prompt(request),
            }],
        }],
        target: route.target.clone(),
        cache_key: None,
        compaction_instruction: None,
    }
}

pub(crate) fn put(ctx: &Ctx, route: &Route, request: &Request) -> Result<BlobId, String> {
    let body = serde_json::to_vec(&turn(route, request)).expect("a turn is JSON");
    ctx.blob_put(HashKind::Sha256, harness::PART, body)
        .map_err(|error| format!("the request was not put: {error:?}"))
}

pub(crate) fn request(route: &Route, body: BlobId) -> model::Op {
    let prefer = match &route.target {
        Target::Pinned { account, .. } | Target::Preferred { account, .. } => Some(account.clone()),
        Target::Unpinned | Target::Unnamed => None,
    };
    model::Op::Request {
        provider: route.service.clone(),
        prefer,
        head: http::Head {
            method: http::Method::Post,
            target: model_wire::TURN.into(),
            headers: vec![("content-type".into(), "application/json".into())],
        },
        body: vec![body],
        delivery: model::Delivery::Whole,
        wait: Some(harness::TURN_WAIT),
    }
}

pub(crate) async fn ask(ctx: &Ctx, route: &Route, body: BlobId) -> Result<Answer, String> {
    let op = request(route, body);
    let answered = ctx.call_raw(model::PROGRAM, abi::encode(&op)).await;
    ctx.blob_release(body);
    let bytes = answered.map_err(|error| format!("model answered no response: {error:?}"))?;
    let response: http::Response =
        abi::decode(&bytes).map_err(|_| "the model answer is not an HTTP response".to_owned())?;
    read(&response)
}

pub(crate) fn read(response: &http::Response) -> Result<Answer, String> {
    if response.status != 200 {
        let failure = serde_json::from_slice::<model_wire::Failure>(&response.body);
        return Err(failure
            .map(|failure| failure.message)
            .unwrap_or_else(|_| format!("the model answered {}", response.status)));
    }
    let body = String::from_utf8_lossy(&response.body);
    for event in body.split("\n\n") {
        let Some(data) = model_wire::event_data(event.as_bytes()) else {
            continue;
        };
        match serde_json::from_str::<Event>(&data) {
            Ok(Event::Reply(reply)) => {
                let text = reply
                    .said
                    .into_iter()
                    .filter_map(|block| match block {
                        Block::Text { text, .. } => Some(text),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                return Ok(Answer {
                    text: unfenced(&text),
                });
            }
            Ok(Event::Failed(failure)) => return Err(failure.message),
            _ => continue,
        }
    }
    Err("the model's stream ended without its reply".to_owned())
}

fn unfenced(text: &str) -> String {
    let trimmed = text.trim();
    let inner = trimmed
        .strip_prefix("```")
        .and_then(|rest| rest.strip_suffix("```"))
        .and_then(|rest| rest.split_once('\n'))
        .map(|(_, body)| body.trim());
    inner.unwrap_or(trimmed).to_owned()
}
