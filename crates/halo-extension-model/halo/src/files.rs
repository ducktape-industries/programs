//! The files that the messages of an encrypted request attach, which stand on the network encrypted under
//! keys of their own that only its words tell. Whoever answers it reads them here as its provider takes
//! them: a picture as the model looks at it, a PDF as it is, and of a text its beginning. Each request
//! reads them anew, since nothing that was told of it stays on this computer once it is answered.
use abi::BlobId;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use heard_text::amount;
use model_wire::{Message, PDF, Request, UserBlock, picture};
use picture_fit::described;
use program::Ctx;
use seal::segments::{self, SEGMENT};
use sealed_words::{File, Held, Said, parted};

use crate::hosted;

/// The most a provider takes of a file in one request: 32 MB of it, as base64.
const LARGEST: u64 = 24 * 1024 * 1024;
/// How much of a text a model is shown.
const TEXT: usize = 128 * 1024;

/// Files a message of a request attaches, and the block of it that what they show goes before.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Attached {
    pub(crate) message: usize,
    pub(crate) before: usize,
    pub(crate) files: Vec<File>,
}

/// Takes what `held` opens of files out of the messages of `request`, which are left as their words.
pub(crate) fn taken_out(request: &mut Request, held: &Held) -> Vec<Attached> {
    let mut attached = Vec::new();
    for (message, said) in request.messages.iter_mut().enumerate() {
        let Message::User { blocks } = said else {
            continue;
        };
        for block in std::mem::take(blocks) {
            let UserBlock::Text { text } = block else {
                blocks.push(block);
                continue;
            };
            for part in parted(&text, held) {
                match part {
                    Said::Text(text) if text.trim().is_empty() => {}
                    Said::Text(text) => blocks.push(UserBlock::Text { text }),
                    Said::Files(files) => attached.push(Attached {
                        message,
                        before: blocks.len(),
                        files,
                    }),
                }
            }
        }
    }
    attached
}

/// Puts what each file shows back where its message attached it.
pub(crate) async fn shown(ctx: &Ctx, request: &mut Request, attached: Vec<Attached>) {
    for at in attached.into_iter().rev() {
        let mut seen = Vec::new();
        for file in &at.files {
            seen.extend(look(ctx, file).await);
        }
        if let Some(Message::User { blocks }) = request.messages.get_mut(at.message) {
            blocks.splice(at.before..at.before, seen);
        }
    }
}

async fn look(ctx: &Ctx, file: &File) -> Vec<UserBlock> {
    let seen = match read(ctx, file).await {
        Ok(bytes) => seen(file, &bytes),
        Err(why) => Err(why),
    };
    seen.unwrap_or_else(|why| {
        let text = format!("{}: not shown, {why}", file.name);
        vec![UserBlock::Text { text }]
    })
}

async fn segment(ctx: &Ctx, file: &File, index: usize) -> Result<Vec<u8>, String> {
    let chunk = file.chunks.get(index).ok_or("it holds nothing")?;
    let held = hosted::blobs(ctx, vec![BlobId::Sha256(*chunk)]).await;
    let held = held.map_err(|error| format!("this node could not read it: {}", error.message))?;
    let sealed = held.into_iter().next().flatten();
    let sealed = sealed.ok_or("this node does not hold it")?.body;
    let is_last = index + 1 == file.chunks.len();
    segments::open(&file.key, index as u64, is_last, &sealed)
        .map_err(|_| "its key does not open it".to_owned())
}

/// What of a file is needed to show it: all of a picture or a PDF, and the first piece of any other.
async fn read(ctx: &Ctx, file: &File) -> Result<Vec<u8>, String> {
    if file.media.starts_with("audio/") {
        return Err("it is a sound, which you can't hear in an encrypted conversation: say so, and ask them to write what it says".to_owned());
    }
    let mut bytes = segment(ctx, file, 0).await?;
    if !is_shown_whole(&bytes) {
        return Ok(bytes);
    }
    let most = file.chunks.len() as u64 * SEGMENT;
    if most > LARGEST {
        return Err(format!(
            "{}, too large to show: a model takes at most {}",
            amount(file.size),
            amount(LARGEST)
        ));
    }
    for index in 1..file.chunks.len() {
        bytes.extend(segment(ctx, file, index).await?);
    }
    Ok(bytes)
}

fn is_pdf(bytes: &[u8]) -> bool {
    bytes.starts_with(b"%PDF-")
}

fn is_shown_whole(bytes: &[u8]) -> bool {
    is_pdf(bytes) | picture::format(bytes).is_some()
}

/// What a model is shown of a file by the bytes it starts with, whatever type its message gave it.
pub(crate) fn seen(file: &File, bytes: &[u8]) -> Result<Vec<UserBlock>, String> {
    let (name, size) = (&file.name, bytes.len() as u64);
    let image = |text: String, media: &str, bytes: &[u8]| {
        let image = UserBlock::Image {
            media: media.to_owned(),
            data: STANDARD.encode(bytes),
        };
        vec![UserBlock::Text { text }, image]
    };
    if is_pdf(bytes) {
        let text = format!("{name}: {PDF}, {}", amount(size));
        return Ok(image(text, PDF, bytes));
    }
    if picture::format(bytes).is_none() {
        return text(file, bytes).map(|text| vec![UserBlock::Text { text }]);
    }
    let fitted = picture_fit::fitted(bytes)?;
    let media = fitted.format.media();
    let what = format!("{name}: {}", described(media, size, fitted.side));
    Ok(match fitted.copy {
        None => image(what, media, bytes),
        Some(copy) => {
            let text = format!("{what}, {}", copy.told());
            image(text, picture::Format::Jpeg.media(), &copy.bytes)
        }
    })
}

fn text(file: &File, bytes: &[u8]) -> Result<String, String> {
    let first = &bytes[..bytes.len().min(TEXT)];
    let read = match std::str::from_utf8(first) {
        Ok(read) => Some(read),
        Err(error) if error.error_len().is_none() => {
            std::str::from_utf8(&first[..error.valid_up_to()]).ok()
        }
        Err(_) => None,
    };
    let is_text = |read: &&str| !read.contains('\0');
    let read = read.filter(is_text).ok_or(
        "it is neither a picture, a PDF nor a text, and no other kind of file can be read here",
    )?;
    let name = &file.name;
    Ok(match file.size > read.len() as u64 {
        true => format!(
            "{name}, a text of {}, of which only the first {} can be read here:\n{read}",
            amount(file.size),
            amount(read.len() as u64)
        ),
        false => format!("{name}, a text:\n{read}"),
    })
}
