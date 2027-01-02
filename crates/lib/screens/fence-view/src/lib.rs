//! A fenced code block, the same in every view: a `mermaid` block drawn as its diagram, a
//! `json-render` block as its screen, any other as its code with Copy. A view keeps [`Fences`] and
//! draws each block through them.

#[macro_use(say)]
extern crate view as _;

mod diagram;
mod draw;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use json_render::Surfaces;
use view::design::{Answers, Ladder};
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

/// The fenced blocks a view draws, by the [`Key`] it gives each; a clone holds the same ones.
#[derive(Clone, Default)]
pub struct Fences {
    screens: Surfaces,
    blocks: Rc<RefCell<BTreeMap<String, Entity<Block>>>>,
    labels: Option<Entity<Labels>>,
    copied: Option<Entity<Answers>>,
}

const COPY_CODE: Words = crate::sentences::copy_code;
const COPIED: Words = crate::sentences::copied;

impl Fences {
    /// What a view keeps from its `attach` on: only there can it ask for its labels' sizes and what
    /// its screens ask. The `Default` one draws nothing, and panics if it is asked to.
    pub fn new(cx: &mut App) -> Self {
        Self {
            screens: Surfaces::new(cx),
            blocks: Rc::default(),
            labels: Some(cx.new(Labels::new)),
            copied: Some(cx.new(|_| Answers::default())),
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
            Some(self.read(Key { block, place }, lang, text, ladder, theme, cx))
        }
    }

    fn copy(
        &self,
        place: &str,
        text: &str,
        ladder: &Ladder,
        theme: &Theme,
        cx: &App,
    ) -> AnyElement {
        let copied = self.copied.as_ref();
        let copied = copied.expect("a view makes its fences in attach, with Fences::new");
        let control = format!("{place}-copy");
        let answer = copied.get().of(&control, cx);
        let (copied, said, code) = (copied.clone(), control.clone(), text.to_owned());
        let press = move |_: &ClickEvent, _: &mut Window, app: &mut App| {
            copied.update(app, |_, cx| {
                design::copies(code.clone(), said.clone(), |answers| answers, cx)
            });
        };
        let side = match ladder.touch {
            true => ladder.secondary.size,
            false => ladder.secondary.size,
        };
        design::icon_button(
            ElementId::Name(control.into()),
            design::done_icon("copy", COPIED, answer, side, theme),
            COPY_CODE,
            ladder,
            theme,
            press,
        )
        .into_any_element()
    }

    pub fn read(
        &self,
        key: Key<'_>,
        lang: &str,
        text: &str,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut App,
    ) -> AnyElement {
        let copy = Some(self.copy(key.place, text, ladder, theme, cx));
        let code = match ladder.touch {
            true => markdown::phone::code_box_with(key.place, lang, text, copy, ladder, theme),
            false => markdown::desktop::code_with(key.place, lang, text, copy, theme),
        };
        let fence = Fence {
            key,
            lang,
            text,
            source: Source::Read,
            stance: Stance::Boxed,
            written: None,
            asks_its_reader: false,
            code,
        };
        self.draw(fence, ladder, theme, cx)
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

view::sentences!();
