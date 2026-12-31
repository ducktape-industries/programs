//! What the reader's presses do: reads again, each form's submit, and the ways to the sections that
//! other programs show. A refusal lands on the form it came from.
use identity_role::link::{APPROVALS, INVITES};
use identity_role::{Change, Op, Ownership, Party, Standing, act};
use view::host::Ended;
use view::prelude::*;

use crate::queries::{Deed, Found};
use crate::state::{Answering, Choice, Form, Lookup, Problem, Section, Sheet};
use crate::{Settings, queries, state, words};

/// An op sent, and what to say once it landed.
type Sent = (Ended, SharedString);

async fn saying(sent: impl Future<Output = Ended>, landed: impl Into<SharedString>) -> Sent {
    (sent.await, landed.into())
}

async fn change_agent(
    host: Host,
    identity: Option<String>,
    op: impl program::Act<Program = identity_role::Contract>,
) -> Ended {
    let Some(identity) = identity else {
        return Ended::Unsent(Error::new("identity_unread", say!(identity_unread)));
    };
    let sent = host.send_to(&identity, op);
    host.ended(&identity, sent.await).await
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
        self.lead_on(cx);
        let followed = same_reader && !self.account.rests();
        if followed {
            return cx.notify();
        }
        self.read_account(cx);
        self.read_governed(cx);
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
            shares: std::mem::take(&mut self.shares),
            knows: std::mem::take(&mut self.knows),
            leads_on: self.leads_on,
            keeps_talk: std::mem::take(&mut self.keeps_talk),
            tells: std::mem::take(&mut self.tells),
            results: std::mem::take(&mut self.results),
            ..Self::default()
        };
    }

    pub(crate) fn select_section(&mut self, section: Section, cx: &mut Context<Self>) {
        self.section = section;
        self.nowhere = None;
        self.close_sheet(cx);
        self.close_key_sheet(cx);
    }

    pub(crate) fn route_to(&mut self, route: &str, cx: &mut Context<Self>) {
        match Section::of_slug(route) {
            Some(section) if self.screen_of(section).is_some() => {
                self.leads_on = Some(section);
                self.lead_on(cx);
            }
            Some(section) => self.select_section(section, cx),
            None => self.nowhere = Some(route.to_owned()).filter(|route| !route.is_empty()),
        }
        cx.notify();
    }

    /// Who shows `section` in place of this view, and the way to it there; none for one shown here.
    pub(crate) fn screen_of(
        &self,
        section: Section,
    ) -> Option<(&view::Seat, &'static [&'static str])> {
        match section {
            Section::Approvals => Some((&self.knows, &[APPROVALS])),
            Section::Invites => Some((&self.knows, &[INVITES])),
            Section::Policies => Some((&self.shares, &[])),
            Section::Account | Section::Notifications | Section::Agents => None,
        }
    }

    pub(crate) fn way_to(&self, section: Section) -> Option<String> {
        let (shows, way) = self.screen_of(section)?;
        shows.mint(&self.session.chain_id, way)
    }

    /// Goes on to the screen a way from before names, once that is known.
    pub(crate) fn lead_on(&mut self, cx: &mut Context<Self>) {
        let Some(section) = self.leads_on else {
            return;
        };
        let screen = self.screen_of(section);
        let is_shown_nowhere = screen.is_none_or(|(shows, _)| shows.stands_empty());
        if let Some(link) = self.way_to(section) {
            self.leads_on = None;
            cx.host().open_link(&link);
        } else if is_shown_nowhere {
            self.leads_on = None;
            self.nowhere = Some(section.slug().to_owned());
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
        self.close_sheet(cx);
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
                    answering.lookup = Lookup::Idle;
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
        let created = cx.host().act(act::Create {
            name,
            scheme: abi::Scheme::Ed25519,
        });
        // Once it lands the form stays under way until the session tells the account.
        let creating = cx.hear(created, |view: &mut Self, ended, cx| {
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
        let label = self.key_called(&key);
        let host = cx.host();
        let (asked, removed) = (key.clone(), key.clone());
        let sent = async move {
            let remove = act::RemoveKey {
                account,
                key: asked.clone(),
            };
            let ended = host.act(remove).await;
            let stays = match &ended {
                Ended::Applied(_) => queries::still_holds(&host, account, &asked).await,
                _ => None,
            };
            (ended, words::removed(&label, stays).into())
        };
        self.send(
            sent,
            move |v| v.remove_key.entry(key.clone()).or_default(),
            self.sheet,
            move |view, _| {
                if view.key_sheet.as_ref() == Some(&removed) {
                    view.key_sheet = None;
                }
            },
            cx,
        );
    }

    fn key_called(&self, key: &[u8]) -> String {
        let Some(Some(queries::Seat::Account(account))) = self.account.ready() else {
            return String::new();
        };
        let held = (account.keys.iter().enumerate()).find(|(_, held)| held.key == key);
        held.map(|(index, held)| words::key_label(held.label.as_deref(), index))
            .unwrap_or_default()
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
        let sent = cx.host().act(act::SetName {
            account: number,
            name,
        });
        self.send(
            saying(sent, landed),
            move |v| v.renames.entry(number).or_default(),
            self.sheet,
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
        let whole = identity_role::Answering::Whole(ownership.clone());
        self.send_answers(
            state::Asked::Answers(ownership),
            whole,
            number,
            self.sheet,
            cx,
        );
    }

    pub(crate) fn person_typed(
        &mut self,
        number: u64,
        change: &view::wire::TextChange,
        cx: &mut Context<Self>,
    ) {
        let Some(answering) = self.answering.get_mut(&number) else {
            return;
        };
        if change.preedit.is_some() {
            answering.lookup = Lookup::Composing;
            cx.notify();
            return;
        }
        self.find_person(number, change.text.trim().to_owned(), cx);
    }

    fn find_person(&mut self, number: u64, typed: String, cx: &mut Context<Self>) {
        let answering = self.answering.entry(number).or_default();
        if answering.lookup.names(&typed) {
            return;
        }
        answering.form.drops_its_problem();
        if typed.is_empty() {
            answering.lookup = Lookup::Idle;
            cx.notify();
            return;
        }
        let find = queries::find(cx.host(), typed.clone());
        let read = cx.land(find, move |view, result, cx| {
            let Some(answering) = view.answering.get_mut(&number) else {
                return;
            };
            let Lookup::Finding { typed, .. } = std::mem::take(&mut answering.lookup) else {
                return;
            };
            match result {
                Ok(found) => answering.lookup = Lookup::Found { typed, found },
                Err(error) => answering
                    .form
                    .stops(Problem::Refused(design::sentence(&error))),
            }
            cx.notify();
        });
        answering.lookup = Lookup::Finding { typed, _read: read };
        cx.notify();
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
        if answering.busy() | answering.lookup.pending() {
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
        let found = match &answering.lookup {
            Lookup::Found { typed: read, found } if read == &typed => found,
            _ => return self.find_person(number, typed, cx),
        };
        let party = match found {
            Found::Party(party) => party.clone(),
            Found::Nobody | Found::Several => {
                let problem = if matches!(found, Found::Nobody) {
                    Problem::NoSuchAccount
                } else {
                    Problem::SeveralAccounts
                };
                form.stops(problem);
                cx.notify();
                return;
            }
        };
        let answers_anyone =
            (self.agent(number)).is_some_and(|agent| matches!(agent.ownership, Ownership::Anyone));
        let adds = match answers_anyone {
            true => identity_role::Answering::NarrowedTo(party),
            false => identity_role::Answering::One {
                party,
                answered: true,
            },
        };
        self.send_answers(state::Asked::Adds, adds, number, self.sheet, cx);
    }

    pub(crate) fn remove_listed_person(
        &mut self,
        number: u64,
        party: &Party,
        cx: &mut Context<Self>,
    ) {
        let removes = identity_role::Answering::One {
            party: party.clone(),
            answered: false,
        };
        self.send_answers(
            state::Asked::Removes(party.clone()),
            removes,
            number,
            self.sheet,
            cx,
        );
    }

    fn send_answers(
        &mut self,
        asked: state::Asked,
        answers: identity_role::Answering,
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
        let landed = match &answers {
            identity_role::Answering::One { party, answered } => {
                words::answers_party(party, self.accounts.names(), *answered)
            }
            _ => say!(saved).to_owned(),
        };
        let sent = change_agent(
            cx.host(),
            self.knows.program().map(str::to_owned),
            act::SetAccount {
                account: number,
                changes: vec![Change::Answers(answers)],
            },
        );
        let which: fn(&mut Answering) -> &mut Form = match &asked {
            state::Asked::Adds => |answering| &mut answering.form,
            state::Asked::Answers(_) | state::Asked::Removes(_) => |answering| &mut answering.pick,
        };
        answering.asked = Some(asked.clone());
        self.send(
            saying(sent, landed),
            move |v| which(v.answering.entry(number).or_default()),
            from,
            move |v, _| v.answers_landed(number, asked),
            cx,
        );
    }

    fn answers_landed(&mut self, number: u64, asked: state::Asked) {
        if matches!(asked, state::Asked::Removes(_)) {
            return;
        }
        if let Some(answering) = self.answering.get_mut(&number) {
            answering.lookup = Lookup::Idle;
            if matches!(asked, state::Asked::Answers(_)) {
                answering.form.text.reset("");
            }
        }
        let state::Asked::Answers(chosen) = asked else {
            return;
        };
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
        let sent = cx.host().act(act::MakeAgent {
            name,
            manager: None,
            changes: Vec::new(),
        });
        self.send(
            saying(sent, landed),
            |v| &mut v.create_agent,
            self.sheet,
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
                agent.number == account && agent.standing() != Standing::Revoked
            }))
        };
        let request = design::unhex(self.agent_key.text.text().trim())
            .and_then(|bytes| abi::decode::<Op>(&bytes).ok())
            .and_then(|op| match op {
                Op::AddKey {
                    scheme,
                    label,
                    consent,
                } if mine(consent.account) => Some(act::AddKey {
                    scheme,
                    label,
                    consent,
                }),
                _ => None,
            });
        let Some(request) = request else {
            self.agent_key.stops(Problem::NotAKeyRequest);
            cx.notify();
            return;
        };
        let sent = change_agent(cx.host(), self.knows.program().map(str::to_owned), request);
        self.send(
            saying(sent, say!(key_added)),
            |v| &mut v.agent_key,
            self.sheet,
            |v, _| v.key_for = None,
            cx,
        );
    }

    /// Does to whether `account` acts what its manager pressed.
    pub(crate) fn set_standing(&mut self, account: u64, deed: Deed, cx: &mut Context<Self>) {
        if self.agent_standing.busy() {
            return;
        }
        let host = cx.host();
        let identity = self.knows.program().map(str::to_owned);
        let sent = async move {
            match deed {
                Deed::Suspend | Deed::Resume => {
                    let paused = deed == Deed::Suspend;
                    change_agent(host, identity, act::Pause { account, paused }).await
                }
                Deed::Revoke => {
                    let accounts = vec![account];
                    change_agent(host, identity, act::RevokeMany { accounts }).await
                }
            }
        };
        self.standing_sent = Some((account, deed));
        self.send(
            saying(sent, words::done(deed)),
            |v| &mut v.agent_standing,
            self.sheet,
            |_, _| {},
            cx,
        );
    }

    pub(crate) fn is_setting(&self, account: u64, deed: Deed) -> bool {
        self.agent_standing.busy() & (self.standing_sent == Some((account, deed)))
    }

    fn send(
        &mut self,
        sent: impl Future<Output = Sent> + 'static,
        form: impl Fn(&mut Settings) -> &mut Form + Clone + 'static,
        from: Option<Sheet>,
        then: impl FnOnce(&mut Settings, &[u8]) + 'static,
        cx: &mut Context<Self>,
    ) {
        if form(self).busy() {
            return;
        }
        let of = form.clone();
        let sending = cx.hear(sent, move |view: &mut Self, (ended, landed), cx| {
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
}
