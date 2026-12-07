//! The viewer: Grida's embed framed by a page this view writes (`viewer.html`), joined to a room by
//! a socket under `VIEWS`, shown the room's document at each change and asked for its frames'
//! pictures, which the view keeps where `canvas_files` says, with an index chat reads.
use base64::Engine as _;
use canvas_files::{Preview, Previews, picture_of};
use files::BlobId;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::document::{Document, Frame, Grida1};

pub const VIEWS: &str = "wss://canvas.ducktape.invalid/view/";
const PAGE: &str = include_str!("viewer.html");

pub fn page(room: &str) -> String {
    let socket = Value::from(format!("{VIEWS}{room}")).to_string();
    let html = PAGE.replace("SOCKET", &socket);
    let encoded = base64::engine::general_purpose::STANDARD.encode(html);
    format!("data:text/html;base64,{encoded}")
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Told<'a> {
    Show {
        document: Grida1<'a>,
    },
    Focus {
        scene: Option<String>,
        frame: Option<String>,
    },
    Export {
        frames: Vec<String>,
    },
}

impl<'a> Told<'a> {
    pub fn show(document: &'a Document) -> Told<'a> {
        Told::Show {
            document: document.grida1(),
        }
    }

    pub fn focus(frame: Option<&Frame>) -> Told<'a> {
        Told::Focus {
            scene: frame.map(|frame| frame.scene.clone()),
            frame: frame.map(|frame| frame.id.clone()),
        }
    }

    pub fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Heard {
    Frame {
        id: String,
        png: Option<String>,
    },
    Exported,
    #[serde(other)]
    Other,
}

pub fn heard(text: &str) -> Heard {
    serde_json::from_str(text).unwrap_or(Heard::Other)
}

pub fn picture(png: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(png).ok()
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Asked {
    #[default]
    Shown,
    Saved,
}

#[derive(Debug, Default)]
pub struct Exporting {
    pub asked: Asked,
    pub socket: u32,
    pub clock: u64,
    pub frames: Vec<Frame>,
    pub kept: Option<Previews>,
    pub base: Option<BlobId>,
    pub pictures: Vec<(String, Vec<u8>)>,
}

impl Exporting {
    pub fn wanted(&self, kept: Option<&Previews>) -> bool {
        match (self.asked, kept) {
            (_, None) => true,
            (Asked::Shown, Some(kept)) => kept.clock == self.clock,
            (Asked::Saved, Some(kept)) => kept.clock <= self.clock,
        }
    }

    pub fn owed(&self) -> Vec<String> {
        (self.frames.iter())
            .filter(|frame| self.kept_as(frame).is_none())
            .map(|frame| frame.id.clone())
            .collect()
    }

    fn kept_as(&self, frame: &Frame) -> Option<&Preview> {
        (self.kept.iter())
            .flat_map(|kept| &kept.frames)
            .find(|kept| kept.id == frame.id && kept.stamp == frame.stamp && kept.picture.is_some())
    }

    pub fn previews(&self, room: &str) -> Previews {
        let frames = (self.frames.iter())
            .map(|frame| {
                let taken = self.pictures.iter().any(|(id, _)| *id == frame.id);
                let picture = match taken {
                    true => Some(picture_of(room, &frame.id)),
                    false => self.kept_as(frame).and_then(|kept| kept.picture.clone()),
                };
                Preview {
                    id: frame.id.clone(),
                    name: frame.name.clone(),
                    scene: frame.scene.clone(),
                    stamp: picture
                        .as_ref()
                        .map(|_| frame.stamp.clone())
                        .unwrap_or_default(),
                    picture,
                }
            })
            .collect();
        Previews {
            clock: self.clock,
            frames,
        }
    }

    pub fn gone(&self, room: &str) -> Vec<String> {
        let now = self.previews(room);
        let held: Vec<&String> = (now.frames.iter())
            .filter_map(|frame| frame.picture.as_ref())
            .collect();
        (self.kept.iter())
            .flat_map(|kept| &kept.frames)
            .filter_map(|frame| frame.picture.clone())
            .filter(|path| !held.contains(&path))
            .collect()
    }

    pub fn changes(&self, room: &str) -> bool {
        self.kept.as_ref() != Some(&self.previews(room))
    }
}

#[cfg(test)]
mod tests;
