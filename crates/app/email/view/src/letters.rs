//! The letters written here and not sent, each in a record of this device's store by the name its route
//! knows it by (`view::unsent`), sealed as the mail of its address is. A record holds a letter's words
//! and the names of its files: one taken up without them says which to put in again.
use std::collections::BTreeMap;

use email_contract::{MailboxId, ThreadId};
use serde::{Deserialize, Serialize};
use view::prelude::*;
use view::unsent::{Records, Writes};

use crate::Email;
use crate::draft::Sent;

/// A letter as its record holds it.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Written {
    pub(crate) from: Option<MailboxId>,
    pub(crate) to: String,
    pub(crate) subject: String,
    pub(crate) text: String,
    pub(crate) thread: Option<ThreadId>,
    pub(crate) refers: Vec<String>,
    pub(crate) also: Vec<String>,
    pub(crate) files: Vec<String>,
    /// It was sent, and nothing said here yet how that ended.
    pub(crate) sent: Option<Sent>,
}

impl Writes for Email {
    const IN_SNAPSHOT: bool = false;

    fn records(&mut self) -> &mut Records {
        &mut self.records
    }

    fn writer(&self) -> Option<u64> {
        self.account()
    }

    fn written(&self) -> BTreeMap<String, Vec<u8>> {
        let written = self.drafts.iter().filter(|(_, draft)| !draft.is_blank());
        let written = written.map(|(name, draft)| {
            let words = serde_json::to_vec(&draft.written()).unwrap_or_default();
            (name.clone(), words)
        });
        written.collect()
    }

    fn take_up(&mut self, name: &str, words: Option<&[u8]>, cx: &mut Context<Self>) {
        let written = match words.map(serde_json::from_slice::<Written>) {
            None => Written::default(),
            Some(Ok(written)) => written,
            Some(Err(_)) => return,
        };
        let held = self.drafts.remove(name).unwrap_or_default();
        let mut draft = held.taken_up(written);
        let is_open = self.route.letter() == name && self.route.writes();
        if is_open {
            draft.from = self.route.mailbox();
        }
        if is_open || !draft.is_untouched() {
            self.drafts.insert(name.to_owned(), draft);
            self.ask_after(name, cx);
        }
    }

    fn is_out(&self, name: &str) -> bool {
        let draft = self.drafts.get(name);
        draft.is_some_and(|draft| draft.out.is_some())
    }

    async fn keep_words(host: Host, label: String, words: Vec<u8>) -> Result<(), Error> {
        files_sealed::keep_sealed(&host, &label, &words).await
    }

    async fn kept_words(host: Host, label: String) -> Result<Option<Vec<u8>>, Error> {
        files_sealed::kept_sealed(&host, &label).await
    }
}
