//! What the reader wrote and no block has carried: change forms, reviews, replies and edited files
//! under the account that wrote each and the thing it is for, each kept in the device's store until
//! it is sent (`view::unsent`); a new repository under its account. A form put away while it is out
//! stays until it is answered.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use view::Entity;
use view::prelude::*;
use view::unsent::{Records, Writes};

use crate::editor::{Edit, Editor};
use crate::state::{
    ChangeForm, ChangeTab, Forge, NewRepo, Pending, Progress, RepoTab, ReviewSession, Said, Scope,
    change_key,
};
use crate::words;

/// Who wrote a draft, in which repository, and about which change: none for a new one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct DraftKey {
    pub by: Option<u64>,
    pub repo: String,
    pub change: Option<u64>,
}

/// A draft that goes out as one op.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Thing {
    Form(DraftKey),
    Review(DraftKey),
    Reply(DraftKey),
}

impl Thing {
    pub(crate) fn key(&self) -> &DraftKey {
        match self {
            Self::Form(key) | Self::Review(key) | Self::Reply(key) => key,
        }
    }

    pub(crate) fn scope(&self) -> Scope {
        let key = self.key();
        let change = key.change.map(|n| change_key(&key.repo, n));
        match (self, change) {
            (Self::Reply(_), Some(change)) => Scope::Reply(change),
            (_, Some(change)) => Scope::Change(change),
            (_, None) => Scope::Changes(key.repo.clone()),
        }
    }

    fn name(&self) -> String {
        let kind = match self {
            Self::Form(_) => "form",
            Self::Review(_) => "review",
            Self::Reply(_) => "reply",
        };
        let DraftKey { repo, change, .. } = self.key();
        let change = change.map_or_else(|| "new".to_owned(), |n| n.to_string());
        format!("{kind}/{change}/{repo}")
    }
}

/// A draft as its record holds it.
#[derive(Serialize, Deserialize)]
enum Written {
    Form(DraftKey, ChangeForm),
    Review(DraftKey, ReviewSession),
    Reply(DraftKey, TextField),
    Edit(Edit),
}

impl Written {
    fn thing(&self) -> Option<Thing> {
        match self {
            Self::Form(key, _) => Some(Thing::Form(key.clone())),
            Self::Review(key, _) => Some(Thing::Review(key.clone())),
            Self::Reply(key, _) => Some(Thing::Reply(key.clone())),
            Self::Edit(_) => None,
        }
    }

    fn name(&self) -> String {
        match (self, self.thing()) {
            (Self::Edit(edit), _) => edit.name(),
            (_, thing) => thing.map(|thing| thing.name()).unwrap_or_default(),
        }
    }

    fn sending_as(&self) -> String {
        match self {
            Self::Form(_, form) => form.sending_as(),
            Self::Review(..) => words::REVIEWING.to_owned(),
            Self::Reply(..) => words::REPLYING.to_owned(),
            Self::Edit(_) => String::new(),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Kept {
    written: Written,
    /// it went out, and no answer to it was heard
    unanswered: bool,
}

impl Writes for Forge {
    fn records(&mut self) -> &mut Records {
        &mut self.records
    }

    fn writer(&self) -> Option<u64> {
        self.my_account()
    }

    fn written(&self) -> BTreeMap<String, Vec<u8>> {
        let by = self.my_account();
        let forms = (self.forms.iter())
            .filter(|(_, form)| form.is_written())
            .map(|(key, form)| Written::Form(key.clone(), form.still()));
        let reviews = (self.reviews.iter())
            .filter(|(_, review)| review.is_written())
            .map(|(key, review)| Written::Review(key.clone(), review.still()));
        let replies = (self.replies.iter())
            .filter(|(_, reply)| !reply.is_blank())
            .map(|(key, reply)| Written::Reply(key.clone(), reply.still()));
        let drafts = forms.chain(reviews).chain(replies);
        let mine = drafts.filter(|draft| draft.thing().is_some_and(|thing| thing.key().by == by));
        let edits = self.editors.values().flat_map(|editor| {
            let editor = editor.get();
            let written = editor.edits.iter();
            let written = written.filter(|edit| (edit.by == by) & edit.is_written());
            let written = written.map(|edit| Written::Edit(edit.still()));
            written.collect::<Vec<_>>()
        });
        mine.chain(edits)
            .map(|written| {
                let unanswered = (written.thing()).is_some_and(|thing| self.is_unanswered(&thing));
                let name = written.name();
                let kept = Kept {
                    written,
                    unanswered,
                };
                (name, serde_json::to_vec(&kept).unwrap_or_default())
            })
            .collect()
    }

    fn take_up(&mut self, name: &str, words: Option<&[u8]>, cx: &mut Context<Self>) {
        let Some(words) = words else {
            return self.let_go(name, cx);
        };
        let Ok(kept) = serde_json::from_slice::<Kept>(words) else {
            return;
        };
        if let Some(thing) = kept.written.thing() {
            self.forget_unanswered(&thing);
            if kept.unanswered & !self.is_unanswered(&thing) {
                self.next_pending += 1;
                self.pending.push(Pending {
                    id: self.next_pending,
                    by: thing.key().by,
                    scope: thing.scope(),
                    label: kept.written.sending_as(),
                    progress: Progress::Unanswered,
                    of: Some(thing),
                });
            }
        }
        match kept.written {
            Written::Form(key, form) => {
                let held = self.forms.entry(key).or_default();
                *held = ChangeForm {
                    sent: held.sent,
                    away: held.away,
                    ..form.fresh()
                };
            }
            Written::Review(key, review) => {
                let held = self.reviews.entry(key).or_default();
                *held = ReviewSession {
                    verdict: held.verdict,
                    finishing: held.finishing,
                    ..review.fresh()
                };
            }
            Written::Reply(key, reply) => {
                self.replies.insert(key, reply.fresh());
            }
            Written::Edit(edit) => {
                let editor = self.editor_of(&edit.repo, cx);
                editor.update(cx, |editor, cx| {
                    editor.take_up(edit.fresh());
                    cx.notify();
                });
            }
        }
    }
}

impl Forge {
    fn let_go(&mut self, name: &str, cx: &mut Context<Self>) {
        let by = self.my_account();
        let is_it = |thing: Thing| (thing.key().by == by) & (thing.name() == name);
        self.forms.retain(|key, _| !is_it(Thing::Form(key.clone())));
        self.reviews
            .retain(|key, _| !is_it(Thing::Review(key.clone())));
        for (key, reply) in &mut self.replies {
            if is_it(Thing::Reply(key.clone())) {
                reply.reset("");
            }
        }
        let key = (by, name.to_owned());
        let holds = |editor: &&Entity<Editor>| editor.get().edit(&key).is_some();
        if let Some(editor) = self.editors.values().find(holds) {
            editor.update(cx, |editor, cx| {
                editor.end_edit(&key);
                cx.notify();
            });
        }
    }

    fn holds(&self, thing: &Thing) -> bool {
        match thing {
            Thing::Form(key) => self.forms.get(key).is_some_and(ChangeForm::is_written),
            Thing::Review(key) => (self.reviews.get(key)).is_some_and(ReviewSession::is_written),
            Thing::Reply(key) => self.replies.get(key).is_some_and(|reply| !reply.is_blank()),
        }
    }

    fn is_unanswered(&self, thing: &Thing) -> bool {
        let mut of_it = (self.pending.iter()).filter(|op| op.of.as_ref() == Some(thing));
        of_it.any(|op| !matches!(op.progress, Progress::Refused(_)))
    }

    pub(crate) fn forget_unanswered(&mut self, thing: &Thing) {
        self.pending
            .retain(|op| (op.of.as_ref() != Some(thing)) | (op.progress != Progress::Unanswered));
    }

    /// A draft that went out unanswered is said so only while it is still there.
    pub(crate) fn drop_answered_records(&mut self) {
        let mut pending = std::mem::take(&mut self.pending);
        pending.retain(|op| {
            let is_there = op.of.as_ref().is_none_or(|thing| self.holds(thing));
            is_there | (op.progress != Progress::Unanswered)
        });
        self.pending = pending;
    }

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

    pub(crate) fn has_change_moved(&self, form: &ChangeForm) -> bool {
        let open = self.change().map(|(change, ..)| change);
        let now = open.filter(|change| form.edit == Some(change.n));
        let has_moved = now.map(Said::of).is_some_and(|now| {
            let is_since = form.began.as_ref().is_some_and(|began| *began != now);
            is_since & (form.says() != now)
        });
        has_moved & !self.sending(form.sent)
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

    pub(crate) fn draws(&self, scope: &Scope) -> bool {
        let tab = (self.nav.change.is_none()).then_some(self.nav.tab);
        let is_open = |repo: &String| self.nav.repo.as_ref() == Some(repo);
        let talks = self.touch | (self.nav.change_tab == ChangeTab::Conversation);
        let open = self.open_change_key();
        match scope {
            Scope::Repos => self.nav.repo.is_none(),
            Scope::Changes(repo) => {
                is_open(repo) & matches!(tab, Some(RepoTab::Changes | RepoTab::Refs))
            }
            Scope::Settings(repo) => is_open(repo) & (tab == Some(RepoTab::Settings)),
            Scope::Change(change) => open.as_ref() == Some(change),
            Scope::Reply(change) => talks & (open.as_ref() == Some(change)),
        }
    }

    pub(crate) fn open_change_key(&self) -> Option<String> {
        Some(change_key(self.nav.repo.as_deref()?, self.nav.change?))
    }
}
