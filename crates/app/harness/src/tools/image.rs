//! `image_view` shows the model an image file of `files` at a snapshot, looked at off the block path;
//! `image_generate` asks an image-drawing provider in the model pool for its models and has it
//! draw one image, as harness, committing the kept chunks.
use std::collections::BTreeMap;

use ::program::{BlobId, Error, ExecCtx, HashKind, invalid, not_found, wrong_state};
use abi::role::halo::http::{self, Response};
use base64::Engine;
use files_contract::{Change, Content, EntryInfo, Node};
use identity_contract::AccountNumber;
use model_wire::adapt::{self, Provider};
use model_wire::{
    Block, Class, Failure, ImageMask, Message, Offered, ServerTool, Stop, Target, UserBlock,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::files::{resolved, snapshot, snapshot_schema, stat, with_file, with_files};
use super::{Run, Seat, Tool, blob, held_for, object};
use crate::Wire;
use crate::pictures::{self, Picture};

#[derive(Deserialize)]
pub(crate) struct ViewArgs {
    path: String,
    snapshot: Option<String>,
}

pub(crate) struct View;

impl Tool for View {
    const NAME: &'static str = "image_view";
    const DOING: &'static str = "looking at a picture";
    const ICON: &'static str = "image";
    const DESCRIPTION: &'static str = "Look at an image (png, jpeg, gif or webp) or a PDF of the network's filesystem: the result names it, and the file comes with it as it is. An image over 1568 px on its longest side comes as a JPEG copy scaled to that, and so does, at its own size, one whose copy is under half its bytes or whose file the model's provider refuses for its size. It stays in your context until the conversation is summarized, or until the model refuses a request over its images, after which it reads as words. An image kept elsewhere, such as a screenshot, is copied into files first, then viewed here.";
    type Args = ViewArgs;

    fn schema() -> Value {
        object(
            json!({
                "path": { "type": "string", "description": "an absolute file path, like /shared/qa/shot.png or /shared/qa/report.pdf" },
                "snapshot": snapshot_schema(),
            }),
            &["path"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: ViewArgs) -> Result<Run, Error> {
        let named = snapshot(&args.snapshot)?;
        let Some(at) = resolved(ctx, seat.agent, named)? else {
            return Err(not_found(
                "files holds nothing yet: commit an image file before trying to view it",
            ));
        };
        let path = args.path;
        let Some(EntryInfo {
            node: Node::File { .. },
            ..
        }) = stat(ctx, seat.agent, &path, Some(&at))?
        else {
            return Err(not_found(format!("there is no file at {path}")));
        };
        let (thread, call) = (seat.thread, seat.call.to_owned());
        let seen = path.clone();
        with_file(ctx, seat.agent, seen, named, move |ctx, at, bytes| {
            let format = pictures::format(&bytes);
            let media = match format {
                Some(format) => format.media(),
                None if pictures::is_pdf(&bytes) => model_wire::PDF,
                None => {
                    return Err(invalid(format!(
                        "{path} is not a png, jpeg, gif or webp image, nor a PDF"
                    )));
                }
            };
            let mut answer = json!({
                "path": path,
                "snapshot": blob(&at),
                "size": bytes.len(),
                "media_type": media,
            });
            let side = format.and_then(|format| pictures::dimensions(&bytes, format));
            if let Some((width, height)) = side {
                answer["width"] = json!(width);
                answer["height"] = json!(height);
            }
            let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
            let picture = Picture {
                name,
                source: pictures::PictureSource::File { path, snapshot: at },
            };
            pictures::opened(ctx, thread, &call, vec![picture]);
            Ok(Run::Done(answer))
        })
    }
}

const DRAW: &str =
    "Draw the image the user describes, once, as described. Answer with nothing else.";
const IMAGES: &str = "/shared/images";
const DAY_MS: u64 = 86_400_000;

#[derive(Deserialize)]
pub(crate) struct GenerateArgs {
    prompt: String,
    provider: Option<String>,
    size: Option<String>,
    aspect_ratio: Option<String>,
    quality: Option<String>,
    background: Option<String>,
    action: Option<String>,
    model: Option<String>,
    moderation: Option<String>,
    input_fidelity: Option<String>,
    output_format: Option<String>,
    output_compression: Option<u64>,
    #[serde(default)]
    references: Vec<String>,
    mask: Option<String>,
    snapshot: Option<String>,
}

struct Given {
    references: Vec<UserBlock>,
    mask: Option<ImageMask>,
}

pub(crate) struct Generate;

impl Tool for Generate {
    const NAME: &'static str = "image_generate";
    const DOING: &'static str = "drawing a picture";
    const ICON: &'static str = "image-plus";
    const DESCRIPTION: &'static str = "Make one image from a text prompt, optionally from reference images and a mask, through any image-drawing provider in the network's model pool. When provider is omitted, harness prefers the calling conversation's provider if it draws images and is available, else the first available image-drawing provider in the pool. When model is omitted, the provider's adapter supplies its default image model. Omitted options keep the provider's defaults; a value the provider refuses fails the call with its message. The image is committed to files as you under /shared/images/<date>/, named by the format the provider answered, and the result gives a chat Attachment's fields: path, snapshot, name, size, content_type, plus revised_prompt, provider and model.";
    const WRITES: bool = true;
    type Args = GenerateArgs;

    fn schema() -> Value {
        let providers: Vec<&str> = Provider::ALL
            .iter()
            .filter(|provider| provider.draws_images())
            .map(|provider| provider.word())
            .collect();
        let defaults: Vec<String> = Provider::ALL
            .iter()
            .filter_map(|provider| {
                provider
                    .default_image_model()
                    .map(|model| format!("{model} on {}", provider.word()))
            })
            .collect();
        object(
            json!({
                "prompt": { "type": "string", "description": "what to draw: subject, style, composition, any text it must show" },
                "provider": { "type": "string", "description": format!("the model pool provider that draws ({}); omitted, prefers the calling conversation's provider if it draws and is available, else the first available drawing provider", providers.join(", ")) },
                "size": { "type": "string", "description": "size or resolution: 1024x1024, 1024x1536, 1536x1024, auto, or 1K/2K/4K/8K" },
                "aspect_ratio": { "type": "string", "description": "aspect ratio for providers that take one, such as 1:1, 16:9, 3:4 or 4:3" },
                "quality": { "type": "string", "description": "auto, low, medium or high; high takes longer" },
                "background": { "type": "string", "description": "auto, opaque or transparent" },
                "action": { "type": "string", "description": "generate, edit or auto: draw anew or edit the references; the tool decides if omitted" },
                "model": { "type": "string", "description": format!("the image model that draws ({}); omitted, uses the provider's default", defaults.join(", ")) },
                "moderation": { "type": "string", "description": "auto or low" },
                "input_fidelity": { "type": "string", "description": "high or low: how closely an edit keeps the references' details" },
                "output_format": { "type": "string", "description": "png, jpeg or webp; the file is named by the format returned" },
                "output_compression": { "type": "integer", "description": "0-100, how much a jpeg or webp is compressed" },
                "references": { "type": "array", "items": { "type": "string" }, "description": "absolute files paths of png, jpeg, gif or webp images to draw from or edit, read as you and sent ahead of the prompt" },
                "mask": { "type": "string", "description": "an absolute files path of a mask png for editing the first reference" },
                "snapshot": snapshot_schema(),
            }),
            &["prompt"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: GenerateArgs) -> Result<Run, Error> {
        let (thread, agent) = (seat.thread, seat.agent);
        let call = seat.call.to_owned();
        with_files(ctx, agent, given(ctx, agent, &args)?, move |ctx, files| {
            let given = pictured(&args, files)?;
            let seat = Seat {
                thread,
                agent,
                call: &call,
                shown: None,
            };
            asked(ctx, &seat, args, given)
        })
    }
}

fn asked(ctx: &ExecCtx, seat: &Seat, args: GenerateArgs, given: Given) -> Result<Run, Error> {
    let provider = choose_provider(ctx, seat, args.provider.as_deref())?;
    let service = provider.word().to_owned();
    let delivery = crate::let_go::drawing(seat.thread, seat.call);
    let request = model_contract::Op::RequestFor {
        provider: service.clone(),
        capability: model_contract::Capability::Image,
        head: http::Head {
            method: http::Method::Get,
            target: model_wire::LISTED.to_owned(),
            headers: Vec::new(),
        },
        body: Vec::new(),
        delivery: delivery.clone(),
    };
    let line = held_for(seat.thread, seat.call);
    let then = move |ctx: &ExecCtx, answer: Result<Vec<u8>, Error>| {
        let output = answer.map_err(|error| unanswered(&service, error))?;
        let model = turn_model(provider, &output, args.model.as_deref())?;
        drawing(ctx, service, model, (line, delivery), args, given)
    };
    Ok(Run::Model {
        request,
        then: Box::new(then),
    })
}

fn choose_provider(ctx: &ExecCtx, seat: &Seat, asked: Option<&str>) -> Result<Provider, Error> {
    if let Some(name) = asked {
        let Some(provider) = Provider::named(name).filter(|provider| provider.draws_images())
        else {
            return Err(invalid(format!(
                "no image was drawn: provider {name} does not support image generation"
            )));
        };
        return Ok(provider);
    }
    let mut candidates = Vec::new();
    let thread_provider = crate::state::MODEL_KEPT
        .get(ctx, &seat.thread)?
        .and_then(|kept| Provider::named(&kept.provider))
        .filter(|provider| provider.draws_images());
    if let Some(provider) = thread_provider {
        candidates.push(provider);
    }
    for provider in Provider::ALL {
        let added = provider.draws_images() && !candidates.contains(&provider);
        if added {
            candidates.push(provider);
        }
    }
    for &provider in &candidates {
        if provider_available(ctx, seat.agent, provider.word())? {
            return Ok(provider);
        }
    }
    candidates
        .into_iter()
        .next()
        .ok_or_else(|| invalid("no image was drawn: no provider supports image generation"))
}

fn provider_available(ctx: &ExecCtx, agent: AccountNumber, provider: &str) -> Result<bool, Error> {
    let ask = model_contract::Query::AvailabilityFor {
        provider: provider.to_owned(),
        capability: model_contract::Capability::Image,
        usage: model_contract::UsageCheck::Known,
    };
    let reply = crate::readers::query::<model_contract::Query, model_contract::Reply>(
        ctx,
        agent,
        model_contract::PROGRAM,
        &ask,
    )?;
    Ok(matches!(
        reply,
        model_contract::Reply::AvailabilityFor(model_contract::Availability::Available(count)) if count > 0
    ))
}

fn turn_model(
    provider: Provider,
    output: &[u8],
    asked_model: Option<&str>,
) -> Result<String, Error> {
    let service = provider.word();
    let response = abi::decode::<Response>(output).map_err(::program::kernel::error_from)?;
    if response.status != 200 {
        let failure = crate::wire::harness::failure(&response);
        return Err(stopped(service, response.status, &failure));
    }
    let offered: Vec<Offered> = serde_json::from_slice(&response.body).map_err(|error| {
        let why = format!("{service}'s list of models does not read: {error}");
        undrawn(service, Class::Wire, &why)
    })?;
    adapt::image_turn_model(provider, &offered, asked_model)
        .map_err(|why| invalid(format!("no image was drawn: {why}")))
}

// the files of the references, then of the mask
fn given(
    ctx: &ExecCtx,
    agent: AccountNumber,
    args: &GenerateArgs,
) -> Result<Vec<(String, Option<BlobId>)>, Error> {
    let pictures = args.references.iter().chain(&args.mask);
    let names_no_picture = args.references.is_empty() && args.mask.is_none();
    if names_no_picture {
        return Ok(Vec::new());
    }
    let named = snapshot(&args.snapshot)?;
    if resolved(ctx, agent, named)?.is_none() {
        return Err(not_found(
            "files holds nothing yet, so no reference or mask can be read",
        ));
    }
    Ok(pictures.map(|path| (path.clone(), named)).collect())
}

fn pictured(args: &GenerateArgs, files: Vec<(BlobId, Vec<u8>)>) -> Result<Given, Error> {
    let mut files = files.into_iter();
    let mut picture = |path: &String| -> Result<(String, String), Error> {
        let bytes = files.next().map(|(_, bytes)| bytes).unwrap_or_default();
        let Some(format) = pictures::format(&bytes) else {
            return Err(invalid(format!(
                "no image was drawn: {path} is not a png, jpeg, gif or webp image"
            )));
        };
        let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
        Ok((format.media().to_owned(), data))
    };
    let mut given = Given {
        references: Vec::new(),
        mask: None,
    };
    for path in &args.references {
        let (media, data) = picture(path)?;
        given.references.push(UserBlock::Image { media, data });
    }
    if let Some(path) = &args.mask {
        let (media, data) = picture(path)?;
        given.mask = Some(ImageMask { media, data });
    }
    Ok(given)
}

fn drawing(
    ctx: &ExecCtx,
    service: String,
    model: String,
    (line, delivery): (Vec<u8>, model_contract::Delivery),
    args: GenerateArgs,
    given: Given,
) -> Result<Run, Error> {
    let image = model_wire::Image {
        size: args.size,
        aspect_ratio: args.aspect_ratio,
        quality: args.quality,
        background: args.background,
        action: args.action,
        model: args.model,
        moderation: args.moderation,
        input_fidelity: args.input_fidelity,
        output_format: args.output_format,
        output_compression: args.output_compression,
        input_image_mask: given.mask,
    };
    let mut blocks = given.references;
    blocks.push(UserBlock::Text { text: args.prompt });
    let turn = model_wire::Request {
        model: model.clone(),
        system: vec![DRAW.into()],
        server_tools: vec![ServerTool::ImageGeneration(Box::new(image))],
        messages: vec![Message::User { blocks }],
        target: Target::Unpinned,
        ..model_wire::Request::default()
    };
    let turn = serde_json::to_vec(&turn).expect("a turn is JSON");
    let line = [line.as_slice(), b"turn"].concat();
    let part = ctx.blob_put_on(HashKind::Sha256, crate::PART, turn, line)?;
    let request = model_contract::Op::RequestFor {
        provider: service.clone(),
        capability: model_contract::Capability::Image,
        head: crate::wire::turn_head(Wire::Harness),
        body: vec![part],
        delivery,
    };
    let then = move |ctx: &ExecCtx, answer: Result<Vec<u8>, Error>| {
        let output = answer.map_err(|error| unanswered(&service, error))?;
        committed(ctx, &output, service, model)
    };
    Ok(Run::Model {
        request,
        then: Box::new(then),
    })
}

struct Drawn {
    media: String,
    chunks: Vec<BlobId>,
    size: u64,
    revised_prompt: String,
}

// the pool says itself whether no account draws or the way to one was lost
fn unanswered(service: &str, error: Error) -> Error {
    let message = format!(
        "no image was drawn: no answer came back from {service}: {}",
        error.message
    );
    Error::new(error.code, message)
}

// invalid input where the same request would be turned down again, else a wrong state
fn undrawn(service: &str, class: Class, why: &str) -> Error {
    match class {
        Class::Refused | Class::Pictures | Class::Overflow => invalid(format!(
            "no image was drawn: {service} refused the request: {why}"
        )),
        Class::Dropped => wrong_state(format!(
            "no image was drawn: the connection to {service} broke off: {why}"
        )),
        Class::Wire => wrong_state(format!("no image was drawn: {why}")),
        Class::Provider | Class::Overloaded | Class::Limited | Class::Unknown => wrong_state(
            format!("no image was drawn: {service} failed to draw it: {why}"),
        ),
    }
}

// either ask, for the models or for the drawing, that ended in a failure
fn stopped(service: &str, status: u16, failure: &Failure) -> Error {
    let why = &failure.message;
    match (status, failure.class) {
        (401..=403, Class::Provider) => wrong_state(format!(
            "no image was drawn: {service} turned the account away: {why}"
        )),
        (400 | 404 | 422, Class::Provider) => undrawn(service, Class::Refused, why),
        (_, class) => undrawn(service, class, why),
    }
}

// the image the turn's reply carries, else why there is none
fn drawn(response: &Response, service: &str) -> Result<Drawn, Error> {
    let reply = crate::wire::harness::whole(response)
        .map_err(|failure| stopped(service, response.status, &failure))?;
    image_of(reply, service)
}

fn image_of(reply: model_wire::Reply, service: &str) -> Result<Drawn, Error> {
    let mut words = Vec::new();
    let mut failed = None;
    let mut told: Vec<String> = Vec::new();
    if reply.stop == Stop::Refusal {
        failed = Some(Class::Refused);
        told.extend(reply.stop_details);
    }
    for block in reply.said {
        match block {
            Block::Kept {
                media,
                chunks,
                size,
                revised_prompt,
            } if !chunks.is_empty() => {
                let named = |chunk: &String| {
                    chunk_id(chunk).ok_or_else(|| {
                        invalid(format!(
                            "no image was drawn: the model node named a chunk {chunk:?}, not 64 hex digits"
                        ))
                    })
                };
                let chunks: Result<Vec<BlobId>, Error> = chunks.iter().map(named).collect();
                return Ok(Drawn {
                    media,
                    chunks: chunks?,
                    size,
                    revised_prompt,
                });
            }
            Block::Image { data, .. } if !data.is_empty() => {
                return Err(invalid(
                    "no image was drawn: the model node answered the image's bytes, not the chunks it keeps",
                ));
            }
            Block::Kept { .. } | Block::Image { .. } => {
                failed.get_or_insert(Class::Provider);
                told.push("the image came back empty, with no reason given".to_owned());
            }
            Block::Undrawn { class, message } => {
                failed = match failed {
                    Some(Class::Refused) => failed,
                    _ => Some(class),
                };
                told.push(message);
            }
            Block::Text { text, .. } if !text.trim().is_empty() => words.push(text),
            _ => {}
        }
    }
    if !words.is_empty() {
        told.push(format!("the model said {:?}", words.join("\n")));
    }
    if told.is_empty() {
        told.push("it gave no reason".to_owned());
    }
    let why = told.join("; ");
    Err(match failed {
        Some(class) => undrawn(service, class, &why),
        None => invalid(format!(
            "no image was drawn: the model answered without drawing: {why}"
        )),
    })
}

pub(super) fn chunk_id(chunk: &str) -> Option<BlobId> {
    let digest: [u8; 32] = design::unhex(chunk)?.try_into().ok()?;
    Some(BlobId::Sha256(digest))
}

fn committed(ctx: &ExecCtx, output: &[u8], provider: String, model: String) -> Result<Run, Error> {
    let response = abi::decode::<Response>(output).map_err(::program::kernel::error_from)?;
    let drawn = drawn(&response, &provider)?;
    let size = drawn.size;
    let Some(first) = drawn.chunks.first() else {
        return Err(invalid("the image the model drew is empty"));
    };
    let name = format!(
        "{}.{}",
        &abi::hex(first.digest())[..16],
        extension_of(&drawn.media)
    );
    let content = Content::Chunks {
        size,
        chunks: drawn.chunks,
    };
    let path = format!("{IMAGES}/{}/{name}", day(ctx.env().time));
    let commit = files_contract::Op::Commit {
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
        target: files_contract::PROGRAM.into(),
        payload: abi::encode(&commit),
        rollback: false,
    };
    let answer = json!({
        "path": path,
        "name": name,
        "size": size,
        "content_type": drawn.media,
        "revised_prompt": drawn.revised_prompt,
        "provider": provider,
        "model": model,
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

fn extension_of(media: &str) -> &str {
    let subtype = media.rsplit('/').next().unwrap_or(media);
    subtype.split('+').next().unwrap_or(subtype)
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
