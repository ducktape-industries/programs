//! What the codes one judging compares say of themselves and of each other. A judging comes back to the
//! same codes many times, most of all where releases go in together, and each is a large blob: so each is
//! walked once, and each two are held against each other once.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use ::program::requires::{self, Stated};
use ::program::schema::{CALLS_SECTION, Callee, SECTION as SCHEMA_SECTION, judge};
use ::program::{BlobId, ProgramId, QueryCtx, answers, section, since};

const RELEASED: &str = "the released code";

/// The sections in which code says what a judging asks of it.
const SAYS: [&str; 5] = [
    SCHEMA_SECTION,
    answers::SECTION,
    CALLS_SECTION,
    requires::SECTION,
    since::SECTION,
];

type Said<K, V> = RefCell<BTreeMap<K, Rc<V>>>;

pub(crate) struct Codes<'c> {
    pub(crate) ctx: &'c QueryCtx,
    says: Said<BlobId, Result<BTreeMap<&'static str, Vec<u8>>, String>>,
    calls: Said<BlobId, Result<Vec<Call>, String>>,
    runs: Said<(ProgramId, BlobId), judge::Runs>,
    breaks: Said<(BlobId, BlobId), Option<judge::Reason>>,
}

/// Whom a code calls, the interface of it that code was built against, and how it met each code that
/// one may run.
pub(crate) struct Call {
    pub(crate) named: Callee,
    built_against: Vec<u8>,
    met: Said<BlobId, Option<judge::Unmet>>,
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
            runs: RefCell::default(),
            breaks: RefCell::default(),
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

    pub(crate) fn calls(&self, code: BlobId) -> Rc<Result<Vec<Call>, String>> {
        once(&self.calls, code, || {
            let calls = judge::calls(self.section(code, CALLS_SECTION), RELEASED)?;
            let calls = calls.into_iter().map(|(named, built_against)| Call {
                named,
                built_against,
                met: RefCell::default(),
            });
            Ok(calls.collect())
        })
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
        let built_against = &call.built_against;
        let Some(code) = code else {
            return judge::meets(callee, built_against, None);
        };
        let unmet = once(&call.met, code, || {
            let runs = once(&self.runs, (callee.clone(), code), || {
                let schema = self.section(code, SCHEMA_SECTION);
                judge::Runs::of(callee, schema, self.section(code, answers::SECTION))
            });
            judge::meets(callee, built_against, Some(&runs))
        });
        (*unmet).clone()
    }
}
