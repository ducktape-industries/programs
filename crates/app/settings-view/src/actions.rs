//! What the reader's presses do: reads again, each form's submit, and the ways to the sections that
//! other programs show. A refusal lands on the form it came from.
use identity_role::act;
use identity_role::link::{APPROVALS, INVITES};
use view::host::Ended;
use view::prelude::*;

use crate::state::{Form, Problem, Section};
use crate::{Settings, queries, words};

/// An op sent, and what to say once it landed.
type Sent = (Ended, SharedString);

async fn saying(sent: impl Future<Output = Ended>, landed: impl Into<SharedString>) -> Sent {
    (sent.await, landed.into())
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
        if self.session.account != session.account {
            self.clear_photo();
        }
        self.session = session;
        self.lead_on(cx);
        self.watch_editor(cx);
        let followed = same_reader && !self.account.rests();
        if followed {
            return cx.notify();
        }
        self.read_account(cx);
        self.read_governed(cx);
    }

    // For another account: what is open, typed, sent and refused was the last one's.
    fn begin_again(&mut self) {
        *self = Self {
            session: std::mem::take(&mut self.session),
            whose: std::mem::take(&mut self.whose),
            section: self.section,
            editor: self.editor,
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
        self.leads_on = None;
        self.close_key_sheet(cx);
    }

    pub(crate) fn route_to(&mut self, route: &str, cx: &mut Context<Self>) {
        self.leads_on = None;
        let agent = programs_contract::link::photo_of(route);
        if self.editor != agent {
            self.clear_photo();
            self.editor = agent;
            self.target = Reread::default();
        }
        if agent.is_some() {
            self.select_section(Section::Account, cx);
            self.watch_editor(cx);
            return cx.notify();
        }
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
            Section::Agents => Some((&self.runs_agents, &[agents_trait::link::AGENTS])),
            Section::Account | Section::Notifications => None,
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
        self.close_key_sheet(cx);
    }

    pub(crate) fn puts_nowhere_away(&mut self, cx: &mut Context<Self>) {
        self.nowhere = None;
        cx.notify();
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
            move |view, _| {
                view.renames.remove(&number);
            },
            cx,
        );
    }

    pub(crate) fn cancel_rename(&mut self, number: u64, cx: &mut Context<Self>) {
        (self.renames).retain(|agent, form| *agent != number || form.busy());
        cx.notify();
    }

    fn name_of(&self, number: u64) -> Option<String> {
        let own = match self.account.ready() {
            Some(Some(queries::Seat::Account(account))) => {
                (account.number == number).then_some(&account.name)
            }
            _ => None,
        };
        own.cloned()
    }

    fn send(
        &mut self,
        sent: impl Future<Output = Sent> + 'static,
        form: impl Fn(&mut Settings) -> &mut Form + Clone + 'static,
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
            }
            cx.notify();
        });
        form(self).sends(sending);
        cx.notify();
    }
}
