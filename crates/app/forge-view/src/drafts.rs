//! What the reader wrote and no block has carried: change forms, reviews and replies under the
//! account that wrote each and the thing it is for, a new repository under its account. A form put
//! away while it is out stays until it is answered.
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::state::{ChangeForm, ChangeTab, Forge, NewRepo, RepoTab, change_key};

/// Who wrote a draft, in which repository, and about which change: none for a new one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct DraftKey {
    pub by: Option<u64>,
    pub repo: String,
    pub change: Option<u64>,
}

impl Forge {
    pub(crate) fn draft_key(&self) -> Option<DraftKey> {
        Some(DraftKey {
            by: self.my_account(),
            repo: self.nav.repo.clone()?,
            change: self.nav.change,
        })
    }

    pub(crate) fn review_key(&self) -> Option<DraftKey> {
        self.draft_key().filter(|key| key.change.is_some())
    }

    pub(crate) fn change_form(&self) -> Option<&ChangeForm> {
        let form = self.forms.get(&self.draft_key()?);
        form.filter(|form| !form.away)
    }

    pub(crate) fn change_form_mut(&mut self) -> Option<&mut ChangeForm> {
        let key = self.draft_key()?;
        self.forms.get_mut(&key).filter(|form| !form.away)
    }

    pub(crate) fn repo_form(&self) -> Option<&NewRepo> {
        let form = self.new_repos.get(&self.my_account());
        let among_repos = self.nav.repo.is_none();
        form.filter(|form| among_repos & !form.away)
    }

    pub(crate) fn repo_form_mut(&mut self) -> Option<&mut NewRepo> {
        let by = self.my_account();
        let among_repos = self.nav.repo.is_none();
        let form = self.new_repos.get_mut(&by);
        form.filter(|form| among_repos & !form.away)
    }

    pub(crate) fn reply(&self) -> Option<&TextField> {
        self.replies.get(&self.review_key()?)
    }

    pub(crate) fn seat_reply(&mut self) {
        let here = self.review_key();
        self.replies
            .retain(|key, reply| (Some(key) == here.as_ref()) | !reply.is_blank());
        if let Some(key) = here {
            self.replies.entry(key).or_default();
        }
    }

    pub(crate) fn put_form_away(&mut self) {
        let Some(key) = self.draft_key() else { return };
        let sent = self.forms.get(&key).and_then(|form| form.sent);
        match self.sending(sent) {
            true => {
                if let Some(form) = self.forms.get_mut(&key) {
                    form.away = true;
                }
            }
            false => {
                self.forms.remove(&key);
            }
        }
    }

    pub(crate) fn put_repo_form_away(&mut self) {
        let by = self.my_account();
        let sent = self.new_repos.get(&by).and_then(|form| form.sent);
        match self.sending(sent) {
            true => {
                if let Some(form) = self.new_repos.get_mut(&by) {
                    form.away = true;
                }
            }
            false => {
                self.new_repos.remove(&by);
            }
        }
    }

    pub(crate) fn draws(&self, scope: &str) -> bool {
        let tab = (self.nav.change.is_none()).then_some(self.nav.tab);
        let in_a_repo = self.nav.repo.is_some();
        let talks = self.touch | (self.nav.change_tab == ChangeTab::Conversation);
        let reply = self.reply_scope().filter(|_| talks);
        match scope {
            "repos" => !in_a_repo,
            "changes" => in_a_repo & matches!(tab, Some(RepoTab::Changes | RepoTab::Refs)),
            "settings" => in_a_repo & (tab == Some(RepoTab::Settings)),
            scope => {
                let open = self.open_change_key();
                (open.as_deref() == Some(scope)) | (reply.as_deref() == Some(scope))
            }
        }
    }

    pub(crate) fn open_change_key(&self) -> Option<String> {
        Some(change_key(self.nav.repo.as_deref()?, self.nav.change?))
    }
}
