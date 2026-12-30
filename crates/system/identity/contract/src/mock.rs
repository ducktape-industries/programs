//! The identity role for a native test: profiles over a `MockChain`'s book, or a roster a test
//! seats as a sibling, answered as identity answers any asker.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use abi::kernel::identity::Read as Asked;
use abi::open::{Later, Open};
use program::{
    Acts, Book, Cause, Env, Error, IdentityAnswers, MockChain, Origin, Principal, ProgramId,
};
use store::{PageResponse, PageRows};

use crate::{
    Account, AccountNumber, Card, Category, Control, Crossing, EphemeralKey, Face, Key, Kind, Life,
    LinkId, Nature, Profile, Query, Reference, Reply, ResourceAddress, Rights, Sort, Standing,
    name,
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

fn crossing_of(
    book: &Book,
    profiles: &BTreeMap<AccountNumber, Profile>,
    moderated: &Moderated,
    number: AccountNumber,
) -> Option<Crossing> {
    let profile = profile_of(book, profiles, number)?;
    let nature = match profile.kind {
        Kind::User => Nature::Person,
        Kind::System(_) => Nature::Program,
        Kind::Program {
            category: Category::Resource,
            standing,
            ..
        } => Nature::Resource { standing },
        Kind::Program {
            category: Category::Computer,
            standing,
            ..
        } => Nature::Node { standing },
        Kind::Program { standing, .. } => Nature::Agent { standing },
        Kind::Foreign { .. } => *moderated.natures.get(&number)?,
    };
    Some(Crossing {
        name: profile.name,
        avatar: None,
        updated_at: 0,
        nature: nature.into(),
        keys: Default::default(),
    })
}

fn acts_for(
    profiles: &BTreeMap<AccountNumber, Profile>,
    account: AccountNumber,
    any_of: &[AccountNumber],
) -> bool {
    let mut met = BTreeSet::new();
    let mut next = Some(account);
    while let Some(at) = next.filter(|at| met.insert(*at)) {
        let (standing, manager) = match profiles.get(&at).map(|held| &held.kind) {
            Some(Kind::Program {
                standing, manager, ..
            }) => (*standing, Some(*manager)),
            _ => (Standing::Active, None),
        };
        if standing != Standing::Active {
            return false;
        }
        if any_of.contains(&at) {
            return true;
        }
        next = manager;
    }
    false
}

fn every(book: &Book, profiles: &BTreeMap<AccountNumber, Profile>) -> Vec<Profile> {
    let mut numbers: Vec<AccountNumber> = book.accounts.keys().copied().collect();
    numbers.extend(profiles.keys().copied());
    numbers.sort_unstable();
    numbers.dedup();
    (numbers.into_iter())
        .filter_map(|number| profile_of(book, profiles, number))
        .collect()
}

fn in_one_page(faces: impl Iterator<Item = Face>) -> Reply {
    Reply::Found(PageRows {
        items: faces.map(Into::into).collect(),
        next: None,
    })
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

pub fn found(accounts: &[Face], query: &Query) -> Option<Reply> {
    match query {
        Query::Faces { accounts: asked } => {
            let of = |number: &AccountNumber| {
                let face = accounts.iter().find(|face| face.number == *number);
                face.cloned().map(Into::into)
            };
            Some(Reply::Faces(asked.iter().map(of).collect()))
        }
        Query::Named {
            starts, programs, ..
        } => {
            let chosen = |face: &&Face| !face.revoked & (*programs | face.is_somebody());
            let chosen = accounts.iter().filter(chosen).cloned();
            let found = name::found(chosen, starts);
            Some(in_one_page(found.into_iter()))
        }
        Query::Among { sort, .. } => Some(in_one_page(sorted(accounts, *sort).cloned())),
        Query::Count { sort } => Some(Reply::Count(sorted(accounts, *sort).count() as u64)),
        Query::HadSent { .. } => Some(Reply::Sent(Vec::new())),
        Query::MayCount { .. } => Some(Reply::MayCount(true)),
        Query::MayActFor { .. } | Query::AgreedTo { .. } => Some(Reply::MayActFor(Vec::new())),
        _ => None,
    }
}

pub fn people(name: impl Fn(AccountNumber) -> String, query: &Query) -> Option<Reply> {
    let Query::Faces { accounts } = query else {
        return None;
    };
    let person = |number: &AccountNumber| Profile {
        number: *number,
        name: name(*number),
        kind: Kind::User,
    };
    let people: Vec<Face> = accounts.iter().map(person).map(Face::from).collect();
    found(&people, query)
}

pub fn held(accounts: &[Account], query: &Query) -> Option<Reply> {
    let one = |number: AccountNumber| {
        let mut held = accounts.iter();
        held.find(|account| account.number == number)
    };
    let of_key = |key: &[u8]| {
        let mut held = accounts.iter();
        let held = held.find(|account| account.holds(key));
        held.map(|account| account.number)
    };
    match query {
        Query::Get { number } => Some(Reply::Account(one(*number).cloned())),
        Query::OfKey { key } => Some(Reply::Number(of_key(key))),
        Query::Profile { number } => Some(Reply::Profile(one(*number).map(Account::profile))),
        Query::Status { .. } => Some(Reply::Status(None)),
        Query::Managed { by, .. } => {
            let managed = accounts.iter().filter(|account| {
                let Kind::Program { manager, .. } = account.kind() else {
                    return false;
                };
                manager == *by
            });
            Some(Reply::Accounts(PageResponse {
                height: 0,
                items: managed.cloned().collect(),
                next: None,
            }))
        }
        Query::Resolve { references } => {
            let of = |reference: &Reference| match reference {
                Reference::Account(number) => one(*number).map(|account| account.number),
                Reference::Key(key) => of_key(key),
                Reference::Name(name) => {
                    holder(accounts.iter().map(Account::profile).collect(), name)
                }
            };
            Some(Reply::Resolved(references.iter().map(of).collect()))
        }
        _ => {
            let faces: Vec<Face> = accounts.iter().map(Account::face).collect();
            found(&faces, query)
        }
    }
}

fn sorted(accounts: &[Face], sort: Sort) -> impl Iterator<Item = &Face> {
    let of_it = move |face: &&Face| !face.revoked && Sort::of(&face.kind) == sort;
    accounts.iter().filter(of_it)
}

fn holder(profiles: Vec<Profile>, whole: &str) -> Option<AccountNumber> {
    let mut holders = (profiles.into_iter())
        .map(Face::from)
        .filter(|face| !face.revoked && face.number < crate::FOREIGN)
        .filter(|face| name::key(&face.name) == name::key(whole));
    let holder = holders.next()?;
    holders.next().is_none().then_some(holder.number)
}

#[derive(Default)]
struct Moderated {
    blocks: BTreeSet<(AccountNumber, AccountNumber)>,
    operators: BTreeSet<AccountNumber>,
    natures: BTreeMap<AccountNumber, Nature>,
    homes: BTreeMap<LinkId, String>,
    ephemeral: BTreeMap<Vec<u8>, ResourceAddress>,
}

impl Moderated {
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

    fn face(&self, profile: Profile) -> Face {
        let home = match profile.kind {
            Kind::Foreign { link, .. } => self.homes.get(&link).cloned(),
            Kind::User | Kind::Program { .. } | Kind::System(_) => None,
        };
        Face {
            home: Later(home),
            ..Face::from(profile)
        }
    }
}

fn answer(
    book: &Book,
    profiles: &BTreeMap<AccountNumber, Profile>,
    moderated: &Moderated,
    crosspond: Option<&ProgramId>,
    request: &[u8],
) -> Result<Vec<u8>, Error> {
    let reply = match abi::decode(request).map_err(program::kernel::error_from)? {
        Query::OfKey { key } | Query::ReadsAs { key } | Query::FirstAccountOf { key } => {
            Reply::Number(book.account_for(&Asked::Account(key), crosspond)?)
        }
        Query::OfProgram { program } => {
            Reply::Number(book.account_for(&Asked::OfProgram(program), crosspond)?)
        }
        Query::Runs { program, account } => {
            Reply::Number(book.account_for(&Asked::Runs { program, account }, crosspond)?)
        }
        Query::OfForeign { link, account } => Reply::Number(book.foreign_for(link, account)?),
        Query::Profile { number } => Reply::Profile(profile_of(book, profiles, number)),
        Query::Crossing { number } => {
            Reply::Crossing(crossing_of(book, profiles, moderated, number).map(Into::into))
        }
        Query::HomeCard { number } => {
            let crossing = crossing_of(book, profiles, moderated, number);
            Reply::HomeCard(crossing.and_then(|crossing| crossing.home_card()))
        }
        Query::Being { number } => {
            let crossing = crossing_of(book, profiles, moderated, number);
            let card = crossing.and_then(|crossing| crossing.home_card());
            Reply::Being(card.map(|card| card.being))
        }
        Query::Profiles { after, limit } => {
            let mut page: Vec<Profile> = every(book, profiles)
                .into_iter()
                .filter(|profile| after.is_none_or(|after| profile.number > after))
                .collect();
            let limit = limit.max(1) as usize;
            let more = page.len() > limit;
            page.truncate(limit);
            let next = page.last().filter(|_| more).map(|profile| profile.number);
            Reply::Profiles {
                profiles: page,
                next,
            }
        }
        Query::Resolve { references } => {
            let resolve = |reference| match reference {
                Reference::Account(number) => {
                    Ok(profile_of(book, profiles, number).map(|profile| profile.number))
                }
                Reference::Key(key) => book.account_for(&Asked::Account(key), crosspond),
                Reference::Name(name) => Ok(holder(every(book, profiles), &name)),
            };
            let resolved: Result<_, Error> = references.into_iter().map(resolve).collect();
            Reply::Resolved(resolved?)
        }
        asked @ (Query::Faces { .. }
        | Query::Named { .. }
        | Query::Among { .. }
        | Query::Count { .. }) => {
            let faces: Vec<Face> = (every(book, profiles).into_iter())
                .map(|profile| moderated.face(profile))
                .collect();
            found(&faces, &asked).expect("a question for some accounts")
        }
        Query::RunBy { program, .. } => {
            let run = |held: &Profile| match &held.kind {
                Kind::Program {
                    script: Some(script),
                    ..
                } => script.calls == program,
                _ => false,
            };
            in_one_page(
                every(book, profiles)
                    .into_iter()
                    .filter(run)
                    .map(Face::from),
            )
        }
        Query::Blocks { pairs } => Reply::Blocks(
            (pairs.iter())
                .map(|pair| moderated.blocks.contains(pair))
                .collect(),
        ),
        Query::Blocked { by, .. } => {
            let blocked = moderated.blocks.iter().filter(|(who, _)| *who == by);
            let listed = |&(_, account): &(AccountNumber, AccountNumber)| {
                let held = profiles.get(&account);
                let card = Card {
                    name: held.map(|held| held.name.clone()).unwrap_or_default(),
                    avatar: None,
                    bio: None,
                    updated_at: 0,
                };
                (account, card)
            };
            Reply::Blocked(PageResponse {
                height: 0,
                items: blocked.map(listed).collect(),
                next: None,
            })
        }
        Query::Managed { by, .. } => Reply::Accounts(PageResponse {
            height: 0,
            items: (profiles.values())
                .filter_map(|held| managed(held, by))
                .collect(),
            next: None,
        }),
        Query::ActsFor { account, any_of } => Reply::ActsFor(acts_for(profiles, account, &any_of)),
        Query::Standings { accounts } => {
            let standing = |number| match profile_of(book, profiles, number)?.kind {
                Kind::Program { standing, .. } => Some(standing),
                Kind::User | Kind::System(_) | Kind::Foreign { .. } => Some(Standing::Active),
            };
            Reply::Standings(accounts.into_iter().map(standing).collect())
        }
        Query::EphemeralKey { key } => {
            Reply::EphemeralKey(moderated.ephemeral(&key).map(|held| Open::of(&held)))
        }
        Query::Operates { account } => Reply::Operates(moderated.operators.contains(&account)),
        Query::MayActFor { .. } | Query::AgreedTo { .. } | Query::ToName { .. } => {
            Reply::MayActFor(Vec::new())
        }
        Query::MayCount { .. } => Reply::MayCount(true),
        Query::Guards { .. } => Reply::Guards(PageResponse {
            height: 0,
            items: Vec::new(),
            next: None,
        }),
        Query::SentBy { .. } => Reply::Number(None),
        Query::HadSent { .. } => Reply::Sent(Vec::new()),
        Query::AgreedAhead { .. } => Reply::AgreedAhead(None),
        Query::Operators { .. } => Reply::Operators(PageResponse {
            height: 0,
            items: moderated.operators.iter().copied().collect(),
            next: None,
        }),
        other => {
            return Err(Error::new(
                program::code::UNSUPPORTED,
                format!("no identity program is seated to answer {other:?}"),
            ));
        }
    };
    Ok(abi::encode(&reply))
}

fn managed(held: &Profile, by: AccountNumber) -> Option<Account> {
    let Kind::Program {
        manager,
        category,
        standing,
        script,
    } = &held.kind
    else {
        return None;
    };
    let life = match standing {
        Standing::Active => Life::Active { keys: Vec::new() },
        Standing::Suspended => Life::Suspended { keys: Vec::new() },
        Standing::Revoked => Life::Revoked,
    };
    let control = Control::Program {
        manager: *manager,
        category: *category,
        life,
        script: script.clone(),
    };
    let card = Card {
        name: held.name.clone(),
        avatar: None,
        bio: None,
        updated_at: 0,
    };
    (*manager == by).then_some(Account {
        number: held.number,
        card,
        control,
    })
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
    if let Some(answers) = chain.identity_answers() {
        let any: Rc<dyn std::any::Any> = answers;
        if let Ok(profiled) = any.downcast::<Profiled>() {
            return profiled;
        }
    }
    let profiled = Rc::new(Profiled::default());
    chain.answer_identity_with(profiled.clone());
    profiled
}

/// The identity program's profiles on a [`MockChain`] with no identity program seated: what
/// `Profile` and `Profiles` answer there, and what each profile's kind tells the kernel (a
/// program's account, who runs an agent, whether it acts).
pub trait Profiles {
    fn profile(&self, profile: Profile);
    fn profiles(&self) -> Vec<Profile>;
    fn block(&self, by: AccountNumber, account: AccountNumber);
    fn operate(&self, account: AccountNumber);
    fn nature(&self, account: AccountNumber, nature: Nature);
    fn home(&self, link: LinkId, called: &str);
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
        every(&self.book(), &held)
    }

    fn block(&self, by: AccountNumber, account: AccountNumber) {
        let held = profiled(self);
        held.moderated.borrow_mut().blocks.insert((by, account));
    }

    fn operate(&self, account: AccountNumber) {
        let held = profiled(self);
        held.moderated.borrow_mut().operators.insert(account);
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
}

/// The identity role over a fixed roster, seated as a [`program::MockHost`]'s sibling.
pub trait HostIdentity {
    fn identity(&self, roster: impl Into<Roster>) {
        self.moderated_identity(roster, &[], &[]);
    }

    fn moderated_identity(
        &self,
        roster: impl Into<Roster>,
        blocks: &[(AccountNumber, AccountNumber)],
        operators: &[AccountNumber],
    );

    /// The frame of an op that `by` had sent as `account` (`ActFor`), on a host whose identity says so.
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
        operators: &[AccountNumber],
    ) {
        let moderated = Moderated {
            blocks: blocks.iter().copied().collect(),
            operators: operators.iter().copied().collect(),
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

    fn sent_for(&self, account: AccountNumber, by: AccountNumber, env: Env) -> Env {
        const TICKET: u64 = 9;
        let role = program::MockHost::role(abi::role::IDENTITY);
        let mut host = self.borrow_mut();
        let others = host.siblings.remove(&role).expect("identity is seated");
        let knows: program::Sibling = Box::new(move |env, asked| match abi::decode(asked) {
            Ok(Query::SentBy { ticket: TICKET }) => Ok(abi::encode(&Reply::Number(Some(by)))),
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
