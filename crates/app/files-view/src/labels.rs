//! The labels of the bare duck:// links an open markdown file draws, asked of their programs
//! (`view::labels`) for the file on screen, never for a sealed one, whose words stay here.
use view::prelude::*;

use crate::Files;

impl Files {
    pub(crate) fn settle_labels(&mut self, cx: &mut Context<Self>) {
        let links = self
            .file
            .ready()
            .filter(|file| file.sealed.is_none())
            .and_then(|file| file.doc.as_ref())
            .map(|doc| markdown::labels::bare_links(doc))
            .unwrap_or_default();
        let chain = self.chain.clone();
        let one_read_for_every_link = links.len() as u64;
        self.labels.show(
            &chain,
            links,
            one_read_for_every_link,
            cx,
            |files: &mut Files| &mut files.labels,
        );
    }

    pub(crate) fn labelled(&self, doc: &[markdown::Block]) -> Vec<markdown::Block> {
        markdown::labels::labelled(doc, &|link| self.labels.label(link).map(str::to_owned))
    }
}
