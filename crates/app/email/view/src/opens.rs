//! A mail's body as a page draws it, once this device opened it: its words with their formatting, the
//! pictures that stand in them, what it quotes apart, and its attached pictures.
use std::collections::BTreeMap;
use std::sync::Arc;

use email_contract::Mail;
use email_sealed::{Opens, Unread};
use mail::page::Piece;
use mail::reading::Read;
use markdown::Block;
use view::picture::{picture_format, picture_size};
use view::prelude::*;

use crate::member::InApp;

/// A mail's body as its page draws it, its attached pictures ready by the number of their file.
pub(crate) struct Opened {
    pub(crate) read: Read,
    /// What the mail says itself, and what it quotes at its end.
    pub(crate) own: Vec<Stretch>,
    pub(crate) quoted: Vec<Stretch>,
    pub(crate) pictures: BTreeMap<usize, Picture>,
}

/// What a mail says up to its next picture, or that picture.
pub(crate) enum Stretch {
    Said(Vec<Block>),
    Pictured {
        /// Its number among all the mail carries ([`Read::carried`]).
        file: usize,
        /// What it shows, in words.
        words: String,
        picture: Picture,
    },
}

#[derive(Clone)]
pub(crate) struct Picture {
    pub(crate) image: Arc<Image>,
    pub(crate) size: (u32, u32),
}

impl Picture {
    pub(crate) fn of(bytes: &[u8]) -> Option<Picture> {
        let (format, size) = (picture_format(bytes)?, picture_size(bytes)?);
        let image = Arc::new(Image::from_bytes(format, bytes.to_vec()));
        Some(Picture { image, size })
    }
}

fn as_a_quote(stretch: Stretch) -> Stretch {
    match stretch {
        Stretch::Said(said) if !said.iter().any(|block| matches!(block, Block::Quote(_))) => {
            Stretch::Said(vec![Block::Quote(said)])
        }
        stretch => stretch,
    }
}

fn stretches(pieces: Vec<Piece>, pictures: &BTreeMap<String, (usize, Picture)>) -> Vec<Stretch> {
    let mut stretches = Vec::new();
    for piece in pieces {
        match (piece, stretches.last_mut()) {
            (Piece::Said(block), Some(Stretch::Said(said))) => said.push(block),
            (Piece::Said(block), _) => stretches.push(Stretch::Said(vec![block])),
            (Piece::Picture { id, words }, _) => {
                let carried = pictures.get(&id).cloned();
                stretches.extend(carried.map(|(file, picture)| Stretch::Pictured {
                    file,
                    words,
                    picture,
                }));
            }
        }
    }
    stretches
}

impl Opened {
    /// A picture in its words that this app can't draw is a file of the mail.
    fn of(mut read: Read) -> Opened {
        let mut standing = Vec::new();
        for carried in std::mem::take(&mut read.pictures) {
            match Picture::of(&carried.file.bytes) {
                Some(picture) => standing.push((carried, picture)),
                None => read.files.push(carried.file),
            }
        }
        let files = read.files.iter().enumerate();
        let pictures = files.filter_map(|(at, file)| Some((at, Picture::of(&file.bytes)?)));
        let pictures = pictures.collect();
        let first = read.files.len();
        let mut by_id = BTreeMap::new();
        for (at, (carried, picture)) in standing.into_iter().enumerate() {
            by_id.insert(carried.id.clone(), (first + at, picture));
            read.pictures.push(carried);
        }
        let page = read.page.drawn();
        let quoted = stretches(page.quoted, &by_id);
        Opened {
            own: stretches(page.own, &by_id),
            quoted: quoted.into_iter().map(as_a_quote).collect(),
            pictures,
            read,
        }
    }
}

pub(crate) async fn body(host: Host, opens: Opens, mail: Mail) -> Result<Opened, Error> {
    let read = opens.body::<InApp>(&host, &mail).await;
    read.map(Opened::of).map_err(|unread| match unread {
        Unread::Shut => Error::new("unauthorized", say!(this_device_cant_open_this_mail)),
        Unread::NoMail => Error::new("invalid_input", say!(what_came_is_not_written)),
        Unread::Failed(refusal) => refusal,
    })
}
