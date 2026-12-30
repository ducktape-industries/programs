//! What codes say of themselves and of each other. A code never changes, so each is walked once and each
//! two are held against each other once, however many judgings come back to them: what is found is kept
//! while the code runs or its release waits. A run finds only so much, so a judging of any number of
//! releases goes on in the next block until all it asks is known (`judged`).
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use ::program::crosspond::{self, Spoken, Version};
use ::program::requires::{self, Stated};
use ::program::schema::{CALLS_SECTION, Callee, SECTION as SCHEMA_SECTION, judge};
use ::program::{BlobId, Error, ExecCtx, ProgramId, QueryCtx, answers, asks, section, since};

use crate::state::{BREAKS, Called, Lies, MEETS, SAYS, Says};

const RELEASED: &str = "the released code";

// What a run spends on finding, as release's wasm was measured: on each byte of two interfaces held
// against each other at the most, on a walk of a code, and on each byte of what that code says of whom
// it calls and asks.
const BYTE_COMPARED: u64 = 700;
const CODE_WALKED: u64 = 5_000_000;
const BYTE_WALKED: u64 = 120;

/// The sections in which code says little, kept as they stand in it.
const SHORT: [&str; 3] = [requires::SECTION, since::SECTION, crosspond::SECTION];
/// Those that are read again for each code compared with this one.
const LONG: [&str; 2] = [SCHEMA_SECTION, answers::SECTION];

type Known<K, V> = RefCell<BTreeMap<K, V>>;

pub(crate) struct Codes<'c> {
    pub(crate) ctx: &'c QueryCtx,
    /// Where what is found is kept, none in a question.
    keeps: Option<&'c ExecCtx>,
    /// What this run may still spend on finding. It goes on while any is left, so each finds something,
    /// however little a network lets a run spend.
    fuel_left: Cell<u64>,
    is_short: Cell<bool>,
    says: Known<BlobId, Option<Rc<Result<Says, String>>>>,
    breaks: Known<(BlobId, BlobId), Option<judge::Reason>>,
    meets: Known<(BlobId, ProgramId, [u8; 32]), Option<judge::Unmet>>,
    interfaces: Known<[u8; 32], Rc<judge::BuiltAgainst>>,
    runs: Known<(BlobId, ProgramId), Rc<Read<judge::Runs>>>,
    rules: OnceCell<u64>,
}

/// Whom `by` calls or its view asks, and the interface of it that code was built against.
pub(crate) struct Call {
    by: BlobId,
    pub(crate) callee: Callee,
    by_its_view: bool,
    built_against: [u8; 32],
    lies: Lies,
}

impl Call {
    pub(crate) fn stops(&self, needs: Option<&Stated>, lacks_a_stated_program: bool) -> bool {
        judge::stops(
            &self.callee,
            self.by_its_view,
            needs,
            lacks_a_stated_program,
        )
    }
}

/// What was made of codes, what that spent, and whether each could be read: what one that couldn't gave
/// is not kept.
struct Read<T> {
    makes: T,
    spent: u64,
    is_whole: bool,
}

fn compares(read: &judge::Read) -> u64 {
    let bytes = read.as_ref().ok().and_then(Option::as_ref);
    BYTE_COMPARED * bytes.map_or(0, |bytes| bytes.len() as u64)
}

/// What `judge` makes of the codes it asks about; none while this run could not find all of it, and then
/// whoever asks books the same run again, which goes on from what this one kept. So `judge` only reads.
/// Half of what the network lets a run spend goes to finding, and the rest is for judging by what is
/// known, all of it in the last of these runs.
pub(crate) fn judged<T>(
    ctx: &ExecCtx,
    judge: impl FnOnce(&Codes<'_>) -> Result<T, Error>,
) -> Result<Option<T>, Error> {
    let limits = validators_role::limits(ctx)?.unwrap_or_default();
    let codes = Codes {
        keeps: Some(ctx),
        fuel_left: Cell::new(limits.fuel / 2),
        ..Codes::of(ctx)
    };
    let judged = judge(&codes);
    match codes.is_short.get() {
        true => Ok(None),
        false => judged.map(Some),
    }
}

/// Drops what is kept of a code that neither runs nor waits any more.
pub(crate) fn forget(ctx: &ExecCtx, code: BlobId) -> Result<(), Error> {
    let code = abi::encode(&code);
    SAYS.remove(ctx, &code);
    for (key, _) in BREAKS.scan(ctx, BREAKS.prefix_of(&code))? {
        BREAKS.remove(ctx, &key);
    }
    for (key, _) in MEETS.scan(ctx, MEETS.prefix_of(&code))? {
        MEETS.remove(ctx, &key);
    }
    Ok(())
}

fn once<K: Ord, V: Clone>(known: &Known<K, V>, key: K, find: impl FnOnce() -> V) -> V {
    if let Some(known) = known.borrow().get(&key) {
        return known.clone();
    }
    let found = find();
    known.borrow_mut().insert(key, found.clone());
    found
}

fn at(ctx: &QueryCtx, code: BlobId, lies: Lies) -> Result<Vec<u8>, String> {
    section::at(ctx, code, lies.offset, lies.len).map_err(|error| error.message)
}

/// Walks a code for what it says of itself, and for where the rest lies in it. Beside that stands what
/// the walk spent.
fn walked(ctx: &QueryCtx, code: BlobId) -> Result<(Says, u64), String> {
    let customs = section::list(ctx, code).map_err(|error| error.message)?;
    let customs = customs.unwrap_or_default();
    let lies = |name: &str| {
        let custom = customs.iter().find(|custom| custom.name == name)?;
        Some(Lies {
            offset: custom.offset,
            len: custom.len,
        })
    };
    let read = |name: &str| lies(name).map(|lies| at(ctx, code, lies)).transpose();
    let mut short = BTreeMap::new();
    for name in SHORT {
        if let Some(section) = read(name)? {
            short.insert(name.to_owned(), section);
        }
    }
    let long = LONG.into_iter();
    let long = long.filter_map(|name| Some((name.to_owned(), lies(name)?)));
    let calls = match lies(SCHEMA_SECTION) {
        Some(_) => judge::calls(Ok(read(CALLS_SECTION)?), RELEASED),
        None => Ok(Vec::new()),
    };
    let asked = judge::asks(Ok(read(asks::SECTION)?), RELEASED);
    let begins = |name: &str| lies(name).map_or(0, |lies| lies.offset);
    let calls = calls.and_then(|calls| {
        let calls = each_lies(ctx, begins(CALLS_SECTION), calls);
        let asked = each_lies(ctx, begins(asks::SECTION), asked?);
        Ok(calls.into_iter().chain(asked).collect())
    });
    let says = Says {
        short,
        long: long.collect(),
        calls,
    };
    let bytes = |name: &str| lies(name).map_or(0, |lies| lies.len);
    let bytes = bytes(CALLS_SECTION) + bytes(asks::SECTION);
    Ok((says, CODE_WALKED + BYTE_WALKED * bytes))
}

/// Where the interface each of `calls` was built against lies in the code: their section, which begins
/// there, counts them and then says of each its callee, a length and that many bytes.
fn each_lies(ctx: &QueryCtx, begins: u64, calls: Vec<judge::Call>) -> Vec<Called> {
    const COUNT: u64 = 4;
    let mut offset = begins + COUNT;
    let calls = calls.into_iter().map(|call| {
        let lies = Lies {
            offset: offset + abi::encode(&call.callee).len() as u64 + COUNT,
            len: call.built_against.len() as u64,
        };
        offset = lies.offset + lies.len;
        let (name, is_a_role) = match call.callee {
            Callee::Program(name) => (name, false),
            Callee::Role(role) => (role, true),
        };
        Called {
            name,
            is_a_role,
            by_its_view: call.by_its_view,
            built_against: ctx.sha256(call.built_against),
            lies,
        }
    });
    calls.collect()
}

impl<'c> Codes<'c> {
    /// For whoever asks what single codes say: it finds all it is asked and keeps nothing.
    pub(crate) fn of(ctx: &'c QueryCtx) -> Self {
        Self {
            ctx,
            keeps: None,
            fuel_left: Cell::new(u64::MAX),
            is_short: Cell::new(false),
            says: RefCell::default(),
            breaks: RefCell::default(),
            meets: RefCell::default(),
            interfaces: RefCell::default(),
            runs: RefCell::default(),
            rules: OnceCell::new(),
        }
    }

    /// What `look` makes of codes, kept by `keep`; none where this run finds no more. What couldn't be
    /// read is looked for again each time, so it takes nothing off what a run may spend: judgings that
    /// meet much of it would otherwise never come to an end.
    fn finds<T>(
        &self,
        look: impl FnOnce() -> Read<T>,
        keep: impl FnOnce(&ExecCtx, &T),
    ) -> Option<T> {
        if self.fuel_left.get() == 0 {
            self.is_short.set(true);
            return None;
        }
        let Read {
            makes,
            spent,
            is_whole,
        } = look();
        if self.is_short.get() {
            return None;
        }
        if is_whole {
            let left = self.fuel_left.get().saturating_sub(spent);
            self.fuel_left.set(left);
        }
        if let (true, Some(ctx)) = (is_whole, self.keeps) {
            keep(ctx, &makes);
        }
        Some(makes)
    }

    fn says(&self, code: BlobId) -> Option<Rc<Result<Says, String>>> {
        once(&self.says, code, || {
            let key = abi::encode(&code);
            if let Ok(Some(kept)) = SAYS.get(self.ctx, &key) {
                return Some(Rc::new(Ok(kept)));
            }
            let look = || {
                let walked = walked(self.ctx, code);
                Read {
                    spent: walked.as_ref().map_or(0, |(_, spent)| *spent),
                    is_whole: walked.is_ok(),
                    makes: walked.map(|(says, _)| says),
                }
            };
            let keep = |ctx: &ExecCtx, says: &Result<Says, String>| {
                if let Ok(says) = says {
                    SAYS.put(ctx, &key, says);
                }
            };
            self.finds(look, keep).map(Rc::new)
        })
    }

    fn said<T>(
        &self,
        code: BlobId,
        what: impl FnOnce(&Says) -> Option<T>,
    ) -> Result<Option<T>, String> {
        let Some(says) = self.says(code) else {
            return Ok(None);
        };
        Ok(what((*says).as_ref().map_err(String::clone)?))
    }

    fn short(&self, code: BlobId, name: &str) -> judge::Read {
        self.said(code, |says| says.short.get(name).cloned())
    }

    fn long(&self, code: BlobId, name: &str) -> judge::Read {
        let lies = self.said(code, |says| says.long.get(name).copied())?;
        lies.map(|lies| at(self.ctx, code, lies)).transpose()
    }

    pub(crate) fn needs(&self, code: BlobId) -> Result<Option<Stated>, String> {
        judge::needs(self.short(code, requires::SECTION), RELEASED)
    }

    pub(crate) fn since(&self, code: BlobId) -> Result<Option<u64>, String> {
        judge::since(self.short(code, since::SECTION), RELEASED)
    }

    /// The versions of the protocol or trait of `role` that `code` implements.
    pub(crate) fn speaks(&self, code: BlobId, role: &str) -> Vec<Version> {
        let section = self.short(code, crosspond::SECTION).ok().flatten();
        let spoken = section.and_then(|section| abi::decode::<Spoken>(&section).ok());
        crosspond::versions_in(spoken.unwrap_or_default(), role)
    }

    /// Whether `role`, once `code` fills it, is a seat, at which programs only ask each other.
    pub(crate) fn takes_a_seat(&self, code: BlobId, role: &str) -> bool {
        !programs_role::is_office(role, || !self.speaks(code, role).is_empty())
    }

    /// The version of the rules this network runs.
    pub(crate) fn rules_in_force(&self) -> Result<u64, Error> {
        if let Some(rules) = self.rules.get() {
            return Ok(*rules);
        }
        let now = validators_role::settings(self.ctx, None)?.protocol;
        let rules = now.map_or(abi::began::FIRST, |now| now.version);
        Ok(*self.rules.get_or_init(|| rules))
    }

    /// Whether the program that fills `role` here says it leaves `feature` out.
    pub(crate) fn leaves_out(&self, role: &str, feature: &str) -> Result<bool, Error> {
        let env = self.ctx.env();
        let filler = env.role(role)?;
        let runs = programs_role::named_under(self.ctx, filler, None)?.program;
        Ok(runs.is_some_and(|runs| {
            let says = self.runs(filler, runs.code);
            says.makes.leaves_out(role, feature)
        }))
    }

    /// Whom `code` calls, and whom its view asks. Code with no interface of its own is a view with no
    /// program behind it, which calls nobody.
    pub(crate) fn calls(&self, code: BlobId) -> Result<Vec<Call>, String> {
        let calls = self.said(code, |says| Some(says.calls.clone()))?;
        let calls = calls.transpose()?.unwrap_or_default().into_iter();
        let calls = calls.map(|called| Call {
            by: code,
            callee: match called.is_a_role {
                true => Callee::Role(called.name),
                false => Callee::Program(called.name),
            },
            by_its_view: called.by_its_view,
            built_against: called.built_against,
            lies: called.lies,
        });
        Ok(calls.collect())
    }

    /// Why `released` may not take the place of `over` by its own interface.
    pub(crate) fn breaks(&self, over: BlobId, released: BlobId) -> Option<judge::Reason> {
        once(&self.breaks, (released, over), || {
            let key = (abi::encode(&released), abi::encode(&over));
            if let Ok(Some(kept)) = BREAKS.get(self.ctx, &key) {
                return kept.map(|(says, shows)| judge::Reason { says, shows });
            }
            let look = || {
                let live = self.long(over, SCHEMA_SECTION);
                let new = self.long(released, SCHEMA_SECTION);
                Read {
                    spent: compares(&live) + compares(&new),
                    is_whole: live.is_ok() && new.is_ok(),
                    makes: judge::breaks(live, new, RELEASED),
                }
            };
            let keep = |ctx: &ExecCtx, breaks: &Option<judge::Reason>| {
                let breaks = breaks.clone().map(|why| (why.says, why.shows));
                BREAKS.put(ctx, &key, &breaks);
            };
            self.finds(look, keep).flatten()
        })
    }

    /// How a call meets `callee`, whom it names here, where that one runs `code`.
    pub(crate) fn meets(
        &self,
        call: &Call,
        callee: &ProgramId,
        code: Option<BlobId>,
    ) -> Option<judge::Unmet> {
        let Some(code) = code else {
            return Some(judge::Unmet::Absent);
        };
        let built_against = call.built_against;
        once(&self.meets, (code, callee.clone(), built_against), || {
            let key = (abi::encode(&code), callee.clone(), built_against);
            if let Ok(Some(kept)) = MEETS.get(self.ctx, &key) {
                return kept;
            }
            let look = || {
                let runs = self.runs(callee, code);
                match self.interface(call) {
                    Ok(interface) => Read {
                        makes: judge::meets(callee, &interface, Some(&runs.makes)),
                        spent: runs.spent + BYTE_COMPARED * call.lies.len,
                        is_whole: runs.is_whole,
                    },
                    Err(why) => Read {
                        makes: Some(judge::Unmet::Unlike(why)),
                        spent: 0,
                        is_whole: false,
                    },
                }
            };
            let keep = |ctx: &ExecCtx, meets: &Option<judge::Unmet>| MEETS.put(ctx, &key, meets);
            self.finds(look, keep).flatten()
        })
    }

    fn interface(&self, call: &Call) -> Result<Rc<judge::BuiltAgainst>, String> {
        if let Some(read) = self.interfaces.borrow().get(&call.built_against) {
            return Ok(read.clone());
        }
        let bytes = at(self.ctx, call.by, call.lies)?;
        let read = Rc::new(judge::BuiltAgainst::read(&bytes));
        let mut interfaces = self.interfaces.borrow_mut();
        interfaces.insert(call.built_against, read.clone());
        Ok(read)
    }

    fn runs(&self, callee: &ProgramId, code: BlobId) -> Rc<Read<judge::Runs>> {
        once(&self.runs, (code, callee.clone()), || {
            let schema = self.long(code, SCHEMA_SECTION);
            let answers = self.long(code, answers::SECTION);
            Rc::new(Read {
                spent: compares(&schema) + compares(&answers),
                is_whole: schema.is_ok() && answers.is_ok(),
                makes: judge::Runs::of(callee, schema, answers),
            })
        })
    }
}
