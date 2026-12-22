//! Who reads a direct room: the account identity says a query is read for
//! (`ReadingAccount`) or, from a program chat's params list, the reader its `As` names; the kernel
//! reads all.
use std::cell::OnceCell;

use ::program::{
    Error, Origin, Principal, ProgramId, QueryCtx, invalid, unauthorized, unexpected_reply,
};
use identity_contract::ReadingAccount as _;

use crate::state::{CHANNELS, MEMBERS};
use crate::{ChannelRow, is_direct};

pub(crate) struct Reader {
    asking: Asking,
    account: OnceCell<Option<Principal>>,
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
        })
    }

    pub(crate) fn room(&self, ctx: &QueryCtx, channel_id: &str) -> Result<(), Error> {
        let Some(room) = CHANNELS.get(ctx, &channel_id.to_owned())? else {
            return Ok(());
        };
        match self.reads(ctx, &room)? {
            true => Ok(()),
            false => Err(unauthorized(format!(
                "{channel_id} is a direct room: only its two peers read it"
            ))),
        }
    }

    pub(crate) fn may_read(&self, ctx: &QueryCtx, channel_id: &str) -> Result<bool, Error> {
        match CHANNELS.get(ctx, &channel_id.to_owned())? {
            Some(room) => self.reads(ctx, &room),
            None => Ok(false),
        }
    }

    fn reads(&self, ctx: &QueryCtx, room: &ChannelRow) -> Result<bool, Error> {
        let is_kernel = matches!(self.asking, Asking::Kernel);
        if is_kernel {
            return Ok(true);
        }
        let direct = is_direct(&room.id);
        if !direct {
            return Ok(true);
        }
        let Some(account) = self.account(ctx)? else {
            return Ok(false);
        };
        let seated = MEMBERS.has(ctx, &(room.id.clone(), account.clone()));
        Ok(room.admits(&account, seated))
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
    let role = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = programs_contract::Query::Program(ctx.env().program.clone());
    match ctx.query::<programs_contract::Query, programs_contract::Reply>(&role, &asked)? {
        programs_contract::Reply::Program { entry, .. } => match entry {
            Some(entry) => proxied(&entry.params),
            None => Ok(Vec::new()),
        },
        other => Err(unexpected_reply(&role, "Program", &other)),
    }
}

pub(crate) fn proxied(params: &[u8]) -> Result<Vec<ProgramId>, Error> {
    if params.is_empty() {
        return Ok(Vec::new());
    }
    abi::decode(params).map_err(|_| {
        invalid("chat's params do not read as its proxies: a borsh Vec of program ids")
    })
}
