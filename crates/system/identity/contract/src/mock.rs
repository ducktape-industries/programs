//! The identity role for a native test: profiles over a `MockChain`'s book, or a roster a test
//! seats as a sibling, answered as identity answers any asker.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use abi::kernel::identity::Read as Asked;
use program::{Acts, Book, Error, IdentityAnswers, MockChain, ProgramId};

use crate::{AccountNumber, Crossing, Kind, Nature, Profile, Query, Reply, Standing};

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
    pub fn book(&self) -> Book {
        Book {
            keys: self.keys.clone(),
            accounts: (self.profiles.values())
                .map(|profile| (profile.number, acts(&profile.kind)))
                .collect(),
        }
    }
}

pub fn acts(kind: &Kind) -> Acts {
    match kind {
        Kind::User => Acts::User,
        Kind::System(program) => Acts::System(program.clone()),
        Kind::Program {
            script, standing, ..
        } => Acts::Program {
            calls: script.as_ref().map(|script| script.calls.clone()),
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
    answer(&roster.book(), &roster.profiles, crosspond, request)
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
    number: AccountNumber,
) -> Option<Crossing> {
    let profile = profile_of(book, profiles, number)?;
    let nature = match profile.kind {
        Kind::User => Nature::Person,
        Kind::System(_) => Nature::Program,
        Kind::Program { standing, .. } => Nature::Agent { standing },
        Kind::Foreign { .. } => return None,
    };
    Some(Crossing {
        name: profile.name,
        avatar: None,
        updated_at: 0,
        nature: nature.into(),
    })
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

fn answer(
    book: &Book,
    profiles: &BTreeMap<AccountNumber, Profile>,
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
            Reply::Crossing(crossing_of(book, profiles, number).map(Into::into))
        }
        Query::HomeCard { number } => {
            let crossing = crossing_of(book, profiles, number);
            Reply::HomeCard(crossing.and_then(|crossing| crossing.home_card()))
        }
        Query::Being { number } => {
            let crossing = crossing_of(book, profiles, number);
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
        other => {
            return Err(Error::new(
                program::code::UNSUPPORTED,
                format!("no identity program is seated to answer {other:?}"),
            ));
        }
    };
    Ok(abi::encode(&reply))
}

struct Profiled(RefCell<BTreeMap<AccountNumber, Profile>>);

impl IdentityAnswers for Profiled {
    fn answer(
        &self,
        book: &Book,
        crosspond: Option<&ProgramId>,
        request: &[u8],
    ) -> Result<Vec<u8>, Error> {
        answer(book, &self.0.borrow(), crosspond, request)
    }
}

fn profiled(chain: &MockChain) -> Rc<Profiled> {
    if let Some(answers) = chain.identity_answers() {
        let any: Rc<dyn std::any::Any> = answers;
        if let Ok(profiled) = any.downcast::<Profiled>() {
            return profiled;
        }
    }
    let profiled = Rc::new(Profiled(RefCell::default()));
    chain.answer_identity_with(profiled.clone());
    profiled
}

/// The identity program's profiles on a [`MockChain`] with no identity program seated: what
/// `Profile` and `Profiles` answer there, and what each profile's kind tells the kernel (a
/// program's account, who runs an agent, whether it acts).
pub trait Profiles {
    fn profile(&self, profile: Profile);
    fn profiles(&self) -> Vec<Profile>;
}

impl Profiles for MockChain {
    fn profile(&self, profile: Profile) {
        self.book_mut()
            .accounts
            .insert(profile.number, acts(&profile.kind));
        profiled(self)
            .0
            .borrow_mut()
            .insert(profile.number, profile);
    }

    fn profiles(&self) -> Vec<Profile> {
        let held = profiled(self);
        let held = held.0.borrow();
        every(&self.book(), &held)
    }
}

/// The identity role over a fixed roster, seated as a [`program::MockHost`]'s sibling.
pub trait HostIdentity {
    fn identity(&self, roster: impl Into<Roster>);
}

impl HostIdentity for program::MockHost {
    fn identity(&self, roster: impl Into<Roster>) {
        let roster = roster.into();
        let answer: program::Sibling = Box::new(move |_, request| identity_role(&roster, request));
        self.borrow_mut()
            .siblings
            .insert(program::MockHost::role(abi::role::IDENTITY), answer);
    }
}

pub fn answer_identity(chain: &MockChain) {
    profiled(chain);
}
