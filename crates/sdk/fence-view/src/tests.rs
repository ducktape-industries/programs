//! Fenced blocks in a small view that keeps each drawn one until what it drew from moves, as the
//! views of a document do.
mod diagrams;
mod documents;
mod screens;

use serde::{Deserialize, Serialize};
use view::design;
use view::prelude::*;
use view::testing::TestAppContext;

use crate::{Fence, Fences, Key, Source, Stance};

#[derive(Clone, PartialEq)]
struct Block {
    lang: &'static str,
    text: &'static str,
    source: Source,
}

fn read(lang: &'static str, text: &'static str) -> Block {
    let source = Source::Read;
    Block { lang, text, source }
}

fn editable(lang: &'static str, text: &'static str) -> Block {
    let source = Source::Editable;
    Block { lang, text, source }
}

fn edited(lang: &'static str, text: &'static str) -> Block {
    let source = Source::Edited;
    Block { lang, text, source }
}

#[derive(Default, Serialize, Deserialize)]
struct Document {
    #[serde(skip)]
    blocks: Vec<Block>,
    #[serde(skip)]
    fences: Fences,
}

impl View for Document {
    const NAME: &'static str = "Document";
    const CAPABILITIES: &'static [Capability] = &[Capability::Text];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.fences = Fences::new(cx);
    }
}

impl Render for Document {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let blocks: Vec<Block> = self.blocks.clone();
        let drawn = blocks.into_iter().enumerate().map(|(at, block)| {
            let key = format!("fence-{at}");
            let seen = block.clone();
            let id = ElementId::Name(format!("{key}-kept").into());
            cx.memo(id.clone(), seen, move |document: &mut Document, _, cx| {
                let theme = *cx.global::<view::Theme>();
                let code = div().id(format!("{key}-code")).child(block.text);
                let fence = Fence {
                    key: Key::of_one_place(&key),
                    lang: block.lang,
                    text: block.text,
                    source: block.source,
                    stance: Stance::Boxed,
                    written: None,
                    asks_its_reader: false,
                    code: code.into_any_element(),
                };
                let fences = document.fences.clone();
                let drawn = fences.draw(fence, &design::POINTER, &theme, cx);
                div().id(id.clone()).child(drawn)
            })
        });
        div().children(drawn.collect::<Vec<_>>())
    }
}

fn shown(cx: &mut TestAppContext, document: &Entity<Document>, blocks: Vec<Block>) {
    cx.update(document, |document, _, cx| {
        document.blocks = blocks;
        cx.notify();
    });
    cx.run_until_parked();
}

fn clicked(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn stands(cx: &TestAppContext, id: &str) -> bool {
    cx.find(id).is_some()
}
