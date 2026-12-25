//! The screenshots a request carries sealed to the model nodes, named by their blob: the node that
//! answers opens each and puts it back as its image where it was taken for the program, agent and
//! node the request names, or as words where it was not or the node can't open it.
use std::collections::{BTreeMap, BTreeSet};

use crate::{Message, Request, Shown, UserBlock};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unsealed {
    Shot { bound: Vec<u8>, data: String },
    Words(String),
}

pub fn bound(program: &str, agent: u64, node: &str) -> Vec<u8> {
    format!("{program} {agent} {node}").into_bytes()
}

pub fn program_of(bound: &[u8]) -> Option<(&str, &[u8])> {
    let at = bound.iter().position(|byte| *byte == b' ')?;
    let program = std::str::from_utf8(&bound[..at]).ok()?;
    Some((program, &bound[at..]))
}

pub fn bound_as(program: &str, rest: &[u8]) -> Vec<u8> {
    [program.as_bytes(), rest].concat()
}

pub fn sealed(request: &Request) -> BTreeSet<String> {
    let mut blobs = BTreeSet::new();
    for message in &request.messages {
        let Message::User { blocks } = message else {
            continue;
        };
        for block in blocks {
            match block {
                UserBlock::SealedImage { blob, .. } => {
                    blobs.insert(blob.clone());
                }
                UserBlock::Result { content, .. } => {
                    for shown in content {
                        if let Shown::SealedImage { blob, .. } = shown {
                            blobs.insert(blob.clone());
                        }
                    }
                }
                UserBlock::Text { .. } | UserBlock::Image { .. } | UserBlock::Tools { .. } => {}
            }
        }
    }
    blobs
}

pub fn unseal(request: &mut Request, requester: &str, opened: &BTreeMap<String, Unsealed>) {
    for message in &mut request.messages {
        let Message::User { blocks } = message else {
            continue;
        };
        for block in blocks.iter_mut() {
            match block {
                UserBlock::SealedImage {
                    media,
                    blob,
                    agent,
                    node,
                } => {
                    if let Some(unsealed) = opened.get(blob.as_str()) {
                        let asked = bound(requester, *agent, node);
                        *block = match shown_for(unsealed, blob, &asked) {
                            Ok(data) => UserBlock::Image {
                                media: media.clone(),
                                data,
                            },
                            Err(text) => UserBlock::Text { text },
                        };
                    }
                }
                UserBlock::Result { content, .. } => {
                    for item in content.iter_mut() {
                        if let Shown::SealedImage {
                            media,
                            blob,
                            agent,
                            node,
                        } = item
                            && let Some(unsealed) = opened.get(blob.as_str())
                        {
                            let asked = bound(requester, *agent, node);
                            *item = match shown_for(unsealed, blob, &asked) {
                                Ok(data) => Shown::Image {
                                    media: media.clone(),
                                    data,
                                },
                                Err(text) => Shown::Text { text },
                            };
                        }
                    }
                }
                UserBlock::Text { .. } | UserBlock::Image { .. } | UserBlock::Tools { .. } => {}
            }
        }
    }
}

fn shown_for(unsealed: &Unsealed, blob: &str, asked: &[u8]) -> Result<String, String> {
    match unsealed {
        Unsealed::Shot { bound, data } if bound.as_slice() == asked => Ok(data.clone()),
        Unsealed::Shot { .. } => Err(format!(
            "screenshot {blob}: not shown, as it was taken for another program, agent or node than this call's"
        )),
        Unsealed::Words(text) => Err(text.clone()),
    }
}
