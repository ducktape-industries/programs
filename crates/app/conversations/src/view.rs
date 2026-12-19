//! The reads a view makes of chat: the roster and the links its users of other networks come over
//! into [`Names`], a channel's roots into one page. Each takes the asker (`|ask| host.query(ask)` in a view), so
//! this crate links no view runtime. Names are display text, not identity.
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;

use ::program::Error;

use store::KeyCodec;

use crate::tables::{HEADS, LISTENING, MESSAGES, POSTED_IN, REACTIONS, REPLIES, ROOTS, SAVED};
use crate::{
    Address, Kind, LinkId, MsgRow, Name, PageRequest, PageResponse, Principal, Profile, Resource,
    ask, is_foreign,
};

pub async fn roster<F, G>(
    accounts: impl Fn(identity::ask::List) -> F,
    link: impl Fn(crosspond::ask::Link) -> G,
) -> Result<Names, Error>
where
    F: Future<Output = Result<PageResponse<identity::Account>, Error>>,
    G: Future<Output = Result<Option<crosspond::Link>, Error>>,
{
    let mut rows = Vec::new();
    let mut after = None;
    loop {
        let page = accounts(identity::ask::List {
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
    accounts: Vec<identity::Account>,
    link: impl Fn(crosspond::ask::Link) -> G,
) -> Result<Names, Error>
where
    G: Future<Output = Result<Option<crosspond::Link>, Error>>,
{
    let names = Names::from_accounts(accounts);
    let mut links = BTreeMap::new();
    for held in names.links() {
        if let Some(row) = link(crosspond::ask::Link { link: held }).await? {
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

    pub fn from_accounts(accounts: impl IntoIterator<Item = identity::Account>) -> Self {
        let mut names = Self {
            heard: true,
            ..Self::empty()
        };
        for account in accounts {
            if !identity::view::account_listed(&account) {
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
                Kind::Program { standing, .. } if !identity::view::standing_listed(standing)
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
            Principal::Account(account) => {
                match (
                    self.name(principal).filter(|name| !name.is_empty()),
                    self.heard,
                ) {
                    (Some(name), _) => format!("@{name}"),
                    (None, true) => format!("@account-{account}"),
                    (None, false) => "@".into(),
                }
            }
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

    fn current(&self, resource: Resource) -> Resource {
        match self.now.get(&resource.program) {
            Some(now) => Resource::new(now, &resource.kind, &resource.id),
            None => resource,
        }
    }

    fn current_key(&self, key: String) -> String {
        let Some((program, rest)) = key.split_once(' ') else {
            return key;
        };
        match self.now.get(program) {
            Some(now) => format!("{now} {rest}"),
            None => key,
        }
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

pub fn heads_written<'a>(
    keys: impl IntoIterator<Item = &'a Vec<u8>>,
    stored: &Stored,
) -> BTreeSet<Resource> {
    resources_under(HEADS.key(&()), keys, stored)
}

pub fn listening_written<'a>(
    keys: impl IntoIterator<Item = &'a Vec<u8>>,
    account: u64,
    stored: &Stored,
) -> BTreeSet<Resource> {
    resources_under(LISTENING.key(&account), keys, stored)
}

pub fn posted_in_written<'a>(
    keys: impl IntoIterator<Item = &'a Vec<u8>>,
    account: u64,
    stored: &Stored,
) -> BTreeSet<Resource> {
    resources_under(POSTED_IN.key(&account), keys, stored)
}

pub fn saves_written<'a>(
    keys: impl IntoIterator<Item = &'a Vec<u8>>,
    account: u64,
    stored: &Stored,
) -> Vec<(u64, Resource, u64)> {
    let table = SAVED.key(&account);
    keys.into_iter()
        .filter_map(|key| {
            let mut rest = key.strip_prefix(table.as_slice())?;
            let (newest, root_key, seq) =
                <(u64, String, u64)>::decode_key(&mut rest).filter(|_| rest.is_empty())?;
            let resource = stored.current(Resource::of_key(&root_key)?);
            Some((crate::state::newest_first(newest), resource, seq))
        })
        .collect()
}

pub fn rows_written<'a>(
    keys: impl IntoIterator<Item = &'a Vec<u8>>,
    stored: &Stored,
) -> BTreeSet<(String, u64)> {
    let tables = [MESSAGES.key(&()), REACTIONS.key(&())];
    keys.into_iter()
        .filter_map(|key| {
            let mut rest = tables
                .iter()
                .find_map(|table| key.strip_prefix(table.as_slice()))?;
            let root_key = String::decode_key(&mut rest)?;
            Some((stored.current_key(root_key), u64::decode_key(&mut rest)?))
        })
        .collect()
}

fn resources_under<'a>(
    table: Vec<u8>,
    keys: impl IntoIterator<Item = &'a Vec<u8>>,
    stored: &Stored,
) -> BTreeSet<Resource> {
    keys.into_iter()
        .filter_map(|key| {
            let mut rest = key.strip_prefix(table.as_slice())?;
            let root_key = String::decode_key(&mut rest).filter(|_| rest.is_empty())?;
            Some(stored.current(Resource::of_key(&root_key)?))
        })
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Written {
    pub seqs: BTreeSet<u64>,
    pub roots: bool,
    pub replies: BTreeSet<(u64, u64)>,
}

impl Written {
    pub fn merge(&mut self, other: Written) {
        self.seqs.extend(other.seqs);
        self.roots |= other.roots;
        self.replies.extend(other.replies);
    }
}

pub fn messages_written<'a>(
    keys: impl IntoIterator<Item = &'a Vec<u8>>,
    at: &crate::Address,
    stored: &Stored,
) -> Written {
    let at = stored.address(at);
    let (place, resource) = (at.root_key(), at.resource.key());
    let rows = [MESSAGES.key(&place), REACTIONS.key(&resource)];
    let (roots, replies) = (ROOTS.key(&place), REPLIES.key(&resource));
    let mut written = Written::default();
    for key in keys {
        let row = rows
            .iter()
            .find_map(|table| key.strip_prefix(table.as_slice()));
        if let Some(mut rest) = row {
            written.seqs.extend(u64::decode_key(&mut rest));
        } else if key.starts_with(&roots) {
            written.roots = true;
        } else if let Some(mut rest) = key.strip_prefix(replies.as_slice()) {
            written.replies.extend(<(u64, u64)>::decode_key(&mut rest));
        }
    }
    written
}

pub fn parts_written(
    keys: &[Vec<u8>],
    resource: &Resource,
    stored: &Stored,
) -> Vec<Vec<crate::Part>> {
    let at = stored.resource(resource).key();
    let mut parts: Vec<Vec<crate::Part>> = Vec::new();
    for key in keys {
        let Ok((root_key, anchor)) = crate::state::PART_HEADS.key_of(key) else {
            continue;
        };
        let anchor = (root_key == at)
            .then(|| crate::address::anchor_of(&anchor))
            .flatten();
        if let Some(anchor) = anchor.filter(|anchor| !parts.contains(anchor)) {
            parts.push(anchor);
        }
    }
    parts
}

#[cfg(test)]
mod names_tests {
    use super::*;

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
        assert_eq!(Names::empty().mention(&seven), "@");
        assert_eq!(heard.mention(&seven), "@account-7");
        assert_eq!(heard.name(&Principal::Account(8)), Some("ada"));
    }
}
