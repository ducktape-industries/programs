//! The host calls the tools make: the computer's commands (`process`) and files (`workdir`) as far
//! as the agent's `Shell` reaches, screen and input, this placement (`placement`) and the node's own
//! ops (`submit`), each failure a refusal.
use abi::role::halo::{
    Opened, PLACEMENT, PROCESS, Placement, ProcessAsk, SUBMIT, Scope, WORKDIR, WorkdirAsk,
};
use borsh::BorshDeserialize;
use contract::{Op, Reach};
use program::{Ctx, Error};

use crate::answer::Refused;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Shell {
    Within(Scope),
    Unconfined,
}

impl Shell {
    pub(crate) fn of(agent: u64, reach: Option<Reach>) -> Shell {
        let reach = reach.unwrap_or(Reach::Confined { opened: Vec::new() });
        match reach {
            Reach::Unconfined => Shell::Unconfined,
            Reach::Confined { opened } => Shell::Within(Scope {
                folder: agent.to_string(),
                opened: opened
                    .into_iter()
                    .map(|opened| Opened {
                        path: opened.path,
                        writable: opened.writable,
                    })
                    .collect(),
            }),
        }
    }

    pub(crate) fn run(&self, argv: Vec<String>) -> ProcessAsk {
        match self {
            Shell::Within(scope) => ProcessAsk::RunWithin {
                scope: scope.clone(),
                argv,
            },
            Shell::Unconfined => ProcessAsk::Run { argv },
        }
    }

    pub(crate) fn kept(&self, name: String, argv: Vec<String>, background: bool) -> ProcessAsk {
        let scope = match self {
            Shell::Within(scope) => Some(scope.clone()),
            Shell::Unconfined => None,
        };
        ProcessAsk::StartKept {
            name,
            scope,
            argv,
            background,
        }
    }

    fn scope(&self) -> Option<Scope> {
        match self {
            Shell::Within(scope) => Some(scope.clone()),
            Shell::Unconfined => None,
        }
    }

    pub(crate) fn asking(&self, name: String, argv: Vec<String>) -> ProcessAsk {
        ProcessAsk::StartAsking {
            name,
            scope: self.scope(),
            argv,
        }
    }

    pub(crate) fn answer(&self, id: u64, ask: String, answer: Vec<u8>) -> ProcessAsk {
        ProcessAsk::Answer {
            scope: self.scope(),
            id,
            ask,
            answer,
        }
    }

    pub(crate) fn put_asked(&self, id: u64, ask: String, kind: String) -> ProcessAsk {
        ProcessAsk::PutAsked {
            scope: self.scope(),
            id,
            ask,
            kind,
        }
    }

    pub(crate) fn next(&self, id: u64, every_ms: Option<u64>) -> ProcessAsk {
        match self {
            Shell::Within(scope) => ProcessAsk::NextWithin {
                scope: scope.clone(),
                id,
                every_ms,
            },
            Shell::Unconfined => ProcessAsk::Next { id, every_ms },
        }
    }

    pub(crate) fn stop(&self, id: u64) -> ProcessAsk {
        match self {
            Shell::Within(scope) => ProcessAsk::StopWithin {
                scope: scope.clone(),
                id,
            },
            Shell::Unconfined => ProcessAsk::Stop { id },
        }
    }

    pub(crate) fn read(&self, path: String) -> WorkdirAsk {
        match self {
            Shell::Within(scope) => WorkdirAsk::ReadWithin {
                scope: scope.clone(),
                path,
            },
            Shell::Unconfined => WorkdirAsk::Read { path },
        }
    }

    pub(crate) fn write(&self, path: String, bytes: Vec<u8>) -> WorkdirAsk {
        match self {
            Shell::Within(scope) => WorkdirAsk::WriteWithin {
                scope: scope.clone(),
                path,
                bytes,
            },
            Shell::Unconfined => WorkdirAsk::Write { path, bytes },
        }
    }

    pub(crate) fn walk(
        &self,
        path: Option<String>,
        glob: Option<String>,
        after: Option<u64>,
        limit: u64,
    ) -> WorkdirAsk {
        match self {
            Shell::Within(scope) => WorkdirAsk::WalkWithin {
                scope: scope.clone(),
                path,
                glob,
                after,
                limit,
            },
            Shell::Unconfined => WorkdirAsk::Walk {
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

pub(crate) async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    let answer = ctx.call_raw(PLACEMENT, Vec::new()).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

pub(crate) async fn submit(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    submit_to(ctx, &ctx.env().program, abi::encode(op)).await
}

pub(crate) async fn submit_to(ctx: &Ctx, program: &str, op: Vec<u8>) -> Result<(), Error> {
    let asked = (program.to_owned(), op);
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
}
