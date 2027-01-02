//! The pictures and PDFs a request names in place of carrying them, each by the blobs that hold its bytes in
//! turn. The node that answers reads those blobs and puts each back as what the provider takes, or as words
//! where it can't, so what a request says of a picture is a line however large the picture is. A request that
//! draws names its references and its mask so too, and is refused where one can't be read.
use std::collections::{BTreeMap, BTreeSet};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use crate::{Class, Failure, ImageMask, Message, Request, ServerTool, Shown, UserBlock};

struct Named {
    media: String,
    blobs: Vec<String>,
}

fn by_block(block: &UserBlock) -> Vec<Named> {
    match block {
        UserBlock::Kept { media, blobs } => vec![Named {
            media: media.clone(),
            blobs: blobs.clone(),
        }],
        UserBlock::Result { content, .. } => content.iter().filter_map(by_shown).collect(),
        UserBlock::Text { .. } | UserBlock::Image { .. } | UserBlock::Tools { .. } => Vec::new(),
    }
}

fn by_shown(shown: &Shown) -> Option<Named> {
    match shown {
        Shown::Kept { media, blobs } => Some(Named {
            media: media.clone(),
            blobs: blobs.clone(),
        }),
        Shown::Text { .. } | Shown::Image { .. } => None,
    }
}

fn by_mask(mask: &ImageMask) -> Option<Named> {
    (!mask.blobs.is_empty()).then(|| Named {
        media: mask.media.clone(),
        blobs: mask.blobs.clone(),
    })
}

fn named(request: &Request) -> Vec<Named> {
    let users = request.messages.iter().filter_map(|message| match message {
        Message::User { blocks } => Some(blocks),
        Message::Assistant { .. } => None,
    });
    let masks = request.server_tools.iter().filter_map(|tool| match tool {
        ServerTool::ImageGeneration(image) => image.input_image_mask.as_ref().and_then(by_mask),
        ServerTool::WebSearch | ServerTool::WebFetch => None,
    });
    let blocks = users.flatten().flat_map(by_block);
    blocks.chain(masks).collect()
}

/// Puts back each named picture as its image, whose base64 `read` gives, or as the words it gives
/// instead. A mask it has words for stays named.
fn put_back(request: &mut Request, read: impl Fn(&[String]) -> Result<String, String>) {
    let shown = |Named { media, blobs }: Named| match read(&blobs) {
        Ok(data) => Shown::Image { media, data },
        Err(text) => Shown::Text { text },
    };
    for message in &mut request.messages {
        let Message::User { blocks } = message else {
            continue;
        };
        for block in blocks.iter_mut() {
            if let UserBlock::Result { content, .. } = block {
                for item in content.iter_mut() {
                    if let Some(back) = by_shown(item).map(shown) {
                        *item = back;
                    }
                }
                continue;
            }
            let back = by_block(block).pop().map(shown);
            if let Some(back) = back {
                *block = back.into();
            }
        }
    }
    for tool in &mut request.server_tools {
        let ServerTool::ImageGeneration(image) = tool else {
            continue;
        };
        let Some(mask) = &mut image.input_image_mask else {
            continue;
        };
        if let Some(Ok(data)) = by_mask(mask).map(|named| read(&named.blobs)) {
            mask.data = data;
            mask.blobs.clear();
        }
    }
}

/// The blobs that hold the pictures a request names.
pub fn kept(request: &Request) -> BTreeSet<String> {
    let blobs = named(request).into_iter().map(|named| named.blobs);
    blobs.flatten().collect()
}

/// Puts back each picture the request names by its blobs, `read` holding what each of them read as: its
/// bytes, or why it has none. A request that draws is refused where one has none: words in the place of
/// a reference would have it draw another picture.
pub fn show(
    request: &mut Request,
    read: &BTreeMap<String, Result<Vec<u8>, String>>,
) -> Result<(), Failure> {
    let unread = |blob: &String| {
        let why = match read.get(blob) {
            Some(Ok(_)) => return None,
            Some(Err(why)) => why.as_str(),
            None => "nothing read it",
        };
        Some(format!("picture blob {blob}: not shown, as {why}"))
    };
    let draws = |tool: &ServerTool| matches!(tool, ServerTool::ImageGeneration(_));
    if request.server_tools.iter().any(draws) {
        let missing = kept(request).iter().find_map(unread);
        missing.map_or(Ok(()), |why| Err(Failure::new(Class::Wire, why)))?;
    }
    let joined = |blobs: &[String]| match blobs.iter().find_map(unread) {
        Some(why) => Err(why),
        None => {
            let pieces = blobs
                .iter()
                .filter_map(|blob| read.get(blob)?.as_deref().ok());
            Ok(STANDARD.encode(pieces.collect::<Vec<&[u8]>>().concat()))
        }
    };
    put_back(request, joined);
    Ok(())
}
