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

const NEXT_BESIDE: u8 = 28;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shell {
    env: Env,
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
    pub(crate) fn of(agent: u64, reach: Option<Reach>) -> Shell {
        let reach = reach.unwrap_or(Reach::Confined { opened: Vec::new() });
        let env = env_of(agent, reach);
        Shell { env }
    }

    fn confined_scope(&self) -> Option<Scope> {
        match self.env.isolation {
            Isolation::Unconfined => None,
            Isolation::Folder | Isolation::Full { .. } => Some(self.env.scope.clone()),
        }
    }

    pub(crate) fn run(&self, argv: Vec<String>) -> ProcessAsk {
        let env = self.env.clone();
        ProcessAsk::RunIn { env, argv }
    }

    pub(crate) fn kept(&self, name: String, argv: Vec<String>, background: bool) -> ProcessAsk {
        ProcessAsk::KeptIn {
            env: self.env.clone(),
            name,
            argv,
            background,
        }
    }

    pub(crate) fn asking(&self, name: String, argv: Vec<String>) -> ProcessAsk {
        ProcessAsk::AskingIn {
            env: self.env.clone(),
            name,
            argv,
        }
    }

    pub(crate) fn answer(&self, id: u64, ask: String, answer: Vec<u8>) -> ProcessAsk {
        ProcessAsk::AnswerIn {
            env: self.env.clone(),
            id,
            ask,
            answer,
        }
    }

    pub(crate) fn put_asked(&self, id: u64, ask: String, kind: String) -> ProcessAsk {
        ProcessAsk::PutAskedIn {
            env: self.env.clone(),
            id,
            ask,
            kind,
        }
    }

    pub(crate) fn next(&self, id: u64) -> ProcessAsk {
        ProcessAsk::NextIn {
            env: self.env.clone(),
            id,
            every_ms: None,
        }
    }

    pub(crate) fn next_beside(&self, id: u64, held: Vec<String>) -> ProcessAsk {
        ProcessAsk::NextBeside {
            env: self.env.clone(),
            id,
            every_ms: None,
            held,
        }
    }

    pub(crate) fn stop(&self, id: u64) -> ProcessAsk {
        let env = self.env.clone();
        ProcessAsk::StopIn { env, id }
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

pub(crate) async fn hands_asks_beside(ctx: &Ctx) -> bool {
    let takes: Result<Vec<u8>, Refused> =
        awaited(ctx, PROCESS_TAKES, Vec::new(), "process takes").await;
    takes.is_ok_and(|takes| takes.contains(&NEXT_BESIDE))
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
