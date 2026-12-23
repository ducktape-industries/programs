//! The watches harness keeps in `watched/`: a compute row kept while a run's want also named owners
//! reads as today's; RecodeComputeWatches rewrites a bounded page a call, deleted once none is left.
use ::program::{Error, ExecCtx, QueryCtx, Range};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use store::Map;

use crate::state::{Streamed, Watching};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct OwnersWant {
    pub labels: Vec<String>,
    pub owners: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub(crate) enum KeptStreamed {
    Egress(egress_contract::Request),
    Compute {
        body: Vec<u8>,
        want: OwnersWant,
        keep: String,
        every: Option<u64>,
    } = 2,
    Labelled {
        body: Vec<u8>,
        want: compute::Want,
        keep: String,
        every: Option<u64>,
    },
    Routed {
        want: workspace::Want,
        call: workspace::ToolCall,
    },
    RoutedTo {
        node: Option<Vec<u8>>,
        want: workspace::Want,
        call: workspace::ToolCall,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct KeptWatching {
    pub thread: u64,
    pub agent: AccountNumber,
    pub call: String,
    pub tool: String,
    pub about: String,
    pub request: KeptStreamed,
}

pub struct Watches(pub(crate) Map<u64, KeptWatching>);

impl Watches {
    pub const fn new(prefix: &'static str) -> Self {
        Watches(Map::new(prefix))
    }

    pub const fn table(&self) -> ::program::schema::Table {
        self.0.table()
    }

    pub fn get(&self, ctx: &QueryCtx, watch: &u64) -> Result<Option<Watching>, Error> {
        Ok(self.0.get(ctx, watch)?.map(watching))
    }

    pub fn has(&self, ctx: &QueryCtx, watch: &u64) -> bool {
        self.0.has(ctx, watch)
    }

    pub fn put(&self, ctx: &ExecCtx, watch: &u64, row: &Watching) {
        self.0.put(ctx, watch, &kept(row.clone()));
    }

    pub fn remove(&self, ctx: &ExecCtx, watch: &u64) {
        self.0.remove(ctx, watch);
    }
}

pub(crate) fn recode_page(
    ctx: &ExecCtx,
    after: Option<u64>,
    limit: u64,
) -> Result<Option<u64>, Error> {
    let watches = &crate::state::WATCHES.0;
    let size = limit.max(1);
    let mut range = Range::prefix(watches.prefix());
    if let Some(after) = &after {
        range = range.after(watches.key(after));
    }
    let rows = watches.scan(ctx, range.limit(size))?;
    let every_watch_read = (rows.len() as u64) < size;
    let last = rows.last().map(|(watch, _)| *watch);
    for (watch, row) in rows {
        if matches!(row.request, KeptStreamed::Compute { .. }) {
            watches.put(ctx, &watch, &kept(watching(row)));
        }
    }
    let next = match every_watch_read {
        true => None,
        false => last,
    };
    Ok(next)
}

pub(crate) fn recode(ctx: &ExecCtx, after: Option<u64>, limit: u64) -> Result<(), Error> {
    let answered = recode_page(ctx, after, limit)?;
    ctx.set_return_data(abi::encode(&answered));
    Ok(())
}

fn watching(row: KeptWatching) -> Watching {
    let request = match row.request {
        KeptStreamed::Egress(request) => Streamed::Egress(request),
        KeptStreamed::Routed { want, call } => Streamed::Routed { want, call },
        KeptStreamed::RoutedTo { node, want, call } => Streamed::RoutedTo { node, want, call },
        KeptStreamed::Compute {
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
        KeptStreamed::Labelled {
            body,
            want,
            keep,
            every,
        } => Streamed::Compute {
            body,
            want,
            keep,
            every,
        },
    };
    Watching {
        thread: row.thread,
        agent: row.agent,
        call: row.call,
        tool: row.tool,
        about: row.about,
        request,
    }
}

fn kept(row: Watching) -> KeptWatching {
    let request = match row.request {
        Streamed::Egress(request) => KeptStreamed::Egress(request),
        Streamed::Routed { want, call } => KeptStreamed::Routed { want, call },
        Streamed::RoutedTo { node, want, call } => KeptStreamed::RoutedTo { node, want, call },
        Streamed::Compute {
            body,
            want,
            keep,
            every,
        } => KeptStreamed::Labelled {
            body,
            want,
            keep,
            every,
        },
    };
    KeptWatching {
        thread: row.thread,
        agent: row.agent,
        call: row.call,
        tool: row.tool,
        about: row.about,
        request,
    }
}
