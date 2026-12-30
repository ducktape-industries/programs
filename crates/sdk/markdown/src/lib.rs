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

use std::ops::Range;
use std::rc::Rc;

use view::prelude::*;
use view::{Div, InteractiveText};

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
type HoldLink = Rc<dyn Fn(&String, &ClickEvent, &mut Window, &mut App)>;
type LeadsTo = Rc<dyn Fn(&str) -> Option<String>>;
type DrawnOver = Rc<dyn Fn(&str, &str) -> Option<Div>>;

/// What a document's links do, each given its raw destination: a press on one, a press of the second
/// button or a held finger, which is the nodes' around the text unless the caller takes it, the
/// `duck://` address of what it leads to, which is the destination itself unless the caller reads it
/// otherwise, and what the caller draws over its words, for a host that draws a text's ranges.
#[derive(Clone)]
pub struct OnLink {
    press: PressLink,
    hold: Option<HoldLink>,
    leads: LeadsTo,
    draws: DrawnOver,
}

impl OnLink {
    pub fn new(press: impl Fn(&String, &mut Window, &mut App) + 'static) -> Self {
        Self {
            press: Rc::new(press),
            hold: None,
            leads: Rc::new(|destination| Some(destination.to_owned())),
            draws: Rc::new(|_, _| None),
        }
    }

    pub fn holding(
        self,
        hold: impl Fn(&String, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            hold: Some(Rc::new(hold)),
            ..self
        }
    }

    fn heard_on(
        &self,
        words: InteractiveText,
        links: Vec<Range<usize>>,
        targets: Vec<String>,
    ) -> InteractiveText {
        let (press, targets) = (self.press.clone(), Rc::new(targets));
        let held = self.hold.clone().map(|hold| (hold, targets.clone()));
        let words = match held {
            Some((hold, targets)) => words
                .on_aux_click(links.clone(), move |index, event, window, cx| {
                    hold(&targets[index], event, window, cx)
                }),
            None => words,
        };
        words.on_click(links, move |index, window, cx| {
            if let Some(target) = targets.get(index) {
                press(target, window, cx);
            }
        })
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
