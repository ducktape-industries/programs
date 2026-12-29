//! The operations the reader issues, and the forms that stage them.
//!
//! An operation is optimistic: a line where it was issued says what is on its
//! way straight away, stands until the block that carries it lands, and says
//! the reason instead where it is refused. Nothing is guessed into the lists —
//! the next query reconciles them.
use view::prelude::*;
use view::{Ended, Paged};

use crate::api::submitted;
use crate::drafts::Thing;
use crate::select::Writer;
use crate::state::{
    ChangeForm, Forge, Pending, Posting, Progress, Said, Scope, SettingsForm, change_key,
};
use crate::words;
use forge_contract::{Op, OpReply, Principal, Revision, Settings, Verdict, valid_repo_name};
use ownership_contract::{Party, Writers};
use policy_view::link::{Act, Change};

/// Whether the op, once it lands, has a change merged, on its way in, or approved.
fn finishes(op: &Op) -> bool {
    match op {
        Op::Merge { .. } | Op::SquashMerge { .. } | Op::MergeAsk { .. } => true,
        Op::ReviewSubmit { review, .. } => matches!(review.verdict, Verdict::Approve),
        _ => false,
    }
}

/// Whether the op ran and the change it asked to merge went out of its line at once.
fn left_its_line(ended: &Ended) -> bool {
    let Ended::Applied(output) = ended else {
        return false;
    };
    matches!(abi::decode(output), Ok(OpReply::Left { .. }))
}

impl Forge {
    pub(crate) fn submit(&mut self, op: Op, scope: Scope, label: &str, cx: &mut Context<Self>) {
        self.submit_draft(op, scope, None, label, |_, _| {}, cx);
    }

    /// Submits what a draft holds and answers the id it went out as; `applied` drops the draft.
    pub(crate) fn submit_draft(
        &mut self,
        op: Op,
        scope: Scope,
        of: Option<Thing>,
        label: &str,
        applied: impl FnOnce(&mut Self, u64) + 'static,
        cx: &mut Context<Self>,
    ) -> u64 {
        let id = self.issue(scope, of, label, cx);
        let finishes = finishes(&op);
        cx.hear(submitted(cx.host(), op), move |forge, ended, cx| {
            cx.notify();
            if forge.settle(id, &ended) {
                match finishes {
                    true if left_its_line(&ended) => cx.host().failed(),
                    true => cx.haptic(Haptic::Done),
                    false => {}
                }
                applied(forge, id);
            }
        })
        .detach();
        id
    }

    pub(crate) fn issue(
        &mut self,
        scope: Scope,
        of: Option<Thing>,
        label: &str,
        cx: &mut Context<Self>,
    ) -> u64 {
        if let Some(thing) = &of {
            self.forget_unanswered(thing);
        }
        self.next_pending += 1;
        let id = self.next_pending;
        self.pending.push(Pending {
            id,
            by: self.whose.account(),
            scope,
            label: label.to_owned(),
            progress: Progress::Submitting,
            of,
            posts: None,
        });
        cx.notify();
        id
    }

    pub(crate) fn settle(&mut self, id: u64, ended: &Ended) -> bool {
        let by = self.whose.account();
        let Some(op) = self.pending.iter_mut().find(|op| op.id == id) else {
            return false;
        };
        let is_mine = op.by == by;
        let Some(why) = design::ended(ended) else {
            let done = words::done(&op.label);
            self.pending.retain(|op| op.id != id);
            if is_mine {
                self.telling.act(design::Said::polite(done));
            }
            return true;
        };
        let (progress, why) = match ended {
            Ended::Unknown => (
                Progress::Unanswered,
                say!(not_answered_yet_check_whether).to_owned(),
            ),
            _ => (Progress::Refused(why.clone()), why),
        };
        op.progress = progress;
        let (scope, said) = (op.scope.clone(), format!("{} · {why}", op.label));
        match (is_mine, self.draws(&scope)) {
            (true, true) => self.telling.act(design::Said::alert(said)),
            (true, false) => self.notice = said,
            (false, _) => {}
        }
        false
    }

    pub(crate) fn dismiss(&mut self, id: u64, cx: &mut Context<Self>) {
        self.pending
            .retain(|op| op.id != id || op.progress == Progress::Submitting);
        cx.notify();
    }

    pub(crate) fn dismiss_notice(&mut self, cx: &mut Context<Self>) {
        self.notice.clear();
        cx.notify();
    }

    pub(crate) fn dismiss_lost_link(&mut self, cx: &mut Context<Self>) {
        self.on_page.lost_link.clear();
        cx.notify();
    }

    pub(crate) fn create_repo(&mut self, cx: &mut Context<Self>) {
        let sending = (self.repo_form()).is_some_and(|form| self.sending(form.sent));
        let by = self.my_account();
        let Some(form) = self.repo_form_mut().filter(|_| !sending) else {
            return;
        };
        let name = form.name.text().trim().to_owned();
        if !valid_repo_name(&name) {
            form.is_asked = true;
            cx.notify();
            return;
        }
        let hash = if form.sha1 {
            abi::HashKind::Sha1
        } else {
            abi::HashKind::Sha256
        };
        let sent = self.submit_draft(
            Op::Create {
                repo: name.clone(),
                hash,
            },
            Scope::Repos,
            None,
            &say!(creating_name, name),
            move |forge, id| {
                (forge.new_repos).retain(|of, form| (*of != by) | (form.sent != Some(id)));
            },
            cx,
        );
        if let Some(form) = self.repo_form_mut() {
            form.sent = Some(sent);
        }
    }

    pub(crate) fn start_repo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let form = self.new_repos.entry(self.my_account()).or_default();
        form.away = false;
        window.focus(crate::id("forge-new-repo-name"));
        cx.notify();
    }

    pub(crate) fn cancel_repo(&mut self, cx: &mut Context<Self>) {
        self.put_repo_form_away();
        cx.notify();
    }

    pub(crate) fn start_change(
        &mut self,
        from: Vec<u8>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(key) = self.draft_key() else { return };
        let left = ChangeForm {
            repo: self.repo_name(),
            into: self.default_head(),
            ..ChangeForm::default()
        };
        let sent = self.forms.get(&key).and_then(|form| form.sent);
        let picked = !self.sending(sent) & !from.is_empty();
        let form = self.forms.entry(key).or_insert(left);
        form.away = false;
        form.error.clear();
        if picked {
            form.from = from;
        }
        window.focus(crate::id("forge-change-title"));
        self.sync(cx);
        cx.notify();
    }

    pub(crate) fn start_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((change, _, _, _)) = self.change() else {
            return;
        };
        let stands = ChangeForm {
            repo: self.repo_name(),
            edit: Some(change.n),
            from: match &change.from {
                Revision::Ref(name) => name.clone(),
                Revision::Oid(oid) => oid.clone().into_bytes(),
            },
            into: change.into.clone(),
            title: TextField::new(change.title.clone()),
            body: TextField::new(change.body.clone()),
            reviewers: change.reviewers.clone(),
            began: Some(Said::of(change)),
            ..ChangeForm::default()
        };
        let Some(key) = self.draft_key() else { return };
        let began = stands.began.clone();
        let form = self.forms.entry(key).or_insert(stands);
        form.began = form.began.take().or(began);
        form.away = false;
        form.error.clear();
        window.focus(crate::id("forge-change-title"));
        cx.notify();
    }

    pub(crate) fn cancel_change(&mut self, cx: &mut Context<Self>) {
        self.put_form_away();
        cx.notify();
    }

    pub(crate) fn submit_change(&mut self, cx: &mut Context<Self>) {
        let sending = (self.change_form()).is_some_and(|form| self.sending(form.sent));
        let Some(key) = self.draft_key() else { return };
        let Some(form) = self.change_form_mut().filter(|_| !sending) else {
            return;
        };
        if form.title.is_blank() {
            form.error = say!(change_needs_title).into();
            cx.notify();
            return;
        }
        if form.edit.is_none() && form.from.is_empty() {
            return;
        }
        let form = form.clone();
        let (of, label) = (Thing::Form(key.clone()), form.sending_as());
        let op = match form.edit {
            Some(n) => match form.amended(n) {
                Some(op) => op,
                None => return self.cancel_change(cx),
            },
            None => Op::ChangeOpen {
                repo: form.repo.clone(),
                from: Revision::Ref(form.from.clone()),
                into: form.into.clone(),
                title: form.title.text(),
                body: form.body.text(),
                reviewers: form.reviewers.clone(),
            },
        };
        let applied = move |forge: &mut Self, id| {
            (forge.forms).retain(|of, form| (*of != key) | (form.sent != Some(id)));
        };
        let sent = self.submit_draft(op, of.scope(), Some(of), &label, applied, cx);
        if let Some(form) = self.change_form_mut() {
            form.sent = Some(sent);
        }
    }

    pub(crate) fn ask_to_close(&mut self, cx: &mut Context<Self>) {
        self.closing = self.open_change_key();
        cx.notify();
    }

    pub(crate) fn closes(&self) -> bool {
        let closing = self.closing.clone().map(Scope::Change);
        self.pending.iter().any(|op| {
            Some(op.id) == self.close_sent
                && Some(&op.scope) == closing.as_ref()
                && matches!(op.progress, Progress::Submitting)
        })
    }

    pub(crate) fn close_change(&mut self, cx: &mut Context<Self>) {
        let (Some(repo), Some(n)) = (self.nav().repo.clone(), self.nav().change) else {
            return;
        };
        let key = change_key(&repo, n);
        let asks_to_close = self.closing.as_ref() == Some(&key) && !self.closes();
        if !asks_to_close {
            return;
        }
        let id = self.issue(
            Scope::Change(key.clone()),
            None,
            say!(closing_this_change),
            cx,
        );
        self.close_sent = Some(id);
        let sent = submitted(cx.host(), Op::ChangeClose { repo, n });
        cx.hear(sent, move |forge, ended, cx| {
            forge.settle(id, &ended);
            if forge.closing.as_ref() == Some(&key) {
                forge.close_sheet(cx);
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn merge(&mut self, cx: &mut Context<Self>) {
        let (Some(op), Some(scope)) = (self.merge_op(), self.change_scope()) else {
            return;
        };
        self.submit(op, scope, say!(merging_this_change), cx);
    }

    pub(crate) fn configure(&mut self, cx: &mut Context<Self>) {
        let changed = self.settings_form().cloned().unwrap_or_default();
        self.send_settings(changed, cx);
    }

    /// Changes a setting on the desktop's form; Save sends it.
    pub(crate) fn change_settings(
        &mut self,
        change: impl FnOnce(&mut Settings),
        cx: &mut Context<Self>,
    ) {
        let Some((info, _)) = self.repo() else {
            return;
        };
        let saved = info.repo.settings.clone();
        let form = self.settings_form_mut();
        let mut asked = form.over(&saved);
        change(&mut asked);
        form.ask(asked, &saved);
        cx.notify();
    }

    /// The open repository's form is seated, without a change that forge says by now; another's is
    /// kept while it holds one.
    pub(crate) fn seat_settings(&mut self) {
        let here = self.nav.repo.clone();
        self.settings_forms
            .retain(|repo, form| (Some(repo) == here.as_ref()) | form.is_written());
        let Some(here) = here else {
            return;
        };
        let saved = self.repo().map(|(info, _)| info.repo.settings.clone());
        let form = self.settings_forms.entry(here).or_default();
        if let Some(saved) = saved {
            form.ask(form.over(&saved), &saved);
        }
    }

    pub(crate) fn configure_with(
        &mut self,
        change: impl FnOnce(&mut Settings),
        cx: &mut Context<Self>,
    ) {
        let Some((info, _)) = self.repo() else {
            return;
        };
        let saved = info.repo.settings.clone();
        let mut asked = saved.clone();
        change(&mut asked);
        let mut changed = SettingsForm::default();
        changed.ask(asked, &saved);
        self.send_settings(changed, cx);
    }

    fn send_settings(&mut self, changed: SettingsForm, cx: &mut Context<Self>) {
        if !changed.changes_a_setting() {
            return;
        }
        let edit = Op::SettingsEdit {
            repo: self.repo_name(),
            head: changed.head,
            allow_force: changed.allow_force,
            allow_delete: changed.allow_delete,
        };
        let scope = self.settings_scope();
        self.submit(edit, scope, say!(saving_these_settings), cx);
    }

    pub(crate) fn grant(&mut self, cx: &mut Context<Self>) {
        let form = self.settings_form_mut();
        let Some(principal) = Principal::parse(form.grant.text().trim()) else {
            self.notice = say!(grant_takes_account_number).into();
            cx.notify();
            return;
        };
        self.grant_to(principal, cx);
    }

    pub(crate) fn grant_to(&mut self, principal: Principal, cx: &mut Context<Self>) {
        let Some(number) = principal.account() else {
            self.notice = say!(grant_takes_account_number).into();
            cx.notify();
            return;
        };
        let Some(list) = self.writers() else {
            self.notice = words::READING_WRITERS.said.into();
            cx.notify();
            return;
        };
        let party = Party::Account(number);
        let writes = match list {
            Writers::Anyone => true,
            Writers::Listed(parties) => parties.contains(&party),
            Writers::Owner => false,
        };
        if writes {
            self.notice = say!(they_can_write_here_already).into();
            let repo = self.repo_name();
            self.forget_grant(&repo, &party);
            cx.notify();
            return;
        }
        let change = Change {
            come: vec![party],
            gone: Vec::new(),
        };
        self.set_writers(Act::Change(change), say!(granting_write_access), cx);
    }

    // The number typed is let go once its account writes; a refusal leaves it in the field.
    fn forget_grant(&mut self, repo: &str, let_in: &Party) {
        let Some(form) = self.settings_forms.get_mut(repo) else {
            return;
        };
        let typed = Principal::parse(form.grant.text().trim());
        let number = typed.and_then(|principal| principal.account());
        if number.map(Party::Account).as_ref() == Some(let_in) {
            form.grant.reset("");
        }
    }

    pub(crate) fn revoke(&mut self, writer: Writer, cx: &mut Context<Self>) {
        let act = match writer {
            Writer::Everyone => Act::Pick(Writers::Owner),
            Writer::Party(party) => Act::Change(Change {
                come: Vec::new(),
                gone: vec![party],
            }),
        };
        self.set_writers(act, say!(revoking_write_access), cx);
    }

    fn set_writers(&mut self, act: Act, label: &str, cx: &mut Context<Self>) {
        let repo = self.repo_name();
        let item = policy_view::Item {
            program: self.program().to_owned(),
            key: forge_contract::owned_repo_key(&repo),
            label: policy_view::Label::Name(say!(repo_writers, repo)),
        };
        let owner = self.repo_owner_on_record();
        let let_in = match &act {
            Act::Change(change) => change.come.clone(),
            Act::Pick(_) => Vec::new(),
        };
        let of = repo.clone();
        let id = self.issue(self.settings_scope(), None, label, cx);
        let host = cx.host();
        let steps = async move {
            let key = forge_contract::repo_key(&repo);
            let access = act.access_step(&host, &item.program, &key);
            let mut steps: Vec<_> = access.await?.into_iter().collect();
            match owner {
                Some(owner) => {
                    let first = steps.len() as u32;
                    steps.extend(act.steps(&host, item, owner, first).await?);
                }
                None if steps.is_empty() => {
                    return Err(view::host::malformed(say!(repo_has_no_owner_on, repo)));
                }
                None => {}
            }
            Ok(steps)
        };
        let host = cx.host();
        let work = async move {
            let steps = match steps.await {
                Ok(steps) => steps,
                Err(refusal) => return Ended::Unsent(refusal),
            };
            let answer = view::bulk::send(&host, steps).await;
            let answer = answer.map(view::methods::Bulked::submitted);
            host.ended(forge_contract::PROGRAM, answer).await
        };
        cx.hear(work, move |forge, ended, cx| {
            cx.notify();
            if forge.settle(id, &ended) {
                for party in &let_in {
                    forge.forget_grant(&of, party);
                }
            }
        })
        .detach();
    }

    // ------------------------------------------------------ conversation

    pub(crate) fn post_reply(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.review_key() else {
            return;
        };
        let of = Thing::Reply(key);
        let scope = of.scope();
        let text = (self.reply()).map(|reply| reply.text().trim().to_owned());
        let text = text.unwrap_or_default();
        if text.is_empty() || self.busy(&scope) {
            return;
        }
        let Some(talk) = self.talk() else {
            return;
        };
        cx.haptic(Haptic::Tap);
        let at = crate::queries::change_conversation(self.program(), &talk);
        let id = self.issue(scope, Some(of), say!(replying), cx);
        let host = cx.host();
        let named = async move { host.fresh_id("message").await };
        cx.hear(named, move |forge, named, cx| match named {
            Ok(message_id) => forge.send_reply(id, at, Posting { message_id, text }, cx),
            Err(refusal) => {
                forge.reply_ended(id, &Ended::Unsent(refusal));
                cx.notify();
            }
        })
        .detach();
    }

    fn send_reply(
        &mut self,
        id: u64,
        at: conversations_contract::Address,
        posting: Posting,
        cx: &mut Context<Self>,
    ) {
        let post = conversations_contract::Op::Post {
            at,
            message_id: posting.message_id.clone(),
            blocks: conversations_contract::parse_message(&posting.text),
            in_timeline: false,
        };
        if let Some(op) = self.pending.iter_mut().find(|op| op.id == id) {
            op.posts = Some(posting);
        }
        let host = cx.host();
        let post = async move {
            let answer = host
                .ask::<Submit<::conversations_contract::Contract>>(post)
                .await;
            host.ended(::conversations_contract::PROGRAM, answer).await
        };
        cx.hear(post, move |forge, ended, cx| {
            forge.reply_ended(id, &ended);
            cx.notify();
        })
        .detach();
    }

    fn reply_ended(&mut self, id: u64, ended: &Ended) {
        let sent = self.pending.iter().find(|op| op.id == id).cloned();
        if !self.settle(id, ended) {
            return;
        }
        let Some(Pending {
            of: Some(Thing::Reply(key)),
            posts: Some(posting),
            ..
        }) = sent
        else {
            return;
        };
        let reply = self.replies.get_mut(&key);
        if let Some(reply) = reply.filter(|reply| reply.text().trim() == posting.text) {
            reply.reset("");
        }
        let stands_here = self.review_key().as_ref() == Some(&key);
        if self.touch & stands_here {
            self.on_page.posted = Some(posting.message_id);
        }
    }

    pub(crate) fn settle_the_reply_whose_line_is_read(&mut self, cx: &mut Context<Self>) {
        let lines = self.talk_lines().map_or(&[][..], Paged::rows);
        let is_read = |posting: &Posting| {
            let mut lines = lines.iter();
            lines.any(|line| line.message_id == posting.message_id)
        };
        let landed = (self.pending.iter()).find(|op| op.posts.as_ref().is_some_and(is_read));
        if let Some(id) = landed.map(|op| op.id) {
            self.reply_ended(id, &Ended::Applied(Vec::new()));
            cx.notify();
        }
    }

    /// A phone's reply box stands under the conversation, so the reader's own reply comes at its
    /// end, out of sight: it goes there once the line is read.
    pub(crate) fn follow_the_reply(&mut self) {
        let Some(posted) = self.on_page.posted.as_ref() else {
            return;
        };
        let lines = self.talk_lines().map_or(&[][..], Paged::rows);
        if lines.iter().any(|line| line.message_id == *posted) {
            self.on_page.posted = None;
            self.talk_scroll.scroll_to_bottom();
        }
    }
}
