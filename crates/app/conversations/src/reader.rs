//! Who reads a conversation its program keeps to some readers: the account identity says a query
//! is read for (`ReadingAccount`) or, from a program conversations' params list, the reader its
//! `As` names. That program says itself who reads there, so it names its reader unlisted (`told`).
//! The kernel reads all.
use std::cell::OnceCell;

use ::program::{Error, Origin, Principal, ProgramId, QueryCtx, invalid, unauthorized};
use identity_role::{Moderation as _, ReadingAccount as _};

use crate::{Access, AccountNumber, Readers};

pub(crate) struct Reader {
    asking: Asking,
    account: OnceCell<Option<Principal>>,
    blocking: OnceCell<Option<AccountNumber>>,
}

enum Asking {
    Kernel,
    Reader,
    Proxied {
        program: ProgramId,
        reader: Principal,
    },
}

impl Reader {
    pub(crate) fn of(ctx: &QueryCtx) -> Reader {
        let asking = match &ctx.env().origin {
            Origin::Root => Asking::Kernel,
            Origin::Signed(_) | Origin::Program(_) => Asking::Reader,
        };
        Reader {
            asking,
            account: OnceCell::new(),
            blocking: OnceCell::new(),
        }
    }

    pub(crate) fn naming(ctx: &QueryCtx, reader: Principal) -> Result<Reader, Error> {
        if ctx.reads_for().is_some() {
            return Err(invalid(
                "a query for an account reads as that account: it holds no As naming another",
            ));
        }
        let asking = match &ctx.env().origin {
            Origin::Program(program) => Asking::Proxied {
                program: program.clone(),
                reader,
            },
            Origin::Root | Origin::Signed(_) => return Ok(Reader::of(ctx)),
        };
        Ok(Reader {
            asking,
            account: OnceCell::new(),
            blocking: OnceCell::new(),
        })
    }

    /// As a resource's own program names whom it reads for there.
    pub(crate) fn told(ctx: &QueryCtx, reader: Principal) -> Result<Reader, Error> {
        let named = Reader::naming(ctx, reader.clone())?;
        Ok(Reader {
            account: OnceCell::from(Some(reader)),
            ..named
        })
    }

    pub(crate) fn room(&self, ctx: &QueryCtx, root_key: &str) -> Result<(), Error> {
        if matches!(self.asking, Asking::Kernel) {
            return Ok(());
        }
        let access = crate::opened::access(ctx, root_key)?;
        if access.as_ref().is_some_and(|access| access.moving) {
            return Err(::program::wrong_state(format!(
                "{root_key} is still moving its history over: it reads once that lands"
            )));
        }
        match self.admits(ctx, access)? {
            true => Ok(()),
            false => Err(unauthorized(format!(
                "{root_key} is kept to its readers: you are not one, so one of them tells you what matters"
            ))),
        }
    }

    pub(crate) fn may_read(&self, ctx: &QueryCtx, root_key: &str) -> Result<bool, Error> {
        if matches!(self.asking, Asking::Kernel) {
            return Ok(true);
        }
        let access = crate::opened::access(ctx, root_key)?;
        self.admits(ctx, access)
    }

    pub(crate) fn operates(&self, ctx: &QueryCtx) -> Result<bool, Error> {
        if matches!(self.asking, Asking::Kernel) {
            return Ok(true);
        }
        match self.account(ctx)?.and_then(|me| me.account()) {
            Some(me) => ownership_role::operates(ctx, me),
            None => Ok(false),
        }
    }

    pub(crate) fn is(&self, ctx: &QueryCtx, account: AccountNumber) -> Result<(), Error> {
        let kernel = matches!(self.asking, Asking::Kernel);
        if kernel || self.account(ctx)? == Some(Principal::Account(account)) {
            return Ok(());
        }
        Err(unauthorized(format!(
            "what account {account} has begun to write is read by that account alone"
        )))
    }

    fn admits(&self, ctx: &QueryCtx, access: Option<Access>) -> Result<bool, Error> {
        let Some(access) = access else {
            return Ok(true);
        };
        if access.moving {
            return Ok(false);
        }
        if access.readers == Readers::Anyone {
            return Ok(true);
        }
        match self.account(ctx)? {
            Some(Principal::Account(number)) => Ok(access.readers.admit(number)),
            Some(Principal::Root) | None => Ok(false),
        }
    }

    /// The reader's account, where it blocks someone.
    pub(crate) fn blocking(&self, ctx: &QueryCtx) -> Result<Option<AccountNumber>, Error> {
        if let Some(blocking) = self.blocking.get() {
            return Ok(*blocking);
        }
        let me = match self.asking {
            Asking::Kernel => None,
            Asking::Reader | Asking::Proxied { .. } => {
                self.account(ctx)?.and_then(|me| me.account())
            }
        };
        let blocking = match me {
            Some(me) if ctx.blocks_anyone(me)? => Some(me),
            _ => None,
        };
        Ok(*self.blocking.get_or_init(|| blocking))
    }

    pub(crate) fn account(&self, ctx: &QueryCtx) -> Result<Option<Principal>, Error> {
        if let Some(account) = self.account.get() {
            return Ok(account.clone());
        }
        let named = match &self.asking {
            Asking::Proxied { program, reader } => {
                proxied_by(ctx, program)?.then(|| reader.clone())
            }
            Asking::Kernel | Asking::Reader => None,
        };
        let account = match named {
            Some(reader) => Some(reader),
            None => ctx.reading()?.account().map(Principal::Account),
        };
        Ok(self.account.get_or_init(|| account).clone())
    }
}

fn proxied_by(ctx: &QueryCtx, program: &str) -> Result<bool, Error> {
    let proxies = proxies(ctx)?;
    if proxies.iter().any(|proxy| proxy == program) {
        return Ok(true);
    }
    for proxy in &proxies {
        if ctx.same_program(proxy, program)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn proxies(ctx: &QueryCtx) -> Result<Vec<ProgramId>, Error> {
    let own = programs_role::ask::Program(ctx.env().program.clone());
    match ctx.ask_role(own)? {
        (_, Some(entry)) => proxied(&entry.params),
        (_, None) => Ok(Vec::new()),
    }
}

pub(crate) fn proxied(params: &[u8]) -> Result<Vec<ProgramId>, Error> {
    if params.is_empty() {
        return Ok(Vec::new());
    }
    abi::decode(params).map_err(|_| {
        invalid("conversations' params do not read as its proxies: a borsh Vec of program ids")
    })
}
