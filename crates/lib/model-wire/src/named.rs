//! The pictures a request names in place of carrying them: a screenshot sealed to the model nodes, by
//! its blob (`unseal`), and any other picture or PDF by the blobs that hold its bytes in turn. The node
//! that answers reads those blobs and puts each back as what the provider takes, or as words where it
//! can't, so what a request says of a picture is a line however large the picture is.
use std::collections::{BTreeMap, BTreeSet};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use crate::{Message, Request, Shown, UserBlock};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Named {
    Sealed {
        media: String,
        blob: String,
        agent: u64,
        node: String,
    },
    Kept {
        media: String,
        blobs: Vec<String>,
    },
}

impl Named {
    fn media(&self) -> &str {
        match self {
            Named::Sealed { media, .. } | Named::Kept { media, .. } => media,
        }
    }
}

fn by_block(block: &UserBlock) -> Vec<Named> {
    match block {
        UserBlock::SealedImage {
            media,
            blob,
            agent,
            node,
        } => vec![Named::Sealed {
            media: media.clone(),
            blob: blob.clone(),
            agent: *agent,
            node: node.clone(),
        }],
        UserBlock::Kept { media, blobs } => vec![Named::Kept {
            media: media.clone(),
            blobs: blobs.clone(),
        }],
        UserBlock::Result { content, .. } => content.iter().filter_map(by_shown).collect(),
        UserBlock::Text { .. } | UserBlock::Image { .. } | UserBlock::Tools { .. } => Vec::new(),
    }
}

fn by_shown(shown: &Shown) -> Option<Named> {
    match shown {
        Shown::SealedImage {
            media,
            blob,
            agent,
            node,
        } => Some(Named::Sealed {
            media: media.clone(),
            blob: blob.clone(),
            agent: *agent,
            node: node.clone(),
        }),
        Shown::Kept { media, blobs } => Some(Named::Kept {
            media: media.clone(),
            blobs: blobs.clone(),
        }),
        Shown::Text { .. } | Shown::Image { .. } => None,
    }
}

pub(crate) fn named(request: &Request) -> Vec<Named> {
    let users = request.messages.iter().filter_map(|message| match message {
        Message::User { blocks } => Some(blocks),
        Message::Assistant { .. } => None,
    });
    users.flatten().flat_map(by_block).collect()
}

/// Puts back each named picture `read` answers: as its image, whose base64 `read` gives, or as the
/// words it gives instead. One it answers nothing of stays named.
pub(crate) fn put_back(
    request: &mut Request,
    read: impl Fn(&Named) -> Option<Result<String, String>>,
) {
    let shown = |named: Named| -> Option<Shown> {
        let media = named.media().to_owned();
        Some(match read(&named)? {
            Ok(data) => Shown::Image { media, data },
            Err(text) => Shown::Text { text },
        })
    };
    for message in &mut request.messages {
        let Message::User { blocks } = message else {
            continue;
        };
        for block in blocks.iter_mut() {
            if let UserBlock::Result { content, .. } = block {
                for item in content.iter_mut() {
                    if let Some(back) = by_shown(item).and_then(shown) {
                        *item = back;
                    }
                }
                continue;
            }
            let back = by_block(block).pop().and_then(shown);
            if let Some(back) = back {
                *block = back.into();
            }
        }
    }
}

/// The blobs that hold the pictures a request names, sealed screenshots left out.
pub fn kept(request: &Request) -> BTreeSet<String> {
    let blobs = named(request).into_iter().filter_map(|named| match named {
        Named::Kept { blobs, .. } => Some(blobs),
        Named::Sealed { .. } => None,
    });
    blobs.flatten().collect()
}

/// Puts back each picture the request names by its blobs, `read` holding what each of them read as: its
/// bytes, or why it has none.
pub fn show(request: &mut Request, read: &BTreeMap<String, Result<Vec<u8>, String>>) {
    let joined = |blobs: &[String]| {
        let mut bytes = Vec::new();
        for blob in blobs {
            let unread = |why: &str| format!("picture blob {blob}: not shown, as {why}");
            match read.get(blob) {
                Some(Ok(piece)) => bytes.extend_from_slice(piece),
                Some(Err(why)) => return Err(unread(why)),
                None => return Err(unread("nothing read it")),
            }
        }
        Ok(STANDARD.encode(bytes))
    };
    put_back(request, |named| match named {
        Named::Kept { blobs, .. } => Some(joined(blobs)),
        Named::Sealed { .. } => None,
    });
}
