//! The identity role for a native test: profiles over a `MockChain`'s book, or a roster a test
//! seats as a sibling, answered as whoever fills the role answers any asker.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use abi::kernel::identity::Read as Asked;
use abi::open::Open;
use program::{
    Acts, Book, Cause, Env, Error, IdentityAnswers, MockChain, Origin, Principal, ProgramId,
};
use store::{PageResponse, PageRows};

use crate::{
    Account, AccountNumber, Asker, Category, Control, Crossing, DoneFor, EphemeralKey, Ground, Key,
    Kind, Known, KnownPage, LinkId, NamedOp, Nature, Profile, Query, Ran, ReadsFor, Reference,
    Refusal, Reply, ResourceAddress, Rights, Sort, Standing, Which, name,
};

/// Who holds what, for a host with no identity program seated: each key the account it holds,
/// and each account's profile (a program's account is the profile whose kind names the program).
#[derive(Default)]
pub struct Roster {
    pub keys: BTreeMap<Vec<u8>, AccountNumber>,
    pub profiles: BTreeMap<AccountNumber, Profile>,
}

impl From<Vec<Profile>> for Roster {
    fn from(profiles: Vec<Profile>) -> Roster {
        Roster {
            keys: BTreeMap::new(),
            profiles: profiles
                .into_iter()
                .map(|profile| (profile.number, profile))
                .collect(),
        }
    }
}

impl Roster {
    pub fn users(numbers: impl IntoIterator<Item = AccountNumber>) -> Roster {
        let user = |number| Profile {
            number,
            name: format!("account {number}"),
            kind: Kind::User,
        };
        Roster::from(numbers.into_iter().map(user).collect::<Vec<_>>())
    }

    pub fn book(&self) -> Book {
        let program_of = |number: AccountNumber| match &self.profiles.get(&number)?.kind {
            Kind::System(program) => Some(program.clone()),
            Kind::User | Kind::Program { .. } | Kind::Foreign { .. } => None,
        };
        Book {
            keys: self.keys.clone(),
            accounts: (self.profiles.values())
                .map(|profile| (profile.number, acts(&profile.kind, program_of)))
                .collect(),
        }
    }
}

fn acts(kind: &Kind, program_of: impl FnOnce(AccountNumber) -> Option<ProgramId>) -> Acts {
    match kind {
        Kind::User => Acts::User,
        Kind::System(program) => Acts::System(program.clone()),
        Kind::Program {
            manager,
            category,
            script,
            standing,
        } => Acts::Program {
            calls: match category {
                Category::Resource => program_of(*manager),
                Category::Agent | Category::Computer | Category::Other(_) => {
                    script.as_ref().map(|script| script.calls.clone())
                }
            },
            active: *standing == Standing::Active,
        },
        Kind::Foreign { link, account } => Acts::Foreign {
            link: *link,
            account: *account,
        },
    }
}

pub fn identity_role(roster: &Roster, request: &[u8]) -> Result<Vec<u8>, Error> {
    identity_role_for(roster, None, request)
}

pub fn identity_role_for(
    roster: &Roster,
    crosspond: Option<&ProgramId>,
    request: &[u8],
) -> Result<Vec<u8>, Error> {
    let nobody = Moderated::default();
    answer(
        &roster.book(),
        &roster.profiles,
        &nobody,
        crosspond,
        request,
    )
}

fn profile_of(
    book: &Book,
    profiles: &BTreeMap<AccountNumber, Profile>,
    number: AccountNumber,
) -> Option<Profile> {
    if let Some(profile) = profiles.get(&number) {
        return Some(profile.clone());
    }
    match book.accounts.get(&number)? {
        Acts::User => Some(Profile {
            number,
            name: format!("account {number}"),
            kind: Kind::User,
        }),
        Acts::System(program) => Some(Profile {
            number,
            name: program.clone(),
            kind: Kind::System(program.clone()),
        }),
        Acts::Program { .. } | Acts::Foreign { .. } => None,
    }
}

/// Every account of a book and its profiles, as `Who` tells each.
fn every(
    book: &Book,
    profiles: &BTreeMap<AccountNumber, Profile>,
    moderated: &Moderated,
) -> Vec<Known> {
    let known = |profile| moderated.known(profile);
    everyone(book, profiles).into_iter().map(known).collect()
}

fn everyone(book: &Book, profiles: &BTreeMap<AccountNumber, Profile>) -> Vec<Profile> {
    let mut numbers: Vec<AccountNumber> = book.accounts.keys().copied().collect();
    numbers.extend(profiles.keys().copied());
    numbers.sort_unstable();
    numbers.dedup();
    (numbers.into_iter())
        .filter_map(|number| profile_of(book, profiles, number))
        .collect()
}

fn crossing_of(known: Known) -> Option<Crossing> {
    Some(Crossing {
        name: known.name,
        avatar: None,
        updated_at: 0,
        nature: known.nature?,
        keys: Default::default(),
    })
}

/// An account and each above it that it acts for.
fn acted_for(
    profiles: &BTreeMap<AccountNumber, Profile>,
    account: AccountNumber,
) -> BTreeSet<AccountNumber> {
    let mut up = BTreeSet::new();
    let mut next = Some(account);
    while let Some(at) = next.filter(|at| !up.contains(at)) {
        next = match profiles.get(&at).map(|held| &held.kind) {
            Some(kind) if kind.standing() != Standing::Active => return up,
            Some(Kind::Program { manager, .. }) => Some(*manager),
            _ => None,
        };
        up.insert(at);
    }
    up
}

pub fn user(number: AccountNumber) -> Control {
    Control::User {
        keys: vec![Key {
            scheme: abi::Scheme::Ed25519,
            key: number.to_be_bytes().to_vec(),
            label: None,
            added_at: 0,
        }],
    }
}

/// What a network of these accounts answers a question for some of them.
pub fn found(accounts: &[Known], query: &Query) -> Option<Reply> {
    match query {
        Query::Who { are } => {
            let told = are.iter().map(|named| {
                let known = meant(accounts, named)?;
                Some(Open::of(known))
            });
            Some(Reply::Known(told.collect()))
        }
        Query::Find { which, .. } => Some(Reply::Listed(listed(accounts, which)?)),
        Query::DoneBy { .. } => Some(Reply::Sent(Vec::new())),
        Query::Guards { .. } => Some(Reply::Guards(no_guards())),
        _ => None,
    }
}

fn no_guards() -> PageResponse<Key> {
    PageResponse {
        height: 0,
        items: Vec::new(),
        next: None,
    }
}

fn meant<'a>(accounts: &'a [Known], named: &Reference) -> Option<&'a Known> {
    let is_it = |known: &&Known| match (named, known.kind()) {
        (Reference::Account(number), _) => known.number == *number,
        (Reference::Name(whole), _) => {
            let is_here = known.number < crate::FOREIGN;
            is_here & !known.revoked() & (name::key(&known.name) == name::key(whole))
        }
        (Reference::Program(program), Some(Kind::System(runs))) => runs == *program,
        (
            Reference::Linked { link, account },
            Some(Kind::Foreign {
                link: over,
                account: theirs,
            }),
        ) => (over, theirs) == (*link, *account),
        _ => false,
    };
    let mut meant = accounts.iter().filter(is_it);
    let only = meant.next()?;
    meant.next().is_none().then_some(only)
}

fn listed(accounts: &[Known], which: &Which) -> Option<KnownPage> {
    let mut all = None;
    let chosen: Vec<Known> = match which {
        Which::Every => accounts.to_vec(),
        Which::Of(sort) => {
            let sorted: Vec<Known> = those(accounts, |known, kind| {
                !known.revoked() & (Sort::of(kind) == *sort)
            });
            all = Some(sorted.len() as u64);
            sorted
        }
        Which::Named { starts, programs } => {
            let somebody = those(accounts, |known, _| {
                !known.revoked() & (*programs | known.is_somebody())
            });
            name::found(somebody, starts)
        }
        Which::ManagedBy(by) => those(
            accounts,
            |_, kind| matches!(kind, Kind::Program { manager, .. } if manager == by),
        ),
        Which::RunBy(program) => those(
            accounts,
            |_, kind| matches!(kind, Kind::Program { script: Some(script), .. } if script.calls == *program),
        ),
        Which::Linked { link, name } => those(accounts, |known, kind| {
            let is_named = name.as_ref().is_none_or(|name| known.name == *name);
            is_named & matches!(kind, Kind::Foreign { link: over, .. } if over == link)
        }),
        Which::BlockedBy(_) => return None,
    };
    Some(in_one_page(chosen, all))
}

fn those(accounts: &[Known], chosen: impl Fn(&Known, &Kind) -> bool) -> Vec<Known> {
    let is_chosen = |known: &&Known| known.kind().is_some_and(|kind| chosen(known, &kind));
    accounts.iter().filter(is_chosen).cloned().collect()
}

fn in_one_page(accounts: Vec<Known>, all: Option<u64>) -> KnownPage {
    let accounts = PageRows {
        items: accounts.iter().map(Open::of).collect(),
        next: None,
    };
    KnownPage { accounts, all }
}

pub fn people(name: impl Fn(AccountNumber) -> String, query: &Query) -> Option<Reply> {
    let Query::Who { are } = query else {
        return None;
    };
    let person = |named: &Reference| match named {
        Reference::Account(number) => Some(Known::from(Profile {
            number: *number,
            name: name(*number),
            kind: Kind::User,
        })),
        _ => None,
    };
    let people: Vec<Known> = are.iter().filter_map(person).collect();
    found(&people, query)
}

/// What a network of these accounts answers: one whole, or a question for some of them.
pub fn held(accounts: &[Account], query: &Query) -> Option<Reply> {
    let one = |number: AccountNumber| accounts.iter().find(|account| account.number == number);
    let of_key = |key: &[u8]| accounts.iter().find(|account| account.holds(key));
    match query {
        Query::Get { number } => Some(Reply::Account(one(*number).cloned())),
        Query::OfKey { key } => Some(Reply::Number(of_key(key).map(|account| account.number))),
        Query::Profile { number } => Some(Reply::Profile(one(*number).map(Account::profile))),
        Query::Who { are } => {
            let numbered = |named: &Reference| match named {
                Reference::Key(key) => {
                    of_key(key).map_or(named.clone(), |holder| Reference::Account(holder.number))
                }
                _ => named.clone(),
            };
            let are = are.iter().map(numbered).collect();
            found(&known(accounts), &Query::Who { are })
        }
        _ => found(&known(accounts), query),
    }
}

fn known(accounts: &[Account]) -> Vec<Known> {
    accounts.iter().map(Known::of).collect()
}

#[derive(Default)]
struct Moderated {
    blocks: BTreeSet<(AccountNumber, AccountNumber)>,
    natures: BTreeMap<AccountNumber, Nature>,
    homes: BTreeMap<LinkId, String>,
    ephemeral: BTreeMap<Vec<u8>, ResourceAddress>,
    departures: BTreeMap<AccountNumber, u64>,
    guards: BTreeMap<AccountNumber, Vec<u8>>,
    guests_answered_by: Option<AccountNumber>,
}

impl Moderated {
    fn guards(&self, account: AccountNumber) -> PageResponse<Key> {
        let guard = |key: &Vec<u8>| Key {
            scheme: abi::Scheme::Ed25519,
            key: key.clone(),
            label: None,
            added_at: 0,
        };
        PageResponse {
            items: self.guards.get(&account).map(guard).into_iter().collect(),
            ..no_guards()
        }
    }

    fn ephemeral(&self, key: &[u8]) -> Option<EphemeralKey> {
        let place = self.ephemeral.get(key)?;
        Some(EphemeralKey {
            key: key.to_vec(),
            place: place.clone(),
            rights: Rights::Read,
            until: u64::MAX,
            by: None,
            at: 0,
        })
    }

    /// Whether what a guest says is for another agent than this one.
    fn goes_past(
        &self,
        profiles: &BTreeMap<AccountNumber, Profile>,
        (agent, from): &(AccountNumber, AccountNumber),
    ) -> bool {
        let from = profiles.get(from).map(|from| &from.kind);
        let is_a_guest = matches!(from, Some(Kind::Foreign { .. }));
        is_a_guest && self.guests_answered_by.is_some_and(|named| named != *agent)
    }

    fn departures(&self, account: AccountNumber) -> u64 {
        self.departures.get(&account).copied().unwrap_or_default()
    }

    fn known(&self, profile: Profile) -> Known {
        let departures = self.departures(profile.number);
        let Kind::Foreign { link, .. } = profile.kind else {
            return Known {
                departures,
                ..Known::from(profile)
            };
        };
        Known {
            departures,
            home: self.homes.get(&link).cloned(),
            nature: self.natures.get(&profile.number).map(Open::of),
            ..Known::from(profile)
        }
    }

    fn reads_for(
        &self,
        book: &Book,
        crosspond: Option<&ProgramId>,
        asker: Asker,
    ) -> Result<ReadsFor, Error> {
        let (asked, key) = match asker {
            Asker::Key(key) => (Asked::Account(key.clone()), key),
            Asker::Program {
                program,
                account: Some(account),
            } => (Asked::Runs { program, account }, Vec::new()),
            Asker::Program { program, .. } => (Asked::OfProgram(program), Vec::new()),
        };
        let account = match book.account_for(&asked, crosspond) {
            Err(refused) if refused.code == program::code::UNAUTHORIZED => None,
            told => told?,
        };
        let opened = self.ephemeral(&key);
        Ok(match (account, opened) {
            (Some(account), _) => ReadsFor::Account(account),
            (None, Some(opened)) => ReadsFor::Ephemeral(Open::of(&opened)),
            (None, None) => ReadsFor::Nobody,
        })
    }
}

fn answer(
    book: &Book,
    profiles: &BTreeMap<AccountNumber, Profile>,
    moderated: &Moderated,
    crosspond: Option<&ProgramId>,
    request: &[u8],
) -> Result<Vec<u8>, Error> {
    let everyone = || every(book, profiles, moderated);
    let one = |number| {
        let profile = profile_of(book, profiles, number)?;
        Some(moderated.known(profile))
    };
    let reply = match abi::decode(request).map_err(program::kernel::error_from)? {
        Query::OfKey { key } | Query::ReadsAs { key } => {
            Reply::Number(book.account_for(&Asked::Account(key), crosspond)?)
        }
        Query::ReadFor { asker } => {
            let read = moderated.reads_for(book, crosspond, asker)?;
            Reply::ReadFor(Open::of(&read))
        }
        Query::OfForeign { link, account } => Reply::Number(book.foreign_for(link, account)?),
        Query::Profile { number } => Reply::Profile(profile_of(book, profiles, number)),
        Query::Crossing { number } => {
            Reply::Crossing(one(number).and_then(crossing_of).map(Into::into))
        }
        Query::Who { are } => {
            let numbered = |named| match named {
                Reference::Key(key) => match book.keys.get(&key) {
                    Some(number) => Reference::Account(*number),
                    None => Reference::Key(key),
                },
                named => named,
            };
            let are = are.into_iter().map(numbered).collect();
            found(&everyone(), &Query::Who { are }).expect("a question for some accounts")
        }
        Query::Find {
            which: Which::BlockedBy(by),
            ..
        } => {
            let blocked = moderated.blocks.iter().filter(|(who, _)| *who == by);
            let blocked = blocked.filter_map(|(_, account)| one(*account)).collect();
            Reply::Listed(in_one_page(blocked, None))
        }
        asked @ Query::Find { .. } => {
            found(&everyone(), &asked).expect("a question for some accounts")
        }
        Query::Refuses { pairs, why } => {
            let holds = |pair: &(AccountNumber, AccountNumber)| match why {
                Refusal::Blocked => moderated.blocks.contains(pair),
                Refusal::Unanswered => moderated.goes_past(profiles, pair),
            };
            Reply::Refuses(pairs.iter().map(holds).collect())
        }
        Query::ActsAs {
            among,
            on: Ground::Under(by),
        } => {
            let up = acted_for(profiles, by);
            Reply::MayActFor(among.into_iter().filter(|at| up.contains(at)).collect())
        }
        Query::ActsAs { .. } => Reply::MayActFor(Vec::new()),
        Query::DoneBy { .. } => Reply::Sent(Vec::new()),
        Query::Guards { account, .. } => Reply::Guards(moderated.guards(account)),
        Query::GuestsAnsweredBy => Reply::Number(moderated.guests_answered_by),
        other => {
            return Err(Error::new(
                program::code::UNSUPPORTED,
                format!("no identity program is seated to answer {other:?}"),
            ));
        }
    };
    Ok(abi::encode(&reply))
}

#[derive(Default)]
struct Profiled {
    profiles: RefCell<BTreeMap<AccountNumber, Profile>>,
    moderated: RefCell<Moderated>,
}

impl IdentityAnswers for Profiled {
    fn answer(
        &self,
        book: &Book,
        crosspond: Option<&ProgramId>,
        request: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let (profiles, moderated) = (self.profiles.borrow(), self.moderated.borrow());
        answer(book, &profiles, &moderated, crosspond, request)
    }
}

fn profiled(chain: &MockChain) -> Rc<Profiled> {
    if let Some(profiled) = chain.identity_answers().and_then(mocked) {
        return profiled;
    }
    let profiled = Rc::new(Profiled::default());
    chain.answer_identity_with(profiled.clone());
    profiled
}

fn mocked(answers: Rc<dyn IdentityAnswers>) -> Option<Rc<Profiled>> {
    let any: Rc<dyn std::any::Any> = answers;
    any.downcast::<Profiled>().ok()
}

/// `key` is a guard of `account` from now on, in what [`answer_identity`] has a chain told.
pub fn guard(answers: Rc<dyn IdentityAnswers>, account: AccountNumber, key: &[u8]) {
    let profiled = mocked(answers).expect("the answers of answer_identity");
    let guards = &mut profiled.moderated.borrow_mut().guards;
    guards.insert(account, key.to_vec());
}

/// The identity program's profiles on a [`MockChain`] with no identity program seated: what
/// `Profile` and `Profiles` answer there, and what each profile's kind tells the kernel (a
/// program's account, who runs an agent, whether it acts).
pub trait Profiles {
    fn profile(&self, profile: Profile);
    fn profiles(&self) -> Vec<Profile>;
    fn block(&self, by: AccountNumber, account: AccountNumber);
    fn nature(&self, account: AccountNumber, nature: Nature);
    fn home(&self, link: LinkId, called: &str);
    /// Guests are answered by `agent` alone.
    fn answer_guests_by(&self, agent: AccountNumber);
    /// One of its keys goes.
    fn depart(&self, account: AccountNumber);
    fn departures(&self, account: AccountNumber) -> u64;
}

impl Profiles for MockChain {
    fn profile(&self, profile: Profile) {
        let program_of = |number: AccountNumber| match self.book().accounts.get(&number)? {
            Acts::System(program) => Some(program.clone()),
            Acts::User | Acts::Program { .. } | Acts::Foreign { .. } => None,
        };
        let acts = acts(&profile.kind, program_of);
        self.book_mut().accounts.insert(profile.number, acts);
        profiled(self)
            .profiles
            .borrow_mut()
            .insert(profile.number, profile);
    }

    fn profiles(&self) -> Vec<Profile> {
        let held = profiled(self);
        let held = held.profiles.borrow();
        everyone(&self.book(), &held)
    }

    fn block(&self, by: AccountNumber, account: AccountNumber) {
        let held = profiled(self);
        held.moderated.borrow_mut().blocks.insert((by, account));
    }

    fn nature(&self, account: AccountNumber, nature: Nature) {
        let held = profiled(self);
        held.moderated.borrow_mut().natures.insert(account, nature);
    }

    fn home(&self, link: LinkId, called: &str) {
        let held = profiled(self);
        let homes = &mut held.moderated.borrow_mut().homes;
        homes.insert(link, called.to_owned());
    }

    fn answer_guests_by(&self, agent: AccountNumber) {
        let held = profiled(self);
        held.moderated.borrow_mut().guests_answered_by = Some(agent);
    }

    fn depart(&self, account: AccountNumber) {
        let held = profiled(self);
        let departures = &mut held.moderated.borrow_mut().departures;
        *departures.entry(account).or_default() += 1;
    }

    fn departures(&self, account: AccountNumber) -> u64 {
        profiled(self).moderated.borrow().departures(account)
    }
}

/// The identity role over a fixed roster, seated as a [`program::MockHost`]'s sibling.
pub trait HostIdentity {
    fn identity(&self, roster: impl Into<Roster>) {
        self.moderated_identity(roster, &[]);
    }

    /// Beside the roster, who blocks whom.
    fn moderated_identity(
        &self,
        roster: impl Into<Roster>,
        blocks: &[(AccountNumber, AccountNumber)],
    );

    /// Beside the roster, a guard `key` of `account`'s.
    fn guarded_identity(&self, roster: impl Into<Roster>, account: AccountNumber, key: &[u8]);

    /// The frame of an op that `by` had done as `account` (`ActAs`), on a host whose identity says so.
    fn sent_for(&self, account: AccountNumber, by: AccountNumber, env: Env) -> Env;

    /// Beside the roster, each ephemeral key and the thing it lets whoever holds it read.
    fn identity_letting(
        &self,
        roster: impl Into<Roster>,
        keys: impl IntoIterator<Item = (Vec<u8>, ResourceAddress)>,
    );
}

impl HostIdentity for program::MockHost {
    fn moderated_identity(
        &self,
        roster: impl Into<Roster>,
        blocks: &[(AccountNumber, AccountNumber)],
    ) {
        let moderated = Moderated {
            blocks: blocks.iter().copied().collect(),
            ..Moderated::default()
        };
        seat(self, roster.into(), moderated);
    }

    fn identity_letting(
        &self,
        roster: impl Into<Roster>,
        keys: impl IntoIterator<Item = (Vec<u8>, ResourceAddress)>,
    ) {
        let moderated = Moderated {
            ephemeral: keys.into_iter().collect(),
            ..Moderated::default()
        };
        seat(self, roster.into(), moderated);
    }

    fn guarded_identity(&self, roster: impl Into<Roster>, account: AccountNumber, key: &[u8]) {
        let moderated = Moderated {
            guards: BTreeMap::from([(account, key.to_vec())]),
            ..Moderated::default()
        };
        seat(self, roster.into(), moderated);
    }

    fn sent_for(&self, account: AccountNumber, by: AccountNumber, env: Env) -> Env {
        const TICKET: u64 = 9;
        let role = program::MockHost::role(abi::role::IDENTITY);
        let mut host = self.borrow_mut();
        let others = host.siblings.remove(&role).expect("identity is seated");
        let done = DoneFor {
            account,
            by,
            op: NamedOp {
                program: env.program.clone(),
                op: String::new(),
            },
            time: env.time,
            height: env.height,
        };
        let done = abi::encode(&Reply::Sent(vec![Open::of(&done)]));
        let knows: program::Sibling = Box::new(move |env, asked| match abi::decode(asked) {
            Ok(Query::DoneBy { ops }) if ops == [Ran::Now(TICKET)] => Ok(done.clone()),
            _ => others(env, asked),
        });
        host.siblings.insert(role, knows);
        Env {
            origin: Origin::Signed(Vec::new()),
            sender: Some(Principal::Account(account)),
            cause: Cause::Call { ticket: TICKET },
            ..env
        }
    }
}

fn seat(host: &program::MockHost, roster: Roster, moderated: Moderated) {
    let answer: program::Sibling = Box::new(move |_, request| {
        answer(&roster.book(), &roster.profiles, &moderated, None, request)
    });
    host.borrow_mut()
        .siblings
        .insert(program::MockHost::role(abi::role::IDENTITY), answer);
}

pub fn answer_identity(chain: &MockChain) {
    profiled(chain);
}
