//! What the Policies pane's presses do: its reads (the reader's policies, and the items on one
//! policy for its Remove and Move sheets), its sheets, and each op it sends the ownership program.
//! A refusal lands on the sheet it came from.
use ownership_contract::{Contract as Ownership, Party, Scope, Writers};
use view::methods::Change;
use view::prelude::*;

use crate::queries::{self, Found};
use crate::state::{Choice, Form, PolicyForm, PolicySheet, Problem, Section};
use crate::{Settings, words};

impl Settings {
    fn owner(&self) -> Option<Party> {
        self.session.account.map(Party::Account)
    }

    pub(crate) fn refresh_policies(&mut self, cx: &mut Context<Self>) {
        let Some(owner) = self.owner() else {
            *self.holdings = Loadable::Idle;
            return;
        };
        cx.reread(
            self,
            |view| &mut view.holdings,
            move |_, cx| policy_view::holdings(cx.host(), owner),
            Self::refresh_policies,
        );
    }

    pub(crate) fn policies_reseated(&mut self, cx: &mut Context<Self>) {
        *self.holdings = Loadable::Idle;
        self.policy_sheet = None;
        if self.section == Section::Policies {
            self.refresh_policies(cx);
        }
    }

    pub(crate) fn ownership_moved(&mut self, change: Option<Change>, cx: &mut Context<Self>) {
        if self.shown() != Section::Policies {
            return;
        }
        let Some(owner) = self.owner() else {
            return;
        };
        let touched = match change {
            None => true,
            Some(change) => [
                ownership_contract::Query::Policies {
                    owner: owner.clone(),
                    page: ownership_contract::PageRequest::every(),
                },
                ownership_contract::Query::Defaults {
                    owner: owner.clone(),
                    page: ownership_contract::PageRequest::every(),
                },
                ownership_contract::Query::Open {
                    owner: owner.clone(),
                },
                ownership_contract::Query::OnlyMe { owner },
            ]
            .iter()
            .any(|query| change.touches::<Ownership, _>(query)),
        };
        if touched {
            self.refresh_policies(cx);
        }
    }

    pub(crate) fn open_policy_sheet(&mut self, sheet: PolicySheet, cx: &mut Context<Self>) {
        if !self.policy_write.busy {
            self.policy_write = Form::default();
        }
        match &sheet {
            PolicySheet::Edit(id) => self.policy_form = self.form_for(*id),
            PolicySheet::Remove(id) | PolicySheet::Move(id) => {
                let work = policy_view::items(cx.host(), *id);
                self.policy_items = Loadable::Idle;
                cx.load(self, work, |view| &mut view.policy_items);
            }
            PolicySheet::Actions(_) | PolicySheet::Default(_) => {}
        }
        self.policy_sheet = Some(sheet);
        cx.notify();
    }

    fn form_for(&self, id: Option<u64>) -> PolicyForm {
        let Some(holdings) = self.holdings.ready() else {
            return PolicyForm::default();
        };
        let names = holdings.names.clone();
        let Some(policy) = id.and_then(|id| holdings.policy(id)) else {
            return PolicyForm {
                names,
                ..PolicyForm::default()
            };
        };
        let (grant, listed) = match &policy.write {
            Writers::Anyone => (Choice::Anyone, Vec::new()),
            Writers::Owner => (Choice::Manager, Vec::new()),
            Writers::Listed(parties) => (Choice::Specific, parties.clone()),
        };
        PolicyForm {
            name: Form {
                text: TextField::new(policy.name.clone()),
                ..Form::default()
            },
            grant,
            listed,
            names,
            person: Form::default(),
        }
    }

    pub(crate) fn close_policy_sheet(&mut self, cx: &mut Context<Self>) {
        self.policy_sheet = None;
        if !self.policy_form.name.busy && !self.policy_form.person.busy {
            self.policy_form = PolicyForm::default();
        }
        if !self.policy_write.busy {
            self.policy_write = Form::default();
        }
        self.policy_items = Loadable::Idle;
        cx.notify();
    }

    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        if self.photo.is_some() {
            return self.cancel_photo(cx);
        }
        if self.key_sheet.is_some() {
            return self.close_key_sheet(cx);
        }
        match self.policy_sheet {
            Some(_) => self.close_policy_sheet(cx),
            None => self.close_sheet(cx),
        }
    }

    pub(crate) fn pick_grant(&mut self, grant: Choice, cx: &mut Context<Self>) {
        self.policy_form.grant = grant;
        cx.notify();
    }

    pub(crate) fn add_policy_person(&mut self, cx: &mut Context<Self>) {
        let person = &mut self.policy_form.person;
        if person.busy {
            return;
        }
        let typed = person.text.text().trim().to_string();
        if typed.is_empty() {
            person.problem = Some(Problem::Empty);
            cx.notify();
            return;
        }
        person.busy = true;
        person.problem = None;
        cx.notify();
        let find = queries::find(cx.host(), typed.clone());
        cx.land(find, move |view, found, cx| {
            let form = &mut view.policy_form;
            form.person.busy = false;
            form.person.problem = match found {
                Ok(Found::Party(identity_contract::Party::Account(number))) => {
                    if typed.trim_start_matches('#').parse::<u64>().is_err() {
                        form.names.insert(number, typed);
                    }
                    form.listed(Party::Account(number));
                    None
                }
                Ok(Found::Party(identity_contract::Party::Program(program))) => {
                    form.listed(Party::Program(program));
                    None
                }
                Ok(Found::Nobody) => Some(Problem::NoSuchAccount),
                Ok(Found::Several) => Some(Problem::SeveralAccounts),
                Err(refusal) => Some(Problem::Refused(
                    design::failure(&Err(refusal)).expect("an error is never a landed write"),
                )),
            };
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn remove_policy_person(&mut self, party: &Party, cx: &mut Context<Self>) {
        self.policy_form.listed.retain(|listed| listed != party);
        cx.notify();
    }

    pub(crate) fn save_policy(&mut self, cx: &mut Context<Self>) {
        let Some(PolicySheet::Edit(editing)) = self.policy_sheet.clone() else {
            return;
        };
        let form = &mut self.policy_form;
        let name = form.name.text.text().trim().to_string();
        if name.is_empty() {
            form.name.problem = Some(Problem::Empty);
            cx.notify();
            return;
        }
        let write = match form.grant {
            Choice::Anyone => Writers::Anyone,
            Choice::Manager => Writers::Owner,
            Choice::Specific => Writers::Listed(form.listed.clone()),
        };
        let op = match editing {
            Some(policy) => ownership_contract::Op::Edit {
                policy,
                name,
                write,
            },
            None => ownership_contract::Op::Create { name, write },
        };
        self.land_policy_op(op, |view| &mut view.policy_form.name, cx);
    }

    pub(crate) fn retire_policy(&mut self, policy: u64, cx: &mut Context<Self>) {
        let op = ownership_contract::Op::Retire { policy };
        self.land_policy_op(op, |view| &mut view.policy_write, cx);
    }

    pub(crate) fn switch_policy(&mut self, from: u64, to: u64, cx: &mut Context<Self>) {
        let op = ownership_contract::Op::Switch { from, to };
        self.land_policy_op(op, |view| &mut view.policy_write, cx);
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
        let op = ownership_contract::Op::SetDefault { scope, policy };
        self.land_policy_op(op, |view| &mut view.policy_write, cx);
    }

    fn land_policy_op(
        &mut self,
        op: ownership_contract::Op,
        form: fn(&mut Settings) -> &mut Form,
        cx: &mut Context<Self>,
    ) {
        let pending = form(self);
        if pending.busy {
            return;
        }
        pending.busy = true;
        pending.problem = None;
        cx.notify();
        let from = self.policy_sheet.clone();
        let ask = cx.host().ask::<Submit<Ownership>>(op);
        cx.land(ask, move |view, result, cx| {
            let problem = design::failure(&result);
            let landed = problem.is_none();
            let sent = form(view);
            sent.busy = false;
            sent.problem = problem.map(Problem::Refused);
            if landed && view.policy_sheet == from {
                view.close_policy_sheet(cx);
            }
            view.refresh_policies(cx);
            cx.notify();
        })
        .detach();
    }
}

impl PolicyForm {
    fn listed(&mut self, party: Party) {
        if !self.listed.contains(&party) {
            self.listed.push(party);
        }
        self.person.text.reset("");
    }
}

pub(crate) fn problem_text(form: &Form, empty: &str) -> Option<String> {
    form.problem
        .as_ref()
        .map(|problem| words::problem_text(problem, empty))
}
