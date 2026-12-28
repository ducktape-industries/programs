//! The smallest `View` and `Notifier` exported from one crate root (`export_view!`,
//! `export_notifier!`): the wasm32 probe for the entity-and-listeners shape and for one module
//! carrying both.

use serde::{Deserialize, Serialize};
use view::sentence::{Line, Pack, Written};
use view::{
    ClickEvent, Context, InteractiveElement, IntoElement, Notifier, ParentElement, Render,
    StatefulInteractiveElement, View, Window, div,
};

#[derive(Serialize, Deserialize, Default)]
pub struct Exported {
    presses: u32,
}

const ENGLISH: Written<'static> = Written {
    plurals: "one: i = 1 and v = 0",
    between: ",",
    zero: '0',
    last: 3,
    others: 3,
    least: 1,
};
const MANIFEST: Pack = Pack {
    of: "exported/manifest",
    languages: &[("en", ENGLISH)],
    manifest: &[],
};
const NAME: Line = shown("exported", &["Exported"]);
const DESCRIPTION: Line = shown("what_it_is", &["export_view! wasm32 probe"]);
const WORDS: Pack = Pack {
    of: "exported",
    manifest: &[NAME, DESCRIPTION],
    ..MANIFEST
};

const fn shown(name: &'static str, lines: &'static [&'static str]) -> Line {
    Line {
        pack: &MANIFEST,
        name,
        lines,
        is_open: true,
    }
}

impl View for Exported {
    const NAME: &'static str = NAME.english();
    const DESCRIPTION: &'static str = DESCRIPTION.english();
    const PACK: Option<&'static Pack> = Some(&WORDS);
}

impl Render for Exported {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let press = cx.listener(|view, _: &ClickEvent, _, cx| {
            view.presses += 1;
            cx.notify();
        });
        div()
            .id("press")
            .on_click(press)
            .child(self.presses.to_string())
    }
}

view::export_view!(Exported);

pub struct ExportedNotices;

impl Notifier for ExportedNotices {
    const NAME: &'static str = NAME.english();
    fn new(_: &mut Context<Self>) -> Self {
        ExportedNotices
    }
}

view::export_notifier!(ExportedNotices);
