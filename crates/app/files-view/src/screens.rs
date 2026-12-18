//! A `.spec.json` file drawn by json-render as the screen it describes, one surface per path so
//! its state stays with its file; an op it asks is sent as the reader once they approve it, and
//! the ops settled are kept on this device per reader.
use json_render::{KeptSettled, render, sending};
use view::design::Ladder;
use view::prelude::*;
use view::store;

use crate::Files;

const SETTLED: &str = "screens-settled";

pub(crate) fn draw(
    view: &Files,
    path: &str,
    spec: &str,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Files>,
) -> AnyElement {
    let key = format!("files-screen-{path}");
    let surface = view.screens.get(&key);
    let hooks = sending(&surface, Files::save_screens, cx);
    render(&surface, &key, spec, ladder, theme, &hooks, cx)
}

impl Files {
    fn screens_key(&self) -> Option<String> {
        let account = self.reader.account?;
        Some(format!("reader/{account}/{SETTLED}"))
    }

    pub(crate) fn load_screens(&mut self, cx: &mut Context<Self>) {
        self.screens_kept = None;
        let Some(key) = self.screens_key() else {
            return;
        };
        let settled = store::get::<KeptSettled>(&cx.host(), &key);
        cx.land(settled, move |files, settled, cx| {
            let still_this_reader = files.screens_key().as_ref() == Some(&key);
            if !still_this_reader {
                return;
            }
            match settled {
                Ok(settled) => {
                    let loaded = settled.unwrap_or_default();
                    files.screens.keep(loaded.clone());
                    files.screens_kept = Some(key);
                    if files.screens.kept() != loaded {
                        files.save_screens(cx);
                    }
                    cx.notify();
                }
                Err(refusal) => cx.log_refused("the settled screen ops", &refusal),
            }
        })
        .detach();
    }

    pub(crate) fn save_screens(&mut self, cx: &mut Context<Self>) {
        if let Some(key) = &self.screens_kept {
            store::set(&cx.host(), key, Some(&self.screens.kept()));
        }
    }
}
