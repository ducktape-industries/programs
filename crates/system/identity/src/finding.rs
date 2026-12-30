//! The accounts by name and by the program that runs them: a search reads the accounts it finds
//! and no others.

use std::collections::BTreeMap;

use ::program::{Error, ExecCtx, ProgramId, QueryCtx};
use abi::open::Open;
use identity_contract::{KnownPage, name};
use identity_role::{first_two, told_apart};
use store::found::{FoundBy, FoundLink};
use store::{Counted, Indexed, Set};

use crate::devices::KEYS_GONE;
use crate::rules::{
    self, ACCOUNTS, CROSSINGS, FOREIGN_NAMED, MANAGED, NAMES, STATUSES, narrowed_to,
};
use crate::{
    Account, AccountNumber, Control, Face, Kind, Known, LinkId, Ownership, PageRequest,
    PageResponse, Reference, Sort, Which,
};

const WHOLE: u8 = 0;
const FROM_A_LATER_WORD: u8 = 1;

/// What is left of a name from one of its words on, whether that is the whole name, and whose it is.
type Word = (String, u8, AccountNumber);

pub(crate) const BY_NAME: Set<Word> = Set::new("by-name/");
pub(crate) const RUN_BY: Set<(ProgramId, AccountNumber)> = Set::new("run-by/");
pub(crate) const AMONG: Counted<u8, AccountNumber> = Counted::new("among/", "among-count/");
pub(crate) const LISTED: Indexed = Indexed::new("accounts-listed");
pub(crate) const NAMED: Indexed = Indexed::new("accounts-called");

/// What crosspond calls each linked network, asked once in a run however many accounts are of it.
#[derive(Default)]
struct Homes(BTreeMap<u64, Option<String>>);

impl Homes {
    fn of(&mut self, ctx: &QueryCtx, kind: &Kind) -> Result<Option<String>, Error> {
        let Kind::Foreign { link, .. } = kind else {
            return Ok(None);
        };
        if let Some(home) = self.0.get(link) {
            return Ok(home.clone());
        }
        let home = crosspond_trait::called(ctx, *link)?;
        self.0.insert(*link, home.clone());
        Ok(home)
    }
}

pub(crate) fn called(ctx: &QueryCtx, account: &Account) -> Result<String, Error> {
    called_from(ctx, &mut Homes::default(), account)
}

/// With its number beside the name wherever another account goes by the same one.
pub(crate) fn called_apart(ctx: &QueryCtx, account: &Account) -> Result<String, Error> {
    let called = called(ctx, account)?;
    let found = found(ctx, &called, true, first_two())?;
    Ok(told_apart(called, account.number, found.items))
}

fn called_from(ctx: &QueryCtx, homes: &mut Homes, account: &Account) -> Result<String, Error> {
    let known = Known {
        home: homes.of(ctx, &account.kind())?,
        ..Known::of(account)
    };
    Ok(known.called())
}

fn words(ctx: &QueryCtx, homes: &mut Homes, account: &Account) -> Result<Vec<Word>, Error> {
    if account.revoked() {
        return Ok(Vec::new());
    }
    let name = name::key(&called_from(ctx, homes, account)?);
    let words = name::words(&name).enumerate();
    Ok(words
        .map(|(at, rest)| {
            let whole = if at == 0 { WHOLE } else { FROM_A_LATER_WORD };
            (rest.to_owned(), whole, account.number)
        })
        .collect())
}

fn runner(account: &Account) -> Option<&ProgramId> {
    match &account.control {
        Control::Program {
            script: Some(script),
            ..
        } => Some(&script.calls),
        _ => None,
    }
}

fn sort(account: &Account) -> Option<Sort> {
    (!account.revoked()).then(|| Sort::of(&account.kind()))
}

pub(crate) fn keep(ctx: &ExecCtx, account: &Account) -> Result<(), Error> {
    let mut homes = Homes::default();
    let was = ACCOUNTS.get(ctx, &account.number)?;
    let held = was.as_ref().map(|was| words(ctx, &mut homes, was));
    let held = held.transpose()?.unwrap_or_default();
    let now = words(ctx, &mut homes, account)?;
    for gone in held.iter().filter(|word| !now.contains(word)) {
        BY_NAME.remove(ctx, gone);
    }
    if let Some(ran) = was.as_ref().and_then(runner) {
        RUN_BY.remove(ctx, &(NAMES.stored(ctx, ran)?, account.number));
    }
    let moved_from = (was.as_ref().and_then(sort)).filter(|held| sort(account) != Some(*held));
    if let Some(held) = moved_from {
        AMONG.keep(ctx, &(held as u8, account.number), false)?;
    }
    for word in &now {
        BY_NAME.insert(ctx, word);
    }
    list(ctx, account)?;
    ACCOUNTS.put(ctx, &account.number, account);
    Ok(())
}

fn list(ctx: &ExecCtx, account: &Account) -> Result<(), Error> {
    if let Some(runs) = runner(account) {
        RUN_BY.insert(ctx, &(NAMES.stored(ctx, runs)?, account.number));
    }
    if let Some(sort) = sort(account) {
        AMONG.keep(ctx, &(sort as u8, account.number), true)?;
    }
    Ok(())
}

pub(crate) fn list_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    LISTED.page(ctx, &ACCOUNTS, limit, |_, account| list(ctx, &account))
}

pub(crate) fn name_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    let mut homes = Homes::default();
    NAMED.page(ctx, &ACCOUNTS, limit, |_, account| {
        for word in words(ctx, &mut homes, &account)? {
            BY_NAME.insert(ctx, &word);
        }
        Ok(())
    })
}

fn every_word(ctx: &QueryCtx) -> Result<impl Iterator<Item = Word>, Error> {
    let mut homes = Homes::default();
    let accounts = ACCOUNTS.all(ctx)?.into_iter();
    let words = accounts.map(|(_, account)| words(ctx, &mut homes, &account));
    let words: Vec<Vec<Word>> = words.collect::<Result<_, Error>>()?;
    Ok(words.into_iter().flatten())
}

pub(crate) fn holder(ctx: &QueryCtx, whole: &str) -> Result<Option<AccountNumber>, Error> {
    let name = name::key(whole);
    let holders = match NAMED.whole(ctx)? {
        true => {
            let two = BY_NAME.prefix_of(&(name, WHOLE)).limit(2);
            BY_NAME.scan(ctx, two)?
        }
        false => every_word(ctx)?
            .filter(|(held, whole, _)| *whole == WHOLE && *held == name)
            .collect(),
    };
    let mut here = holders
        .into_iter()
        .map(|(_, _, number)| number)
        .filter(|number| *number < crate::FOREIGN);
    match (here.next(), here.next()) {
        (Some(only), None) => Ok(Some(only)),
        _ => Ok(None),
    }
}

/// The accounts a list is of, each as `Who` tells it, and how many there are where that is counted.
pub(crate) fn find(ctx: &QueryCtx, which: Which, page: PageRequest) -> Result<KnownPage, Error> {
    let all = match which {
        Which::Of(sort) => Some(count(ctx, sort)?),
        _ => None,
    };
    let accounts = match which {
        Which::Every => {
            let every = ACCOUNTS.range(ctx, &page)?;
            told(ctx, every.map(|(number, _)| number))?
        }
        Which::Of(sort) => told(ctx, among(ctx, sort, &page)?)?,
        Which::Named { starts, programs } => found(ctx, &starts, programs, page)?,
        Which::ManagedBy(by) => {
            let managed = MANAGED.range_of(ctx, &by, &page)?;
            told(ctx, managed.map(|(_, number)| number))?
        }
        Which::RunBy(program) => told(ctx, run_by(ctx, &program, &page)?)?,
        Which::Linked { link, name } => told(ctx, linked(ctx, link, name, &page)?)?,
        Which::BlockedBy(by) => told(ctx, crate::blocks::blocked_by(ctx, by, &page)?)?,
    };
    let accounts = accounts.map(|known| Open::of(&known)).into();
    Ok(KnownPage { accounts, all })
}

pub(crate) fn found(
    ctx: &QueryCtx,
    starts: &str,
    programs: bool,
    mut page: PageRequest,
) -> Result<PageResponse<Known>, Error> {
    let starts = name::key(starts);
    let prefix = BY_NAME.starting(&starts);
    let unlisted = match NAMED.whole(ctx)? {
        true => None,
        false => {
            let found = every_word(ctx)?.filter(|(rest, _, _)| rest.starts_with(&starts));
            let mut found: Vec<Word> = found.collect();
            found.sort();
            Some(found)
        }
    };
    let mut homes = Homes::default();
    let mut shown = Vec::new();
    loop {
        let listing = page.listing(ctx, prefix.clone())?;
        let words = match &unlisted {
            None => BY_NAME.scan(ctx, listing.scan_ahead(&prefix))?,
            Some(words) => words.clone(),
        };
        let found = listing.reply(words.into_iter().map(|word| (BY_NAME.key(&word), word)));
        let before = shown.len();
        for (rest, _, number) in found.items {
            let Some(known) = known(ctx, &mut homes, number)? else {
                continue;
            };
            let name = name::key(&known.called());
            let first = name::words(&name).find(|rest| rest.starts_with(&starts));
            if (programs | known.is_somebody()) & (first == Some(rest.as_str())) {
                shown.push(known);
            }
        }
        let left = listing.limit() - (shown.len() - before) as u64;
        if (left == 0) | found.next.is_none() {
            return Ok(PageResponse {
                height: found.height,
                items: shown,
                next: found.next,
            });
        }
        page = PageRequest::resume(found.next, left);
    }
}

fn sort_of(known: &Known) -> Option<Sort> {
    known.kind().as_ref().map(Sort::of)
}

pub(crate) fn links(
    ctx: &QueryCtx,
    typed: &str,
    page: PageRequest,
) -> Result<PageResponse<FoundLink>, Error> {
    let program = &ctx.env().program;
    Ok(found(ctx, typed, false, page)?.filter_map(|known| {
        let beside = match sort_of(&known)? {
            Sort::Agent => "Agent",
            Sort::Person => "Person",
            Sort::Linked => "On a linked network",
            Sort::Program => "Program",
            Sort::Computer => "Computer",
        };
        Some(FoundLink {
            address: ducklink::path(program, &[&known.number.to_string()])?,
            name: known.called(),
            beside: beside.to_owned(),
            by: FoundBy::Name,
        })
    }))
}

pub(crate) fn run_by(
    ctx: &QueryCtx,
    program: &str,
    page: &PageRequest,
) -> Result<PageResponse<AccountNumber>, Error> {
    let program = NAMES.stored(ctx, program)?;
    let run = match LISTED.whole(ctx)? {
        true => RUN_BY.range_of(ctx, &program, page)?,
        false => {
            let listing = page.listing(ctx, RUN_BY.key(&program))?;
            let mut run = Vec::new();
            for (number, account) in ACCOUNTS.all(ctx)? {
                let runs = runner(&account).map(|runs| NAMES.stored(ctx, runs));
                if runs.transpose()?.as_ref() == Some(&program) {
                    let row = (program.clone(), number);
                    run.push((RUN_BY.key(&row), row));
                }
            }
            listing.reply(run)
        }
    };
    Ok(run.map(|(_, number)| number))
}

fn linked(
    ctx: &QueryCtx,
    link: LinkId,
    name: Option<String>,
    page: &PageRequest,
) -> Result<PageResponse<AccountNumber>, Error> {
    let users = match name {
        Some(name) => FOREIGN_NAMED.range_of(ctx, &(link, name), page)?,
        None => FOREIGN_NAMED.range_of(ctx, &link, page)?,
    };
    Ok(users.map(|(_, _, number)| number))
}

pub(crate) fn among(
    ctx: &QueryCtx,
    of: Sort,
    page: &PageRequest,
) -> Result<PageResponse<AccountNumber>, Error> {
    let pairs = AMONG.pairs();
    let found = match LISTED.whole(ctx)? {
        true => pairs.range_of(ctx, &(of as u8), page)?,
        false => {
            let accounts = ACCOUNTS.all(ctx)?.into_iter();
            let sorted = accounts.filter(|(_, account)| sort(account) == Some(of));
            let rows = sorted.map(|(number, _)| (of as u8, number));
            let listing = page.listing(ctx, pairs.key(&(of as u8)))?;
            listing.reply(rows.map(|row| (pairs.key(&row), row)))
        }
    };
    Ok(found.map(|(_, number)| number))
}

pub(crate) fn count(ctx: &QueryCtx, of: Sort) -> Result<u64, Error> {
    if LISTED.whole(ctx)? {
        return AMONG.count(ctx, &(of as u8));
    }
    let accounts = ACCOUNTS.all(ctx)?;
    let sorted = accounts
        .iter()
        .filter(|(_, account)| sort(account) == Some(of));
    Ok(sorted.count() as u64)
}

pub(crate) fn told(
    ctx: &QueryCtx,
    numbers: PageResponse<AccountNumber>,
) -> Result<PageResponse<Known>, Error> {
    let mut homes = Homes::default();
    let mut told = Vec::new();
    for number in numbers.items {
        told.extend(known(ctx, &mut homes, number)?);
    }
    Ok(PageResponse {
        height: numbers.height,
        items: told,
        next: numbers.next,
    })
}

pub(crate) fn who(ctx: &QueryCtx, are: &[Reference]) -> Result<Vec<Option<Open<Known>>>, Error> {
    let mut homes = Homes::default();
    let who = are.iter().map(|named| {
        let known = match rules::resolve(ctx, named)? {
            Some(number) => known(ctx, &mut homes, number)?,
            None => None,
        };
        Ok(known.as_ref().map(Open::of))
    });
    who.collect()
}

pub(crate) fn faces(
    ctx: &QueryCtx,
    accounts: &[AccountNumber],
) -> Result<Vec<Option<Open<Face>>>, Error> {
    let mut homes = Homes::default();
    let known = (accounts.iter()).map(|number| known(ctx, &mut homes, *number));
    known.map(|known| Ok(known?.and_then(face))).collect()
}

pub(crate) fn face(known: Known) -> Option<Open<Face>> {
    Face::of(known).map(Open::from)
}

fn known(ctx: &QueryCtx, homes: &mut Homes, number: AccountNumber) -> Result<Option<Known>, Error> {
    let Some(account) = rules::shown(ctx, number)? else {
        return Ok(None);
    };
    let itself = Known::of(&account);
    let nature = match account.control {
        Control::Foreign { .. } => {
            let card = CROSSINGS.get(ctx, &number)?.and_then(|card| card.read());
            card.map(|card| card.nature)
        }
        _ => itself.nature,
    };
    let answers = match account.control {
        Control::Program { .. } => Some(narrowed_to(ctx, number)?.unwrap_or(Ownership::Anyone)),
        _ => None,
    };
    let known = Known {
        looks: rules::looks(ctx, number)?,
        status: STATUSES.get(ctx, &number)?,
        nature,
        standing: rules::standing_of(ctx, &account),
        answers,
        home: homes.of(ctx, &account.kind())?,
        departures: KEYS_GONE.get(ctx, &number)?.unwrap_or_default(),
        ..itself
    };
    match rules::awaits_its_picture(ctx, &account)? {
        true => Ok(Some(known)),
        false => crate::stand_ins::worn(ctx, known).map(Some),
    }
}
