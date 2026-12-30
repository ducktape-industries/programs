//! The state Settings keeps: what it read, and each form as typed.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use view::prelude::*;
use view::{Menu, MenuRow, Paged, Task, Words};

use crate::photo::Photo;
use crate::policies::OpenSheet;
use crate::queries::{Agent, Seat};
use crate::words;

pub(crate) const COPY_DEVICE_INVITE: &str = "settings/device-invite/copy";

#[derive(Default, Serialize, Deserialize)]
pub struct Settings {
    pub(crate) session: Session,
    #[serde(default)]
    pub(crate) whose: view::Whose,
    pub(crate) section: Section,
    pub(crate) sheet: Option<Sheet>,
    pub(crate) account: Reread<Option<Seat>>,
    #[serde(skip)]
    pub(crate) answers: design::Answers,
    #[serde(skip)]
    pub(crate) results: design::Results,
    pub(crate) create_account: Form,
    pub(crate) create_agent: Form,
    pub(crate) agent_key: Form,
    #[serde(default)]
    pub(crate) key_for: Option<(u64, bool)>,
    #[serde(rename = "rename_agent")]
    pub(crate) renames: BTreeMap<u64, Form>,
    #[serde(default)]
    pub(crate) remove_key: BTreeMap<Vec<u8>, Form>,
    #[serde(default)]
    pub(crate) key_sheet: Option<Vec<u8>>,
    pub(crate) agent_standing: Form,
    #[serde(skip)]
    pub(crate) standing_sent: Option<identity_contract::Op>,
    #[serde(default)]
    pub(crate) agent: AgentPick,
    pub(crate) answering: BTreeMap<u64, Answering>,
    pub(crate) holdings: Reread<policy_view::Holdings>,
    #[serde(default)]
    pub(crate) policy: Option<Entity<OpenSheet>>,
    pub(crate) change_photo: Form,
    pub(crate) remove_photo: Form,
    pub(crate) photo_of: Option<u64>,
    #[serde(skip)]
    pub(crate) photo: Option<Photo>,
    #[serde(skip)]
    pub(crate) accounts: view::accounts::Accounts,
    #[serde(skip)]
    pub(crate) reads_files: bool,
    #[serde(skip)]
    pub(crate) shows_add_device: Option<bool>,
    #[serde(skip)]
    pub(crate) runs_agents: view::Seat,
    #[serde(skip)]
    pub(crate) device: DeviceInviting,
    #[serde(skip)]
    pub(crate) meeting: meeting_view::Meeting,
    #[serde(skip)]
    pub(crate) governed: crate::trust::Governed,
    #[serde(skip)]
    pub(crate) acting: crate::approvals::Acting,
    #[serde(skip)]
    pub(crate) guarding: crate::guarding::Guarding,
    #[serde(skip)]
    pub(crate) rings: crate::rings::Rings,
    /// The route of a link that names no section, until the reader goes on.
    #[serde(skip)]
    pub(crate) nowhere: Option<String>,
}

impl meeting_view::Meets for Settings {
    fn meeting(&mut self) -> &mut meeting_view::Meeting {
        &mut self.meeting
    }

    fn results(&mut self) -> &mut design::Results {
        &mut self.results
    }

    fn reader(&self) -> Option<u64> {
        self.session.account
    }
}

/// Invites' device invites: the one just made; the invites this account made that still stand on
/// identity, read while Invites is open, each withdrawn by its key; the one write out, the one
/// withdrawn last, which the read before it still names, what refused one, and the copy.
#[derive(Default)]
pub(crate) struct DeviceInviting {
    pub(crate) made: Option<MadeInvite>,
    pub(crate) standing: Option<Paged<Vec<u8>, Settings>>,
    pub(crate) makes_none: bool,
    pub(crate) _asks: Option<Task<()>>,
    pub(crate) out: Option<InviteWrite>,
    pub(crate) withdrawn: Option<Vec<u8>>,
    pub(crate) problem: Option<InviteRefused>,
    pub(crate) uncopied: Option<String>,
    pub(crate) answers: design::Answers,
}

/// What an invite's write was refused for: the making of one, or the withdrawal of the one whose
/// key it names.
pub(crate) struct InviteRefused {
    pub(crate) withdraws: Option<Vec<u8>>,
    pub(crate) said: String,
}

/// Where on Invites a device invite stands: the one just made, or those made before.
#[derive(PartialEq)]
pub(crate) enum InvitePart {
    Made,
    Unused,
}

/// An invite's write on its way: one being made, or the withdrawal of the one whose key it names.
pub(crate) struct InviteWrite {
    pub(crate) withdraws: Option<Vec<u8>>,
    pub(crate) _sending: Task<()>,
}

impl DeviceInviting {
    pub(crate) fn makes(&self) -> bool {
        (self.out.as_ref()).is_some_and(|out| out.withdraws.is_none())
    }

    pub(crate) fn withdraws(&self, key: &[u8]) -> bool {
        (self.out.as_ref()).is_some_and(|out| out.withdraws.as_deref() == Some(key))
    }

    pub(crate) fn has_made(&self, key: &[u8]) -> bool {
        (self.made.as_ref()).is_some_and(|made| made.invite.key == key)
    }

    pub(crate) fn lists(&self, key: &[u8]) -> bool {
        let is_gone = self.withdrawn.as_deref() == Some(key);
        !(is_gone | self.has_made(key))
    }

    /// The refusal of a write pressed in `part`.
    pub(crate) fn refused(&self, part: InvitePart) -> Option<&str> {
        let refused = self.problem.as_ref()?;
        let pressed_in = match &refused.withdraws {
            Some(key) if !self.has_made(key) => InvitePart::Unused,
            _ => InvitePart::Made,
        };
        (pressed_in == part).then_some(refused.said.as_str())
    }
}

/// The invite just made: its code where its text is a link, whether it brings in only a device on a
/// network of its own with a computer of this one, which it then names, and whether identity still
/// keeps it, which `_stands` hears.
pub(crate) struct MadeInvite {
    pub(crate) invite: DeviceInvite,
    pub(crate) code: Option<design::Qr>,
    pub(crate) nearby: bool,
    pub(crate) used: bool,
    pub(crate) _stands: Standing,
}

/// The agent the desk's Agents pane shows: the first, one by number, or the form that connects one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum AgentPick {
    #[default]
    First,
    Agent(u64),
    Connect,
}

impl Settings {
    pub(crate) fn sections(&self) -> Vec<Section> {
        let (has_account, has_a_key) = match self.account.ready() {
            Some(seat) => (matches!(seat, Some(Seat::Account(_))), seat.is_some()),
            None => (self.session.account.is_some(), true),
        };
        let is_a_person = match self.account.ready() {
            Some(_) => self.person().is_some(),
            None => has_account,
        };
        Section::ALL
            .into_iter()
            .filter(|section| match section {
                Section::Account => true,
                Section::Approvals => is_a_person,
                Section::Invites => has_a_key,
                Section::Notifications | Section::Agents | Section::Policies => has_account,
            })
            .collect()
    }

    pub(crate) fn writing(&self) -> bool {
        let forms = [
            &self.create_account,
            &self.create_agent,
            &self.agent_key,
            &self.agent_standing,
        ];
        forms
            .into_iter()
            .chain(self.renames.values())
            .chain(self.remove_key.values())
            .any(Form::busy)
            || self.answering.values().any(Answering::busy)
    }

    pub(crate) fn whom<'a>(&'a self, agent: &'a Agent) -> &'a identity_contract::Ownership {
        let answering = self.answering.get(&agent.number);
        answering.map_or(&agent.ownership, |it| it.chosen(&agent.ownership))
    }

    pub(crate) fn choice(&self, agent: &Agent) -> Choice {
        let answering = self.answering.get(&agent.number);
        Choice::shown(self.whom(agent), answering.is_some_and(|it| it.listing))
    }

    pub(crate) fn photo_shown(&self) -> Option<&Photo> {
        let number = self.photo_of?;
        self.photo.as_ref().filter(|_| self.shows_card_of(number))
    }

    pub(crate) fn name_shown(&self) -> Option<(u64, &Form)> {
        let number = self.session.account?;
        let form = self.renames.get(&number)?;
        self.shows_card_of(number).then_some((number, form))
    }

    fn shows_card_of(&self, number: u64) -> bool {
        let stands_in = match self.session.account == Some(number) {
            true => Section::Account,
            false => Section::Agents,
        };
        self.shown() == stands_in
    }

    pub(crate) fn shown(&self) -> Section {
        match self.sections().contains(&self.section) {
            true => self.section,
            false => Section::Account,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Sheet {
    Actions(u64),
    Rename(u64),
    Answers(u64),
    CreateAgent,
    AddKey,
}

impl Sheet {
    pub(crate) fn after_landing(self) -> Option<Sheet> {
        match self {
            Self::Rename(number) => Some(Self::Actions(number)),
            Self::CreateAgent | Self::AddKey => None,
            Self::Actions(_) | Self::Answers(_) => Some(self),
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Answering {
    pub(crate) listing: bool,
    pub(crate) pick: Form,
    pub(crate) form: Form,
    #[serde(skip)]
    pub(crate) asked: Option<Asked>,
}

/// What was pressed last of whom an agent answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    Answers(identity_contract::Ownership),
    Adds,
    Removes(identity_contract::Party),
}

impl Answering {
    pub(crate) fn busy(&self) -> bool {
        self.pick.busy() || self.form.busy()
    }

    /// The press whose write is out: it alone turns.
    fn out(&self) -> Option<&Asked> {
        self.asked.as_ref().filter(|_| self.busy())
    }

    pub(crate) fn chooses(&self) -> bool {
        matches!(self.out(), Some(Asked::Answers(_)))
    }

    pub(crate) fn adds(&self) -> bool {
        self.out() == Some(&Asked::Adds)
    }

    pub(crate) fn removes(&self, party: &identity_contract::Party) -> bool {
        matches!(self.out(), Some(Asked::Removes(removed)) if removed == party)
    }

    /// Whom the agent answers, as its person left it: the choice on its way, else what was `read`.
    pub(crate) fn chosen<'a>(
        &'a self,
        read: &'a identity_contract::Ownership,
    ) -> &'a identity_contract::Ownership {
        match self.out() {
            Some(Asked::Answers(chosen)) => chosen,
            _ => read,
        }
    }

    pub(crate) fn stopped(&self) -> &Form {
        match self.pick.problem() {
            Some(_) => &self.pick,
            None => &self.form,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Choice {
    #[default]
    Manager,
    Specific,
    Anyone,
}

impl Choice {
    pub(crate) const ALL: [Choice; 3] = [Self::Manager, Self::Specific, Self::Anyone];

    pub(crate) fn shown(ownership: &identity_contract::Ownership, listing: bool) -> Self {
        match (ownership, listing) {
            (identity_contract::Ownership::Listed(_), _) | (_, true) => Self::Specific,
            (identity_contract::Ownership::Owner, false) => Self::Manager,
            (identity_contract::Ownership::Anyone, false) => Self::Anyone,
        }
    }

    pub(crate) fn granted(write: &ownership_contract::Writers) -> Self {
        match write {
            ownership_contract::Writers::Anyone => Self::Anyone,
            ownership_contract::Writers::Owner => Self::Manager,
            ownership_contract::Writers::Listed(_) => Self::Specific,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Manager => say!(only_me),
            Self::Specific => say!(specific_people),
            Self::Anyone => say!(anyone),
        }
    }
    pub(crate) fn slug(self) -> &'static str {
        match self {
            Self::Manager => "manager",
            Self::Specific => "specific",
            Self::Anyone => "anyone",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Section {
    #[default]
    Account,
    Notifications,
    Agents,
    Policies,
    Invites,
    // last: a view that is open through an update reads its section back by its place here
    Approvals,
}

pub(crate) const PLACES: &[view::Place] = &[
    Section::Approvals.place("icons/circle-check.svg"),
    Section::Notifications.place("icons/bell.svg"),
    Section::Agents.place("icons/bot.svg"),
    Section::Policies.place("icons/shield.svg"),
    Section::Invites.place("icons/user-plus.svg"),
];

/// Inviting someone comes first, where identity's description sends people to look for it.
pub(crate) const MENUS: &[MenuRow] = &[
    Section::Invites.row(
        "icons/user-plus.svg",
        words::INVITE_SOMEONE,
        crate::sentences::link_or_qr_code_that_lets,
    ),
    Section::Account.row(
        "icons/key-round.svg",
        crate::sentences::profile_and_keys,
        crate::sentences::your_picture_name_and_keys,
    ),
    Section::Approvals.row(
        "icons/circle-check.svg",
        Section::Approvals.words(),
        crate::sentences::what_is_done_without_asking,
    ),
    Section::Notifications.row(
        "icons/bell.svg",
        Section::Notifications.words(),
        crate::sentences::what_rings_your_phone_and_raises,
    ),
    Section::Agents.row(
        "icons/circle-user.svg",
        Section::Agents.words(),
        crate::sentences::agents_your_account_manages,
    ),
    Section::Policies.row(
        "icons/lock.svg",
        Section::Policies.words(),
        crate::sentences::who_may_write_what_you,
    ),
];

impl Section {
    pub(crate) const ALL: [Self; 6] = [
        Self::Account,
        Self::Approvals,
        Self::Notifications,
        Self::Agents,
        Self::Policies,
        Self::Invites,
    ];

    const fn place(self, icon: &'static str) -> view::Place {
        view::Place {
            route: self.slug(),
            icon,
            name: self.words().english(),
        }
    }
    const fn row(self, icon: &'static str, name: Words, about: Words) -> MenuRow {
        MenuRow {
            menu: Menu::Account,
            route: self.slug(),
            icon,
            name: name.english(),
            about: about.english(),
        }
    }
    const fn words(self) -> Words {
        match self {
            Self::Account => crate::sentences::account,
            Self::Approvals => crate::sentences::approvals,
            Self::Notifications => crate::sentences::notifications,
            Self::Agents => crate::sentences::my_agents,
            Self::Policies => crate::sentences::policies,
            Self::Invites => crate::sentences::invites,
        }
    }
    pub(crate) fn label(self) -> &'static str {
        self.words().said()
    }
    pub(crate) fn of_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|section| section.slug() == slug)
    }
    pub(crate) const fn slug(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Approvals => "approvals",
            Self::Notifications => "notifications",
            Self::Agents => "agents",
            Self::Policies => "policies",
            Self::Invites => "invites",
        }
    }
}

/// What is typed for one write, the text it opened with, the write while it is out, and why the last
/// one stopped. A form let go of lets its write's answer go with it.
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Form {
    pub(crate) text: TextField,
    #[serde(default)]
    pub(crate) opened: String,
    #[serde(skip)]
    pub(crate) sending: Option<Task<()>>,
    problem: Option<Problem>,
    #[serde(default)]
    stopped_at: String,
}

impl Form {
    pub(crate) fn holding(text: String) -> Self {
        Self {
            text: TextField::new(text.clone()),
            opened: text,
            ..Self::default()
        }
    }

    pub(crate) fn busy(&self) -> bool {
        self.sending.is_some()
    }

    pub(crate) fn sends(&mut self, sending: Task<()>) {
        self.sending = Some(sending);
        self.problem = None;
    }

    pub(crate) fn stops(&mut self, problem: Problem) {
        self.problem = Some(problem);
        self.stopped_at = self.text.text();
    }

    pub(crate) fn drops_its_problem(&mut self) {
        self.problem = None;
    }

    /// Why the last write stopped, while the field still holds what it stopped at.
    pub(crate) fn problem(&self) -> Option<&Problem> {
        let problem = self.problem.as_ref();
        problem.filter(|_| self.text.text() == self.stopped_at)
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) enum Problem {
    Empty,
    NotAKeyRequest,
    NoSuchAccount,
    SeveralAccounts,
    NotAPicture,
    Refused(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum PolicySheet {
    Actions(u64),
    Edit(Option<u64>),
    Remove(u64),
    Move(u64),
    Default(#[serde(with = "view::borsh_bytes")] ownership_contract::Scope),
}

impl Default for PolicySheet {
    fn default() -> Self {
        Self::Edit(None)
    }
}
