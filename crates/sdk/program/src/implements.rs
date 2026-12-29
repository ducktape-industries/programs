//! What a program implements of the traits its network's programs reach each other by: each trait
//! with the versions it was written in, and the entry a call made through one takes in place of
//! the program's own `Op` or `Query`.
use borsh::{BorshDeserialize, BorshSerialize};

use crate::awaiting::{Ctx, Root};
use crate::crosspond::{Records, Version};
use crate::{Error, Program, QueryCtx, code};

/// Traits by name, each with its versions, oldest first.
pub type Traits = &'static [(&'static str, &'static [Version])];

pub(crate) const BY_TRAIT: &[u8] = b"\xffby trait";

/// A trait a program was built to ask others by, and each version of it that it knows, oldest
/// first. A program that speaks one of them can be asked: what it was built before, it answers
/// `UNSUPPORTED`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Asks {
    pub of: String,
    pub versions: Vec<Version>,
}

/// A call through a trait: which one, and the borsh of its op or query.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Called {
    pub of: String,
    pub asked: Vec<u8>,
}

impl Called {
    pub fn sealed(of: &str, asked: &impl BorshSerialize) -> Vec<u8> {
        let called = Called {
            of: of.to_owned(),
            asked: abi::encode(asked),
        };
        let mut bytes = BY_TRAIT.to_vec();
        bytes.extend(abi::encode(&called));
        bytes
    }

    pub fn read(bytes: &[u8]) -> Option<Called> {
        abi::decode(bytes.strip_prefix(BY_TRAIT)?).ok()
    }

    /// What a payload asks by the trait `W`.
    pub fn opened<W: crate::within::Within, T: BorshDeserialize>(bytes: &[u8]) -> Option<T> {
        let called = Called::read(bytes).filter(|called| called.of == W::NAME)?;
        abi::decode(&called.asked).ok()
    }

    pub fn unasked(&self) -> Error {
        Error::new(
            code::UNSUPPORTED,
            format!("this program implements no {}", self.of),
        )
    }
}

/// The traits a program implements, oldest version first, with their records, the roles among them
/// (a trait asked of the program an address names is none), and the functions an op and a query made
/// through one run by.
#[derive(Clone, Copy)]
pub struct Implements {
    pub traits: Traits,
    pub roles: fn() -> Vec<&'static str>,
    pub records: fn() -> Records,
    pub take: fn(&Ctx, &Called) -> Root,
    pub answer: fn(&QueryCtx, &Called) -> Result<Vec<u8>, Error>,
}

/// What a trait's `take` comes back with: what became of the call, or the work that ends with it.
pub trait Taken {
    fn root(self) -> Root;
}

impl Taken for Result<(), Error> {
    fn root(self) -> Root {
        Box::pin(std::future::ready(self))
    }
}

impl Taken for Root {
    fn root(self) -> Root {
        self
    }
}

/// A call through a trait never reaches the program's own `execute`, whose first line refuses a key
/// on no account, so it is refused here for every program.
pub(crate) fn take<P: Program>(ctx: &Ctx, called: &Called) -> Root {
    if let Err(refused) = ctx.signed_by_an_account() {
        return Err(refused).root();
    }
    match P::IMPLEMENTS {
        Some(implements) => (implements.take)(ctx, called),
        None => Err(called.unasked()).root(),
    }
}

pub(crate) fn answered<P: Program>(
    ctx: &QueryCtx,
    request: &[u8],
) -> Option<Result<Vec<u8>, Error>> {
    let called = Called::read(request)?;
    Some(match P::IMPLEMENTS {
        Some(implements) => (implements.answer)(ctx, &called),
        None => Err(called.unasked()),
    })
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
