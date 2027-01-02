//! The files and diffs forge-view shows a line per row, as the host keeps them parsed
//! (`code.open`). Which rows show only the draw knows: it notes a text it lacks, the host is asked
//! once the draw is done, and what a page had open is closed once the next one stands in its place.
use std::collections::BTreeMap;

use view::design::wanted::Wanted;
use view::methods::{CodeClose, CodeOpen, CodeSource, refusal};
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
    /// The host would not take it: its lines stay plain.
    Refused,
}

#[derive(Default)]
pub(crate) struct CodeSources {
    sources: BTreeMap<String, Source>,
    left: Vec<u32>,
    missing: Wanted<BTreeMap<String, CodeSource>>,
}

impl CodeSources {
    pub(crate) fn source(
        &self,
        key: &str,
        language: &str,
        text: impl FnOnce() -> String,
    ) -> Option<u32> {
        match self.sources.get(key) {
            Some(Source::Open(handle)) => return Some(*handle),
            Some(Source::Opening | Source::Refused) => return None,
            None => {}
        }
        self.missing.note(|missing| {
            let is_news = !missing.contains_key(key);
            if is_news {
                let language = language.to_owned();
                let text = text();
                missing.insert(key.to_owned(), CodeSource { text, language });
            }
            is_news
        });
        None
    }

    fn open(&mut self, key: String, source: CodeSource, cx: &mut Context<Forge>) {
        if self.sources.contains_key(&key) {
            return;
        }
        self.sources.insert(key.clone(), Source::Opening);
        let opened = cx.host().ask::<CodeOpen>(source);
        cx.land(opened, move |forge, opened, cx| {
            forge.code_sources.opened(key, opened, cx);
        })
        .detach();
    }

    fn opened(&mut self, key: String, opened: Result<u32, Error>, cx: &mut Context<Forge>) {
        let waited = self.sources.get_mut(&key);
        let waited = waited.filter(|source| matches!(source, Source::Opening));
        match (waited, opened) {
            (Some(source), Ok(handle)) => {
                *source = Source::Open(handle);
                cx.notify();
            }
            (None, Ok(handle)) => close(handle, cx),
            (waited, Err(refused)) => {
                if let Some(source) = waited {
                    *source = Source::Refused;
                }
                if refused.code != refusal::UNKNOWN_REQUEST {
                    cx.log_refused("a file's colours", &refused);
                }
            }
        }
    }

    /// The reader left the page that asked. Its lines are still drawn until the next one is read.
    pub(crate) fn leave(&mut self) {
        let sources = std::mem::take(&mut self.sources).into_values();
        self.left.extend(sources.filter_map(|source| match source {
            Source::Open(handle) => Some(handle),
            Source::Opening | Source::Refused => None,
        }));
    }

    pub(crate) fn has_left(&self) -> bool {
        !self.left.is_empty()
    }

    pub(crate) fn close_left(&mut self, cx: &mut Context<Forge>) {
        for handle in std::mem::take(&mut self.left) {
            close(handle, cx);
        }
    }
}

impl Forge {
    pub(crate) fn follow_code(&mut self, cx: &mut Context<Self>) {
        type Missing = BTreeMap<String, CodeSource>;
        cx.heed(&self.code_sources.missing, |forge, missing: Missing, cx| {
            for (key, source) in missing {
                forge.code_sources.open(key, source, cx);
            }
        })
        .detach();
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
