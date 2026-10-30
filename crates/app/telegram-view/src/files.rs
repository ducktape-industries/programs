//! Profile photos and photo messages read from Telegram, one picture at a time per lane, held as images.
use crate::{Telegram, auth::decode, chats::Peer, history::Picture, rpc::Rpc, stickers::Sticker};
use grammers_tl_types::{self as tl, Serializable};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use view::prelude::*;

const PART: i32 = 1024 * 1024;
const LANES: usize = 4;

/// A picture the view reads: a person's or chat's photo, or a photo message's.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum FileKey {
    Face(Peer, i64),
    Picture(i64),
    Sticker(i64, String),
}

/// Where reading a picture stands.
#[derive(Clone)]
pub(crate) enum Fetch {
    Waiting,
    Reading,
    Ready(Arc<Image>),
    Elsewhere,
    Failed,
}

#[derive(Default)]
pub(crate) struct Files {
    pub(crate) all: BTreeMap<FileKey, Fetch>,
    queue: VecDeque<FileKey>,
    pictures: BTreeMap<i64, Picture>,
    stickers: BTreeMap<i64, Sticker>,
    parts: BTreeMap<FileKey, Vec<u8>>,
}

impl Telegram {
    pub(crate) fn face(&self, peer: Peer) -> Option<Arc<Image>> {
        let photo = self.chats.profiles.get(&peer)?.photo?;
        match self.files.all.get(&FileKey::Face(peer, photo)) {
            Some(Fetch::Ready(image)) => Some(image.clone()),
            _ => None,
        }
    }

    pub(crate) fn picture(&self, id: i64) -> Option<&Fetch> {
        self.files.all.get(&FileKey::Picture(id))
    }

    pub(crate) fn sticker_image(&self, sticker: &Sticker, size: &str) -> Option<Arc<Image>> {
        match self
            .files
            .all
            .get(&FileKey::Sticker(sticker.id, size.to_owned()))
        {
            Some(Fetch::Ready(image)) => Some(image.clone()),
            _ => None,
        }
    }

    pub(crate) fn want_sticker(&mut self, sticker: &Sticker, size: &str, cx: &mut Context<Self>) {
        self.files.stickers.insert(sticker.id, sticker.clone());
        self.want(FileKey::Sticker(sticker.id, size.to_owned()), cx);
    }

    pub(crate) fn want_face(&mut self, peer: Peer, photo: i64, cx: &mut Context<Self>) {
        self.want(FileKey::Face(peer, photo), cx);
    }

    pub(crate) fn want_picture(&mut self, picture: Picture, cx: &mut Context<Self>) {
        let key = FileKey::Picture(picture.id);
        self.files.pictures.insert(picture.id, picture);
        self.want(key, cx);
    }

    fn want(&mut self, key: FileKey, cx: &mut Context<Self>) {
        if self.files.all.contains_key(&key) {
            return;
        }
        self.files.all.insert(key.clone(), Fetch::Waiting);
        self.files.queue.push_back(key);
        self.read_files(cx);
    }

    pub(crate) fn read_files(&mut self, cx: &mut Context<Self>) {
        let reading_is_unavailable = !self.live.ready || self.live.session.user.is_none();
        if reading_is_unavailable {
            return;
        }
        while self.lanes_in_use() < LANES {
            let Some(key) = self.files.queue.pop_front() else {
                return;
            };
            match self.location(&key) {
                Some(location) => {
                    self.files.all.insert(key.clone(), Fetch::Reading);
                    self.read_part(key, location, 0, cx);
                }
                None => {
                    self.files.all.insert(key, Fetch::Failed);
                }
            }
        }
    }

    fn lanes_in_use(&self) -> usize {
        self.live
            .calls
            .values()
            .filter(|call| matches!(call.kind, Rpc::File(_, _)))
            .count()
    }

    fn location(&self, key: &FileKey) -> Option<tl::enums::InputFileLocation> {
        Some(match key {
            FileKey::Face(peer, photo) => tl::enums::InputFileLocation::InputPeerPhotoFileLocation(
                tl::types::InputPeerPhotoFileLocation {
                    big: false,
                    peer: self.input_peer(*peer).ok()?,
                    photo_id: *photo,
                },
            ),
            FileKey::Picture(id) => {
                let picture = self.files.pictures.get(id)?;
                tl::enums::InputFileLocation::InputPhotoFileLocation(
                    tl::types::InputPhotoFileLocation {
                        id: picture.id,
                        access_hash: picture.access_hash,
                        file_reference: picture.file_reference.clone(),
                        thumb_size: picture.size.clone(),
                    },
                )
            }
            FileKey::Sticker(id, size) => {
                let sticker = self.files.stickers.get(id)?;
                tl::enums::InputFileLocation::InputDocumentFileLocation(
                    tl::types::InputDocumentFileLocation {
                        id: sticker.id,
                        access_hash: sticker.access_hash,
                        file_reference: sticker.file_reference.clone(),
                        thumb_size: size.clone(),
                    },
                )
            }
        })
    }

    fn read_part(
        &mut self,
        key: FileKey,
        location: tl::enums::InputFileLocation,
        offset: i64,
        cx: &mut Context<Self>,
    ) {
        self.call(
            Rpc::File(key, offset),
            tl::functions::upload::GetFile {
                precise: false,
                cdn_supported: false,
                location,
                offset,
                limit: PART,
            }
            .to_bytes(),
            cx,
        );
    }

    pub(crate) fn file_reply(
        &mut self,
        key: FileKey,
        offset: i64,
        body: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let tl::enums::upload::File::File(file) = decode::<tl::enums::upload::File>(body)? else {
            self.file_done(key, Fetch::Elsewhere, cx);
            return Ok(());
        };
        let whole_part = file.bytes.len() == PART as usize;
        let read = self.files.parts.entry(key.clone()).or_default();
        read.extend_from_slice(&file.bytes);
        let next_part_location = whole_part.then(|| self.location(&key)).flatten();
        if let Some(location) = next_part_location {
            self.read_part(key, location, offset + i64::from(PART), cx);
            return Ok(());
        }
        let bytes = self.files.parts.remove(&key).unwrap_or_default();
        let fetch = match format(&bytes) {
            Some(format) => Fetch::Ready(Arc::new(Image::from_bytes(format, bytes))),
            None => Fetch::Failed,
        };
        self.file_done(key, fetch, cx);
        Ok(())
    }

    pub(crate) fn file_failed(&mut self, key: FileKey, error: &str, cx: &mut Context<Self>) {
        self.files.parts.remove(&key);
        let fetch = match error.starts_with("FILE_MIGRATE_") {
            true => Fetch::Elsewhere,
            false => Fetch::Failed,
        };
        self.file_done(key, fetch, cx);
    }

    fn file_done(&mut self, key: FileKey, fetch: Fetch, cx: &mut Context<Self>) {
        self.files.all.insert(key, fetch);
        self.read_files(cx);
        cx.notify();
    }
}

fn format(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some(ImageFormat::Jpeg);
    }
    if bytes.starts_with(b"\x89PNG") {
        return Some(ImageFormat::Png);
    }
    let webp = bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP";
    webp.then_some(ImageFormat::Webp)
}
