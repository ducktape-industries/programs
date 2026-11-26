//! The files and diffs forge-view shows a line per row, as the host keeps them parsed
//! (`code.open`): each opened the first time a render draws it, closed once a render no longer does.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use view::methods::{CodeClose, CodeOpen, CodeSource};
use view::prelude::*;

use crate::Forge;

pub(crate) struct SourceText {
    pub(crate) key: String,
    pub(crate) language: String,
    pub(crate) text: String,
}

enum Source {
    Opening,
    Open(u32),
}

#[derive(Default)]
pub(crate) struct CodeSources {
    sources: RefCell<BTreeMap<String, Source>>,
    drawn: RefCell<BTreeSet<String>>,
}

impl CodeSources {
    pub(crate) fn source(
        &self,
        key: &str,
        language: &str,
        text: impl FnOnce() -> String,
        cx: &mut Context<Forge>,
    ) -> Option<u32> {
        self.drawn.borrow_mut().insert(key.to_owned());
        if let Some(source) = self.sources.borrow().get(key) {
            return match source {
                Source::Opening => None,
                Source::Open(handle) => Some(*handle),
            };
        }
        self.sources
            .borrow_mut()
            .insert(key.to_owned(), Source::Opening);
        let host = cx.host();
        let asked = CodeSource {
            text: text(),
            language: language.to_owned(),
        };
        let key = key.to_owned();
        cx.land(
            async move { host.ask::<CodeOpen>(asked).await },
            move |forge, opened, cx| {
                if let Ok(handle) = opened {
                    forge.code_sources.opened(key, handle, cx);
                }
            },
        )
        .detach();
        None
    }

    fn opened(&self, key: String, handle: u32, cx: &mut Context<Forge>) {
        let waited = matches!(self.sources.borrow().get(&key), Some(Source::Opening));
        match waited {
            true => {
                self.sources.borrow_mut().insert(key, Source::Open(handle));
                cx.notify();
            }
            false => close(handle, cx),
        }
    }

    pub(crate) fn sweep(&self, cx: &mut Context<Forge>) {
        let drawn = std::mem::take(&mut *self.drawn.borrow_mut());
        let gone: Vec<String> = self
            .sources
            .borrow()
            .keys()
            .filter(|key| !drawn.contains(*key))
            .cloned()
            .collect();
        for key in gone {
            let removed = self.sources.borrow_mut().remove(&key);
            if let Some(Source::Open(handle)) = removed {
                close(handle, cx);
            }
        }
    }
}

fn close(handle: u32, cx: &mut Context<Forge>) {
    let host = cx.host();
    cx.land(
        async move { host.ask::<CodeClose>(handle).await },
        |_, _, _| {},
    )
    .detach();
}
