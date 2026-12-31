//! Whom a query is read for, which every program that shows some of its rows to some people alone asks.
use abi::open::Open;
use abi::{AccountNumber, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, Origin, Principal, QueryCtx};

use crate::{EphemeralKey, ask};

/// Who asks something of a program: a key that signed a query, or a program, for the account it runs
/// and names or for its own.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Asker {
    Key(Vec<u8>) = 0,
    Program {
        program: ProgramId,
        account: Option<AccountNumber>,
    } = 1,
}

/// Whom an asker's query is read for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum ReadsFor {
    Nobody = 0,
    Account(AccountNumber) = 1,
    /// Whoever holds a key that opens one thing of one program, and has no account.
    Ephemeral(Open<EphemeralKey>) = 2,
}

/// Whom a query is read for: the chain itself, or the account its signing key acts or reads as,
/// or its asking program's own account, or the account the asking program runs and names in its
/// query (`program::reads_for`); `None` for no account, and for one that program does not run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reading {
    /// The chain itself, which reads everything.
    Chain,
    /// An account, or none.
    Account(Option<AccountNumber>),
    /// Somebody with no account who holds the secret of an ephemeral key: they read the one thing of
    /// the asked program that it is for, and else what anybody does.
    Ephemeral(EphemeralKey),
}

impl Reading {
    pub fn sees(&self, owner: Option<AccountNumber>) -> bool {
        owner.is_none() || *self == Reading::Chain || self.account() == owner
    }

    pub fn account(&self) -> Option<AccountNumber> {
        match self {
            Reading::Chain | Reading::Ephemeral(_) => None,
            Reading::Account(account) => *account,
        }
    }
}

/// Whom the identity role says a query is read for, or a key reads as.
pub trait ReadingAccount {
    fn reading(&self) -> Result<Reading, Error>;
    fn key_reads_as(&self, key: &[u8]) -> Result<Option<AccountNumber>, Error>;
}

impl ReadingAccount for QueryCtx {
    fn reading(&self) -> Result<Reading, Error> {
        let asker = match &self.env().origin {
            Origin::Root => return Ok(Reading::Chain),
            Origin::Signed(key) => Asker::Key(key.clone()),
            Origin::Program(program) => Asker::Program {
                program: program.clone(),
                account: self.reads_for(),
            },
        };
        let opens_here = |held: &EphemeralKey| held.place.program == self.env().program;
        Ok(match read_for(self, asker)? {
            ReadsFor::Nobody => Reading::Account(None),
            ReadsFor::Account(account) => Reading::Account(Some(account)),
            ReadsFor::Ephemeral(held) => match held.read().filter(opens_here) {
                Some(held) => Reading::Ephemeral(held),
                None => Reading::Account(None),
            },
        })
    }

    fn key_reads_as(&self, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
        account_read_for(self, Asker::Key(key.to_vec()))
    }
}

/// The account a program acts as.
pub fn account_of(ctx: &QueryCtx, program: &ProgramId) -> Result<Option<AccountNumber>, Error> {
    let program = program.clone();
    let itself = Asker::Program {
        program,
        account: None,
    };
    account_read_for(ctx, itself)
}

/// Whether an account acts now by this program, as an agent does by the one that runs it.
pub fn is_run_by(
    ctx: &QueryCtx,
    account: AccountNumber,
    program: &ProgramId,
) -> Result<bool, Error> {
    let program = program.clone();
    let as_it = Asker::Program {
        program,
        account: Some(account),
    };
    Ok(account_read_for(ctx, as_it)? == Some(account))
}

/// Who asks this run for something: the account it is sent as, or the one of its own that the program
/// has which asks by itself. It is whom a computer's owner lets in there, or doesn't.
pub fn asker(ctx: &QueryCtx) -> Result<Option<AccountNumber>, Error> {
    let env = ctx.env();
    if let Some(Principal::Account(account)) = env.sender {
        return Ok(Some(account));
    }
    match env.sending_program() {
        Ok(program) => account_of(ctx, &program),
        Err(_) => Ok(None),
    }
}

fn account_read_for(ctx: &QueryCtx, asker: Asker) -> Result<Option<AccountNumber>, Error> {
    Ok(match read_for(ctx, asker)? {
        ReadsFor::Account(account) => Some(account),
        ReadsFor::Nobody | ReadsFor::Ephemeral(_) => None,
    })
}

fn read_for(ctx: &QueryCtx, asker: Asker) -> Result<ReadsFor, Error> {
    if matches!(&asker, Asker::Key(key) if key.is_empty()) {
        return Ok(ReadsFor::Nobody);
    }
    let told = ctx.ask_role(ask::ReadFor { asker })?;
    Ok(told.read().unwrap_or(ReadsFor::Nobody))
}
