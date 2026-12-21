//! The viewer: Grida's embed framed by a page this view writes (`viewer.html`), joined to a room by
//! a socket under `VIEWS` and shown the room's document at each change; under a finger the page
//! shows the PNG Grida's own renderer paints of each frame, at the screen's density, and pinches.
use base64::Engine as _;
use serde::Serialize;
use serde_json::Value;

use crate::document::{Document, Frame, Grida1};

pub const VIEWS: &str = "wss://canvas.ducktape.invalid/view/";
const PAGE: &str = include_str!("viewer.html");

pub fn page(room: &str, touch: bool) -> String {
    let socket = Value::from(format!("{VIEWS}{room}")).to_string();
    let html = PAGE
        .replace("TOUCH", &touch.to_string())
        .replace("SOCKET", &socket);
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

#[cfg(test)]
mod tests;
