//! What the reader's presses do: reads again, each form's submit, the node
//! invite and the device invite (the host's text, kept on identity until a
//! device uses it or it is withdrawn). A refusal lands on the form it came from.
use view::prelude::*;

use crate::queries::Found;
use crate::state::{
    Answering, Choice, Form, InviteWrite, MadeInvite, Problem, Section, Sheet, TTL,
};
use crate::{Settings, queries};
use identity_contract::{Contract as Identity, Ownership, Party};

impl Settings {
    pub(crate) fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        if session.account.is_some() {
            self.create_account = Form::default();
        }
        let same_reader = (
            &self.session.chain_id,
            &self.session.signer,
            self.session.account,
        ) == (&session.chain_id, &session.signer, session.account);
        self.session = session;
        let followed = same_reader && !self.account.rests();
        if followed {
            return cx.notify();
        }
        self.policies_reseated(cx);
        self.read_account(cx);
        self.read_governed(cx);
        if self.section == Section::Invites {
            self.read_device_invites(cx);
        }
    }

    pub(crate) fn select_section(&mut self, section: Section, cx: &mut Context<Self>) {
        self.section = section;
        self.close_sheet(cx);
        self.close_key_sheet(cx);
        self.close_policy_sheet(cx);
        if section == Section::Policies {
            self.refresh_policies(cx);
        }
        if section == Section::Invites {
            self.read_device_invites(cx);
        }
    }

    pub(crate) fn route_to(&mut self, route: &str, cx: &mut Context<Self>) {
        if let Some(section) = Section::of_slug(route) {
            self.select_section(section, cx);
            cx.notify();
        }
    }

    pub(crate) fn open_sheet(&mut self, sheet: Sheet, cx: &mut Context<Self>) {
        self.sheet = Some(sheet);
        cx.notify();
    }

    pub(crate) fn close_sheet(&mut self, cx: &mut Context<Self>) {
        let unsent = |form: &mut Form| {
            if !form.busy {
                *form = Form::default();
            }
        };
        match self.sheet.take() {
            Some(Sheet::Actions(number) | Sheet::Rename(number) | Sheet::Answers(number)) => {
                self.rename_agent
                    .retain(|agent, form| *agent != number || form.busy);
                if let Some(answering) = self.answering.get_mut(&number) {
                    answering.listing = false;
                    unsent(&mut answering.pick);
                    unsent(&mut answering.form);
                }
            }
            Some(Sheet::CreateAgent) => {
                unsent(&mut self.create_agent);
                self.key_for = None;
            }
            Some(Sheet::AddKey) => {
                unsent(&mut self.agent_key);
                self.key_for = None;
            }
            None => {}
        }
        cx.notify();
    }

    pub(crate) fn open_answers(&mut self, number: u64, cx: &mut Context<Self>) {
        self.answering.entry(number).or_default();
        self.sheet = Some(Sheet::Answers(number));
        cx.notify();
    }

    pub(crate) fn open_rename(&mut self, number: u64, cx: &mut Context<Self>) {
        self.sheet = Some(Sheet::Rename(number));
        self.begin_rename(number, cx);
    }

    pub(crate) fn open_key_sheet(&mut self, key: Vec<u8>, cx: &mut Context<Self>) {
        self.key_sheet = Some(key);
        cx.notify();
    }

    pub(crate) fn close_key_sheet(&mut self, cx: &mut Context<Self>) {
        if let Some(key) = self.key_sheet.take() {
            self.remove_key
                .retain(|removed, form| *removed != key || form.busy);
        }
        cx.notify();
    }

    pub(crate) fn read_account(&mut self, cx: &mut Context<Self>) {
        self.account = Reread::default();
        self.refresh_account(cx);
    }

    pub(crate) fn refresh_account(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.account,
            |view, reading| view.account_query(reading.host()),
            Self::refresh_account,
        );
    }

    fn account_query(
        &self,
        host: Host,
    ) -> impl Future<Output = Result<Option<queries::Seat>, view::host::Error>> + 'static + use<>
    {
        let (signer, number) = (self.session.signer.clone(), self.session.account);
        queries::account(host, signer, number)
    }

    pub(crate) fn submit_create_account(&mut self, cx: &mut Context<Self>) {
        if self.create_account.busy {
            return;
        }
        let name = self.create_account.text.text().trim().to_string();
        if name.is_empty() {
            self.create_account.problem = Some(Problem::Empty);
            cx.notify();
            return;
        }
        self.create_account.problem = None;
        self.create_account.busy = true;
        cx.notify();
        let op = identity_contract::Op::Create {
            name,
            scheme: abi::Scheme::Ed25519,
        };
        let ask = cx.host().ask::<Submit<Identity>>(op);
        cx.land(ask, |view, result, cx| {
            if let Some(said) = design::failure(&result) {
                view.create_account.busy = false;
                view.create_account.problem = Some(Problem::Refused(said));
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn remove_key(&mut self, key: Vec<u8>, cx: &mut Context<Self>) {
        let Some(account) = self.session.account else {
            return;
        };
        let op = identity_contract::Op::RemoveKey {
            account,
            key: key.clone(),
        };
        let from = self.sheet;
        let removed = key.clone();
        self.land_agent_op(
            move |host| host.ask::<Submit<Identity>>(op),
            move |v| v.remove_key.entry(key.clone()).or_default(),
            from,
            None,
            move |view, _| {
                if view.key_sheet.as_ref() == Some(&removed) {
                    view.key_sheet = None;
                }
            },
            cx,
        );
    }

    pub(crate) fn begin_rename(&mut self, number: u64, cx: &mut Context<Self>) {
        let name = self.agent_name(number).unwrap_or_default();
        self.rename_agent.entry(number).or_insert_with(|| Form {
            text: TextField::new(name),
            ..Form::default()
        });
        cx.notify();
    }

    pub(crate) fn submit_rename_agent(&mut self, number: u64, cx: &mut Context<Self>) {
        let form = self.rename_agent.entry(number).or_default();
        let name = form.text.text().trim().to_string();
        if name.is_empty() {
            form.problem = Some(Problem::Empty);
            cx.notify();
            return;
        }
        let op = identity_contract::Op::SetName {
            account: number,
            name,
        };
        let from = self.sheet;
        self.submit_agent_op(
            op,
            move |v| v.rename_agent.entry(number).or_default(),
            from,
            |_, _| {},
            cx,
        );
    }

    pub(crate) fn cancel_rename_agent(&mut self, number: u64, cx: &mut Context<Self>) {
        self.rename_agent.remove(&number);
        if self.sheet == Some(Sheet::Rename(number)) {
            self.sheet = Some(Sheet::Actions(number));
        }
        cx.notify();
    }

    fn agent_name(&self, number: u64) -> Option<String> {
        self.agent(number).map(|agent| agent.name.clone())
    }

    pub(crate) fn agent(&self, number: u64) -> Option<&queries::Agent> {
        match self.account.ready() {
            Some(Some(queries::Seat::Account(account))) => {
                account.agents.iter().find(|agent| agent.number == number)
            }
            _ => None,
        }
    }

    fn listed(&self, number: u64) -> Vec<Party> {
        self.agent(number)
            .map(|agent| agent.ownership.listed().to_vec())
            .unwrap_or_default()
    }

    pub(crate) fn pick_ownership(&mut self, number: u64, choice: Choice, cx: &mut Context<Self>) {
        match choice {
            Choice::Manager => self.answer(number, Ownership::Owner, cx),
            Choice::Specific => self.open_people(number, cx),
            Choice::Anyone => self.answer(number, Ownership::Anyone, cx),
        }
    }

    fn open_people(&mut self, number: u64, cx: &mut Context<Self>) {
        let answering = self.answering.entry(number).or_default();
        if answering.busy() {
            return;
        }
        answering.listing = true;
        cx.notify();
    }

    fn answer(&mut self, number: u64, ownership: Ownership, cx: &mut Context<Self>) {
        let answering = self.answering.entry(number).or_default();
        if answering.busy() {
            return;
        }
        answering.listing = false;
        answering.pick.problem = None;
        answering.form.problem = None;
        let unchanged = self
            .agent(number)
            .is_some_and(|agent| agent.ownership == ownership);
        if unchanged {
            cx.notify();
            return;
        }
        let from = self.sheet;
        self.submit_ownership(number, ownership, |answering| &mut answering.pick, from, cx);
    }

    pub(crate) fn submit_listed_person(&mut self, number: u64, cx: &mut Context<Self>) {
        let Some(answering) = self.answering.get_mut(&number) else {
            let opened = Answering {
                listing: true,
                ..Answering::default()
            };
            self.answering.insert(number, opened);
            cx.notify();
            return;
        };
        if answering.busy() {
            return;
        }
        answering.pick.problem = None;
        let form = &mut answering.form;
        let typed = form.text.text().trim().to_string();
        if typed.is_empty() {
            form.problem = Some(Problem::Empty);
            cx.notify();
            return;
        }
        form.busy = true;
        form.problem = None;
        cx.notify();
        let from = self.sheet;
        let find = queries::find(cx.host(), typed);
        cx.land(find, move |view, found, cx| {
            view.found(number, from, found, cx)
        })
        .detach();
    }

    fn found(
        &mut self,
        number: u64,
        from: Option<Sheet>,
        found: Result<Found, view::host::Error>,
        cx: &mut Context<Self>,
    ) {
        let form = &mut self.answering.entry(number).or_default().form;
        form.busy = false;
        let problem = match found {
            Ok(Found::Party(party)) => {
                let mut listed = self.listed(number);
                listed.push(party);
                let ownership = Ownership::Listed(listed);
                return self.submit_ownership(
                    number,
                    ownership,
                    |answering| &mut answering.form,
                    from,
                    cx,
                );
            }
            Ok(Found::Nobody) => Problem::NoSuchAccount,
            Ok(Found::Several) => Problem::SeveralAccounts,
            Err(refusal) => Problem::Refused(
                design::failure(&Err(refusal)).expect("an error is never a landed write"),
            ),
        };
        form.problem = Some(problem);
        cx.notify();
    }

    pub(crate) fn remove_listed_person(
        &mut self,
        number: u64,
        party: &Party,
        cx: &mut Context<Self>,
    ) {
        let mut listed = self.listed(number);
        listed.retain(|listed| listed != party);
        let ownership = Ownership::Listed(listed);
        let from = self.sheet;
        self.submit_ownership(number, ownership, |answering| &mut answering.form, from, cx);
    }

    fn submit_ownership(
        &mut self,
        number: u64,
        ownership: Ownership,
        which: fn(&mut Answering) -> &mut Form,
        from: Option<Sheet>,
        cx: &mut Context<Self>,
    ) {
        let answering = self.answering.entry(number).or_default();
        if answering.busy() {
            return;
        }
        answering.pick.problem = None;
        answering.form.problem = None;
        let op = identity_contract::Op::SetOwnership {
            account: number,
            ownership,
        };
        self.land_agent_op(
            move |host| host.ask::<Submit<Identity>>(op),
            move |v| which(v.answering.entry(number).or_default()),
            from,
            Some(number),
            |_, _| {},
            cx,
        );
    }

    pub(crate) fn submit_create_agent(&mut self, cx: &mut Context<Self>) {
        let name = self.create_agent.text.text().trim().to_string();
        if name.is_empty() {
            self.create_agent.problem = Some(Problem::Empty);
            cx.notify();
            return;
        }
        let op = identity_contract::Op::CreateAgent { name };
        self.submit_agent_op(op, |v| &mut v.create_agent, self.sheet, Self::created, cx);
    }

    fn created(&mut self, output: &[u8]) {
        let Ok(number) = view::methods::decode::<u64>(output) else {
            return;
        };
        self.key_for = Some((number, true));
        self.agent = crate::state::AgentPick::Agent(number);
        if self.sheet == Some(Sheet::CreateAgent) {
            self.sheet = Some(Sheet::AddKey);
        }
    }

    pub(crate) fn open_key_for(&mut self, number: u64, sheet: bool, cx: &mut Context<Self>) {
        self.key_for = Some((number, false));
        if sheet {
            self.sheet = Some(Sheet::AddKey);
        }
        cx.notify();
    }

    pub(crate) fn pick_agent(&mut self, pick: crate::state::AgentPick, cx: &mut Context<Self>) {
        self.key_for = self.key_for.filter(
            |(number, _)| matches!(pick, crate::state::AgentPick::Agent(picked) if picked == *number),
        );
        self.agent = pick;
        cx.notify();
    }

    pub(crate) fn submit_agent_key(&mut self, cx: &mut Context<Self>) {
        let mine = |account: u64| {
            matches!(self.account.ready(), Some(Some(queries::Seat::Account(a)))
            if a.agents.iter().any(|agent| {
                agent.number == account && agent.standing() != identity_contract::Standing::Revoked
            }))
        };
        let op = design::unhex(self.agent_key.text.text().trim())
            .and_then(|bytes| abi::decode::<identity_contract::Op>(&bytes).ok())
            .filter(
                |op| matches!(op, identity_contract::Op::AddKey { consent, .. } if mine(consent.account)),
            );
        let Some(op) = op else {
            self.agent_key.problem = Some(Problem::NotAKeyRequest);
            cx.notify();
            return;
        };
        self.submit_agent_op(
            op,
            |v| &mut v.agent_key,
            self.sheet,
            |v, _| v.key_for = None,
            cx,
        );
    }

    pub(crate) fn set_standing(&mut self, op: identity_contract::Op, cx: &mut Context<Self>) {
        self.submit_agent_op(op, |v| &mut v.agent_standing, self.sheet, |_, _| {}, cx);
    }

    fn submit_agent_op(
        &mut self,
        op: identity_contract::Op,
        form: impl Fn(&mut Settings) -> &mut Form + 'static,
        from: Option<Sheet>,
        then: fn(&mut Settings, &[u8]),
        cx: &mut Context<Self>,
    ) {
        self.land_agent_op(
            move |host| host.ask::<Submit<Identity>>(op),
            form,
            from,
            None,
            then,
            cx,
        );
    }

    fn land_agent_op<Asked>(
        &mut self,
        submit: impl FnOnce(&Host) -> Asked,
        form: impl Fn(&mut Settings) -> &mut Form + 'static,
        from: Option<Sheet>,
        answered: Option<u64>,
        then: impl FnOnce(&mut Settings, &[u8]) + 'static,
        cx: &mut Context<Self>,
    ) where
        Asked: Future<Output = Result<Submitted, view::host::Error>> + 'static,
    {
        if form(self).busy {
            return;
        }
        let pending = form(self);
        pending.busy = true;
        pending.problem = None;
        cx.notify();
        let ask = submit(&cx.host());
        cx.land(ask, move |view, result, cx| {
            let problem = design::failure(&result);
            let landed = problem.is_none();
            let form = form(view);
            form.busy = false;
            match problem {
                None => form.text.reset(""),
                Some(said) => form.problem = Some(Problem::Refused(said)),
            }
            view.rename_agent.retain(|_, form| {
                form.busy || form.problem.is_some() || !form.text.text().is_empty()
            });
            if let Some(answering) = answered
                .filter(|_| landed)
                .and_then(|number| view.answering.get_mut(&number))
            {
                answering.form.text.reset("");
            }
            if let Ok(Submitted::Applied { output, .. }) = &result {
                then(view, output);
            }
            if landed && view.sheet == from {
                view.sheet = from.and_then(Sheet::after_landing);
            }
            view.refresh_account(cx);
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn mint_invite(&mut self, cx: &mut Context<Self>) {
        self.copied = Loadable::Idle;
        let ask = cx.host().ask::<InviteCreate>(CreateInvite {
            ttl_days: TTL[self.ttl],
        });
        self.invite = Loadable::Idle;
        cx.load(self, ask, |view| &mut view.invite);
    }

    pub(crate) fn make_device_invite(&mut self, cx: &mut Context<Self>) {
        if self.device.out.is_some() {
            return;
        }
        self.device.out = Some(InviteWrite::Making);
        self.device.made = None;
        self.device.problem = None;
        self.device.copied = Loadable::Idle;
        cx.notify();
        let ask = cx.host().ask::<InviteDevice>(());
        cx.land(ask, |view, made, cx| match made {
            Ok(made) => view.stand_device_invite(made, cx),
            Err(refusal) => {
                view.device.out = None;
                view.device.problem = Some(design::sentence(&refusal));
                cx.notify();
            }
        })
        .detach();
    }

    fn stand_device_invite(&mut self, made: DeviceInvite, cx: &mut Context<Self>) {
        let op = identity_contract::Op::Invite {
            key: made.key.clone(),
        };
        let ask = cx.host().ask::<Submit<Identity>>(op);
        cx.land(ask, move |view, result, cx| {
            view.device.out = None;
            match design::failure(&result) {
                None => {
                    view.device.made = Some(Self::made_invite(made, cx));
                    view.read_device_invites(cx);
                }
                Some(said) => view.device.problem = Some(said),
            }
            cx.notify();
        })
        .detach();
    }

    fn made_invite(invite: DeviceInvite, cx: &mut Context<Self>) -> MadeInvite {
        let key = invite.key.clone();
        let ask = identity_contract::ask::Invite { key };
        let stands = cx.watch(ask, |view: &mut Self, maker, cx| {
            if let (Ok(None), Some(made)) = (maker, view.device.made.as_mut()) {
                made.used = true;
                view.read_device_invites(cx);
                cx.notify();
            }
        });
        let is_link = invite.text.starts_with("https://");
        MadeInvite {
            code: is_link.then(|| design::Qr::of(&invite.text)).flatten(),
            invite,
            used: false,
            _stands: stands,
        }
    }

    pub(crate) fn read_device_invites(&mut self, cx: &mut Context<Self>) {
        self.device_invites_after(None, cx);
    }

    pub(crate) fn more_device_invites(&mut self, cx: &mut Context<Self>) {
        let next = (self.device.standing.ready()).and_then(|page| page.next.clone());
        if next.is_some() {
            self.device_invites_after(next, cx);
        }
    }

    fn device_invites_after(&mut self, after: Option<Vec<u8>>, cx: &mut Context<Self>) {
        let Some(maker) = self.session.account else {
            return;
        };
        let host = cx.host();
        let page = identity_contract::PageRequest { after, limit: None };
        let work = async move {
            host.query(identity_contract::ask::Invites { maker, page })
                .await
        };
        self.device.standing = Loadable::Idle;
        cx.load(self, work, |view| &mut view.device.standing);
    }

    pub(crate) fn withdraw_device_invite(&mut self, key: Vec<u8>, cx: &mut Context<Self>) {
        if self.device.out.is_some() {
            return;
        }
        let op = identity_contract::Op::WithdrawInvite { key: key.clone() };
        self.device.out = Some(InviteWrite::Withdrawing(key.clone()));
        cx.notify();
        let ask = cx.host().ask::<Submit<Identity>>(op);
        cx.land(ask, move |view, result, cx| {
            view.device.out = None;
            match design::failure(&result) {
                None => {
                    let was_made =
                        (view.device.made.as_ref()).is_some_and(|made| made.invite.key == key);
                    if was_made {
                        view.device.made = None;
                        view.device.copied = Loadable::Idle;
                    }
                    view.read_device_invites(cx);
                }
                Some(said) => view.device.problem = Some(said),
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn copy_device_invite(&mut self, cx: &mut Context<Self>) {
        let Some(made) = self.device.made.as_ref() else {
            return;
        };
        let ask = cx.host().ask::<ClipboardWrite>(made.invite.text.clone());
        self.device.copied = Loadable::Idle;
        cx.load(self, ask, |view| &mut view.device.copied);
    }

    pub(crate) fn copy_invite(&mut self, cx: &mut Context<Self>) {
        let Some(invite) = self.invite.ready() else {
            return;
        };
        let ask = cx.host().ask::<ClipboardWrite>(invite.invite.clone());
        self.copied = Loadable::Idle;
        cx.load(self, ask, |view| &mut view.copied);
    }
}
