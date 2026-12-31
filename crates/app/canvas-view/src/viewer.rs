//! The viewer: Grida's embed framed by a page this view writes (`viewer.html`), joined to a room by
//! a socket under `VIEWS` and shown the room's document at each change; under a finger the page
//! shows the PNG Grida's own renderer paints of each frame, at the screen's density, and pinches. That
//! picture is cut at the window and never widens the page, for a phone's browser grows the window it
//! tells of with the page, and the picture is fitted to that window. A letter whose font Grida has not
//! read yet is a box in that picture, and Grida never says when it has one, so the page reads the same
//! files itself, before Grida does and again once the document is in, and asks for the picture only then. An image a frame holds is asked of the page, which finds it in
//! the document. Until its drawing shows the page says what it waits on, and why when it cannot show.
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::json;
use view::{Hsla, Theme, design};

use crate::document::{Document, Frame, Grida1};
use crate::room::Unshown;

pub const VIEWS: &str = "wss://canvas.ducktape.invalid/view/";
const PAGE: &str = include_str!("viewer.html");

pub fn page(room: &str, file: &str, touch: bool, theme: &Theme) -> String {
    let given = json!({
        "socket": format!("{VIEWS}{room}"),
        "file": file,
        "touch": touch,
        "again": design::TRY_AGAIN,
        "colours": Colours::of(theme),
    });
    let given = given.to_string().replace('<', "\\u003c");
    let html = PAGE
        .replacen("/*type*/", &design::type_scale::css(touch), 1)
        .replacen("GIVEN", &given, 1);
    let encoded = base64::engine::general_purpose::STANDARD.encode(html);
    format!("data:text/html;base64,{encoded}")
}

fn css(colour: Hsla) -> String {
    let colour = colour.to_rgb();
    let [r, g, b] = [colour.r, colour.g, colour.b].map(|part| (part * 255.).round());
    format!("rgb({r} {g} {b} / {})", colour.a)
}

/// The colours the page speaks in, as CSS.
#[derive(Debug, PartialEq, Serialize)]
pub struct Colours {
    ground: String,
    ink: String,
    quiet: String,
    raised: String,
}

impl Colours {
    fn of(theme: &Theme) -> Self {
        Self {
            ground: css(theme.background),
            ink: css(theme.foreground),
            quiet: css(theme.muted),
            raised: css(theme.surface_raised),
        }
    }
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
    Look {
        colours: Colours,
    },
    Refused {
        head: String,
        why: String,
        again: bool,
    },
}

/// What the page asks of the view.
#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Asked {
    /// Read the file again.
    Again,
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

    pub fn look(theme: &Theme) -> Told<'a> {
        Told::Look {
            colours: Colours::of(theme),
        }
    }

    pub fn refused(file: &str, unshown: Unshown) -> Told<'a> {
        let again = matches!(unshown, Unshown::Unread(_));
        let (head, why) = match unshown {
            Unshown::NoFile => (
                say!(file_is_not_in_files, file),
                say!(it_was_moved_renamed_or).to_owned(),
            ),
            Unshown::NoDocument => (
                say!(file_holds_no_canvas, file),
                say!(its_contents_are_not_canvas).to_owned(),
            ),
            Unshown::Unread(sentence) => (say!(file_could_not_be_read, file), sentence),
        };
        Told::Refused { head, why, again }
    }

    pub fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
