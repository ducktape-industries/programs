//! The reads a view makes of chat: the roster and the links its users of other networks come over
//! into [`Names`], a channel's roots into one page. Each takes the asker (`|ask| host.query(ask)` in a view), so
//! this crate links no view runtime. Names, and what a resource is [`called`], are display text, not identity.
use crate::{
    Address, Kind, LinkId, MsgRow, Name, PageRequest, PageResponse, Principal, Profile, Resource,
    ask, is_foreign,
};
use ::program::Error;
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;

const FIRST_NUMBER_NOBODY_COUNTED: u64 = 1_000_000_000;

/// What a person calls a resource: its kind, and its id unless a clock or a device made it up.
pub fn called(resource: &Resource) -> String {
    let number = resource.id.parse::<u64>();
    let made_up = number.is_ok_and(|number| number >= FIRST_NUMBER_NOBODY_COUNTED);
    match made_up {
        true => resource.kind.clone(),
        false => format!("{} {}", resource.kind, resource.id),
    }
}

pub async fn roster<F, G>(
    accounts: impl Fn(identity_contract::ask::List) -> F,
    link: impl Fn(crosspond_contract::ask::Link) -> G,
) -> Result<Names, Error>
where
    F: Future<Output = Result<PageResponse<identity_contract::Account>, Error>>,
    G: Future<Output = Result<Option<crosspond_contract::Link>, Error>>,
{
    let mut rows = Vec::new();
    let mut after = None;
    loop {
        let page = accounts(identity_contract::ask::List {
            page: PageRequest {
                after,
                ..PageRequest::every()
            },
        })
        .await?;
        rows.extend(page.items);
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    named(rows, link).await
}

pub async fn named<G>(
    accounts: Vec<identity_contract::Account>,
    link: impl Fn(crosspond_contract::ask::Link) -> G,
) -> Result<Names, Error>
where
    G: Future<Output = Result<Option<crosspond_contract::Link>, Error>>,
{
    let names = Names::from_accounts(accounts);
    let mut links = BTreeMap::new();
    for held in names.links() {
        if let Some(row) = link(crosspond_contract::ask::Link { link: held }).await? {
            links.insert(held, row.name);
        }
    }
    Ok(names.with_links(&links))
}

pub async fn roots<F: Future<Output = Result<PageResponse<MsgRow>, Error>>>(
    ask: impl Fn(ask::Roots) -> F,
    at: Address,
    viewer: Vec<Principal>,
    mut below: Option<Vec<u8>>,
    want: usize,
    per_page: u64,
) -> Result<(Vec<MsgRow>, bool), Error> {
    let mut rows = Vec::new();
    loop {
        let page = ask(ask::Roots {
            at: at.clone(),
            viewer: viewer.clone(),
            page: PageRequest {
                after: below,
                limit: Some(per_page),
            },
        })
        .await?;
        rows.extend(page.items);
        below = page.next;
        if below.is_none() || rows.len() >= want {
            break;
        }
    }
    rows.sort_by_key(|row| row.seq);
    Ok((rows, below.is_some()))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Names {
    profiles: BTreeMap<u64, Profile>,
    revoked: BTreeSet<u64>,
    handles: BTreeMap<u64, String>,
    issued: BTreeMap<(LinkId, u64), u64>,
    networks: BTreeMap<u64, String>,
    logos: BTreeMap<LinkId, String>,
    heard: bool,
}

impl Names {
    pub const fn empty() -> Self {
        Self {
            profiles: BTreeMap::new(),
            revoked: BTreeSet::new(),
            handles: BTreeMap::new(),
            issued: BTreeMap::new(),
            networks: BTreeMap::new(),
            logos: BTreeMap::new(),
            heard: false,
        }
    }

    pub fn heard(&self) -> bool {
        self.heard
    }

    fn hold(&mut self, profile: Profile) {
        if let Kind::Foreign { link, account } = profile.kind {
            self.issued.insert((link, account), profile.number);
        }
        self.profiles.insert(profile.number, profile);
    }

    pub fn issued(&self, link: LinkId, account: u64) -> Option<u64> {
        self.issued.get(&(link, account)).copied()
    }

    pub fn afar(&self, number: u64) -> Option<(LinkId, u64)> {
        match self.profiles.get(&number)?.kind {
            Kind::Foreign { link, account } => Some((link, account)),
            _ => None,
        }
    }

    pub fn links(&self) -> BTreeSet<LinkId> {
        (self.profiles.values())
            .filter_map(|profile| match profile.kind {
                Kind::Foreign { link, .. } => Some(link),
                _ => None,
            })
            .collect()
    }

    pub fn with_links(mut self, links: &BTreeMap<LinkId, String>) -> Self {
        let mut sharing: BTreeMap<&str, usize> = BTreeMap::new();
        for name in links.values() {
            *sharing.entry(name.as_str()).or_default() += 1;
        }
        let network = |link: LinkId| match links.get(&link) {
            Some(name) if sharing[name.as_str()] > 1 => format!("{name}#{link}"),
            Some(name) => name.clone(),
            None => format!("link {link}"),
        };
        for profile in self.profiles.values() {
            if let Kind::Foreign { link, .. } = profile.kind {
                let home = network(link);
                let handle = format!("{home}/{}", profile.name);
                self.handles.insert(profile.number, handle);
                self.networks.insert(profile.number, home);
            }
        }
        self
    }

    pub fn with_logos(self, logos: BTreeMap<LinkId, String>) -> Self {
        Self { logos, ..self }
    }

    pub fn from_accounts(accounts: impl IntoIterator<Item = identity_contract::Account>) -> Self {
        let mut names = Self {
            heard: true,
            ..Self::empty()
        };
        for account in accounts {
            if !identity_contract::view::account_listed(&account) {
                names.revoked.insert(account.number);
            }
            names.hold(account.profile());
        }
        names
    }

    pub fn from_roster(roster: impl IntoIterator<Item = Profile>) -> Self {
        let mut names = Self {
            heard: true,
            ..Self::empty()
        };
        for profile in roster {
            let revoked = matches!(
                profile.kind,
                Kind::Program { standing, .. } if !identity_contract::view::standing_listed(standing)
            );
            if revoked {
                names.revoked.insert(profile.number);
            }
            names.hold(profile);
        }
        names
    }

    pub fn people(&self) -> impl Iterator<Item = u64> + '_ {
        self.profiles
            .keys()
            .copied()
            .filter(|number| !self.revoked.contains(number) && !is_foreign(*number))
    }

    pub fn listed(&self, principal: &Principal) -> bool {
        principal
            .account()
            .is_none_or(|number| !self.revoked.contains(&number))
    }

    pub fn foreigners(&self) -> impl Iterator<Item = u64> + '_ {
        self.profiles
            .keys()
            .copied()
            .filter(|number| is_foreign(*number))
    }

    pub fn pickable(&self, principal: &Principal) -> bool {
        principal.account().is_some() && self.listed(principal)
    }

    fn profile(&self, principal: &Principal) -> Option<&Profile> {
        self.profiles.get(&principal.account()?)
    }

    pub fn kind(&self, principal: &Principal) -> Option<&Kind> {
        self.profile(principal).map(|profile| &profile.kind)
    }

    pub fn name(&self, principal: &Principal) -> Option<&str> {
        let handle = self.handles.get(&principal.account()?);
        handle
            .map(String::as_str)
            .or_else(|| self.profile(principal).map(|profile| profile.name.as_str()))
    }

    pub fn network(&self, principal: &Principal) -> Option<&str> {
        self.networks.get(&principal.account()?).map(String::as_str)
    }

    pub fn logo(&self, principal: &Principal) -> Option<&str> {
        let (link, _) = self.afar(principal.account()?)?;
        self.logos.get(&link).map(String::as_str)
    }

    pub fn author(&self, principal: &Principal) -> String {
        self.member(principal)
    }

    pub fn member(&self, principal: &Principal) -> String {
        let name = match (self.name(principal), self.heard) {
            (Some(name), _) => name.to_owned(),
            (None, true) => unnamed(principal),
            (None, false) => not_heard_yet(principal),
        };
        match self.note(principal) {
            Some(note) => format!("{name} ({note})"),
            None => name,
        }
    }

    fn note(&self, principal: &Principal) -> Option<&'static str> {
        match self.kind(principal)? {
            Kind::User if !self.listed(principal) => Some("revoked"),
            kind => design::note(kind),
        }
    }

    pub fn mention(&self, principal: &Principal) -> String {
        match principal {
            Principal::Account(account) => self
                .name(principal)
                .filter(|name| !name.is_empty())
                .map_or_else(|| format!("@account-{account}"), |name| format!("@{name}")),
            Principal::Root => "@system".into(),
        }
    }

    pub fn program(&self, principal: &Principal) -> Option<&str> {
        match self.kind(principal)? {
            Kind::System(program) => Some(program),
            Kind::User | Kind::Program { .. } | Kind::Foreign { .. } => None,
        }
    }

    pub fn badge(&self, principal: &Principal) -> Option<String> {
        let kind = self.kind(principal)?;
        design::badge(kind, |manager| self.member(&Principal::Account(manager)))
    }
}

pub fn unnamed(principal: &Principal) -> String {
    match principal {
        Principal::Account(number) => format!("account {number}"),
        Principal::Root => "system".into(),
    }
}

fn not_heard_yet(principal: &Principal) -> String {
    match principal {
        Principal::Account(_) => String::new(),
        Principal::Root => unnamed(principal),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stored {
    kept: BTreeMap<String, String>,
    now: BTreeMap<String, String>,
}

impl Stored {
    pub fn of(names: Vec<(String, Name)>) -> Stored {
        let mut stored = Stored::default();
        for (name, other) in names {
            match other {
                Name::StoredAs(kept) => stored.kept.insert(name, kept),
                Name::Now(now) => stored.now.insert(name, now),
            };
        }
        stored
    }

    pub fn resource(&self, resource: &Resource) -> Resource {
        let program = self
            .kept
            .get(&resource.program)
            .unwrap_or(&resource.program);
        Resource::new(program, &resource.kind, &resource.id)
    }

    pub fn address(&self, at: &Address) -> Address {
        Address::at(self.resource(&at.resource), at.anchor.clone())
    }

    pub fn program<'a>(&'a self, program: &'a str) -> &'a str {
        self.kept.get(program).map_or(program, String::as_str)
    }

    pub fn current_program<'a>(&'a self, program: &'a str) -> &'a str {
        self.now.get(program).map_or(program, String::as_str)
    }
}

pub async fn stored<F: Future<Output = Result<PageResponse<(String, Name)>, Error>>>(
    ask: impl Fn(ask::Renamed) -> F,
) -> Result<Stored, Error> {
    let mut names = Vec::new();
    let mut after = None;
    loop {
        let page = ask(ask::Renamed {
            page: PageRequest {
                after,
                ..PageRequest::every()
            },
        })
        .await?;
        names.extend(page.items);
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    Ok(Stored::of(names))
}

#[cfg(test)]
mod names_tests {
    use super::*;

    #[test]
    fn a_resource_is_called_by_its_kind_and_a_number_or_name_a_person_would_say() {
        let said = |kind: &str, id: &str| called(&Resource::new("garage/tools", kind, id));
        assert_eq!(said("task", "1952"), "task 1952");
        assert_eq!(said("change", "web:12"), "change web:12");
        assert_eq!(said("page", "1796724416"), "page");
        assert_eq!(said("page", "5284720193740219384"), "page");
    }

    #[test]
    fn an_account_is_drawn_by_its_number_only_once_a_read_roster_leaves_it_unnamed() {
        let seven = Principal::Account(7);
        assert_eq!(Names::empty().member(&seven), "");
        assert_eq!(Names::empty().member(&Principal::Root), "system");
        let heard = Names::from_roster([Profile {
            number: 8,
            name: "ada".into(),
            kind: Kind::User,
        }]);
        assert_eq!(heard.member(&seven), "account 7");
        assert_eq!(heard.name(&Principal::Account(8)), Some("ada"));
    }
}
