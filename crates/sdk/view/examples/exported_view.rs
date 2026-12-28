//! The smallest `View` and `Notifier` exported from one crate root (`export_view!`,
//! `export_notifier!`): the wasm32 probe for the entity-and-listeners shape and for one module
//! carrying both.

use serde::{Deserialize, Serialize};
use view::sentence::Pack;
use view::{
    ClickEvent, Context, InteractiveElement, IntoElement, Notifier, ParentElement, Render,
    StatefulInteractiveElement, View, Window, div,
};

#[derive(Serialize, Deserialize, Default)]
pub struct Exported {
    presses: u32,
}

const NO_WORDS: Pack = Pack {
    of: "exported",
    languages: &[],
};

impl View for Exported {
    const NAME: &'static str = "Exported";
    const DESCRIPTION: &'static str = "export_view! wasm32 probe";
    const PACK: Option<&'static Pack> = Some(&NO_WORDS);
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
    const NAME: &'static str = "Exported";
    fn new(_: &mut Context<Self>) -> Self {
        ExportedNotices
    }
}

view::export_notifier!(ExportedNotices);
