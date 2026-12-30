//! The watches harness keeps in `watched/`: a compute row kept while a run's want also named owners
//! reads as today's, and an upgrade rewrites a bounded page of them a run until none is left.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, Range, corrupt};
use abi::NetworkId;
use abi::role::halo::http::Head;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use store::Map;

use crate::state::{Requested, Streamed, ToolAsked, Watching};

pub(crate) mod tool;

/// What a run wanted of a machine, as its row says it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Want {
    pub labels: Vec<String>,
}

/// A request as its row says it: harness asks the outside by HTTP alone, so it reads no other.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) enum Request {
    Relay {
        note: Vec<u8>,
    },
    Http {
        service: String,
        head: Head,
        body: Vec<BlobId>,
    },
    Crosspond {
        link: NetworkId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct OwnersWant {
    pub labels: Vec<String>,
    pub owners: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub(crate) enum KeptStreamed {
    Egress(Request),
    Compute {
        body: Vec<u8>,
        want: OwnersWant,
        keep: String,
        every: Option<u64>,
    } = 2,
    Labelled {
        body: Vec<u8>,
        want: Want,
        keep: String,
        every: Option<u64>,
    },
    Routed {
        want: Want,
        call: tool::ToolCall,
    },
    RoutedTo {
        node: Option<Vec<u8>>,
        want: Want,
        call: tool::ToolCall,
    },
    Tool(ToolAsked),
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
        let kept = self.0.get(ctx, watch)?;
        kept.map(|row| watching(row).ok_or_else(|| self.unread(watch)))
            .transpose()
    }

    fn unread(&self, watch: &u64) -> Error {
        let why = "streams from a request harness never sends";
        corrupt("watched", &self.0.key(watch), why)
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
            let row = watching(row).ok_or_else(|| crate::state::WATCHES.unread(&watch))?;
            watches.put(ctx, &watch, &kept(row));
        }
    }
    let next = match every_watch_read {
        true => None,
        false => last,
    };
    Ok(next)
}

fn watching(row: KeptWatching) -> Option<Watching> {
    let request = match row.request {
        KeptStreamed::Egress(Request::Http {
            service,
            head,
            body,
        }) => Streamed::Egress(Requested {
            service,
            head,
            body,
        }),
        KeptStreamed::Egress(Request::Relay { .. } | Request::Crosspond { .. }) => return None,
        KeptStreamed::Routed { want, call } => Streamed::Tool(tool::asked(None, want, call)?),
        KeptStreamed::RoutedTo { node, want, call } => {
            Streamed::Tool(tool::asked(node, want, call)?)
        }
        KeptStreamed::Tool(asked) => Streamed::Tool(asked),
        KeptStreamed::Compute {
            body,
            want: OwnersWant { labels, .. },
            keep,
            ..
        }
        | KeptStreamed::Labelled {
            body,
            want: Want { labels },
            keep,
            ..
        } => Streamed::Run {
            job: body,
            labels,
            keep,
        },
    };
    Some(Watching {
        thread: row.thread,
        agent: row.agent,
        call: row.call,
        tool: row.tool,
        about: row.about,
        request,
    })
}

fn kept(row: Watching) -> KeptWatching {
    let request = match row.request {
        Streamed::Egress(Requested {
            service,
            head,
            body,
        }) => KeptStreamed::Egress(Request::Http {
            service,
            head,
            body,
        }),
        Streamed::Tool(asked) => KeptStreamed::Tool(asked),
        Streamed::Run { job, labels, keep } => KeptStreamed::Labelled {
            body: job,
            want: Want { labels },
            keep,
            every: None,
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
