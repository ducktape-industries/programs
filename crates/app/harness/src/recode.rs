//! The watches kept while a compute run's want also named owners, recoded so they read again:
//! RecodeComputeWatches recodes a bounded page a call; deleted once the networks it runs on have
//! run it.
use ::program::{Error, ExecCtx, Range};
use borsh::{BorshDeserialize, BorshSerialize};
use identity_contract::AccountNumber;
use store::{Map, Shrunk};

use crate::state::{Streamed, WATCHES, Watching};

#[derive(BorshSerialize, BorshDeserialize)]
struct OldWant {
    labels: Vec<String>,
    owners: Option<u64>,
}

#[derive(BorshSerialize, BorshDeserialize)]
enum OldStreamed {
    Egress(egress_contract::Request),
    Workspace {
        node: Vec<u8>,
        call: workspace::Call,
    },
    Compute {
        body: Vec<u8>,
        want: OldWant,
        keep: String,
        every: Option<u64>,
    },
}

#[derive(BorshSerialize, BorshDeserialize)]
struct OldWatching {
    thread: u64,
    agent: AccountNumber,
    call: String,
    tool: String,
    about: String,
    request: OldStreamed,
}

const OLD_WATCHES: Map<u64, OldWatching> = Map::new("watched/");
const WATCH_THREADS: Map<u64, Shrunk<u64>> = Map::new("watched/");

pub(crate) fn recode(ctx: &ExecCtx, after: Option<u64>, limit: u64) -> Result<(), Error> {
    let size = limit.max(1);
    let mut range = Range::prefix(WATCH_THREADS.prefix());
    if let Some(after) = &after {
        range = range.after(WATCH_THREADS.key(after));
    }
    let watches = WATCH_THREADS.scan(ctx, range.limit(size))?;
    let every_watch_read = (watches.len() as u64) < size;
    let last = watches.last().map(|(watch, _)| *watch);
    for (watch, _) in watches {
        if WATCHES.get(ctx, &watch).is_ok() {
            continue;
        }
        let Some(old) = OLD_WATCHES.get(ctx, &watch)? else {
            continue;
        };
        let request = match old.request {
            OldStreamed::Egress(request) => Streamed::Egress(request),
            OldStreamed::Workspace { node, call } => Streamed::Workspace { node, call },
            OldStreamed::Compute {
                body,
                want,
                keep,
                every,
            } => Streamed::Compute {
                body,
                want: compute::Want {
                    labels: want.labels,
                },
                keep,
                every,
            },
        };
        let watching = Watching {
            thread: old.thread,
            agent: old.agent,
            call: old.call,
            tool: old.tool,
            about: old.about,
            request,
        };
        WATCHES.put(ctx, &watch, &watching);
    }
    let next = match every_watch_read {
        true => None,
        false => last,
    };
    ctx.set_return_data(abi::encode(&next));
    Ok(())
}
