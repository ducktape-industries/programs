//! What a node says it counted, as metrics tells it. A halo asks whichever node it is linked with, so
//! what a node counted of itself is told only where it names itself as the one of this computer; what an
//! older node does not say is not told.
use std::collections::BTreeMap;

use serde::Deserialize;

use super::{Tallied, count, mean, of, spreads};
use crate::spread::Buckets;
use crate::{Count, Counted, Counts, MINUTE, Spreads, Told, Whose};

#[derive(Default, Deserialize)]
#[serde(default)]
struct Health {
    node: String,
    now_ms: u64,
    build: Build,
    tip: Tip,
    applied: Applied,
    queries: Option<Vec<Answered>>,
    stored: Option<Vec<Stored>>,
    memory: Vec<Held>,
    members: Vec<Member>,
    blob_store: Option<BlobStore>,
    requests: Vec<Requests>,
}

/// When the node began to count, and at which height.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Build {
    started_ms: Option<u64>,
    started_at: u64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Tip {
    height: u64,
    age_ms: u64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Applied {
    blocks: u64,
    total_us: u64,
    spread: Vec<(u16, u64)>,
    programs: Vec<Ran>,
    counted: Lists,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Lists {
    runs: Option<Vec<Ran>>,
    tables: Option<Vec<Table>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Call {
    Op,
    Query,
    Kernel,
}

/// Runs of a program, all of them or those of one kind.
#[derive(Deserialize)]
struct Ran {
    program: Option<String>,
    #[serde(default)]
    call: Option<Call>,
    #[serde(default)]
    name: String,
    runs: u64,
    #[serde(default)]
    refused: Option<u64>,
    own_us: u64,
    state_us: u64,
    blobs_us: u64,
    loading_us: u64,
    parking_us: u64,
    #[serde(default)]
    instances_us: u64,
    #[serde(default)]
    queries_us: u64,
    #[serde(default)]
    spread: Vec<(u16, u64)>,
}

impl Ran {
    fn us(&self) -> u64 {
        self.own_us
            + self.state_us
            + self.blobs_us
            + self.loading_us
            + self.parking_us
            + self.instances_us
            + self.queries_us
    }
}

#[derive(Deserialize)]
struct Table {
    program: String,
    table: Option<String>,
    #[serde(default)]
    added: Option<u64>,
    written: u64,
    deleted: u64,
}

#[derive(Deserialize)]
struct Answered {
    /// The kind of who asked.
    #[serde(default)]
    by: String,
    program: Option<String>,
    #[serde(default)]
    name: Option<String>,
    queries: u64,
    ran_out: u64,
    us: u64,
    #[serde(default)]
    fuel: Option<u64>,
    #[serde(default)]
    spread: Vec<(u16, u64)>,
}

impl Answered {
    /// What a program asks apart from the blocks, for an agent or for a long piece of work of its own, keeps no
    /// screen from being drawn, and each may take a second by design. Among the others it would hide how
    /// long people wait.
    fn is_a_programs(&self) -> bool {
        self.by == "program"
    }
}

#[derive(Deserialize)]
struct Stored {
    program: String,
    rows: u64,
    bytes: u64,
}

#[derive(Deserialize)]
struct Held {
    program: String,
    most_bytes: u64,
}

#[derive(Deserialize)]
struct Member {
    key: String,
    signed: Option<u64>,
}

#[derive(Deserialize)]
struct BlobStore {
    live_bytes: u64,
    dead_bytes: u64,
}

#[derive(Deserialize)]
struct Requests {
    open: u64,
}

pub(super) fn counted(
    health: &[u8],
    computer: &[u8],
) -> Result<Option<Tallied>, serde_json::Error> {
    let health: Health = serde_json::from_slice(health)?;
    let Some(began) = health.build.started_ms else {
        return Ok(None);
    };
    let is_of_here = health.node == abi::hex(computer);
    let mut told = vec![itself(&health, began)];
    told.extend(signatures(&health));
    let Health {
        applied,
        queries,
        stored,
        memory,
        ..
    } = health;
    told.extend(applied.programs.into_iter().filter_map(program));
    let mut spread: Vec<Spreads> = Vec::new();
    spread.extend(spreads(Counted::BlockWork, None, None, applied.spread));
    let ran = applied.counted.runs.into_iter().flatten();
    for mut ran in ran {
        let took = std::mem::take(&mut ran.spread);
        if let Some(op) = op(ran) {
            let (program, part) = (op.program.clone(), op.part.clone());
            spread.extend(spreads(Counted::OpTime, program, part, took));
            told.push(op);
        }
    }
    let tables = applied.counted.tables.into_iter().flatten();
    told.extend(tables.filter_map(table));
    let queries = queries.unwrap_or_default();
    spread.extend(answering(&queries));
    told.extend(answers(queries));
    told.extend(stored.into_iter().flatten().map(kept));
    told.extend(memory.into_iter().map(|held| {
        of(
            held.program,
            None,
            vec![count(Counted::Memory, held.most_bytes)],
        )
    }));
    if !is_of_here {
        told.iter_mut().for_each(alike);
    }
    let counts = Counts { began, told };
    Ok(Some(Tallied {
        counts,
        spreads: spread,
    }))
}

fn alike(told: &mut Told) {
    told.counts
        .retain(|count| count.of.whose() == Whose::AnyOnes);
}

fn itself(health: &Health, began: u64) -> Told {
    let Health {
        now_ms,
        build,
        tip,
        applied,
        blob_store,
        requests,
        ..
    } = health;
    let mut counts = vec![
        mean(
            Counted::BlockPace,
            (tip.height.saturating_sub(build.started_at)).saturating_mul(MINUTE),
            now_ms.saturating_sub(began),
        ),
        count(Counted::BlockBehind, tip.age_ms.saturating_mul(1_000)),
        mean(Counted::BlockWork, applied.total_us, applied.blocks),
        count(
            Counted::OpenAsks,
            requests.iter().map(|route| route.open).sum(),
        ),
    ];
    if let Some(blobs) = blob_store {
        counts.push(count(Counted::BlobsKept, blobs.live_bytes));
        counts.push(count(Counted::BlobsLeft, blobs.dead_bytes));
    }
    Told::itself(counts)
}

fn signatures(health: &Health) -> impl Iterator<Item = Told> {
    let height = health.tip.height;
    health.members.iter().filter_map(move |member| {
        let behind = height.saturating_sub(member.signed?);
        Some(Told {
            program: None,
            part: Some(member.key.clone()),
            counts: vec![count(Counted::SignedBehind, behind)],
        })
    })
}

fn program(ran: Ran) -> Option<Told> {
    let counts = vec![
        count(Counted::BlockTime, ran.us()),
        count(Counted::StateTime, ran.state_us),
    ];
    Some(of(ran.program?, None, counts))
}

fn op(ran: Ran) -> Option<Told> {
    if ran.call != Some(Call::Op) {
        return None;
    }
    let mut counts = vec![
        count(Counted::Ops, ran.runs),
        mean(Counted::OpTime, ran.us(), ran.runs),
    ];
    counts.extend(
        ran.refused
            .map(|refused| count(Counted::OpsRefused, refused)),
    );
    Some(of(ran.program?, Some(ran.name), counts))
}

fn table(table: Table) -> Option<Told> {
    let name = table.table?.trim_end_matches('/').to_owned();
    let mut counts = vec![
        count(Counted::RowsWritten, table.written),
        count(Counted::RowsDeleted, table.deleted),
    ];
    counts.extend(table.added.map(|added| count(Counted::RowsAdded, added)));
    Some(of(table.program, Some(name), counts))
}

fn kept(stored: Stored) -> Told {
    let counts = vec![
        count(Counted::Stored, stored.bytes),
        count(Counted::Rows, stored.rows),
    ];
    of(stored.program, None, counts)
}

/// How much a program took to answer queries, of all kinds or of one, whoever asked them, and how long those
/// took that no program asked.
#[derive(Default)]
struct Took {
    queries: u64,
    ran_out: u64,
    fuel: Option<u64>,
    timed: u64,
    us: u64,
}

impl Took {
    fn and(&mut self, more: &Answered) {
        self.queries += more.queries;
        self.ran_out += more.ran_out;
        if !more.is_a_programs() {
            self.timed += more.queries;
            self.us += more.us;
        }
        self.fuel = match more.fuel {
            Some(fuel) => Some(self.fuel.unwrap_or_default() + fuel),
            None => self.fuel,
        };
    }

    fn of_all_kinds(&self) -> Vec<Count> {
        let mut counts = vec![
            count(Counted::Queries, self.queries),
            count(Counted::QueriesCut, self.ran_out),
        ];
        if self.timed > 0 {
            counts.push(mean(Counted::QueryTime, self.us, self.timed));
        }
        counts
    }

    fn of_one_kind(&self) -> Vec<Count> {
        let work = self
            .fuel
            .map(|fuel| mean(Counted::QueryWork, fuel, self.queries));
        let mut counts = vec![count(Counted::QueriesByName, self.queries)];
        counts.extend(work);
        counts
    }
}

fn answering(answered: &[Answered]) -> Vec<Spreads> {
    let mut programs: BTreeMap<&String, Buckets> = BTreeMap::new();
    for kind in answered.iter().filter(|kind| !kind.is_a_programs()) {
        let Some(program) = &kind.program else {
            continue;
        };
        let took = programs.entry(program).or_default();
        for (bucket, held) in &kind.spread {
            *took.entry(*bucket).or_default() += held;
        }
    }
    let programs = programs.into_iter().filter_map(|(program, took)| {
        let took = took.into_iter().collect();
        spreads(Counted::QueryTime, Some(program.clone()), None, took)
    });
    programs.collect()
}

fn answers(answered: Vec<Answered>) -> Vec<Told> {
    let mut programs: BTreeMap<String, Took> = BTreeMap::new();
    let mut kinds: BTreeMap<(String, String), Took> = BTreeMap::new();
    for kind in answered {
        let Some(program) = &kind.program else {
            continue;
        };
        programs.entry(program.clone()).or_default().and(&kind);
        if let Some(name) = &kind.name {
            let called = (program.clone(), name.clone());
            kinds.entry(called).or_default().and(&kind);
        }
    }
    let all = programs
        .into_iter()
        .map(|(program, took)| of(program, None, took.of_all_kinds()));
    let each = kinds
        .into_iter()
        .map(|((program, name), took)| of(program, Some(name), took.of_one_kind()));
    all.chain(each).collect()
}
