//! The state Settings keeps: what it read, and each form as typed.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use view::prelude::*;
use view::{Menu, MenuRow, Task, Words};

use crate::photo::Photo;
use crate::queries::Seat;

#[derive(Default, Serialize, Deserialize)]
pub struct Settings {
    pub(crate) session: Session,
    #[serde(default)]
    pub(crate) whose: view::Whose,
    pub(crate) section: Section,
    pub(crate) account: Reread<Option<Seat>>,
    #[serde(skip)]
    pub(crate) answers: design::Answers,
    #[serde(skip)]
    pub(crate) results: design::Results,
    pub(crate) create_account: Form,
    #[serde(rename = "rename_agent")]
    pub(crate) renames: BTreeMap<u64, Form>,
    #[serde(default)]
    pub(crate) remove_key: BTreeMap<Vec<u8>, Form>,
    #[serde(default)]
    pub(crate) key_sheet: Option<Vec<u8>>,
    pub(crate) change_photo: Form,
    pub(crate) remove_photo: Form,
    pub(crate) photo_of: Option<u64>,
    #[serde(default)]
    pub(crate) editor: Option<u64>,
    #[serde(skip)]
    pub(crate) target: Reread<Option<identity_role::Account>>,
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
        let has_account = match self.account.ready() {
            Some(seat) => matches!(seat, Some(Seat::Account(_))),
            None => self.session.account.is_some(),
        };
        match section {
            Section::Account => true,
            Section::Approvals => match self.account.ready() {
                Some(_) => self.person().is_some(),
                None => has_account,
            },
            Section::Agents | Section::Invites => false,
            Section::Notifications | Section::Policies => has_account,
        }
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

    pub(crate) fn editable_agent(&self) -> Option<&identity_role::Account> {
        let account = self.target.ready()?.as_ref()?;
        let identity_role::Kind::Program {
            manager,
            category: identity_role::Category::Agent,
            ..
        } = account.kind()
        else {
            return None;
        };
        let managed = self.session.account == Some(manager) && !account.revoked();
        let named = self.editor == Some(account.number) && self.target.refused().is_none();
        (named && managed).then_some(account)
    }

    pub(crate) fn shows_card_of(&self, number: u64) -> bool {
        match self.editor {
            Some(_) => self
                .editable_agent()
                .is_some_and(|agent| agent.number == number),
            None => self.session.account == Some(number) && self.shown() == Section::Account,
        }
    }

    pub(crate) fn shown(&self) -> Section {
        match self.sections().contains(&self.section) {
            true => self.section,
            false => Section::Account,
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

pub(crate) const PLACES: &[view::Place] = &[Section::Notifications.place("icons/bell.svg")];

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
            Self::Agents => crate::sentences::agents,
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
    NotAPicture,
    Refused(String),
}
