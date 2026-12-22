//! A fenced code block drawn as the picture its language writes, the same picture in every view: a
//! `mermaid` block its diagram, a `spec` or `json-render` block its screen. A view keeps [`Fences`],
//! draws each such block through them, and hands the code that stands where the picture does not.
mod diagram;
mod draw;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use json_render::Surfaces;
use view::design::Ladder;
use view::prelude::*;

pub use draw::{Fence, Key, Source};

use diagram::{Diagram, Labels};

#[derive(Clone, Copy)]
enum Picture {
    Diagram,
    Screen,
}

impl Picture {
    fn of(lang: &str) -> Option<Self> {
        let lang = lang.trim();
        match lang.eq_ignore_ascii_case("mermaid") {
            true => Some(Self::Diagram),
            false => json_render::is_spec_fence(lang).then_some(Self::Screen),
        }
    }
}

pub fn draws(lang: &str) -> bool {
    Picture::of(lang).is_some()
}

#[derive(Default)]
struct Block {
    source_chosen: bool,
    diagram: Diagram,
    revision: u64,
}

#[derive(Default)]
struct Held {
    blocks: BTreeMap<String, Block>,
    labels: Labels,
}

/// The fenced blocks a view draws as pictures, by the [`Key`] it gives each; a clone holds the same
/// ones.
#[derive(Clone, Default)]
pub struct Fences {
    screens: Surfaces,
    held: Rc<RefCell<Held>>,
}

impl Fences {
    pub fn screens(&self) -> &Surfaces {
        &self.screens
    }

    pub fn revision_under(&self, prefix: &str) -> u64 {
        let held = self.held.borrow();
        let under = held.blocks.range(prefix.to_owned()..);
        let blocks = under.take_while(|(key, _)| key.starts_with(prefix));
        let revisions = blocks.map(|(_, block)| block.revision);
        self.screens.revision_under(prefix) + revisions.sum::<u64>()
    }

    pub fn in_document<V: View>(
        &self,
        document: String,
        drawn_as: &str,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<V>,
    ) -> impl FnMut(&str, &str, &str) -> Option<AnyElement> {
        move |drawn, lang, text| {
            let within = drawn.strip_prefix(drawn_as)?;
            let (block, place) = (format!("{document}{within}"), format!("{document}-{drawn}"));
            let (block, place) = (&*block, &*place);
            self.read(Key { block, place }, lang, text, ladder, theme, cx)
        }
    }

    pub fn read<V: View>(
        &self,
        key: Key<'_>,
        lang: &str,
        text: &str,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<V>,
    ) -> Option<AnyElement> {
        if !draws(lang) {
            return None;
        }
        let code = match ladder.touch {
            true => markdown::phone::code_box(key.place, lang, text, ladder, theme),
            false => markdown::desktop::code(key.place, lang, text, theme),
        };
        let fence = Fence {
            key,
            lang,
            text,
            source: Source::Read,
            code,
        };
        Some(self.draw(fence, ladder, theme, cx))
    }

    fn change<V: 'static>(
        &self,
        place: &str,
        cx: &mut Context<V>,
        change: impl FnOnce(&mut Block) -> bool,
    ) {
        let mut held = self.held.borrow_mut();
        let block = held.blocks.entry(place.to_owned()).or_default();
        if change(block) {
            block.revision += 1;
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests;
