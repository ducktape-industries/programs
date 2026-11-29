//! The labels of the bare duck:// links forge's documents draw: what a frame draws records its
//! links, and the next render asks their programs for their labels (`view::labels`).
use view::prelude::*;

use crate::Forge;

impl Forge {
    pub(crate) fn labelled(&self, blocks: &[markdown::Block]) -> Vec<markdown::Block> {
        self.drawn_links
            .borrow_mut()
            .extend(markdown::labels::bare_links(blocks));
        markdown::labels::labelled(blocks, &|link| self.labels.label(link).map(str::to_owned))
    }

    pub(crate) fn settle_labels(&mut self, cx: &mut Context<Self>) {
        self.shown_links = self.drawn_links.take();
        let chain = self.session.chain_id.clone();
        let one_read_for_every_link = self.shown_links.len() as u64;
        self.labels.show(
            &chain,
            self.shown_links.iter().cloned().collect::<Vec<_>>(),
            one_read_for_every_link,
            cx,
            |forge: &mut Forge| &mut forge.labels,
        );
    }

    pub(crate) fn drew_other_links(&self) -> bool {
        *self.drawn_links.borrow() != self.shown_links
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_records_the_bare_links_it_drew_until_the_next_render_asks_for_them() {
        let mut forge = Forge::default();
        let page = "duck://net-1/@o/pages/42";
        let blocks = markdown::parse(&format!(
            "see {page} and [the room](duck://net-1/chat/general)"
        ));
        let drawn = forge.labelled(&blocks);
        assert_eq!(drawn, blocks, "no label yet: drawn as written");
        assert!(forge.drew_other_links());
        forge.shown_links = forge.drawn_links.take();
        assert_eq!(forge.shown_links.iter().collect::<Vec<_>>(), vec![page]);
        forge.labelled(&blocks);
        assert!(
            !forge.drew_other_links(),
            "the same links again ask nothing new"
        );
    }
}
