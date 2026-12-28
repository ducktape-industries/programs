//! Who can edit the open repository, its settings and the open change, as the ownership program
//! says (through `policy_view::item`), and what the reader may do by it. An item with no record
//! keeps the rule it had before policies; settings with none follow the repository's.
use std::cell::Ref;

use ownership_contract::{Party, Writers};
use policy_view::{Held, Item, Label, Standing};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use crate::Forge;

const REPO: &str = "forge-repo-policy";
const CHANGE: &str = "forge-change-policy";
const SETTINGS: &str = "forge-settings-policy";
const SETTINGS_WHO: &str = "Who can change settings";

impl Forge {
    pub(crate) fn reader(&self) -> Option<Party> {
        self.my_account().map(Party::Account)
    }

    fn repo_item(&self) -> Option<Item> {
        let name = self.nav.repo.clone()?;
        Some(Item {
            program: self.program().to_owned(),
            key: forge_contract::owned_repo_key(&name),
            label: Label::Name(name),
        })
    }

    fn settings_item(&self) -> Option<Item> {
        let name = self.nav.repo.clone()?;
        Some(Item {
            program: self.program().to_owned(),
            key: forge_contract::owned_settings_key(&name),
            label: Label::Name(format!("{name}'s settings")),
        })
    }

    fn change_item(&self) -> Option<Item> {
        let (repo, n) = (self.nav.repo.clone()?, self.nav.change?);
        Some(Item {
            program: self.program().to_owned(),
            key: forge_contract::owned_change_key(&repo, n),
            label: Label::Name(format!("change #{n}")),
        })
    }

    pub(crate) fn hold_policies(&mut self, cx: &mut Context<Self>) {
        let reader = self.reader();
        match self.repo_item() {
            Some(repo) => self.repo_policy.hold(repo, reader.clone(), cx),
            None => self.repo_policy.let_go(cx),
        }
        match self.settings_item() {
            Some(settings) => self.settings_policy.hold(settings, reader.clone(), cx),
            None => self.settings_policy.let_go(cx),
        }
        match self.change_item() {
            Some(change) => self.change_policy.hold(change, reader, cx),
            None => self.change_policy.let_go(cx),
        }
    }

    fn by_policy(&self, read: Option<bool>, before: bool) -> bool {
        match read {
            Some(admits) => self.may_write() && admits,
            None => before,
        }
    }

    /// Whether the open repository's writers hold the reader: its policy by ownership's own
    /// answer, which knows who is in a group it lists, and access's list while one stands beside it.
    pub(crate) fn is_let_write(&self) -> bool {
        let writing = (self.nav.repo.as_ref()).and_then(|repo| self.writers.get(repo)?.ready());
        let (Some(me), Some(writing)) = (self.reader(), writing) else {
            return false;
        };
        let lists = |write: &Writers| match write {
            Writers::Anyone => true,
            Writers::Owner => false,
            Writers::Listed(parties) => parties.contains(&me),
        };
        let judged = self
            .repo_item()
            .and_then(|repo| self.repo_policy.admits(&repo));
        match judged {
            Some(admits) => admits && writing.access.as_ref().is_none_or(lists),
            None => lists(&writing.write),
        }
    }

    pub(crate) fn may_change_repo(&self) -> bool {
        let read = self
            .repo_item()
            .and_then(|repo| self.repo_policy.admits(&repo));
        let policy_admits = read.unwrap_or(true);
        self.writes_repo() && policy_admits
    }

    pub(crate) fn is_left_to_writers(&self) -> bool {
        let policy = self.repo_item();
        let is_judged = policy.is_some_and(|repo| self.repo_policy.standing(&repo).is_some());
        let is_read = is_judged & self.writers().is_some();
        is_read & self.may_write() & !self.may_change_repo()
    }

    pub(crate) fn may_configure(&self) -> bool {
        let settings = self.settings_item();
        let settings = (settings.as_ref()).and_then(|item| self.settings_policy.standing(item));
        let recorded = settings.as_ref().map(|standing| standing.record.is_some());
        let read = match recorded {
            Some(true) => settings.and_then(|standing| standing.admits),
            Some(false) => self
                .repo_item()
                .and_then(|repo| self.repo_policy.admits(&repo)),
            None => None,
        };
        self.by_policy(read, self.owns_repo())
    }

    pub(crate) fn recorded_policy(&self) -> Option<Ref<'_, Standing>> {
        let settings = self.settings_item()?;
        let repo = self.repo_item()?;
        let recorded = |standing: &Ref<'_, Standing>| standing.record.is_some();
        let settings = self.settings_policy.standing(&settings).filter(recorded);
        settings.or_else(|| self.repo_policy.standing(&repo).filter(recorded))
    }

    pub(crate) fn may_edit_change(&self) -> bool {
        let read = self
            .change_item()
            .and_then(|change| self.change_policy.admits(&change));
        self.by_policy(read, self.authored())
    }

    pub(crate) fn repo_owner_on_record(&self) -> Option<Party> {
        let repo = self.repo_item()?;
        let standing = self.repo_policy.standing(&repo)?;
        standing.admits?;
        standing.record.as_ref().map(|record| record.owner.clone())
    }

    pub(crate) fn may_grant(&self) -> bool {
        let repo = self.repo_item();
        match repo.filter(|_| self.repo_owner_on_record().is_some()) {
            Some(repo) => self.may_write() && self.repo_policy.owns(&repo),
            None => self.owns_repo(),
        }
    }

    pub(crate) fn may_close_change(&self) -> bool {
        (self.may_write() && self.authored()) || self.may_change_repo()
    }

    fn authored(&self) -> bool {
        let me = self.me_principal();
        self.change()
            .is_some_and(|(change, ..)| me.as_ref() == Some(&change.author))
    }

    pub(crate) fn policy_sheet_open(&self) -> bool {
        self.policies().iter().any(|held| held.sheet_is_open())
    }

    fn policies(&self) -> [&Held; 3] {
        [
            &self.change_policy,
            &self.repo_policy,
            &self.settings_policy,
        ]
    }

    pub(crate) fn close_policy_sheet(&mut self, cx: &mut Context<Self>) {
        for held in self.policies() {
            held.close_sheet(cx);
        }
    }
}

pub(crate) fn repo_row(forge: &Forge, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
    forge.repo_policy.row(REPO, ladder, theme)
}

pub(crate) fn settings_row(forge: &Forge, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
    let settings = forge.settings_policy.standing(&forge.settings_item()?)?;
    settings.record.as_ref()?;
    let policy = &forge.settings_policy;
    policy.row_titled(SETTINGS, SETTINGS_WHO, ladder, theme)
}

pub(crate) fn change_row(forge: &Forge, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
    forge.change_policy.row(CHANGE, ladder, theme)
}

pub(crate) fn sheet(forge: &Forge, ladder: &Ladder, theme: &Theme) -> Option<AnyElement> {
    let ids = [CHANGE, REPO, SETTINGS];
    let chain = &forge.session.chain_id;
    (forge.policies().into_iter().zip(ids))
        .find_map(|(held, id)| held.sheet(id, chain, ladder, theme))
}
