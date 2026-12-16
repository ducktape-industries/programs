//! Whom a notices query answers: the chain reads every account's; a key reads the account
//! identity says it acts as or reads as; a program reads its own account's notices and the
//! notices about its own objects.
use ::program::{Error, Origin, ProgramId, QueryCtx, code, unauthorized, unexpected_reply};
use identity_contract::{Query, Reply};

use crate::{AccountNumber, Change};

pub(crate) enum Reader {
    Chain,
    Account(Option<AccountNumber>),
    Program {
        program: ProgramId,
        account: Option<AccountNumber>,
    },
}

impl Reader {
    pub(crate) fn asking(ctx: &QueryCtx) -> Result<Reader, Error> {
        match &ctx.env().origin {
            Origin::Root => Ok(Reader::Chain),
            Origin::Signed(key) => Ok(Reader::Account(signed_by(ctx, key)?)),
            Origin::Program(program) => Ok(Reader::Program {
                program: program.clone(),
                account: account_of(
                    ctx,
                    Query::OfProgram {
                        program: program.clone(),
                    },
                )?,
            }),
        }
    }

    fn is(&self, recipient: AccountNumber) -> bool {
        match self {
            Reader::Chain => true,
            Reader::Account(account) => *account == Some(recipient),
            Reader::Program { account, .. } => *account == Some(recipient),
        }
    }

    pub(crate) fn reads(&self, recipient: AccountNumber) -> Result<(), Error> {
        match self.is(recipient) {
            true => Ok(()),
            false => Err(unauthorized(format!(
                "account {recipient}'s notices are read by its own keys and its own program: you are neither"
            ))),
        }
    }

    pub(crate) fn reads_notice(&self, ctx: &QueryCtx, change: &Change) -> Result<(), Error> {
        if self.is(change.recipient) {
            return Ok(());
        }
        let about_its_own_object = match self {
            Reader::Program { program, .. } => ctx.same_program(program, &change.source.program)?,
            Reader::Chain | Reader::Account(_) => false,
        };
        match about_its_own_object {
            true => Ok(()),
            false => Err(unauthorized(format!(
                "notice {} is read by its recipient and by the program whose object it is about: you are neither",
                change.seq
            ))),
        }
    }
}

fn account_of(ctx: &QueryCtx, asked: Query) -> Result<Option<AccountNumber>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(&identity, &asked) {
        Ok(Reply::Number(number)) => Ok(number),
        Ok(other) => Err(unexpected_reply(&identity, "Number", &other)),
        Err(refused) if refused.code == code::UNAUTHORIZED => Ok(None),
        Err(fault) => Err(fault),
    }
}

fn signed_by(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
    let acting = account_of(ctx, Query::OfKey { key: key.to_vec() })?;
    match acting {
        Some(number) => Ok(Some(number)),
        None => account_of(ctx, Query::ReadsAs { key: key.to_vec() }),
    }
}
