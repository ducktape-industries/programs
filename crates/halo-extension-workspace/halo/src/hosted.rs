//! The host calls the tools make: the computer's commands (`process`) in the agent's env, its files
//! (`workdir`) as far as that env reaches, a lock on one of them (`lock`), screen and input, this
//! placement (`placement`) and the node's own ops (`submit`), each failure a refusal.
use abi::role::halo::{
    Env, Isolation, LAND, LOCK, LockAsk, Opened, PLACEMENT, PROCESS, PROCESS_TAKES, Placement,
    ProcessAsk, SUBMIT, Scope, WORKDIR, WorkdirAsk,
};
use borsh::BorshDeserialize;
use contract::{Op, Reach};
use program::{Ctx, Error};

use crate::answer::Refused;

const FIRST_ENV_ASK: u8 = 21;
const NO_FULL_HERE: &str = "this agent's commands are fully confined on this node, and its halo confines none fully yet: it takes no env";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Halo {
    TakesEnvs,
    Older,
}

impl Halo {
    pub(crate) fn of(takes: &[u8]) -> Halo {
        match takes.contains(&FIRST_ENV_ASK) {
            true => Halo::TakesEnvs,
            false => Halo::Older,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shell {
    env: Env,
    halo: Halo,
}

fn agents_own(agent: u64, opened: Vec<contract::Opened>) -> Scope {
    Scope {
        folder: agent.to_string(),
        opened: opened
            .into_iter()
            .map(|opened| Opened {
                path: opened.path,
                writable: opened.writable,
            })
            .collect(),
    }
}

fn env_of(agent: u64, reach: Reach) -> Env {
    match reach {
        Reach::Unconfined => Env {
            scope: Scope {
                folder: String::new(),
                opened: Vec::new(),
            },
            isolation: Isolation::Unconfined,
        },
        Reach::Confined { opened } => Env {
            scope: agents_own(agent, opened),
            isolation: Isolation::Folder,
        },
        Reach::Full { opened, connect } => Env {
            scope: agents_own(agent, opened),
            isolation: Isolation::Full { connect },
        },
    }
}

impl Shell {
    pub(crate) fn of(agent: u64, reach: Option<Reach>, halo: Halo) -> Result<Shell, Refused> {
        let reach = reach.unwrap_or(Reach::Confined { opened: Vec::new() });
        let env = env_of(agent, reach);
        let is_full = matches!(env.isolation, Isolation::Full { .. });
        let is_older = halo == Halo::Older;
        if is_full & is_older {
            return Err(Refused::new(409, NO_FULL_HERE));
        }
        Ok(Shell { env, halo })
    }

    fn confined_scope(&self) -> Option<Scope> {
        match self.env.isolation {
            Isolation::Unconfined => None,
            Isolation::Folder | Isolation::Full { .. } => Some(self.env.scope.clone()),
        }
    }

    pub(crate) fn run(&self, argv: Vec<String>) -> ProcessAsk {
        let env = self.env.clone();
        match (self.halo, self.confined_scope()) {
            (Halo::TakesEnvs, _) => ProcessAsk::RunIn { env, argv },
            (Halo::Older, Some(scope)) => ProcessAsk::RunWithin { scope, argv },
            (Halo::Older, None) => ProcessAsk::Run { argv },
        }
    }

    pub(crate) fn kept(&self, name: String, argv: Vec<String>, background: bool) -> ProcessAsk {
        match self.halo {
            Halo::TakesEnvs => ProcessAsk::KeptIn {
                env: self.env.clone(),
                name,
                argv,
                background,
            },
            Halo::Older => ProcessAsk::StartKept {
                name,
                scope: self.confined_scope(),
                argv,
                background,
            },
        }
    }

    pub(crate) fn asking(&self, name: String, argv: Vec<String>) -> ProcessAsk {
        match self.halo {
            Halo::TakesEnvs => ProcessAsk::AskingIn {
                env: self.env.clone(),
                name,
                argv,
            },
            Halo::Older => ProcessAsk::StartAsking {
                name,
                scope: self.confined_scope(),
                argv,
            },
        }
    }

    pub(crate) fn answer(&self, id: u64, ask: String, answer: Vec<u8>) -> ProcessAsk {
        match self.halo {
            Halo::TakesEnvs => ProcessAsk::AnswerIn {
                env: self.env.clone(),
                id,
                ask,
                answer,
            },
            Halo::Older => ProcessAsk::Answer {
                scope: self.confined_scope(),
                id,
                ask,
                answer,
            },
        }
    }

    pub(crate) fn put_asked(&self, id: u64, ask: String, kind: String) -> ProcessAsk {
        match self.halo {
            Halo::TakesEnvs => ProcessAsk::PutAskedIn {
                env: self.env.clone(),
                id,
                ask,
                kind,
            },
            Halo::Older => ProcessAsk::PutAsked {
                scope: self.confined_scope(),
                id,
                ask,
                kind,
            },
        }
    }

    pub(crate) fn next(&self, id: u64) -> ProcessAsk {
        let every_ms = None;
        let env = self.env.clone();
        match (self.halo, self.confined_scope()) {
            (Halo::TakesEnvs, _) => ProcessAsk::NextIn { env, id, every_ms },
            (Halo::Older, Some(scope)) => ProcessAsk::NextWithin {
                scope,
                id,
                every_ms,
            },
            (Halo::Older, None) => ProcessAsk::Next { id, every_ms },
        }
    }

    pub(crate) fn stop(&self, id: u64) -> ProcessAsk {
        let env = self.env.clone();
        match (self.halo, self.confined_scope()) {
            (Halo::TakesEnvs, _) => ProcessAsk::StopIn { env, id },
            (Halo::Older, Some(scope)) => ProcessAsk::StopWithin { scope, id },
            (Halo::Older, None) => ProcessAsk::Stop { id },
        }
    }

    pub(crate) fn read(&self, path: String) -> WorkdirAsk {
        match self.confined_scope() {
            Some(scope) => WorkdirAsk::ReadWithin { scope, path },
            None => WorkdirAsk::Read { path },
        }
    }

    pub(crate) fn write(&self, path: String, bytes: Vec<u8>) -> WorkdirAsk {
        match self.confined_scope() {
            Some(scope) => WorkdirAsk::WriteWithin { scope, path, bytes },
            None => WorkdirAsk::Write { path, bytes },
        }
    }

    pub(crate) fn walk(
        &self,
        path: Option<String>,
        glob: Option<String>,
        after: Option<u64>,
        limit: u64,
    ) -> WorkdirAsk {
        match self.confined_scope() {
            Some(scope) => WorkdirAsk::WalkWithin {
                scope,
                path,
                glob,
                after,
                limit,
            },
            None => WorkdirAsk::Walk {
                path,
                glob,
                after,
                limit,
            },
        }
    }
}

fn read<T: BorshDeserialize>(shape: &str, bytes: &[u8]) -> Result<T, Refused> {
    abi::decode(bytes).map_err(|fault| {
        Refused::new(
            500,
            format!("the host's {shape} did not decode: {}", fault.sentence),
        )
    })
}

pub(crate) async fn awaited<T: BorshDeserialize>(
    ctx: &Ctx,
    target: &str,
    ask: Vec<u8>,
    shape: &str,
) -> Result<T, Refused> {
    let answer = ctx.call_raw(target, ask).await.map_err(Refused::of)?;
    read(shape, &answer)
}

pub(crate) async fn halo(ctx: &Ctx) -> Halo {
    let takes: Result<Vec<u8>, Refused> =
        awaited(ctx, PROCESS_TAKES, Vec::new(), "process takes").await;
    Halo::of(&takes.unwrap_or_default())
}

pub(crate) async fn process<T: BorshDeserialize>(
    ctx: &Ctx,
    ask: &ProcessAsk,
) -> Result<T, Refused> {
    awaited(ctx, PROCESS, abi::encode(ask), "process answer").await
}

pub(crate) async fn workdir<T: BorshDeserialize>(
    ctx: &Ctx,
    ask: &WorkdirAsk,
) -> Result<T, Refused> {
    awaited(ctx, WORKDIR, abi::encode(ask), "workdir answer").await
}

pub(crate) async fn lock<T: BorshDeserialize>(ctx: &Ctx, ask: &LockAsk) -> Result<T, Refused> {
    awaited(ctx, LOCK, abi::encode(ask), "lock answer").await
}

pub(crate) async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    let answer = ctx.call_raw(PLACEMENT, Vec::new()).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

pub(crate) async fn submit(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    submit_to(ctx, &ctx.env().program, abi::encode(op)).await
}

pub(crate) async fn land(ctx: &Ctx, op: &Op) -> Result<Vec<u8>, Error> {
    let asked = (ctx.env().program.clone(), abi::encode(op));
    ctx.call_raw(LAND, abi::encode(&asked)).await
}

pub(crate) async fn submit_to(ctx: &Ctx, program: &str, op: Vec<u8>) -> Result<(), Error> {
    let asked = (program.to_owned(), op);
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
}
