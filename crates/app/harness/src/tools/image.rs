//! `image_view` shows the model an image file of `files` at a snapshot, scaled off the block path;
//! `image_generate` asks the Codex account harness's openai route names first to draw one with its
//! image tool, as harness itself, and commits the PNG to files as the agent.
use std::collections::BTreeMap;

use ::program::{BlobId, Error, ExecCtx, HashKind, invalid, not_found, unauthorized};
use abi::role::halo::http::Response;
use base64::Engine;
use files::{Change, Content, EntryInfo, Node, Query, Reply};
use identity_contract::AccountNumber;
use model_wire::{Block, Message, ServerTool, Target, UserBlock};
use serde::Deserialize;
use serde_json::{Value, json};

use super::files::{chunked, resolved, snapshot, snapshot_schema, stat};
use super::{Run, Seat, Tool, blob, held_for, object};
use crate::pictures::{self, Picture};
use crate::wire::Answered;
use crate::{TURN_WAIT, Wire};

#[derive(Deserialize)]
pub(crate) struct ViewArgs {
    path: String,
    snapshot: Option<String>,
}

pub(crate) struct View;

impl Tool for View {
    const NAME: &'static str = "image_view";
    const DESCRIPTION: &'static str = "Look at an image file of the network's filesystem (png, jpeg, gif or webp): the result names it, and the image itself comes with it, scaled to at most 1568 px on its longest side and sent as a JPEG when that is fewer bytes than the file. It stays in your context until the conversation is summarized, or until the model refuses a request over its images, after which it reads as words. An image kept elsewhere, such as a screenshot, is copied into files first, then viewed here.";
    type Args = ViewArgs;

    fn schema() -> Value {
        object(
            json!({
                "path": { "type": "string", "description": "an absolute file path, like /shared/qa/shot.png" },
                "snapshot": snapshot_schema(),
            }),
            &["path"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: ViewArgs) -> Result<Run, Error> {
        let Some(at) = resolved(ctx, seat.agent, snapshot(&args.snapshot)?)? else {
            return Err(not_found(
                "files holds nothing yet: commit an image file before trying to view it",
            ));
        };
        let path = args.path;
        let Some(EntryInfo {
            node: Node::File { size, .. },
            ..
        }) = stat(ctx, seat.agent, &path, Some(&at))?
        else {
            return Err(not_found(format!("there is no file at {path}")));
        };
        let read = Query::Read {
            path: path.clone(),
            at: Some(at),
            offset: 0,
            len: u64::MAX,
        };
        let Reply::Contents(contents) =
            crate::readers::query::<Query, Reply>(ctx, seat.agent, files::PROGRAM, &read)?
        else {
            return Err(invalid("files answered a read with something else"));
        };
        let Some(format) = pictures::format(&contents.bytes) else {
            return Err(invalid(format!(
                "{path} is not a png, jpeg, gif or webp image"
            )));
        };
        let mut answer = json!({
            "path": path,
            "snapshot": blob(&at),
            "size": size,
            "media_type": format.media(),
        });
        if let Some((width, height)) = pictures::dimensions(&contents.bytes, format) {
            answer["width"] = json!(width);
            answer["height"] = json!(height);
        }
        let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
        let picture = Picture {
            name,
            path,
            snapshot: at,
        };
        pictures::opened(ctx, seat.thread, seat.call, vec![picture]);
        Ok(Run::Done(answer))
    }
}

const IMAGE_MODEL: &str = "gpt-image-2";
const TURN_MODEL: &str = "gpt-5.5";
const DRAW: &str = "Draw the image the user describes with the image generation tool, once, as described. Answer with nothing else.";
const IMAGES: &str = "/shared/images";
const DAY_MS: u64 = 86_400_000;

#[derive(Deserialize)]
pub(crate) struct GenerateArgs {
    prompt: String,
    size: Option<String>,
    quality: Option<String>,
    background: Option<String>,
}

pub(crate) struct Generate;

impl Tool for Generate {
    const NAME: &'static str = "image_generate";
    const DESCRIPTION: &'static str = "Make one image from a text prompt with gpt-image-2, drawn by the image tool of the Codex account harness's openai route names first. The PNG is committed to files as you under /shared/images/<date>/, and the result gives a chat Attachment's fields: path, snapshot, name, size, content_type, plus revised_prompt and model. It takes 30-60 s and spends that account's Codex quota, so make an image only when it was asked for.";
    const WRITES: bool = true;
    type Args = GenerateArgs;

    fn schema() -> Value {
        object(
            json!({
                "prompt": { "type": "string", "description": "what to draw: subject, style, composition, any text it must show" },
                "size": { "type": "string", "description": "auto, 1024x1024, 1024x1536 or 1536x1024; a hint the model may override" },
                "quality": { "type": "string", "description": "auto, low, medium or high; high takes longer" },
                "background": { "type": "string", "description": "auto, opaque or transparent" },
            }),
            &["prompt"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: GenerateArgs) -> Result<Run, Error> {
        let service = drawing_service(ctx, seat.agent)?;
        let image = model_wire::Image {
            model: IMAGE_MODEL.into(),
            size: args.size,
            quality: args.quality,
            background: args.background,
        };
        let turn = model_wire::Request {
            model: TURN_MODEL.into(),
            system: vec![DRAW.into()],
            server_tools: vec![ServerTool::ImageGeneration(image)],
            messages: vec![Message::User {
                blocks: vec![UserBlock::Text { text: args.prompt }],
            }],
            target: Target::Unpinned,
            ..model_wire::Request::default()
        };
        let turn = serde_json::to_vec(&turn).expect("a turn is JSON");
        let line = [held_for(seat.thread, seat.call).as_slice(), b"turn"].concat();
        let part = ctx.blob_put_on(HashKind::Sha256, crate::PART, turn, line)?;
        let request = model::Op::Request {
            provider: service,
            prefer: None,
            head: crate::wire::turn_head(Wire::Harness),
            body: vec![part],
            delivery: model::Delivery::Whole,
            wait: Some(TURN_WAIT),
        };
        let (thread, call) = (seat.thread, seat.call.to_owned());
        let then = move |ctx: &ExecCtx, output: &[u8]| committed(ctx, thread, &call, output);
        Ok(Run::Model {
            request,
            then: Box::new(then),
        })
    }
}

// the first service of harness's openai route, after those the agent's manager prefers, that
// speaks the harness wire and serves this agent
fn drawing_service(ctx: &ExecCtx, agent: AccountNumber) -> Result<String, Error> {
    let provider = model_wire::codex::PROVIDER;
    let Some(route) = crate::providers::route(ctx, provider)? else {
        return Err(not_found(format!(
            "harness has no {provider} route, so no Codex account draws images"
        )));
    };
    let Some(running) = crate::agents::running(ctx, agent)? else {
        return Err(not_found(format!(
            "account {agent} is no agent harness runs"
        )));
    };
    let services = crate::providers::reached_by(ctx, running.manager, provider, route.services)?;
    let Some(first) = services
        .into_iter()
        .find(|entry| entry.wire.speaks_harness_wire())
    else {
        return Err(not_found(format!(
            "no service of harness's {provider} route speaks the harness wire, so none draws images"
        )));
    };
    let listed = [first.service.as_str()];
    if let Some(refused) = crate::providers::refused_to(ctx, listed, agent, running.manager)? {
        return Err(unauthorized(refused));
    }
    Ok(first.service)
}

struct Drawn {
    media: String,
    data: String,
    revised_prompt: String,
}

// the image the turn's reply carries, else why there is none
fn drawn(response: &Response) -> Result<Drawn, Error> {
    let reply = crate::wire::harness::whole(response).map_err(|answered| {
        let why = match answered {
            Answered::Failed(text) | Answered::Pictures(text) | Answered::TooLarge(text) => text,
            Answered::Overflow => "the prompt does not fit the model's window".to_owned(),
            Answered::Reply(_) => "the model's reply reads as no failure".to_owned(),
        };
        invalid(format!("no image was drawn: {why}"))
    })?;
    image_of(reply.said)
}

fn image_of(said: Vec<Block>) -> Result<Drawn, Error> {
    let mut words = Vec::new();
    for block in said {
        match block {
            Block::Image {
                media,
                data,
                revised_prompt,
            } if !data.is_empty() => {
                return Ok(Drawn {
                    media,
                    data,
                    revised_prompt,
                });
            }
            Block::Text { text, .. } if !text.trim().is_empty() => words.push(text),
            _ => {}
        }
    }
    Err(invalid(match words.is_empty() {
        true => "no image was drawn: the model answered with no image".to_owned(),
        false => format!(
            "no image was drawn: the model answered only {:?}",
            words.join("\n")
        ),
    }))
}

fn committed(ctx: &ExecCtx, thread: u64, call: &str, output: &[u8]) -> Result<Run, Error> {
    let response = abi::decode::<Response>(output).map_err(::program::kernel::error_from)?;
    let drawn = drawn(&response)?;
    let png = base64::engine::general_purpose::STANDARD
        .decode(&drawn.data)
        .map_err(|error| invalid(format!("the image the model drew is not base64: {error}")))?;
    let size = png.len() as u64;
    let content = chunked(ctx, &held_for(thread, call), &png)?;
    let Content::Chunks { chunks, .. } = &content;
    let Some(first) = chunks.first() else {
        return Err(invalid("the image the model drew is empty"));
    };
    let name = format!("{}.png", &abi::hex(first.digest())[..16]);
    let path = format!("{IMAGES}/{}/{name}", day(ctx.env().time));
    let commit = files::Op::Commit {
        base: None,
        message: format!("image_generate: {path}"),
        changes: vec![Change::Put {
            path: path.clone(),
            exec: false,
            meta: BTreeMap::new(),
            content,
        }],
    };
    let write = super::Write {
        target: files::PROGRAM.into(),
        payload: abi::encode(&commit),
        rollback: false,
    };
    let answer = json!({
        "path": path,
        "name": name,
        "size": size,
        "content_type": drawn.media,
        "revised_prompt": drawn.revised_prompt,
        "model": IMAGE_MODEL,
    });
    let read = move |output: &[u8]| {
        let snapshot = abi::decode::<BlobId>(output).map_err(::program::kernel::error_from)?;
        let mut answer = answer;
        answer["snapshot"] = blob(&snapshot);
        Ok(answer)
    };
    Ok(Run::Read {
        writes: vec![write],
        read: Box::new(read),
    })
}

// the UTC date of a time in milliseconds, as Howard Hinnant's civil_from_days reckons it
pub(crate) fn day(time: u64) -> String {
    let days = (time / DAY_MS) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = match month_from_march < 10 {
        true => month_from_march + 3,
        false => month_from_march - 9,
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}
