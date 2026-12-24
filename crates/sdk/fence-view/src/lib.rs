//! A fenced code block drawn as the picture its language writes, the same picture in every view: a
//! `mermaid` block its diagram, a `json-render` block its screen. A view keeps [`Fences`],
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
pub use json_render::Stance;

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
            false => json_render::is_fence(lang).then_some(Self::Screen),
        }
    }
}

pub fn draws(lang: &str) -> bool {
    Picture::of(lang).is_some()
}

/// One drawing of a block, by its place: whether its reader chose its source, and its diagram there.
#[derive(Default)]
struct Block {
    source_chosen: bool,
    diagram: Diagram,
}

/// The fenced blocks a view draws as pictures, by the [`Key`] it gives each; a clone holds the same
/// ones.
#[derive(Clone, Default)]
pub struct Fences {
    screens: Surfaces,
    blocks: Rc<RefCell<BTreeMap<String, Entity<Block>>>>,
    labels: Option<Entity<Labels>>,
}

impl Fences {
    /// What a view keeps from its `attach` on: only there can it ask for its labels' sizes and what
    /// its screens ask. The `Default` one draws nothing, and panics if it is asked to.
    pub fn new(cx: &mut App) -> Self {
        Self {
            screens: Surfaces::new(cx),
            blocks: Rc::default(),
            labels: Some(cx.new(Labels::new)),
        }
    }

    fn labels(&self) -> &Entity<Labels> {
        let labels = self.labels.as_ref();
        labels.expect("a view makes its fences in attach, with Fences::new")
    }

    fn block(&self, place: &str, cx: &mut App) -> Entity<Block> {
        let mut blocks = self.blocks.borrow_mut();
        let block = blocks.entry(place.to_owned());
        block
            .or_insert_with(|| cx.new(|_| Block::default()))
            .clone()
    }

    pub fn screens(&self) -> &Surfaces {
        &self.screens
    }

    pub fn in_document(
        &self,
        document: String,
        drawn_as: &str,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut App,
    ) -> impl FnMut(&str, &str, &str) -> Option<AnyElement> {
        move |drawn, lang, text| {
            let within = drawn.strip_prefix(drawn_as)?;
            let (block, place) = (format!("{document}{within}"), format!("{document}-{drawn}"));
            let (block, place) = (&*block, &*place);
            self.read(Key { block, place }, lang, text, ladder, theme, cx)
        }
    }

    pub fn read(
        &self,
        key: Key<'_>,
        lang: &str,
        text: &str,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut App,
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
            stance: Stance::Boxed,
            written: None,
            code,
        };
        Some(self.draw(fence, ladder, theme, cx))
    }
}

fn change(block: &Entity<Block>, app: &mut App, change: impl FnOnce(&mut Block) -> bool) {
    block.update(app, |block, cx| {
        if change(block) {
            cx.notify();
        }
    });
}

#[cfg(test)]
mod tests;
