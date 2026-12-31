//! The state Settings keeps: what it read, and each form as typed.
use identity_role::{Ownership, Party};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use view::prelude::*;
use view::{Menu, MenuRow, Task, Words};

use crate::photo::Photo;
use crate::queries::{Agent, Deed, Seat};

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
    pub(crate) standing_sent: Option<(u64, Deed)>,
    #[serde(default)]
    pub(crate) agent: AgentPick,
    pub(crate) answering: BTreeMap<u64, Answering>,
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
    /// Who fills the ownership role, whose screen shows policies.
    #[serde(skip)]
    pub(crate) shares: view::Seat,
    /// Who fills the identity role, whose screen shows approvals and invites.
    #[serde(skip)]
    pub(crate) knows: view::Seat,
    /// A section another program shows, which a way asked for here, until its screen is known.
    #[serde(skip)]
    pub(crate) leads_on: Option<Section>,
    #[serde(skip)]
    pub(crate) keeps_talk: view::Seat,
    #[serde(skip)]
    pub(crate) tells: view::Seat,
    #[serde(skip)]
    pub(crate) governed: crate::trust::Governed,
    /// The route of a link that names no section, until the reader goes on.
    #[serde(skip)]
    pub(crate) nowhere: Option<String>,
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
    /// The sections shown here, of those the reader has.
    pub(crate) fn sections(&self) -> Vec<Section> {
        let all = Section::ALL.into_iter();
        let here = all.filter(|section| self.screen_of(*section).is_none());
        here.filter(|section| self.has(*section)).collect()
    }

    /// The sections that screens of other programs show, of those the reader has, each with its way.
    pub(crate) fn ways(&self) -> Vec<(Section, String)> {
        let theirs = Section::ALL
            .into_iter()
            .filter(|section| self.has(*section));
        let ways = theirs.map(|section| Some((section, self.way_to(section)?)));
        ways.flatten().collect()
    }

    fn has(&self, section: Section) -> bool {
        let (has_account, has_a_key) = match self.account.ready() {
            Some(seat) => (matches!(seat, Some(Seat::Account(_))), seat.is_some()),
            None => (self.session.account.is_some(), true),
        };
        match section {
            Section::Account => true,
            Section::Approvals => match self.account.ready() {
                Some(_) => self.person().is_some(),
                None => has_account,
            },
            Section::Invites => has_a_key,
            Section::Notifications | Section::Agents | Section::Policies => has_account,
        }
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

    pub(crate) fn whom<'a>(&'a self, agent: &'a Agent) -> &'a Ownership {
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
    #[serde(skip)]
    pub(crate) lookup: Lookup,
}

#[derive(Default)]
pub(crate) enum Lookup {
    #[default]
    Idle,
    Composing,
    Finding {
        typed: String,
        _read: Task<()>,
    },
    Found {
        typed: String,
        found: crate::queries::Found,
    },
}

impl Lookup {
    pub(crate) fn pending(&self) -> bool {
        matches!(self, Self::Finding { .. } | Self::Composing)
    }

    pub(crate) fn names(&self, name: &str) -> bool {
        match self {
            Self::Finding { typed, .. } | Self::Found { typed, .. } => typed == name,
            Self::Idle | Self::Composing => false,
        }
    }
}

/// What was pressed last of whom an agent answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    Answers(Ownership),
    Adds,
    Removes(Party),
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

    pub(crate) fn removes(&self, party: &Party) -> bool {
        matches!(self.out(), Some(Asked::Removes(removed)) if removed == party)
    }

    /// Whom the agent answers, as its person left it: the choice on its way, else what was `read`.
    pub(crate) fn chosen<'a>(&'a self, read: &'a Ownership) -> &'a Ownership {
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

    pub(crate) fn shown(ownership: &Ownership, listing: bool) -> Self {
        match (ownership, listing) {
            (Ownership::Listed(_), _) | (_, true) => Self::Specific,
            (Ownership::Owner, false) => Self::Manager,
            (Ownership::Anyone, false) => Self::Anyone,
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
    /// No pane: the screen of whichever program fills the ownership role
    Policies,
    /// No pane: the screen of whichever program fills the identity role
    Invites,
    // last: a view that is open through an update reads its section back by its place here
    /// No pane: the screen of whichever program fills the identity role
    Approvals,
}

pub(crate) const PLACES: &[view::Place] = &[
    Section::Notifications.place("icons/bell.svg"),
    Section::Agents.place("icons/bot.svg"),
];

pub(crate) const MENUS: &[MenuRow] = &[
    Section::Account.row(
        "icons/key-round.svg",
        crate::sentences::profile_and_keys,
        crate::sentences::your_picture_name_and_keys,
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
