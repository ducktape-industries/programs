//! What the codes one judging compares say of themselves and of each other. A judging comes back to the
//! same codes many times, most of all where releases go in together, and each is a large blob: so each is
//! walked once, and each two are held against each other once.
use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use ::program::crosspond::{self, Spoken, Version};
use ::program::requires::{self, Stated};
use ::program::schema::{CALLS_SECTION, SECTION as SCHEMA_SECTION, judge};
use ::program::{BlobId, Error, ProgramId, QueryCtx, answers, asks, section, since};

const RELEASED: &str = "the released code";

/// The sections in which code says what a judging asks of it.
const SAYS: [&str; 7] = [
    SCHEMA_SECTION,
    answers::SECTION,
    CALLS_SECTION,
    asks::SECTION,
    requires::SECTION,
    since::SECTION,
    crosspond::SECTION,
];

type Said<K, V> = RefCell<BTreeMap<K, Rc<V>>>;

pub(crate) struct Codes<'c> {
    pub(crate) ctx: &'c QueryCtx,
    says: Said<BlobId, Result<BTreeMap<&'static str, Vec<u8>>, String>>,
    calls: Said<BlobId, Result<Vec<Call>, String>>,
    interfaces: RefCell<Vec<Rc<Interface>>>,
    runs: Said<(ProgramId, BlobId), judge::Runs>,
    breaks: Said<(BlobId, BlobId), Option<judge::Reason>>,
    programs_tells_seats: OnceCell<bool>,
}

/// Whom a code calls or its view asks, and the interface of it that code was built against.
pub(crate) struct Call {
    pub(crate) sent: judge::Call,
    built_against: Rc<Interface>,
}

/// An interface codes were built against, and how it met each code its program may run. The codes one
/// commit made name each program's by the same bytes, however many of them call it.
struct Interface {
    bytes: Vec<u8>,
    read: judge::BuiltAgainst,
    met: Said<(ProgramId, BlobId), Option<judge::Unmet>>,
}

fn once<K: Ord, V>(said: &Said<K, V>, key: K, say: impl FnOnce() -> V) -> Rc<V> {
    if let Some(said) = said.borrow().get(&key) {
        return said.clone();
    }
    let says = Rc::new(say());
    said.borrow_mut().insert(key, says.clone());
    says
}

impl<'c> Codes<'c> {
    pub(crate) fn of(ctx: &'c QueryCtx) -> Self {
        Self {
            ctx,
            says: RefCell::default(),
            calls: RefCell::default(),
            interfaces: RefCell::default(),
            runs: RefCell::default(),
            breaks: RefCell::default(),
            programs_tells_seats: OnceCell::new(),
        }
    }

    fn section(&self, code: BlobId, name: &str) -> judge::Read {
        let says = once(&self.says, code, || {
            section::read_each(self.ctx, code, &SAYS).map_err(|error| error.message)
        });
        let says = (*says).as_ref().map_err(String::clone)?;
        Ok(says.get(name).cloned())
    }

    pub(crate) fn needs(&self, code: BlobId) -> Result<Option<Stated>, String> {
        judge::needs(self.section(code, requires::SECTION), RELEASED)
    }

    pub(crate) fn since(&self, code: BlobId) -> Result<Option<u64>, String> {
        judge::since(self.section(code, since::SECTION), RELEASED)
    }

    /// The versions of the protocol or trait of `role` that `code` implements.
    pub(crate) fn speaks(&self, code: BlobId, role: &str) -> Vec<Version> {
        let section = self.section(code, crosspond::SECTION).ok().flatten();
        let spoken = section.and_then(|section| abi::decode::<Spoken>(&section).ok());
        crosspond::versions_in(spoken.unwrap_or_default(), role)
    }

    /// Whether `role`, once `code` fills it, is a seat, at which programs only ask each other.
    pub(crate) fn takes_a_seat(&self, code: BlobId, role: &str) -> bool {
        !programs_contract::is_office(role, || !self.speaks(code, role).is_empty())
    }

    pub(crate) fn programs_tells_seats(&self) -> Result<bool, Error> {
        if let Some(tells) = self.programs_tells_seats.get() {
            return Ok(*tells);
        }
        let tells = programs_contract::tells_seats(self.ctx)?;
        Ok(*self.programs_tells_seats.get_or_init(|| tells))
    }

    /// Whom `code` calls, and whom its view asks. Code with no interface of its own is a view with no
    /// program behind it, which calls nobody.
    pub(crate) fn calls(&self, code: BlobId) -> Rc<Result<Vec<Call>, String>> {
        once(&self.calls, code, || {
            let mut sent = match self.section(code, SCHEMA_SECTION)? {
                Some(_) => judge::calls(self.section(code, CALLS_SECTION), RELEASED)?,
                None => Vec::new(),
            };
            sent.extend(judge::asks(self.section(code, asks::SECTION), RELEASED)?);
            let calls = sent.into_iter().map(|sent| Call {
                built_against: self.interface(&sent.built_against),
                sent,
            });
            Ok(calls.collect())
        })
    }

    fn interface(&self, bytes: &[u8]) -> Rc<Interface> {
        let mut known = self.interfaces.borrow_mut();
        if let Some(known) = known.iter().find(|known| is_same(&known.bytes, bytes)) {
            return known.clone();
        }
        let interface = Rc::new(Interface {
            bytes: bytes.to_vec(),
            read: judge::BuiltAgainst::read(bytes),
            met: RefCell::default(),
        });
        known.push(interface.clone());
        interface
    }

    /// Why `released` may not take the place of `over` by its own interface.
    pub(crate) fn breaks(&self, over: BlobId, released: BlobId) -> Option<judge::Reason> {
        let breaks = once(&self.breaks, (over, released), || {
            let live = self.section(over, SCHEMA_SECTION);
            judge::breaks(live, self.section(released, SCHEMA_SECTION), RELEASED)
        });
        (*breaks).clone()
    }

    /// How a call meets `callee`, whom it names here, where that one runs `code`.
    pub(crate) fn meets(
        &self,
        call: &Call,
        callee: &ProgramId,
        code: Option<BlobId>,
    ) -> Option<judge::Unmet> {
        let Interface { read, met, .. } = &*call.built_against;
        let Some(code) = code else {
            return judge::meets(callee, read, None);
        };
        let unmet = once(met, (callee.clone(), code), || {
            let runs = once(&self.runs, (callee.clone(), code), || {
                let schema = self.section(code, SCHEMA_SECTION);
                judge::Runs::of(callee, schema, self.section(code, answers::SECTION))
            });
            judge::meets(callee, read, Some(&runs))
        });
        (*unmet).clone()
    }
}

/// Eight bytes at a step: a judging holds megabytes of interfaces against each other, and the comparison
/// of two slices, compiled for a program, goes byte by byte.
fn is_same(one: &[u8], other: &[u8]) -> bool {
    let ((ones, one_ends), (others, other_ends)) = (one.as_chunks::<8>(), other.as_chunks::<8>());
    one.len() == other.len() && one_ends == other_ends && ones.iter().eq(others)
}
