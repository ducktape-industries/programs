//! A text file's edit refused because someone else changed the file since it was opened: the file is
//! read again and both edits are put into one text, which goes again. files keeps no text in reach of
//! an op, so it is the form that puts them together.
use both_edits::both;
use files_contract::{BlobId, NodeRow};
use view::Ended;
use view::file_preview::Shows;
use view::prelude::*;

use crate::queries::{self, Shown};
use crate::state::Opened;
use crate::write::{Form, Write};

/// What an edit was written over, and how its file was read.
#[derive(Clone)]
pub(crate) struct Began {
    pub(crate) text: String,
    pub(crate) shown: Shown,
    pub(crate) chain: String,
    pub(crate) shows: Shows,
}

impl Form {
    pub(crate) fn read_again(&mut self, ended: &Ended, cx: &mut Context<Self>) {
        let Some(began) = self.began.clone() else {
            return;
        };
        let device = self.below.as_ref().and_then(|below| below.device.clone());
        let ask = queries::Ask {
            path: self.write.on().to_owned(),
            shown: began.shown,
            chain: began.chain,
            reader: self.whose.account(),
            device,
            kept: None,
            shows: began.shows,
            code: false,
        };
        let host = cx.host();
        let read = async move {
            let head = host.query(files_contract::ask::Head).await?;
            let read = queries::file(host, ask);
            Ok::<_, Error>((head.map(|row| row.id), read.await?))
        };
        let why = design::ended(ended).unwrap_or_default();
        cx.see_out(read, move |form, read, cx| match read {
            Ok((head, stands)) if stands.base() != form.base => {
                form.goes_over(head, &stands, why, cx)
            }
            _ => form.gives_up(why, cx),
        });
    }

    /// The refusal the edit was to go on from, felt now that it does not.
    fn gives_up(&mut self, why: String, cx: &mut Context<Self>) {
        cx.host().failed();
        self.ends_unlanded(why, cx);
    }

    fn goes_over(
        &mut self,
        head: Option<BlobId>,
        stands: &Opened,
        why: String,
        cx: &mut Context<Self>,
    ) {
        let Some(began) = &mut self.began else {
            return;
        };
        let Some(entry) = &stands.entry else {
            began.text = String::new();
            self.base = head;
            return self.gives_up(say!(someone_removed_this_file_while).into(), cx);
        };
        let text = stands.text().filter(|_| stands.editable());
        let (NodeRow::File { exec: runs, .. }, Some(text)) = (&entry.node, text) else {
            return self.gives_up(why, cx);
        };
        let both = both(&began.text, text, &self.text.text());
        began.text = text.to_owned();
        if let Write::Edit { exec, meta, .. } = &mut self.write {
            *exec = *runs;
            *meta = entry.meta.clone();
        }
        self.base = stands.base();
        self.contents.clear();
        self.text.reset(both);
        self.send(cx);
        cx.notify();
    }
}
