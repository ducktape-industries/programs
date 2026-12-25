//! A document's links, resolved by the SDK's `markdown::links::target` to the web through the host or
//! a file of the repository relative to the document's folder; and its fenced blocks' pictures
//! (`fence_view`), kept by the blob or the change that holds it.
use view::design::Ladder;
use view::prelude::*;

use crate::Forge;
use markdown::OnLink;
pub(crate) use markdown::links::{Target, target};

// A document's links, a relative one resolved against `dir`, its folder
// (the root for a change's body).
pub(crate) fn links(dir: Vec<u8>, forge: &Forge, cx: &mut Context<Forge>) -> OnLink {
    let (from, browsed) = (dir.clone(), forge.browsed());
    let press = cx.listener(move |forge, dest: &String, _, cx| forge.follow_link(&dir, dest, cx));
    OnLink::new(press).leading(move |dest| match target(&from, dest)? {
        Target::Web(url) => Some(url),
        Target::Path(path) => browsed.link("blob", &path),
    })
}

impl Forge {
    pub(crate) fn fences_of_the_blob(
        &self,
        oid: &str,
        drawn_as: &str,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Forge>,
    ) -> impl FnMut(&str, &str, &str) -> Option<AnyElement> {
        let blob = format!("forge-blob-{oid}");
        self.fences.in_document(blob, drawn_as, ladder, theme, cx)
    }

    pub(crate) fn fences_of_the_change(
        &self,
        part: &str,
        drawn_as: &str,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Forge>,
    ) -> impl FnMut(&str, &str, &str) -> Option<AnyElement> {
        let change = self.open_change_key().unwrap_or_default();
        let part = format!("{change}-{part}");
        self.fences.in_document(part, drawn_as, ladder, theme, cx)
    }
}
