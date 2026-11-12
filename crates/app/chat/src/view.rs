//! The reads a view makes of chat: the roster and the links its users of other networks come over
//! into [`Names`], a channel's roots into one page. Each takes the asker (`|ask| host.query(ask)` in a view), so
//! this crate links no view runtime. Names are display text, not identity.
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;

use ::program::Error;

use store::KeyCodec;

use crate::tables::{
    CHANNEL_META, CHANNELS, HEADS, MESSAGES, OPEN_ASKS, REACTIONS, REPLIES, ROOTS,
};
use crate::{Kind, LinkId, MsgRow, PageRequest, PageResponse, Principal, Profile, ask, is_foreign};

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
    let names = Names::from_accounts(rows);
    let mut links = BTreeMap::new();
    for held in names.links() {
        if let Some(row) = link(crosspond::ask::Link { link: held }).await? {
            links.insert(held, row.name);
        }
    }
    Ok(names.with_links(&links))
}

/// A channel's roots as `viewer` sees them, oldest first: pages of
/// `per_page` below the cursor `below` (or the newest) until at least
/// `want` rows are read or the channel ends, and whether older ones remain.
pub async fn roots<F: Future<Output = Result<PageResponse<MsgRow>, Error>>>(
    ask: impl Fn(ask::Roots) -> F,
    channel_id: String,
    viewer: Vec<Principal>,
    mut below: Option<Vec<u8>>,
    want: usize,
    per_page: u64,
) -> Result<(Vec<MsgRow>, bool), Error> {
    let mut rows = Vec::new();
    loop {
        let page = ask(ask::Roots {
            channel_id: channel_id.clone(),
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

/// The roster as a view reads it: each account's profile by number, the accounts identity
/// revoked, and each user of another network as its name at the link it comes over.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Names {
    profiles: BTreeMap<u64, Profile>,
    revoked: BTreeSet<u64>,
    handles: BTreeMap<u64, String>,
    issued: BTreeMap<(LinkId, u64), u64>,
}

impl Names {
    pub const fn empty() -> Self {
        Self {
            profiles: BTreeMap::new(),
            revoked: BTreeSet::new(),
            handles: BTreeMap::new(),
            issued: BTreeMap::new(),
        }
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
                let handle = format!("{}@{}", profile.name, network(link));
                self.handles.insert(profile.number, handle);
            }
        }
        self
    }

    pub fn from_accounts(accounts: impl IntoIterator<Item = identity::Account>) -> Self {
        let mut names = Self::empty();
        for account in accounts {
            if !identity::view::account_listed(&account) {
                names.revoked.insert(account.number);
            }
            names.hold(account.profile());
        }
        names
    }

    pub fn from_roster(roster: impl IntoIterator<Item = Profile>) -> Self {
        let mut names = Self::empty();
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
        principal
            .account()
            .is_some_and(|number| !is_foreign(number))
            && self.listed(principal)
    }

    fn profile(&self, principal: &Principal) -> Option<&Profile> {
        self.profiles.get(&principal.account()?)
    }

    /// What the roster says a principal is; `None` past the roster.
    pub fn kind(&self, principal: &Principal) -> Option<&Kind> {
        self.profile(principal).map(|profile| &profile.kind)
    }

    /// The name the roster gives a principal: an account's own.
    pub fn name(&self, principal: &Principal) -> Option<&str> {
        let handle = self.handles.get(&principal.account()?);
        handle
            .map(String::as_str)
            .or_else(|| self.profile(principal).map(|profile| profile.name.as_str()))
    }

    /// A message's author line: the name, else what the principal is.
    pub fn author(&self, principal: &Principal) -> String {
        self.member(principal)
    }

    /// A member row or a dm peer: the name, else what the
    /// principal is; noted while the account does not act ("(suspended)").
    pub fn member(&self, principal: &Principal) -> String {
        let name = match self.name(principal) {
            Some(name) => name.to_owned(),
            None => unnamed(principal),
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

    /// How a mention reads: `@name`.
    pub fn mention(&self, principal: &Principal) -> String {
        match principal {
            Principal::Account(account) => self
                .name(principal)
                .filter(|name| !name.is_empty())
                .map_or_else(|| format!("@account-{account}"), |name| format!("@{name}")),
            Principal::Root => "@system".into(),
            Principal::Foreign(_) => "a user of another network".into(),
        }
    }

    /// The program an account is the account of.
    pub fn program(&self, principal: &Principal) -> Option<&str> {
        match self.kind(principal)? {
            Kind::System(program) => Some(program),
            Kind::User | Kind::Program { .. } | Kind::Foreign { .. } => None,
        }
    }

    // What an account is, beside its name (`design::badge`): an agent and
    // who manages it ("Agent · managed by Dev"), or the program it is
    // ("Program · forge"). None for a user.
    pub fn badge(&self, principal: &Principal) -> Option<String> {
        let kind = self.kind(principal)?;
        design::badge(kind, |manager| self.member(&Principal::Account(manager)))
    }
}

/// A principal no roster names: its account number, or the system.
pub fn unnamed(principal: &Principal) -> String {
    match principal {
        Principal::Account(number) => format!("account {number}"),
        Principal::Root => "system".into(),
        Principal::Foreign(_) => "a user of another network".into(),
    }
}

// The channels `keys` wrote the row, head or meta of: what the channel list shows of each, which
// `ask::Channel` reads again alone.
pub fn channels_written<'a>(keys: impl IntoIterator<Item = &'a Vec<u8>>) -> BTreeSet<String> {
    let tables = [CHANNELS.key(&()), HEADS.key(&()), CHANNEL_META.key(&())];
    keys.into_iter()
        .filter_map(|key| {
            tables.iter().find_map(|table| {
                let mut rest = key.strip_prefix(table.as_slice())?;
                String::decode_key(&mut rest).filter(|_| rest.is_empty())
            })
        })
        .collect()
}

// The accounts whose open asks `keys` wrote: an ask put to them, answered, withdrawn or edited.
pub fn asks_written<'a>(keys: impl IntoIterator<Item = &'a Vec<u8>>) -> BTreeSet<u64> {
    let table = OPEN_ASKS.key(&());
    keys.into_iter()
        .filter_map(|key| {
            let mut rest = key.strip_prefix(table.as_slice())?;
            u64::decode_key(&mut rest)
        })
        .collect()
}

// What a block wrote of one channel's messages ([`messages_written`]): the seqs whose row or
// reactions it wrote, whether it wrote the timeline's roots, and each reply it added to a
// thread, as (root, reply). A view reads again only these.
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

// What `keys` wrote of channel `channel_id`'s messages.
pub fn messages_written<'a>(
    keys: impl IntoIterator<Item = &'a Vec<u8>>,
    channel_id: &str,
) -> Written {
    let channel = channel_id.to_owned();
    let rows = [MESSAGES.key(&channel), REACTIONS.key(&channel)];
    let (roots, replies) = (ROOTS.key(&channel), REPLIES.key(&channel));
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
