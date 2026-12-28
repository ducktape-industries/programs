//! The labels of the bare duck:// links forge's documents draw. Which links a page draws only its
//! draw knows: it notes the ones not asked for, and their programs are asked once it is done
//! (`view::labels`), for as long as the reader stays on the page.
use std::collections::BTreeSet;

use view::design::wanted::Wanted;
use view::labels::Labels;
use view::prelude::*;

use crate::Forge;

#[derive(Default)]
pub(crate) struct Linked {
    labels: Labels,
    asked: BTreeSet<String>,
    missing: Wanted<BTreeSet<String>>,
}

impl Forge {
    pub(crate) fn labelled(&self, blocks: &[markdown::Block]) -> Vec<markdown::Block> {
        self.note_unasked(markdown::labels::bare_links(blocks));
        let labels = &self.linked.labels;
        markdown::labels::labelled(blocks, &|link| Some(labels.shown(link)))
    }

    pub(crate) fn are_links_named(&self, blocks: &[markdown::Block]) -> bool {
        let Linked { labels, asked, .. } = &self.linked;
        let links = markdown::labels::bare_links(blocks);
        let is_named = |link: &String| asked.contains(link) & !labels.is_coming(link);
        let are_named = links.iter().all(is_named);
        self.note_unasked(links);
        are_named
    }

    fn note_unasked(&self, links: Vec<String>) {
        let Linked { asked, missing, .. } = &self.linked;
        missing.note(|missing| {
            let noted = missing.len();
            missing.extend(links.into_iter().filter(|link| !asked.contains(link)));
            missing.len() > noted
        });
    }

    pub(crate) fn follow_links(&mut self, cx: &mut Context<Self>) {
        cx.heed(
            &self.linked.missing,
            |forge, links: BTreeSet<String>, cx| {
                forge.linked.asked.extend(links);
                forge.ask_labels(cx);
                cx.notify();
            },
        )
        .detach();
    }

    pub(crate) fn leave_links(&mut self, cx: &mut Context<Self>) {
        self.linked.asked.clear();
        self.ask_labels(cx);
    }

    pub(crate) fn ask_labels(&mut self, cx: &mut Context<Self>) {
        let chain = self.session.chain_id.clone();
        let Linked { labels, asked, .. } = &mut self.linked;
        let one_read_for_every_link = asked.len() as u64;
        labels.show(
            &chain,
            asked.iter().cloned(),
            one_read_for_every_link,
            cx,
            |forge: &mut Forge| &mut forge.linked.labels,
        );
    }
}
