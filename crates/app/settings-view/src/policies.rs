//! What the Policies pane's presses do: the read of the reader's policies, and the sheet open over
//! them. A sheet holds what it was given to change, never a copy of the policy it changes: what is
//! drawn is the policy as it stands with those changes, and those alone are sent.
use ownership_contract::{Contract as Ownership, Op, Party, Policy, Reach, Scope, Writers};
use policy_view::Items;
use policy_view::item::{Found, find};
use serde::{Deserialize, Serialize};
use view::WeakEntity;
use view::host::Ended;
use view::prelude::*;

use crate::state::{Choice, Form, PolicySheet, Problem, Section};
use crate::{Settings, words};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct OpenSheet {
    pub(crate) sheet: PolicySheet,
    pub(crate) form: Form,
    named: String,
    grant: Option<Choice>,
    #[serde(with = "view::borsh_bytes")]
    added: Vec<Party>,
    #[serde(with = "view::borsh_bytes")]
    removed: Vec<Party>,
    pub(crate) person: Form,
    #[serde(skip)]
    pub(crate) items: Reread<Items>,
}

impl OpenSheet {
    fn new(sheet: PolicySheet, named: Option<&str>) -> Self {
        let name = Form::holding(named.unwrap_or_default().to_owned());
        Self {
            sheet,
            named: named.unwrap_or_default().to_owned(),
            form: name,
            ..Self::default()
        }
    }

    pub(crate) fn grant(&self, policy: Option<&Policy>) -> Choice {
        let stands = policy.map(|policy| Choice::granted(&policy.write));
        self.grant.or(stands).unwrap_or_default()
    }

    pub(crate) fn listed(&self, policy: Option<&Policy>) -> Vec<Party> {
        let stand = stand_on(policy);
        let kept = stand.iter().filter(|party| !self.removed.contains(party));
        let added = self.added.iter().filter(|party| !stand.contains(party));
        kept.chain(added).cloned().collect()
    }

    fn write(&self) -> Writers {
        match self.grant(None) {
            Choice::Anyone => Writers::Anyone,
            Choice::Manager => Writers::Owner,
            Choice::Specific => Writers::Listed(self.listed(None)),
        }
    }

    // What Save sends: nothing where nothing was changed, and otherwise the name and the people this
    // sheet changed, with who may write where that was picked anew.
    fn saves(&self, policy: Option<&Policy>) -> Option<Op> {
        let name = self.form.text.text().trim().to_owned();
        let Some(policy) = policy else {
            let write = self.write();
            return Some(Op::Create { name, write });
        };
        let renamed = Some(name).filter(|name| *name != self.named);
        let grant = self.grant(Some(policy));
        let stand = stand_on(Some(policy));
        let (add, remove) = match grant {
            Choice::Specific => (
                without(&self.added, |party| stand.contains(party)),
                without(&self.removed, |party| !stand.contains(party)),
            ),
            Choice::Manager | Choice::Anyone => (Vec::new(), Vec::new()),
        };
        if grant != Choice::granted(&policy.write) {
            let to = match grant {
                Choice::Anyone => Reach::Anyone,
                Choice::Manager => Reach::Owner,
                Choice::Specific => Reach::Listed,
            };
            return Some(Op::Regrant {
                policy: policy.id,
                name: renamed,
                to,
                add,
                remove,
            });
        }
        let changed = renamed.is_some() || !add.is_empty() || !remove.is_empty();
        changed.then_some(Op::Amend {
            policy: policy.id,
            name: renamed,
            add,
            remove,
        })
    }

    fn read_items(&mut self, cx: &mut Context<Self>) {
        let (PolicySheet::Remove(policy) | PolicySheet::Move(policy)) = self.sheet else {
            return;
        };
        cx.reread(
            self,
            |open| &mut open.items,
            |_, reading| policy_view::items(reading.host(), policy),
            Self::read_items,
        );
    }

    fn look_up(&mut self, cx: &mut Context<Self>) {
        if self.person.busy() {
            return;
        }
        let typed = self.person.text.text().trim().to_string();
        if typed.is_empty() {
            self.person.stops(Problem::Empty);
            return cx.notify();
        }
        let looking = cx.land(find(cx.host(), typed), |open, found, cx| {
            open.person.sending = None;
            match found {
                Ok(Found::Party(party, _)) => open.add(party),
                Ok(Found::Nobody) => open.person.stops(Problem::NoSuchAccount),
                Ok(Found::Several) => open.person.stops(Problem::SeveralAccounts),
                Err(refusal) => {
                    let said = design::sentence(&refusal);
                    open.person.stops(Problem::Refused(said));
                }
            }
            cx.notify();
        });
        self.person.sends(looking);
        cx.notify();
    }

    fn add(&mut self, party: Party) {
        self.removed.retain(|removed| *removed != party);
        if !self.added.contains(&party) {
            self.added.push(party);
        }
        self.person.text.reset("");
    }

    fn remove(&mut self, party: &Party) {
        self.added.retain(|added| added != party);
        if !self.removed.contains(party) {
            self.removed.push(party.clone());
        }
    }
}

fn stand_on(policy: Option<&Policy>) -> &[Party] {
    match policy.map(|policy| &policy.write) {
        Some(Writers::Listed(parties)) => parties,
        Some(Writers::Anyone | Writers::Owner) | None => &[],
    }
}

fn without(parties: &[Party], known: impl Fn(&Party) -> bool) -> Vec<Party> {
    let left = parties.iter().filter(|party| !known(party));
    left.cloned().collect()
}

impl Settings {
    fn owner(&self) -> Option<Party> {
        self.session.account.map(Party::Account)
    }

    pub(crate) fn refresh_policies(&mut self, cx: &mut Context<Self>) {
        let Some(owner) = self.owner() else {
            self.holdings = Reread::default();
            return;
        };
        cx.reread(
            self,
            |view| &mut view.holdings,
            |_, reading| policy_view::with_scopes(reading.host(), owner),
            Self::refresh_policies,
        );
    }

    pub(crate) fn policies_reseated(&mut self, cx: &mut Context<Self>) {
        self.holdings = Reread::default();
        if self.section == Section::Policies {
            self.refresh_policies(cx);
        }
        if let Some(open) = &self.policy {
            open.update(cx, OpenSheet::read_items);
        }
    }

    // The sheet while its pane is shown. One left with its write out waits there for the answer.
    pub(crate) fn policy_sheet(&self) -> Option<&Entity<OpenSheet>> {
        (self.policy.as_ref()).filter(|_| self.section == Section::Policies)
    }

    fn policy_is_saving(&self) -> bool {
        (self.policy.as_ref()).is_some_and(|open| open.read(|open| open.form.busy()))
    }

    pub(crate) fn open_policy_sheet(&mut self, sheet: PolicySheet, cx: &mut Context<Self>) {
        if self.policy_is_saving() {
            return;
        }
        let policy = match &sheet {
            PolicySheet::Edit(Some(id)) => {
                (self.holdings.ready()).and_then(|held| held.policy(*id))
            }
            _ => None,
        };
        let open = OpenSheet::new(sheet, policy.map(|policy| policy.name.as_str()));
        let open = cx.new(|_| open);
        open.update(cx, OpenSheet::read_items);
        self.policy = Some(open);
        cx.notify();
    }

    // A write under way holds its sheet, so its refusal has somewhere to be read.
    pub(crate) fn close_policy_sheet(&mut self, cx: &mut Context<Self>) {
        if !self.policy_is_saving() {
            self.policy = None;
            cx.notify();
        }
    }

    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        if self.photo_shown().is_some() {
            return self.cancel_photo(cx);
        }
        if let Some((number, _)) = self.name_shown() {
            return self.cancel_rename(number, cx);
        }
        if self.key_sheet.is_some() {
            return self.close_key_sheet(cx);
        }
        match self.policy_sheet().is_some() {
            true => self.close_policy_sheet(cx),
            false => self.close_sheet(cx),
        }
    }

    fn on_policy_sheet(
        &self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut OpenSheet, &mut Context<OpenSheet>),
    ) {
        if let Some(open) = &self.policy {
            open.update(cx, |open, cx| {
                change(open, cx);
                cx.notify();
            });
        }
    }

    pub(crate) fn pick_grant(&mut self, grant: Choice, cx: &mut Context<Self>) {
        self.on_policy_sheet(cx, |open, _| open.grant = Some(grant));
    }

    pub(crate) fn add_policy_person(&mut self, cx: &mut Context<Self>) {
        self.on_policy_sheet(cx, OpenSheet::look_up);
    }

    pub(crate) fn remove_policy_person(&mut self, party: &Party, cx: &mut Context<Self>) {
        self.on_policy_sheet(cx, |open, _| open.remove(party));
    }

    pub(crate) fn save_policy(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.policy.clone() else {
            return;
        };
        let (editing, is_named) = open.read(|open| {
            let editing = match open.sheet {
                PolicySheet::Edit(editing) => editing,
                _ => None,
            };
            (editing, !open.form.text.text().trim().is_empty())
        });
        if !is_named {
            return self.on_policy_sheet(cx, |open, _| open.form.stops(Problem::Empty));
        }
        let holdings = self.holdings.ready();
        let policy = editing.and_then(|id| holdings.and_then(|held| held.policy(id)));
        if editing.is_some() && policy.is_none() {
            return;
        }
        match open.read(|open| open.saves(policy)) {
            Some(op) => self.send_policy(op, cx),
            None => self.close_policy_sheet(cx),
        }
    }

    pub(crate) fn retire_policy(&mut self, policy: u64, cx: &mut Context<Self>) {
        self.send_policy(Op::Retire { policy }, cx);
    }

    pub(crate) fn switch_policy(&mut self, from: u64, to: u64, cx: &mut Context<Self>) {
        self.send_policy(Op::Switch { from, to }, cx);
    }

    pub(crate) fn set_default(
        &mut self,
        scope: Scope,
        policy: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        let unchanged = self
            .holdings
            .ready()
            .is_some_and(|holdings| holdings.default_of(&scope) == policy);
        if unchanged {
            self.close_policy_sheet(cx);
            return;
        }
        self.send_policy(Op::SetDefault { scope, policy }, cx);
    }

    fn send_policy(&mut self, op: Op, cx: &mut Context<Self>) {
        let Some(open) = self.policy.clone().filter(|_| !self.policy_is_saving()) else {
            return;
        };
        let landed = words::policy_changed(&op);
        let host = cx.host();
        let sent = async move {
            let answer = host.ask::<Submit<Ownership>>(op).await;
            host.ended(ownership_contract::PROGRAM, answer).await
        };
        let sheet = open.downgrade();
        let sending = cx.hear(sent, move |view: &mut Self, ended, cx| {
            view.policy_sent(&sheet, landed, &ended, cx);
        });
        open.update(cx, |open, cx| {
            open.form.sends(sending);
            cx.notify();
        });
    }

    fn policy_sent(
        &mut self,
        sheet: &WeakEntity<OpenSheet>,
        landed: &'static str,
        ended: &Ended,
        cx: &mut Context<Self>,
    ) {
        let Some(open) = sheet
            .upgrade()
            .filter(|open| self.policy.as_ref() == Some(open))
        else {
            return;
        };
        let Some(said) = design::ended(ended) else {
            self.policy = None;
            self.results.say(landed);
            return cx.notify();
        };
        open.update(cx, |open, cx| {
            open.form.sending = None;
            open.form.stops(Problem::Refused(said));
            cx.notify();
        });
    }
}

pub(crate) fn problem_text(form: &Form, empty: &str) -> Option<String> {
    form.problem()
        .map(|problem| words::problem_text(problem, empty))
}
