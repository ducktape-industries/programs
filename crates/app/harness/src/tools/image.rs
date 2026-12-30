//! `image_view` keeps an image file of `files` at a snapshot as a picture of the conversation, which is
//! looked at off the block path before the next request (`pictures.rs`); `image_generate` asks an
//! image-drawing provider in the model pool for its models and has it draw one image, as harness, from
//! references named by the blobs that hold them, committing those it kept the picture in.
use ::program::within::{Sealed, filler};
use ::program::{
    BlobId, Error, ExecCtx, HashKind, ProgramId, QueryCtx, invalid, not_found, wrong_state,
};
use abi::role::halo::http::{self, Response};
use files_trait::{EntryInfo, Node, Op as Files, Query, Reply, Snapshot};
use harness_provider_trait::{Answering, Capability, Reads};
use identity_role::AccountNumber;
use model_wire::picture::FORMAT_BYTES;
use model_wire::{Block, Class, Failure, ImageMask, Message, ServerTool, Stop, Target, UserBlock};
use pending_trait::Delivery;
use serde::Deserialize;
use serde_json::{Value, json};

use super::files::{Content, content, hold_blobs, put, resolved, snapshot, snapshot_schema, stat};
use super::{Run, Seat, Tool, blob, held_for, object, unexpected};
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
    const DESCRIPTION: &'static str = "Look at an image (png, jpeg, gif or webp) of the network's filesystem, or at a PDF where your model reads one: the result names it, and the file comes with it as it is. An image over 1568 px on its longest side comes as a JPEG copy scaled to that, and so does, at its own size, one whose copy is under half its bytes or whose file the model's provider refuses for its size. It stays in your context until the conversation is summarized, or until the model refuses a request over its images, after which it reads as words. An image kept elsewhere, such as a screenshot, is copied into files first, then viewed here.";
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
            node: Node::File { size, .. },
            ..
        }) = stat(ctx, seat.agent, &path, Some(&at))?
        else {
            return Err(not_found(format!("there is no file at {path}")));
        };
        let answer = json!({ "path": path, "snapshot": blob(&at), "size": size });
        let picture = Picture {
            name: path.rsplit('/').next().unwrap_or(&path).to_owned(),
            source: pictures::PictureSource::File { path, snapshot: at },
        };
        pictures::opened(ctx, seat.thread, seat.call, vec![picture]);
        Ok(Run::Done(answer))
    }
}

/// What begins the media types of a file that plays, and what people call one.
const PLAYED: [(&str, &str); 2] = [
    ("video/", "a film or a screen recording"),
    ("audio/", "a voice message"),
];

/// What `View` says further to an agent whose provider says which files its models read.
pub(crate) fn shows_too(reads: &Reads) -> String {
    let media = &reads.media;
    let shown = match media.is_empty() {
        true => "Your model is shown images alone: of a PDF, a film or a sound you get words that say what it is.".to_owned(),
        false => format!("You are shown these files too, each whole: {}.", media.join(", ")),
    };
    let most = heard_text::amount(reads.most);
    let together =
        format!("What one call opens may have {most} together, and a gather is one call.");
    let is_shown = |begins: &str| media.iter().any(|one| one.starts_with(begins));
    let played = PLAYED.into_iter().filter(|(begins, _)| is_shown(begins));
    let played: Vec<&str> = played.map(|(_, called)| called).collect();
    let opens = (!played.is_empty()).then(|| {
        format!(
            "So open {} that somebody speaks of here, and tell of what is in it only once you have.",
            played.join(" or ")
        )
    });
    let sentences = [Some(shown), Some(together), opens, reads.how.clone()];
    let sentences = sentences.into_iter().flatten();
    sentences.map(|sentence| format!(" {sentence}")).collect()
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

// a reference or the mask, by the blobs that hold it
struct Given {
    path: String,
    blobs: Vec<BlobId>,
}

struct Pictured {
    given: Given,
    media: &'static str,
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
        object(
            json!({
                "prompt": { "type": "string", "description": "what to draw: subject, style, composition, any text it must show" },
                "provider": { "type": "string", "description": "the model pool provider that draws, by the word agents' settings name it by; omitted, prefers the calling conversation's provider if it draws and is available, else the first available drawing provider" },
                "size": { "type": "string", "description": "size or resolution: 1024x1024, 1024x1536, 1536x1024, auto, or 1K/2K/4K/8K" },
                "aspect_ratio": { "type": "string", "description": "aspect ratio for providers that take one, such as 1:1, 16:9, 3:4 or 4:3" },
                "quality": { "type": "string", "description": "auto, low, medium or high; high takes longer" },
                "background": { "type": "string", "description": "auto, opaque or transparent" },
                "action": { "type": "string", "description": "generate, edit or auto: draw anew or edit the references; the tool decides if omitted" },
                "model": { "type": "string", "description": "the image model that draws, as its provider names it; omitted, uses the provider's default" },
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
        let (given, asks) = given(ctx, agent, &args)?;
        let then = move |ctx: &ExecCtx, answers: Vec<Result<Vec<u8>, Error>>| {
            let given = given.into_iter().zip(answers);
            let given: Result<Vec<Pictured>, Error> = given.map(pictured).collect();
            let seat = Seat {
                thread,
                agent,
                call: &call,
            };
            asked(ctx, &seat, args, given?)
        };
        Ok(Run::Outside {
            asks,
            then: Box::new(then),
        })
    }
}

fn asked(
    ctx: &ExecCtx,
    seat: &Seat,
    args: GenerateArgs,
    given: Vec<Pictured>,
) -> Result<Run, Error> {
    let service = choose_provider(ctx, seat, args.provider.as_deref())?;
    let delivery = crate::let_go::drawing(seat.thread, seat.call);
    let request = harness_provider_trait::Request {
        provider: service.clone(),
        talk: None,
        needs: Some(Capability::Image),
        head: http::Head {
            method: http::Method::Get,
            target: model_wire::LISTED.to_owned(),
            headers: Vec::new(),
        },
        body: Vec::new(),
        delivery: delivery.clone(),
    };
    let line = held_for(seat.thread, seat.call);
    let agent = seat.agent;
    let then = move |ctx: &ExecCtx, answer: Result<Vec<u8>, Error>| {
        let output = answer.map_err(|error| unanswered(&service, error))?;
        let model = turn_model(ctx, &service, &output, args.model.clone())?;
        let asked = Asked { args, given };
        drawing(ctx, agent, service, model, (line, delivery), asked)
    };
    Ok(Run::Model {
        request,
        then: Box::new(then),
    })
}

fn choose_provider(ctx: &ExecCtx, seat: &Seat, asked: Option<&str>) -> Result<String, Error> {
    if let Some(provider) = asked {
        return Ok(provider.to_owned());
    }
    let kept = crate::state::MODEL_KEPT.get(ctx, &seat.thread)?;
    if let Some(kept) = kept.filter(|kept| draws_now(ctx, seat, &kept.provider)) {
        return Ok(kept.provider);
    }
    let choice = crate::model_program::choice(ctx, Capability::Image, seat.agent)?;
    choice.ok_or_else(|| {
        invalid("no image was drawn: no account of a provider that draws takes this agent's calls")
    })
}

// one that can't be asked draws nothing
fn draws_now(ctx: &ExecCtx, seat: &Seat, provider: &str) -> bool {
    let needs = Some(Capability::Image);
    let answering = crate::model_program::answering(ctx, provider, needs, Some(seat.agent), None);
    matches!(answering, Ok(Answering::Now(_)))
}

fn turn_model(
    ctx: &ExecCtx,
    service: &str,
    output: &[u8],
    asked: Option<String>,
) -> Result<String, Error> {
    let response = abi::decode::<Response>(output).map_err(::program::kernel::error_from)?;
    if response.status != 200 {
        let failure = crate::wire::harness::failure(&response);
        return Err(stopped(service, response.status, &failure));
    }
    let offered: Vec<Value> = serde_json::from_slice(&response.body).map_err(|error| {
        let why = format!("{service}'s list of models does not read: {error}");
        undrawn(service, Class::Wire, &why)
    })?;
    let offered = offered.iter().map(|model| model.to_string().into_bytes());
    crate::model_program::draws(ctx, service, offered.collect(), asked)?
        .map_err(|why| invalid(format!("no image was drawn: {why}")))
}

type Asks = Vec<(ProgramId, Vec<u8>)>;

// the references, then the mask, each with the read of the first bytes its format is told by
fn given(
    ctx: &ExecCtx,
    agent: AccountNumber,
    args: &GenerateArgs,
) -> Result<(Vec<Given>, Asks), Error> {
    let paths: Vec<&String> = args.references.iter().chain(&args.mask).collect();
    if paths.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let Some(at) = resolved(ctx, agent, snapshot(&args.snapshot)?)? else {
        return Err(not_found(
            "files holds nothing yet, so no reference or mask can be read",
        ));
    };
    let files = filler::<Files>(ctx)?;
    let mut given = Vec::new();
    let mut asks = Vec::new();
    for path in paths {
        let Some(EntryInfo {
            node: Node::File { file, .. },
            ..
        }) = stat(ctx, agent, path, Some(&at))?
        else {
            return Err(not_found(format!(
                "no image was drawn: there is no file at {path}"
            )));
        };
        let opening = Query::Begins {
            path: path.clone(),
            at: Some(Snapshot::named(at)),
            len: FORMAT_BYTES,
        };
        asks.push((files.clone(), Sealed::of::<Files>(&opening).bytes()));
        let Content { blobs, .. } = content(ctx, agent, file)?;
        let path = path.clone();
        given.push(Given { path, blobs });
    }
    Ok((given, asks))
}

fn pictured((given, answer): (Given, Result<Vec<u8>, Error>)) -> Result<Pictured, Error> {
    let path = &given.path;
    let answer = answer.map_err(|error| {
        let why = format!("no image was drawn: {path} did not read: {}", error.message);
        Error::new(error.code, why)
    })?;
    let contents = match abi::decode(&answer).map_err(::program::kernel::error_from)? {
        Reply::Contents(contents) => contents,
        other => return Err(unexpected(files_trait::NAME, "Begins", &other)),
    };
    let Some(format) = pictures::format(&contents.bytes) else {
        return Err(invalid(format!(
            "no image was drawn: {path} is not a png, jpeg, gif or webp image"
        )));
    };
    let media = format.media();
    Ok(Pictured { given, media })
}

// a picture's blobs held until the drawing is answered, as the model node is told them
fn held(ctx: &ExecCtx, line: &[u8], given: &Given) -> Result<Vec<String>, Error> {
    hold_blobs(ctx, line, &given.blobs).map_err(|error| {
        let why = format!(
            "no image was drawn: {} changed since it was read: {}",
            given.path, error.message
        );
        Error::new(error.code, why)
    })?;
    let blobs = given.blobs.iter().map(|blob| abi::hex(blob.digest()));
    Ok(blobs.collect())
}

struct Asked {
    args: GenerateArgs,
    given: Vec<Pictured>,
}

fn drawing(
    ctx: &ExecCtx,
    agent: AccountNumber,
    service: String,
    model: String,
    (line, delivery): (Vec<u8>, Delivery),
    Asked { args, given }: Asked,
) -> Result<Run, Error> {
    let mut named = Vec::new();
    for (index, Pictured { given, media }) in (0u64..).zip(given) {
        let line = [line.as_slice(), b"given", &index.to_be_bytes()].concat();
        named.push((media.to_owned(), held(ctx, &line, &given)?));
    }
    let mask = args.mask.and_then(|_| named.pop());
    let mask = mask.map(|(media, blobs)| ImageMask {
        media,
        data: String::new(),
        blobs,
    });
    let references = named.into_iter();
    let mut blocks: Vec<UserBlock> = references
        .map(|(media, blobs)| UserBlock::Kept { media, blobs })
        .collect();
    blocks.push(UserBlock::Text { text: args.prompt });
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
        input_image_mask: mask,
    };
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
    let request = harness_provider_trait::Request {
        provider: service.clone(),
        talk: None,
        needs: Some(Capability::Image),
        head: crate::wire::turn_head(),
        body: vec![part],
        delivery,
    };
    let then = move |ctx: &ExecCtx, answer: Result<Vec<u8>, Error>| {
        let output = answer.map_err(|error| unanswered(&service, error))?;
        committed(ctx, agent, &output, service, model)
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

fn committed(
    ctx: &ExecCtx,
    agent: AccountNumber,
    output: &[u8],
    provider: String,
    model: String,
) -> Result<Run, Error> {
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
    let content = Content {
        size,
        blobs: drawn.chunks,
    };
    let path = format!("{IMAGES}/{}/{name}", day(ctx.env().time));
    let message = format!("image_generate: {path}");
    let write = put(ctx, agent, path.clone(), content, message)?;
    let answer = json!({
        "path": path,
        "name": name,
        "size": size,
        "content_type": drawn.media,
        "revised_prompt": drawn.revised_prompt,
        "provider": provider,
        "model": model,
    });
    let read = move |_: &QueryCtx, output: &[u8]| {
        let mut answer = answer;
        answer["snapshot"] = blob(&files_trait::committed(output)?.id());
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
