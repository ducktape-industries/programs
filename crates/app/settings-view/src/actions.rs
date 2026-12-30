//! What the reader's presses do: reads again, each form's submit, and the
//! device invite (the host's text, kept on identity until a device uses it or
//! it is withdrawn). A refusal lands on the form it came from.
use view::Paged;
use view::host::Ended;
use view::prelude::*;

use crate::queries::Found;
use crate::state::{
    Answering, COPY_DEVICE_INVITE, Choice, DeviceInviting, Form, InviteRefused, InviteWrite,
    MadeInvite, Problem, Section, Sheet,
};
use crate::{Settings, queries, state, words};
use identity_contract::{Contract as Identity, Op, Ownership, PageRequest, Party, ask};

const ADD_COMPUTER: &str = "add";

pub(crate) async fn ended(host: Host, op: Op) -> Ended {
    let answer = host.ask::<Submit<Identity>>(op).await;
    host.ended(identity_contract::PROGRAM, answer).await
}

/// `stray` is what is said of an invite that says nowhere where a computer is, where no server leads here either: it
/// would bring nobody in, so none is kept.
async fn device_invite(host: Host, stray: Option<String>) -> Result<DeviceInvite, String> {
    let made = host.ask::<InviteDevice>(()).await;
    let made = made.map_err(|refusal| design::sentence(&refusal))?;
    if let Some(why) = stray.filter(|_| !meeting_view::says_where(&made.text)) {
        return Err(why);
    }
    let key = made.key.clone();
    match design::ended(&ended(host, Op::Invite { key }).await) {
        None => Ok(made),
        Some(said) => Err(said),
    }
}

impl Settings {
    pub(crate) fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        if self.whose.changes(&session) {
            self.begin_again();
        }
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
        self.rings_reseated(cx);
        self.read_account(cx);
        self.read_governed(cx);
        self.read_acting(cx);
        self.read_guards(cx);
        self.read_device_invites(cx);
        meeting_view::read(self, cx);
    }

    /// What opens the page where the program that runs agents takes on `account`, and its words.
    pub(crate) fn takes_on(&self, account: u64) -> Option<(String, String)> {
        let program = self.runs_agents.program()?;
        let [screen, account] = agents_trait::link::take_on(account);
        let chain = &self.session.chain_id;
        let link = ducklink::mint(chain, program, &[screen.as_str(), account.as_str()])?;
        Some((say!(run_it_here_ellipsis).to_owned(), link))
    }

    // For another account: what is open, typed, sent and refused was the last one's.
    fn begin_again(&mut self) {
        *self = Self {
            session: std::mem::take(&mut self.session),
            whose: std::mem::take(&mut self.whose),
            section: self.section,
            accounts: std::mem::take(&mut self.accounts),
            reads_files: self.reads_files,
            shows_add_device: self.shows_add_device,
            runs_agents: std::mem::take(&mut self.runs_agents),
            results: std::mem::take(&mut self.results),
            guarding: self.guarding.kept(),
            ..Self::default()
        };
    }

    pub(crate) fn select_section(&mut self, section: Section, cx: &mut Context<Self>) {
        let left = std::mem::replace(&mut self.section, section);
        self.nowhere = None;
        self.close_sheet(cx);
        self.close_key_sheet(cx);
        if left == Section::Policies {
            self.close_policy_sheet(cx);
        }
        if section == Section::Policies {
            self.refresh_policies(cx);
        }
        if section == Section::Notifications {
            self.read_rings(cx);
        }
        self.read_device_invites(cx);
    }

    pub(crate) fn route_to(&mut self, route: &str, cx: &mut Context<Self>) {
        match Section::of_slug(route) {
            Some(section) => self.select_section(section, cx),
            None => self.nowhere = Some(route.to_owned()).filter(|route| !route.is_empty()),
        }
        cx.notify();
    }

    pub(crate) fn puts_nowhere_away(&mut self, cx: &mut Context<Self>) {
        self.nowhere = None;
        cx.notify();
    }

    pub(crate) fn open_sheet(&mut self, sheet: Sheet, cx: &mut Context<Self>) {
        self.sheet = Some(sheet);
        cx.notify();
    }

    pub(crate) fn close_sheet(&mut self, cx: &mut Context<Self>) {
        let unsent = |form: &mut Form| {
            if !form.busy() {
                *form = Form::default();
            }
        };
        match self.sheet.take() {
            Some(Sheet::Actions(number) | Sheet::Rename(number) | Sheet::Answers(number)) => {
                self.renames
                    .retain(|agent, form| *agent != number || form.busy());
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
                .retain(|removed, form| *removed != key || form.busy());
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
        if self.create_account.busy() {
            return;
        }
        let name = self.create_account.text.text().trim().to_string();
        if name.is_empty() {
            self.create_account.stops(Problem::Empty);
            cx.notify();
            return;
        }
        let op = Op::Create {
            name,
            scheme: abi::Scheme::Ed25519,
        };
        // Once it lands the form stays under way until the session tells the account.
        let creating = cx.hear(ended(cx.host(), op), |view: &mut Self, ended, cx| {
            if let Some(said) = design::ended(&ended) {
                view.create_account.sending = None;
                view.create_account.stops(Problem::Refused(said));
            }
            cx.notify();
        });
        self.create_account.sends(creating);
        cx.notify();
    }

    pub(crate) fn remove_key(&mut self, key: Vec<u8>, cx: &mut Context<Self>) {
        let Some(account) = self.session.account else {
            return;
        };
        let op = Op::RemoveKey {
            account,
            key: key.clone(),
        };
        let removed = key.clone();
        let landed = self.key_removed(&key);
        self.send(
            op,
            move |v| v.remove_key.entry(key.clone()).or_default(),
            self.sheet,
            landed,
            move |view, _| {
                if view.key_sheet.as_ref() == Some(&removed) {
                    view.key_sheet = None;
                }
            },
            cx,
        );
    }

    fn key_removed(&self, key: &[u8]) -> String {
        let Some(Some(queries::Seat::Account(account))) = self.account.ready() else {
            return String::new();
        };
        let held = (account.keys.iter().enumerate()).find(|(_, held)| held.key == key);
        held.map_or_else(String::new, |(index, held)| {
            words::removed(
                self.removal_of(held),
                &words::key_label(held.label.as_deref(), index),
            )
        })
    }

    pub(crate) fn begin_rename(&mut self, number: u64, cx: &mut Context<Self>) {
        let name = self.name_of(number).unwrap_or_default();
        let renames = self.renames.entry(number);
        renames.or_insert_with(|| Form::holding(name));
        cx.notify();
    }

    pub(crate) fn submit_rename(&mut self, number: u64, cx: &mut Context<Self>) {
        let form = self.renames.entry(number).or_default();
        let name = form.text.text().trim().to_string();
        if name.is_empty() {
            form.stops(Problem::Empty);
            cx.notify();
            return;
        }
        if name == form.opened {
            return self.cancel_rename(number, cx);
        }
        let landed = words::renamed(&name);
        let op = Op::SetName {
            account: number,
            name,
        };
        self.send(
            op,
            move |v| v.renames.entry(number).or_default(),
            self.sheet,
            landed,
            move |view, _| {
                view.renames.remove(&number);
            },
            cx,
        );
    }

    pub(crate) fn cancel_rename(&mut self, number: u64, cx: &mut Context<Self>) {
        (self.renames).retain(|agent, form| *agent != number || form.busy());
        if self.sheet == Some(Sheet::Rename(number)) {
            self.sheet = Some(Sheet::Actions(number));
        }
        cx.notify();
    }

    fn name_of(&self, number: u64) -> Option<String> {
        let agents = self.agent(number).map(|agent| &agent.name);
        let own = match self.account.ready() {
            Some(Some(queries::Seat::Account(account))) => {
                (account.number == number).then_some(&account.name)
            }
            _ => None,
        };
        own.or(agents).cloned()
    }

    pub(crate) fn agent(&self, number: u64) -> Option<&queries::Agent> {
        match self.account.ready() {
            Some(Some(queries::Seat::Account(account))) => {
                account.agents.iter().find(|agent| agent.number == number)
            }
            _ => None,
        }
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
        answering.pick.drops_its_problem();
        answering.form.drops_its_problem();
        let unchanged = self
            .agent(number)
            .is_some_and(|agent| agent.ownership == ownership);
        if unchanged {
            cx.notify();
            return;
        }
        let op = Op::SetOwnership {
            account: number,
            ownership: ownership.clone(),
        };
        self.send_answers(state::Asked::Answers(ownership), op, number, self.sheet, cx);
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
        answering.pick.drops_its_problem();
        let form = &mut answering.form;
        let typed = form.text.text().trim().to_string();
        if typed.is_empty() {
            form.stops(Problem::Empty);
            cx.notify();
            return;
        }
        let find = queries::find(cx.host(), typed);
        let from = self.sheet;
        let finding = cx.land(find, move |view, found, cx| {
            view.found(number, from, found, cx)
        });
        form.sends(finding);
        answering.asked = Some(state::Asked::Adds);
        cx.notify();
    }

    fn found(
        &mut self,
        number: u64,
        from: Option<Sheet>,
        found: Result<Found, Error>,
        cx: &mut Context<Self>,
    ) {
        let answers_anyone =
            (self.agent(number)).is_some_and(|agent| matches!(agent.ownership, Ownership::Anyone));
        let form = &mut self.answering.entry(number).or_default().form;
        form.sending = None;
        let problem = match found {
            Ok(Found::Party(party)) => {
                let op = match answers_anyone {
                    true => Op::NarrowTo {
                        account: number,
                        party,
                    },
                    false => Op::AnswerParty {
                        account: number,
                        party,
                        answered: true,
                    },
                };
                return self.send_answers(state::Asked::Adds, op, number, from, cx);
            }
            Ok(Found::Nobody) => Problem::NoSuchAccount,
            Ok(Found::Several) => Problem::SeveralAccounts,
            Err(refusal) => Problem::Refused(design::sentence(&refusal)),
        };
        form.stops(problem);
        cx.notify();
    }

    pub(crate) fn remove_listed_person(
        &mut self,
        number: u64,
        party: &Party,
        cx: &mut Context<Self>,
    ) {
        let op = Op::AnswerParty {
            account: number,
            party: party.clone(),
            answered: false,
        };
        self.send_answers(
            state::Asked::Removes(party.clone()),
            op,
            number,
            self.sheet,
            cx,
        );
    }

    fn send_answers(
        &mut self,
        asked: state::Asked,
        op: Op,
        number: u64,
        from: Option<Sheet>,
        cx: &mut Context<Self>,
    ) {
        let answering = self.answering.entry(number).or_default();
        if answering.busy() {
            return;
        }
        answering.pick.drops_its_problem();
        answering.form.drops_its_problem();
        let landed = match &op {
            Op::AnswerParty {
                party, answered, ..
            } => words::answers_party(party, self.accounts.names(), *answered),
            _ => say!(saved).to_owned(),
        };
        let which: fn(&mut Answering) -> &mut Form = match &asked {
            state::Asked::Adds => |answering| &mut answering.form,
            state::Asked::Answers(_) | state::Asked::Removes(_) => |answering| &mut answering.pick,
        };
        answering.asked = Some(asked.clone());
        self.send(
            op,
            move |v| which(v.answering.entry(number).or_default()),
            from,
            landed,
            move |v, _| v.answers_landed(number, asked),
            cx,
        );
    }

    fn answers_landed(&mut self, number: u64, asked: state::Asked) {
        let state::Asked::Answers(chosen) = asked else {
            return;
        };
        if let Some(answering) = self.answering.get_mut(&number) {
            answering.form.text.reset("");
        }
        if let Some(Some(queries::Seat::Account(account))) = self.account.ready_mut() {
            let agent = (account.agents.iter_mut()).find(|agent| agent.number == number);
            agent
                .into_iter()
                .for_each(|agent| agent.ownership = chosen.clone());
        }
    }

    pub(crate) fn submit_create_agent(&mut self, cx: &mut Context<Self>) {
        let name = self.create_agent.text.text().trim().to_string();
        if name.is_empty() {
            self.create_agent.stops(Problem::Empty);
            cx.notify();
            return;
        }
        let landed = words::created(&name);
        self.send(
            Op::CreateAgent { name },
            |v| &mut v.create_agent,
            self.sheet,
            landed,
            Self::created,
            cx,
        );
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
            .and_then(|bytes| abi::decode::<Op>(&bytes).ok())
            .filter(|op| matches!(op, Op::AddKey { consent, .. } if mine(consent.account)));
        let Some(op) = op else {
            self.agent_key.stops(Problem::NotAKeyRequest);
            cx.notify();
            return;
        };
        self.send(
            op,
            |v| &mut v.agent_key,
            self.sheet,
            say!(key_added),
            |v, _| v.key_for = None,
            cx,
        );
    }

    pub(crate) fn set_standing(&mut self, op: Op, cx: &mut Context<Self>) {
        if self.agent_standing.busy() {
            return;
        }
        let landed = words::standing_changed(&op);
        let from = self.sheet;
        self.standing_sent = Some(op.clone());
        self.send(op, |v| &mut v.agent_standing, from, landed, |_, _| {}, cx);
    }

    pub(crate) fn is_setting(&self, op: &Op) -> bool {
        self.agent_standing.busy() & (self.standing_sent.as_ref() == Some(op))
    }

    fn send(
        &mut self,
        op: Op,
        form: impl Fn(&mut Settings) -> &mut Form + Clone + 'static,
        from: Option<Sheet>,
        landed: impl Into<SharedString>,
        then: impl FnOnce(&mut Settings, &[u8]) + 'static,
        cx: &mut Context<Self>,
    ) {
        if form(self).busy() {
            return;
        }
        let of = form.clone();
        let landed = landed.into();
        let sending = cx.hear(ended(cx.host(), op), move |view: &mut Self, ended, cx| {
            let sent = of(view);
            sent.sending = None;
            match design::ended(&ended) {
                None => sent.text.reset(""),
                Some(_) if ended.is_declined() => {}
                Some(said) => sent.stops(Problem::Refused(said)),
            }
            if let Ended::Applied(output) = &ended {
                view.results.say(landed);
                then(view, output);
                if view.sheet == from {
                    view.sheet = from.and_then(Sheet::after_landing);
                }
            }
            cx.notify();
        });
        form(self).sends(sending);
        cx.notify();
    }

    pub(crate) fn add_computer(&mut self, cx: &mut Context<Self>) {
        let chain = &self.session.chain_id;
        if let Some(link) = ducklink::mint(chain, halo_contract::PROGRAM, &[ADD_COMPUTER]) {
            cx.host().open_link(&link);
        }
    }

    pub(crate) fn make_device_invite(&mut self, cx: &mut Context<Self>) {
        if self.device.out.is_some() {
            return;
        }
        let network = words::network(&self.session);
        let names_no_server = self.meeting.names_no_server();
        let stray = names_no_server.then(|| meeting_view::ui::says_no_where(network));
        let making = device_invite(cx.host(), stray);
        let making = cx.hear(making, |view: &mut Self, made, cx| {
            view.device.out = None;
            match made {
                Ok(made) => {
                    view.device.made = Some(Self::made_invite(made, cx));
                    view.results.say(say!(invite_made));
                }
                Err(said) => {
                    view.device.problem = Some(InviteRefused {
                        withdraws: None,
                        said,
                    })
                }
            }
            cx.notify();
        });
        self.device = DeviceInviting {
            standing: self.device.standing.take(),
            makes_none: self.device.makes_none,
            _asks: self.device._asks.take(),
            out: Some(InviteWrite {
                withdraws: None,
                _sending: making,
            }),
            ..DeviceInviting::default()
        };
        cx.notify();
    }

    fn made_invite(invite: DeviceInvite, cx: &mut Context<Self>) -> MadeInvite {
        let key = invite.key.clone();
        let stands = cx.watch(ask::Invite { key }, |view: &mut Self, maker, cx| {
            if let (Ok(None), Some(made)) = (maker, view.device.made.as_mut()) {
                made.used = true;
                cx.notify();
            }
        });
        let is_link = invite.text.contains("://");
        MadeInvite {
            code: is_link.then(|| design::Qr::of(&invite.text)).flatten(),
            nearby: meeting_view::says_where(&invite.text),
            invite,
            used: false,
            _stands: stands,
        }
    }

    fn read_device_invites(&mut self, cx: &mut Context<Self>) {
        let maker = (self.session.account).filter(|_| self.section == Section::Invites);
        self.device._asks = maker.map(|_| {
            let made = cx.host().ask::<InviteDevice>(());
            cx.hear(made, |view: &mut Self, made, cx| {
                let refused = made.err().map(|refusal| refusal.code);
                view.device.makes_none = refused.as_deref() == Some(refusal::INVITE_UNSUPPORTED);
                cx.notify();
            })
        });
        self.device.standing = maker.map(|maker| {
            Paged::new(
                move |reading, after| {
                    let page = PageRequest { after, limit: None };
                    let host = reading.host();
                    async move {
                        let invites = host.query(ask::Invites { maker, page }).await?;
                        Ok((invites.items, invites.next))
                    }
                },
                |view: &mut Settings| view.device.standing.as_mut(),
                cx,
            )
        });
    }

    pub(crate) fn device_invites_again(&mut self, cx: &mut Context<Self>) {
        if let Some(standing) = &mut self.device.standing {
            standing.reread(cx);
        }
    }

    pub(crate) fn more_device_invites(&mut self, cx: &mut Context<Self>) {
        if let Some(standing) = &mut self.device.standing {
            standing.more(cx);
        }
    }

    pub(crate) fn withdraw_device_invite(&mut self, key: Vec<u8>, cx: &mut Context<Self>) {
        if self.device.out.is_some() {
            return;
        }
        let op = Op::WithdrawInvite { key: key.clone() };
        let withdrawn = key.clone();
        let sending = cx.hear(ended(cx.host(), op), move |view: &mut Self, ended, cx| {
            view.device.out = None;
            let refused = design::ended(&ended);
            let is_gone = refused.is_none();
            view.device.problem = refused.map(|said| InviteRefused {
                withdraws: Some(withdrawn.clone()),
                said,
            });
            if is_gone {
                view.results.say(say!(invite_withdrawn));
                view.device.withdrawn = Some(withdrawn.clone());
            }
            let was_made =
                (view.device.made.as_ref()).is_some_and(|made| made.invite.key == withdrawn);
            if is_gone && was_made {
                view.device.made = None;
                view.device.uncopied = None;
                view.device.answers.rest();
            }
            cx.notify();
        });
        self.device.out = Some(InviteWrite {
            withdraws: Some(key),
            _sending: sending,
        });
        self.device.problem = None;
        cx.notify();
    }

    pub(crate) fn copy_device_invite(&mut self, cx: &mut Context<Self>) {
        let Some(made) = self.device.made.as_ref() else {
            return;
        };
        let ask = cx.host().ask::<ClipboardWrite>(made.invite.text.clone());
        self.device.uncopied = None;
        let landed = cx.land(ask, |view, written, cx| {
            match written {
                Ok(()) => view.device.answers.give(COPY_DEVICE_INVITE, cx),
                Err(refusal) => view.device.uncopied = Some(design::sentence(&refusal)),
            }
            cx.notify();
        });
        landed.detach();
    }
}
