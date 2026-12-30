//! What accounts, groups and programs are called on a screen, from their faces, groups and manifests.
//! One asked for that was not read yet is noted (`Wanted`), so whoever keeps the names
//! (`view::accounts`) asks for the ones a screen shows and no others.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use identity_role::{AccountNumber, Kind, Known, LinkId, Profile, Standing};
use program::Principal;

use crate::wanted::Wanted;
use crate::words;
pub use crate::words::unnamed;

/// An account as far as it is known.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Read<'a> {
    /// Not read yet.
    Coming,
    /// Identity was asked and has none.
    Nobody,
    Is(&'a Known),
}

/// What was asked for and is not read.
#[derive(Debug, Default, PartialEq)]
pub struct Wants {
    pub accounts: BTreeSet<AccountNumber>,
    pub afar: BTreeSet<(LinkId, AccountNumber)>,
    pub groups: BTreeSet<u64>,
    pub programs: BTreeSet<String>,
    pub keys: BTreeSet<Vec<u8>>,
    pub logos: BTreeSet<LinkId>,
}

/// Another network as its mark draws it: its name, and the picture blob of the logo it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Network<'a> {
    pub name: &'a str,
    pub logo: Option<&'a str>,
}

/// An account that was read, and its kind as a screen draws it: none where a newer identity than this
/// screen was built for has a kind it can't read.
#[derive(Clone, Debug, PartialEq)]
struct Held {
    known: Known,
    kind: Option<Kind>,
}

/// What an account of a linked network is called, and what its network is.
#[derive(Clone, Debug, PartialEq)]
struct Handle {
    network: String,
    called: String,
}

/// Whose a key is, as far as it is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    Coming,
    Nobody,
    Account(AccountNumber),
}

/// What accounts are called. A clone holds what was read when it was made and notes what it is asked
/// for with the one it was cloned from.
#[derive(Clone, Debug, Default)]
pub struct Names {
    read: Rc<BTreeMap<AccountNumber, Option<Held>>>,
    kept: Rc<BTreeMap<AccountNumber, Held>>,
    issued: Rc<BTreeMap<(LinkId, AccountNumber), Option<AccountNumber>>>,
    held: Rc<BTreeMap<Vec<u8>, Option<AccountNumber>>>,
    logos: Rc<BTreeMap<LinkId, Option<String>>>,
    handles: Rc<BTreeMap<AccountNumber, Handle>>,
    groups: Rc<BTreeMap<u64, Option<String>>>,
    programs: Rc<BTreeMap<String, Option<String>>>,
    whole: bool,
    wanted: Wanted<Wants>,
}

impl PartialEq for Names {
    fn eq(&self, other: &Names) -> bool {
        fn same<T: PartialEq>(one: &Rc<T>, other: &Rc<T>) -> bool {
            Rc::ptr_eq(one, other) || one == other
        }
        self.whole == other.whole
            && same(&self.read, &other.read)
            && same(&self.kept, &other.kept)
            && same(&self.issued, &other.issued)
            && same(&self.held, &other.held)
            && same(&self.handles, &other.handles)
            && same(&self.logos, &other.logos)
            && same(&self.groups, &other.groups)
            && same(&self.programs, &other.programs)
    }
}

impl Names {
    pub fn empty() -> Names {
        Names::default()
    }

    pub fn of(accounts: impl IntoIterator<Item = Known>) -> Names {
        let mut names = Names {
            whole: true,
            ..Names::default()
        };
        let accounts = accounts.into_iter();
        names.learn(accounts.map(|known| (known.number, Some(known))));
        names
    }

    pub fn from_roster(roster: impl IntoIterator<Item = Profile>) -> Names {
        Names::of(roster.into_iter().map(Known::from))
    }

    pub fn wanted(&self) -> Wanted<Wants> {
        self.wanted.clone()
    }

    pub fn learn(
        &mut self,
        read: impl IntoIterator<Item = (AccountNumber, Option<Known>)>,
    ) -> bool {
        let read = (read.into_iter()).map(|(number, known)| (number, known.map(Held::of)));
        let moved: Vec<_> = read
            .filter(|(number, held)| self.read.get(number) != Some(held))
            .collect();
        if moved.is_empty() {
            return false;
        }
        for (_, held) in &moved {
            if let Some((link, account, number)) = held.as_ref().and_then(Held::afar) {
                Rc::make_mut(&mut self.issued).insert((link, account), Some(number));
            }
        }
        Rc::make_mut(&mut self.read).extend(moved);
        self.call_those_afar();
        true
    }

    pub fn keep(&mut self, accounts: impl IntoIterator<Item = Known>) {
        let kept = (accounts.into_iter()).map(|known| (known.number, Held::of(known)));
        Rc::make_mut(&mut self.kept).extend(kept);
        self.call_those_afar();
    }

    pub fn learn_logo(&mut self, link: LinkId, logo: Option<String>) -> bool {
        if self.logos.get(&link) == Some(&logo) {
            return false;
        }
        Rc::make_mut(&mut self.logos).insert(link, logo);
        true
    }

    pub fn learn_program(&mut self, id: &str, title: Option<String>) -> bool {
        if self.programs.get(id) == Some(&title) {
            return false;
        }
        Rc::make_mut(&mut self.programs).insert(id.to_owned(), title);
        true
    }

    pub fn learn_group(&mut self, group: u64, name: Option<String>) -> bool {
        if self.groups.get(&group) == Some(&name) {
            return false;
        }
        Rc::make_mut(&mut self.groups).insert(group, name);
        true
    }

    pub fn learn_issued(
        &mut self,
        afar: (LinkId, AccountNumber),
        here: Option<AccountNumber>,
    ) -> bool {
        if self.issued.get(&afar) == Some(&here) {
            return false;
        }
        Rc::make_mut(&mut self.issued).insert(afar, here);
        true
    }

    pub fn learn_held(
        &mut self,
        held: impl IntoIterator<Item = (Vec<u8>, Option<AccountNumber>)>,
    ) -> bool {
        let held = held.into_iter();
        let moved: Vec<_> = held
            .filter(|(key, holder)| self.held.get(key) != Some(holder))
            .collect();
        if moved.is_empty() {
            return false;
        }
        Rc::make_mut(&mut self.held).extend(moved);
        true
    }

    pub fn known(&self) -> impl Iterator<Item = &Known> {
        let read = self.read.values().flatten();
        let kept = self.kept.iter();
        let kept = kept.filter(|(number, _)| !self.read.contains_key(*number));
        read.chain(kept.map(|(_, held)| held))
            .map(|held| &held.known)
    }

    fn call_those_afar(&mut self) {
        let handles = self.known().filter_map(|known| {
            let handle = Handle {
                network: known.network()?,
                called: known.called(),
            };
            Some((known.number, handle))
        });
        self.handles = Rc::new(handles.collect());
    }

    pub fn faces(&self) -> impl Iterator<Item = &Known> {
        let read = self.read.values().flatten();
        read.map(|held| &held.known)
    }

    pub fn holds(&self, number: AccountNumber) -> bool {
        self.read.contains_key(&number) || self.kept.contains_key(&number)
    }

    pub fn want(&self, accounts: impl IntoIterator<Item = AccountNumber>) {
        self.wanted.note(|wants| {
            let before = wants.accounts.len();
            wants.accounts.extend(accounts);
            wants.accounts.len() > before
        });
    }

    pub fn want_holders(&self, keys: impl IntoIterator<Item = Vec<u8>>) {
        self.wanted.note(|wants| {
            let before = wants.keys.len();
            wants.keys.extend(keys);
            wants.keys.len() > before
        });
    }

    pub fn read(&self, number: AccountNumber) -> Read<'_> {
        match self.read.get(&number) {
            Some(Some(held)) => return Read::Is(&held.known),
            Some(None) => return Read::Nobody,
            None if self.whole => return Read::Nobody,
            None => {}
        }
        self.wanted.note(|wants| wants.accounts.insert(number));
        let kept = self.kept.get(&number);
        kept.map_or(Read::Coming, |held| Read::Is(&held.known))
    }

    pub fn face(&self, principal: &Principal) -> Option<&Known> {
        match self.read(principal.account()?) {
            Read::Is(known) => Some(known),
            Read::Coming | Read::Nobody => None,
        }
    }

    fn at(&self, number: AccountNumber) -> Option<&Held> {
        match self.read.get(&number) {
            Some(read) => read.as_ref(),
            None => self.kept.get(&number),
        }
    }

    pub fn holds_holder(&self, key: &[u8]) -> bool {
        self.held.contains_key(key)
    }

    pub fn holder(&self, key: &[u8]) -> Holder {
        match self.held.get(key) {
            Some(Some(account)) => return Holder::Account(*account),
            Some(None) => return Holder::Nobody,
            None if self.whole => return Holder::Nobody,
            None => {}
        }
        self.wanted.note(|wants| wants.keys.insert(key.to_vec()));
        Holder::Coming
    }

    pub fn holds_issued(&self, link: LinkId, account: AccountNumber) -> bool {
        self.issued.contains_key(&(link, account))
    }

    pub fn issued(&self, link: LinkId, account: AccountNumber) -> Option<AccountNumber> {
        if let Some(here) = self.issued.get(&(link, account)) {
            return *here;
        }
        if !self.whole {
            self.wanted.note(|wants| wants.afar.insert((link, account)));
        }
        None
    }

    pub fn afar(&self, number: AccountNumber) -> Option<(LinkId, AccountNumber)> {
        let known = self.face(&Principal::Account(number))?;
        let (link, account, _) = self.at(known.number)?.afar()?;
        Some((link, account))
    }

    pub fn listed(&self, principal: &Principal) -> bool {
        self.face(principal).is_none_or(|known| !known.revoked())
    }

    pub fn kind(&self, principal: &Principal) -> Option<&Kind> {
        let known = self.face(principal)?;
        self.at(known.number)?.kind.as_ref()
    }

    pub fn name(&self, principal: &Principal) -> Option<&str> {
        self.called(self.face(principal)?)
    }

    fn called<'a>(&'a self, known: &'a Known) -> Option<&'a str> {
        match known.kind() {
            Some(Kind::Foreign { .. }) => Some(&self.handles.get(&known.number)?.called),
            Some(Kind::User | Kind::Program { .. } | Kind::System(_)) | None => Some(&known.name),
        }
    }

    pub fn called_or_number(&self, number: AccountNumber) -> Option<String> {
        match self.read(number) {
            Read::Coming => None,
            Read::Nobody => Some(format!("#{number}")),
            Read::Is(known) => self.called(known).map(str::to_owned),
        }
    }

    pub fn network(&self, principal: &Principal) -> Option<Network<'_>> {
        self.home(self.face(principal)?)
    }

    pub fn home(&self, known: &Known) -> Option<Network<'_>> {
        let Some(Kind::Foreign { link, .. }) = known.kind() else {
            return None;
        };
        let name = &self.handles.get(&known.number)?.network;
        let logo = self.logos.get(&link);
        let unread = logo.is_none() & !self.whole;
        if unread {
            self.wanted.note(|wants| wants.logos.insert(link));
        }
        let logo = logo.and_then(Option::as_deref);
        Some(Network { name, logo })
    }

    pub fn author(&self, principal: &Principal) -> String {
        self.member(principal)
    }

    pub fn member(&self, principal: &Principal) -> String {
        let Principal::Account(number) = principal else {
            return unnamed(principal);
        };
        match self.read(*number) {
            Read::Coming => String::new(),
            Read::Nobody => unnamed(principal),
            Read::Is(known) => {
                let name = self.name(principal).unwrap_or_default();
                match note(known) {
                    Some(note) if !name.is_empty() => format!("{name} ({note})"),
                    _ => name.to_owned(),
                }
            }
        }
    }

    pub fn program_title(&self, id: &str) -> Option<&str> {
        match self.programs.get(id) {
            Some(title) => title.as_deref(),
            None if self.whole => None,
            None => {
                self.wanted
                    .note(|wants| wants.programs.insert(id.to_owned()));
                None
            }
        }
    }

    pub fn group(&self, group: u64) -> String {
        match self.groups.get(&group) {
            Some(Some(name)) => return words::group(Some(name), group),
            Some(None) => {}
            None if self.whole => {}
            None => {
                self.wanted.note(|wants| wants.groups.insert(group));
                return String::new();
            }
        }
        words::group(None, group)
    }

    pub fn spoken(&self, principal: &Principal) -> String {
        Some(self.member(principal))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| unnamed(principal))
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
        crate::badge(kind, |manager| {
            let named = self.member(&Principal::Account(manager));
            Some(named).filter(|named| !named.is_empty())
        })
    }
}

impl Held {
    fn of(known: Known) -> Held {
        let kind = known.kind();
        Held { known, kind }
    }

    /// The link a linked network's user is behind, their number there, and the one they have here.
    fn afar(&self) -> Option<(LinkId, AccountNumber, AccountNumber)> {
        match self.kind {
            Some(Kind::Foreign { link, account }) => Some((link, account, self.known.number)),
            Some(Kind::User | Kind::Program { .. } | Kind::System(_)) | None => None,
        }
    }
}

fn note(known: &Known) -> Option<&'static str> {
    match known.standing {
        Standing::Active => None,
        Standing::Suspended => Some(words::suspended()),
        Standing::Revoked => Some(words::revoked()),
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    use identity_role::FOREIGN;

    use super::*;

    fn user(number: AccountNumber, name: &str, kind: Kind) -> Known {
        Known::from(Profile {
            number,
            name: name.into(),
            kind,
        })
    }

    #[test]
    fn a_group_is_asked_for_and_drawn_by_its_number_only_once_ownership_has_none() {
        let mut names = Names::empty();
        assert_eq!(names.group(4), "");
        let mut wanted = pin!(names.wanted().next());
        let polled = wanted
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()));
        let Poll::Ready(wants) = polled else {
            panic!("a group that was drawn is wanted");
        };
        assert_eq!(wants.groups, BTreeSet::from([4]));
        assert!(names.learn_group(4, Some("kitchen".into())));
        assert!(!names.learn_group(4, Some("kitchen".into())));
        assert_eq!(names.group(4), "kitchen (group)");
        assert!(names.learn_group(4, None));
        assert_eq!(names.group(4), "group #4");
        assert_eq!(Names::of([]).group(4), "group #4");
    }

    #[test]
    fn an_account_is_drawn_by_its_number_only_once_identity_was_asked_and_has_none() {
        let seven = Principal::Account(7);
        let mut names = Names::empty();
        assert_eq!(names.member(&seven), "");
        assert_eq!(names.member(&Principal::Root), "system");
        names.learn([(7, None), (8, Some(user(8, "ada", Kind::User)))]);
        assert_eq!(names.member(&seven), "account 7");
        assert_eq!(names.name(&Principal::Account(8)), Some("ada"));
        let whole = Names::of([user(8, "ada", Kind::User)]);
        assert_eq!(whole.member(&seven), "account 7");
    }

    #[test]
    fn a_manager_is_called_by_nothing_until_read_then_by_a_name_or_a_number() {
        let mut names = Names::empty();
        assert_eq!(names.called_or_number(8), None);
        names.learn([(7, None), (8, Some(user(8, "ada", Kind::User)))]);
        assert_eq!(names.called_or_number(8), Some("ada".to_owned()));
        assert_eq!(names.called_or_number(7), Some("#7".to_owned()));
    }

    #[test]
    fn what_a_clone_is_asked_for_and_was_not_read_is_heard_once() {
        let mut names = Names::empty();
        names.learn([(1, Some(user(1, "ada", Kind::User)))]);
        let drawn = names.clone();
        let wanted = names.wanted();
        let mut next = pin!(wanted.next());
        let mut cx = Context::from_waker(Waker::noop());
        assert!(next.as_mut().poll(&mut cx).is_pending());
        drawn.member(&Principal::Account(1));
        assert!(next.as_mut().poll(&mut cx).is_pending());
        drawn.member(&Principal::Account(2));
        drawn.member(&Principal::Account(2));
        drawn.issued(3, 9);
        let Poll::Ready(wants) = next.poll(&mut cx) else {
            panic!("an account not read was asked for");
        };
        assert_eq!(wants.accounts, BTreeSet::from([2]));
        assert_eq!(wants.afar, BTreeSet::from([(3, 9)]));
        assert!(pin!(wanted.next()).poll(&mut cx).is_pending());
    }

    fn noted(names: &Names) -> Wants {
        let mut cx = Context::from_waker(Waker::noop());
        match pin!(names.wanted().next()).poll(&mut cx) {
            Poll::Ready(wants) => wants,
            Poll::Pending => Wants::default(),
        }
    }

    #[test]
    fn a_kept_face_is_shown_and_still_asked_for() {
        let mut names = Names::empty();
        names.keep([user(5, "bo", Kind::User)]);
        assert_eq!(names.member(&Principal::Account(5)), "bo");
        assert_eq!(noted(&names).accounts, BTreeSet::from([5]));
        names.learn([(5, Some(user(5, "bob", Kind::User)))]);
        assert_eq!(names.member(&Principal::Account(5)), "bob");
    }

    #[test]
    fn a_linked_networks_user_goes_by_what_identity_calls_its_network() {
        let afar = |number, link, home: Option<&str>| {
            let kind = Kind::Foreign { link, account: 2 };
            Known {
                home: home.map(str::to_owned),
                ..user(FOREIGN + number, "chief", kind)
            }
        };
        let (one, two) = (
            Principal::Account(FOREIGN + 1),
            Principal::Account(FOREIGN + 2),
        );
        let mut names = Names::empty();
        names.keep([afar(1, 1, None)]);
        assert_eq!(names.member(&one), "link 1/chief");
        names.learn([(FOREIGN + 1, Some(afar(1, 1, Some("pond"))))]);
        names.learn([(FOREIGN + 2, Some(afar(2, 4, Some("pond-5b82d975"))))]);
        assert_eq!(names.member(&one), "pond/chief");
        assert_eq!(names.member(&two), "pond-5b82d975/chief");
        assert_eq!(names.issued(4, 2), Some(FOREIGN + 2));
        let home = |names: &Names| names.network(&one).map(|home| home.logo.map(str::to_owned));
        assert_eq!(home(&names), Some(None));
        assert_eq!(noted(&names).logos, BTreeSet::from([1]));
        assert!(names.learn_logo(1, Some("sha256:07".into())));
        assert_eq!(home(&names), Some(Some("sha256:07".into())));
    }
}
