//! Markdown as a document every view draws the same way: `prose`'s [`Block`]s of rich [`Text`] in both
//! designs' drawing ([`desktop`], [`phone`]), a pressed link handed to the caller's [`OnLink`].
//! [`parse`] (feature `parse`) reads markdown text into blocks.

#[macro_use(say)]
extern crate view as _;

pub mod desktop;
pub mod links;
#[cfg(feature = "parse")]
mod parse;
pub mod phone;
pub mod ruled;

use std::rc::Rc;

use view::Div;
use view::prelude::*;

#[cfg(feature = "parse")]
pub use parse::parse;
pub use prose::{Block, Marker, Marks, Text, labels};

fn marker_sign(marker: &Marker, theme: &Theme) -> AnyElement {
    match marker {
        Marker::Sign(sign) => sign.clone().into_any_element(),
        Marker::Task { done } => view::design::tick(*done, theme)
            .role(Role::Image)
            .aria_label(if *done { say!(done) } else { say!(not_done) })
            .into_any_element(),
    }
}

pub const NESTED_LIST_STEP: view::Rems = design::space::LG;

type PressLink = Rc<dyn Fn(&String, &mut Window, &mut App)>;
type LeadsTo = Rc<dyn Fn(&str) -> Option<String>>;
type DrawnOver = Rc<dyn Fn(&str, &str) -> Option<Div>>;

/// What a document's links do, each given its raw destination: a press on one, the `duck://` address
/// of what it leads to, which is the destination itself unless the caller reads it otherwise, and what
/// the caller draws over its words, for a host that draws a text's ranges.
#[derive(Clone)]
pub struct OnLink {
    press: PressLink,
    leads: LeadsTo,
    draws: DrawnOver,
}

impl OnLink {
    pub fn new(press: impl Fn(&String, &mut Window, &mut App) + 'static) -> Self {
        Self {
            press: Rc::new(press),
            leads: Rc::new(|destination| Some(destination.to_owned())),
            draws: Rc::new(|_, _| None),
        }
    }

    pub fn leading(self, leads: impl Fn(&str) -> Option<String> + 'static) -> Self {
        Self {
            leads: Rc::new(leads),
            ..self
        }
    }

    pub fn drawing(self, draws: impl Fn(&str, &str) -> Option<Div> + 'static) -> Self {
        Self {
            draws: Rc::new(draws),
            ..self
        }
    }
}

/// The caller's own drawing of a fenced block, given its element key, its language and its text; with
/// none, the block draws as its code.
pub type DrawFence<'a> = dyn FnMut(&str, &str, &str) -> Option<AnyElement> + 'a;

pub fn as_code(_: &str, _: &str, _: &str) -> Option<AnyElement> {
    None
}

fn cell(row: &[Text], c: usize) -> &Text {
    static BLANK: Text = Text {
        text: String::new(),
        runs: Vec::new(),
    };
    row.get(c).unwrap_or(&BLANK)
}

fn code_said(lang: &str) -> String {
    match lang.trim() {
        "" => say!(code).to_owned(),
        lang => say!(code_lang, lang),
    }
}

// An element id from its name, so a test or the host finds it by what it says.
fn id(text: impl Into<String>) -> ElementId {
    ElementId::Name(text.into().into())
}

view::sentences!();
