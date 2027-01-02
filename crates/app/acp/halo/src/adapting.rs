//! What is true of one coding agent alone, asked on this computer of the program that knows it. acp's chain
//! side says which adapters are on and the code each may answer as. This node runs that very code beside
//! itself (`QUERY_HERE`), so nothing an agent said goes to another computer to be read.
use abi::BlobId;
use abi::open::Open;
use abi::role::halo::{MAX_PAGE, QueryHere};
use acp::{Adapter, Fits, Handed, Limit, PageRequest, fits};
use acp_adapter_trait::{Hello, Query, Reply, Step, asked};
use program::{Ctx, Error, ProgramId, code, invalid, unexpected_reply};

use crate::hosted;
use crate::said::SignIns;
use crate::talk::Told;

/// The program that knows the agent of a turn.
pub(crate) struct Knows {
    program: ProgramId,
    code: BlobId,
    /// The agent's settings say so, and not the name of the command's file alone.
    is_named: bool,
}

/// Every adapter there is, those that are off too.
pub(crate) async fn every(ctx: &Ctx) -> Result<Vec<Adapter>, Error> {
    let mut every = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest {
            after,
            limit: Some(u64::from(MAX_PAGE)),
        };
        let page = match hosted::asked(ctx, &acp::Query::Adapters { page }).await? {
            acp::Reply::Adapters(page) => page,
            other => return Err(unexpected_reply(acp::PROGRAM, "Adapters", &other)),
        };
        every.extend(page.items.iter().filter_map(Open::read));
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(every),
        }
    }
}

/// How the sign-ins of all of them begin: one agent can hold another product's.
pub(crate) fn sign_ins(adapters: &[Adapter]) -> SignIns {
    let begin = adapters.iter().flat_map(|adapter| adapter.sign_ins.iter());
    SignIns::beginning(begin.cloned())
}

/// The one that knows the agent a command of this file starts, or none where nobody here does. An error is
/// why the turn can't run by that command: something changed since it was handed over.
pub(crate) fn who_knows(
    ctx: &Ctx,
    handed: &Handed,
    file: &str,
    adapters: &[Adapter],
) -> Result<Option<Knows>, String> {
    let own = &ctx.env().program;
    let named = &handed.provider;
    let is_named = named != own;
    if is_named {
        let adapter = adapters.iter().find(|adapter| adapter.program == *named);
        let adapter =
            adapter.ok_or_else(|| format!("{named} is no adapter on this network now"))?;
        if let Some(off) = &adapter.off {
            return Err(off.clone());
        }
    }
    match fits(own, named, file, adapters) {
        Fits::Known(adapter) => Ok(knows(adapter, is_named)),
        Fits::Unknown => Ok(None),
        Fits::Another => Err(format!(
            "the command {:?} on that computer starts another agent than the one {named} knows",
            handed.command
        )),
        Fits::Claimed(one, other) => Err(format!(
            "both {} and {} say that {file} is the agent they know: name the right one as the provider in this agent's settings",
            one.program, other.program
        )),
    }
}

/// The one a turn began with, unless it is off by now.
pub(crate) fn still_knows(program: &str, adapters: &[Adapter]) -> Option<Knows> {
    let adapter = adapters.iter().find(|adapter| adapter.program == program)?;
    knows(adapter, false)
}

fn knows(adapter: &Adapter, is_named: bool) -> Option<Knows> {
    Some(Knows {
        program: adapter.program.clone(),
        code: adapter.code?,
        is_named,
    })
}

impl Knows {
    /// How the session of its agent begins, once what started said what it is. Another agent under the
    /// file's name runs as one nobody here knows, unless the settings ask for this one.
    pub(crate) async fn opens(&self, ctx: &Ctx, hello: Hello) -> Result<Told, String> {
        let program = &self.program;
        let later = || format!("{program} answers in words this acp does not know");
        match self.answers(ctx, &Query::Opens(hello)).await {
            Ok(Reply::Opens(Some(opening))) => {
                let opening = opening.read().ok_or_else(later)?;
                Ok(Told::Opens(program.clone(), opening))
            }
            Ok(Reply::Opens(None)) if self.is_named => Err(format!(
                "What started on this agent's computer is not the agent {program} knows, which this agent's settings name."
            )),
            Ok(Reply::Opens(None)) => Ok(Told::Nothing),
            Ok(_) => Err(later()),
            Err(older) if older.code == code::UNSUPPORTED => Err(runs_none_here(&older.message)),
            Err(error) => Err(format!(
                "{program}, which knows the agent on its computer, broke: {}",
                error.message
            )),
        }
    }

    /// What a step is. Without a clear word of that it is the agent's own.
    pub(crate) async fn calls(&self, ctx: &Ctx, step: Step) -> Told {
        match self.answers(ctx, &Query::Calls(step)).await {
            Ok(Reply::Calls(Some(called))) => Told::Calls(called),
            Ok(_) | Err(_) => Told::Own,
        }
    }

    /// The limits of its person's plan, out of what its agent answered to `Opening::asks_left`.
    pub(crate) async fn left(&self, ctx: &Ctx, answer: String) -> Option<Vec<Limit>> {
        match self.answers(ctx, &Query::Left(answer)).await {
            Ok(Reply::Left(limits)) => limits?.iter().map(Open::read).collect(),
            Ok(_) | Err(_) => None,
        }
    }

    async fn answers(&self, ctx: &Ctx, query: &Query) -> Result<Reply, Error> {
        let ask = QueryHere {
            program: self.program.clone(),
            code: self.code,
            query: asked(query),
        };
        let answer = hosted::asked_here(ctx, &ask).await?;
        abi::decode(&answer).map_err(|_| invalid("its answer does not read"))
    }
}

/// Why a turn begins on no computer whose ducktape came before `QUERY_HERE`.
fn runs_none_here(why: &str) -> String {
    format!(
        "This agent's computer can't run the program that knows it: {why}. That takes a newer ducktape there. Whoever's computer it is updates it, and the agent answers again."
    )
}
