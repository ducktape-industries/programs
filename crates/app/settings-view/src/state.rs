//! The state Settings keeps: what it read, and each form as typed.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use view::prelude::*;

use crate::photo::Photo;
use crate::queries::Seat;

pub(crate) const TTL: [u64; 3] = [1, 7, 30];

#[derive(Default, Serialize, Deserialize)]
pub struct Settings {
    #[serde(skip)]
    pub(crate) rem: f32,
    pub(crate) session: Session,
    pub(crate) section: Section,
    pub(crate) sheet: Option<Sheet>,
    pub(crate) account: Reread<Option<Seat>>,
    pub(crate) invite: Loadable<Invite>,
    pub(crate) ttl: usize,
    pub(crate) copied: Loadable<()>,
    pub(crate) create_account: Form,
    pub(crate) create_agent: Form,
    pub(crate) agent_key: Form,
    #[serde(default)]
    pub(crate) key_for: Option<(u64, bool)>,
    pub(crate) rename_agent: BTreeMap<u64, Form>,
    #[serde(default)]
    pub(crate) remove_key: BTreeMap<Vec<u8>, Form>,
    #[serde(default)]
    pub(crate) key_sheet: Option<Vec<u8>>,
    pub(crate) agent_standing: Form,
    #[serde(default)]
    pub(crate) agent: AgentPick,
    pub(crate) answering: BTreeMap<u64, Answering>,
    pub(crate) holdings: Reread<policy_view::Holdings>,
    pub(crate) policy_sheet: Option<PolicySheet>,
    pub(crate) policy_form: PolicyForm,
    pub(crate) policy_items: Reread<policy_view::Items>,
    pub(crate) policy_write: Form,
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
    pub(crate) shows_add_device: bool,
    #[serde(skip)]
    pub(crate) harness: view::Running,
    #[serde(skip)]
    pub(crate) device: DeviceInviting,
    #[serde(skip)]
    pub(crate) governed: crate::trust::Governed,
}

/// Invites' device invites: the one just made; a page of the invites this account made that still
/// stand on identity, each withdrawn by its key; the one write out, the sentence that refused one,
/// and the copy.
#[derive(Default)]
pub(crate) struct DeviceInviting {
    pub(crate) made: Option<MadeInvite>,
    pub(crate) standing: Loadable<identity_contract::PageResponse<Vec<u8>>>,
    pub(crate) out: Option<InviteWrite>,
    pub(crate) problem: Option<String>,
    pub(crate) copied: Loadable<()>,
}

pub(crate) enum InviteWrite {
    Making,
    Withdrawing(Vec<u8>),
}

impl DeviceInviting {
    pub(crate) fn withdraws(&self, key: &[u8]) -> bool {
        matches!(&self.out, Some(InviteWrite::Withdrawing(out)) if out == key)
    }
}

/// The invite just made: its code where its text is a link, and whether identity still keeps it,
/// which `_stands` hears.
pub(crate) struct MadeInvite {
    pub(crate) invite: DeviceInvite,
    pub(crate) code: Option<design::Qr>,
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
        let has_account = matches!(self.account.ready(), Some(Some(Seat::Account(_))));
        [
            Section::Account,
            Section::Agents,
            Section::Policies,
            Section::Invites,
        ]
        .into_iter()
        .filter(|section| has_account || !matches!(section, Section::Agents | Section::Policies))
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
            .chain(self.rename_agent.values())
            .chain(self.remove_key.values())
            .any(|form| form.busy)
            || self.answering.values().any(Answering::busy)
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

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Answering {
    pub(crate) listing: bool,
    pub(crate) pick: Form,
    pub(crate) form: Form,
}

impl Answering {
    pub(crate) fn busy(&self) -> bool {
        self.pick.busy || self.form.busy
    }

    pub(crate) fn stopped(&self) -> &Form {
        match self.pick.problem {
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
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Manager => "Only me",
            Self::Specific => "Specific people",
            Self::Anyone => "Anyone",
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
    Agents,
    Policies,
    Invites,
}

impl Section {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Account => "Account",
            Self::Agents => "My agents",
            Self::Policies => "Policies",
            Self::Invites => "Invites",
        }
    }
    pub(crate) fn of_slug(slug: &str) -> Option<Self> {
        [Self::Account, Self::Agents, Self::Policies, Self::Invites]
            .into_iter()
            .find(|section| section.slug() == slug)
    }
    pub(crate) fn slug(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Agents => "agents",
            Self::Policies => "policies",
            Self::Invites => "invites",
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Form {
    pub(crate) text: TextField,
    #[serde(skip)]
    pub(crate) busy: bool,
    pub(crate) problem: Option<Problem>,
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

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct PolicyForm {
    pub(crate) name: Form,
    pub(crate) grant: Choice,
    #[serde(with = "view::borsh_bytes")]
    pub(crate) listed: Vec<ownership_contract::Party>,
    pub(crate) person: Form,
}

#[cfg(test)]
mod tests {
    use super::Form;

    #[test]
    fn a_form_handed_over_mid_write_is_not_busy_after_the_restore() {
        let form = Form {
            busy: true,
            ..Form::default()
        };
        let restored: Form = serde_json::from_slice(&serde_json::to_vec(&form).unwrap()).unwrap();
        assert!(!restored.busy);
    }
}
