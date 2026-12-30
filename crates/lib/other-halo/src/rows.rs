//! What the program keeps: its two records, and every row written out of them ([`kept`]).
use std::collections::BTreeMap;

use abi::BlobId;
use abi::role::halo::{
    APPROVED as APPROVED_AT, Approved, GRANTS as GRANTS_AT, NODES as NODES_AT,
    OPTIONAL as OPTIONAL_AT, OWNER_GRANTS as OWNER_GRANTS_AT, SLOTS as SLOTS_AT,
};
use abi::{AccountNumber, encode};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use halo_role::{
    Capability, Command, Coordinators, Grants, Lane, Open, PlacementId, Runs, Slot, Terms,
    node_label, over_a_computer,
};
use program::schema::Table;
use program::{Error, ExecCtx, QueryCtx, not_found};
use store::{Item, KeyCodec, Map, Row, Set};

pub(crate) const COMPUTERS: Map<Vec<u8>, Machine> = Map::new("computer/");
pub(crate) const PROGRAMS: Map<String, Permits> = Map::new("program/");
pub(crate) const LANES: Map<String, Lane> = Map::new("lane/");
pub(crate) const MEETS: Item<Coordinators> = Item::new("coordinators");
/// The coordinators its link leads through. A node reads the row itself.
pub(crate) const FOUND_THROUGH: Item<Vec<Vec<u8>>> = Item::new(abi::role::halo::OPENS_BY_LINK);
pub(crate) const LAST_SLOT: Item<PlacementId> = Item::new("last-slot");

/// The computers of each account.
pub(crate) const OWNED: Set<(AccountNumber, Vec<u8>)> = Set::new("owner/");
/// The computers each program was put to work on.
pub(crate) const WORKS_AT: Set<(String, Vec<u8>)> = Set::new("works-at/");
/// The computer and the program of each slot.
pub(crate) const SLOT_OF: Map<PlacementId, (Vec<u8>, String)> = Map::new("slot/");

/// What a halo proves (`abi::role::halo`).
pub(crate) const NODES: Map<Vec<u8>, Option<AccountNumber>> = Map::new(NODES_AT);
pub(crate) const SLOTS: Map<(Vec<u8>, PlacementId), Slot> = Map::new(SLOTS_AT);
pub(crate) const GRANTS: Map<String, Grants> = Map::new(GRANTS_AT);
pub(crate) const OPTIONAL: Map<String, Vec<Capability>> = Map::new(OPTIONAL_AT);
pub(crate) const TAKES: Map<Vec<u8>, Vec<Capability>> = Map::new(OWNER_GRANTS_AT);
pub(crate) const APPROVED: Map<(Vec<u8>, String, String), Approved> = Map::new(APPROVED_AT);

pub(crate) const TABLES: &[Table] = &[
    COMPUTERS.table(),
    PROGRAMS.table(),
    LANES.table(),
    MEETS.table(),
    FOUND_THROUGH.table(),
    LAST_SLOT.table(),
    OWNED.table(),
    WORKS_AT.table(),
    SLOT_OF.table(),
    NODES.table(),
    SLOTS.table(),
    GRANTS.table(),
    OPTIONAL.table(),
    TAKES.table(),
    APPROVED.table(),
];

/// What the vote lets one program do on computers.
#[derive(Clone, Default, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Permits {
    pub grants: Grants,
    pub optional: Vec<Capability>,
}

/// The invite a computer came by, which is used up once its owner says that it is theirs.
#[derive(Clone, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CameBy {
    pub name: String,
    pub invite: Vec<u8>,
    pub proof: Vec<u8>,
}

#[derive(Clone, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Machine {
    pub owner: Option<AccountNumber>,
    pub asks: Option<AccountNumber>,
    pub came_by: Option<CameBy>,
    pub since: u64,
    /// What its halo can do.
    pub can: Vec<Capability>,
    pub runs: Option<Open<Runs>>,
    /// What each program has there, by its name.
    pub apps: BTreeMap<String, App>,
}

#[derive(Clone, Default, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct App {
    /// The powers over the computer its owner said yes to.
    pub lets: Vec<Capability>,
    pub commands: BTreeMap<String, Approval>,
    pub work: Option<Work>,
}

#[derive(Clone, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Approval {
    pub command: Command,
    pub by: AccountNumber,
    pub at: u64,
}

#[derive(Clone, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Work {
    pub id: PlacementId,
    pub by: AccountNumber,
    pub since: u64,
    /// None for everyone in the network.
    pub callers: Option<Vec<AccountNumber>>,
    /// The code the computer said it cannot run.
    pub cannot: Option<BlobId>,
}

pub(crate) fn with<T: Ord>(mut held: Vec<T>, more: Vec<T>) -> Vec<T> {
    held.extend(more);
    held.sort();
    held.dedup();
    held
}

impl Machine {
    pub fn asking(owner: AccountNumber, since: u64) -> Machine {
        Machine {
            owner: None,
            asks: Some(owner),
            came_by: None,
            since,
            can: Capability::BY_DEFAULT.to_vec(),
            runs: None,
            apps: BTreeMap::new(),
        }
    }

    /// Of any program there, as far as the computer can: a halo hands each the part it may have.
    fn takes(&self) -> Vec<Capability> {
        let lets = self.apps.values().flat_map(|app| app.lets.iter().copied());
        let mut takes: Vec<Capability> = lets
            .chain([Capability::Submit, Capability::Lane])
            .filter(|grant| self.can.contains(grant))
            .collect();
        takes.sort();
        takes.dedup();
        takes
    }

    /// What a halo hands a program there while it runs.
    pub fn hands(&self, permits: &Permits) -> Vec<Capability> {
        permits.grants.granted(&permits.optional, &self.takes())
    }

    pub fn work(&self, program: &str) -> Option<&Work> {
        self.apps.get(program)?.work.as_ref()
    }

    /// What a placement of `program` names: all it may do there, and before it is there what it would be
    /// handed.
    pub fn named_by_a_place(&self, program: &str, permits: &Permits) -> Vec<Capability> {
        let lets = self.apps.get(program).map(|app| app.lets.clone());
        let lets = lets.unwrap_or_default();
        match self.work(program) {
            Some(_) => lets,
            None => with(lets, self.unsaid(program, permits)),
        }
    }

    /// What `program` needs there, or would be handed, and has no yes of the owner's to.
    pub fn unsaid(&self, program: &str, permits: &Permits) -> Vec<Capability> {
        let lets = self.apps.get(program).map(|app| app.lets.as_slice());
        let lets = lets.unwrap_or_default();
        let mut unsaid = self.hands(permits);
        unsaid.retain(|grant| over_a_computer(*grant) & !lets.contains(grant));
        unsaid
    }

    /// What `program` needs and the computer cannot do.
    pub fn lacks(&self, permits: &Permits) -> Vec<Capability> {
        let mut lacks = permits.grants.grants.clone();
        lacks.retain(|grant| !self.can.contains(grant));
        lacks
    }
}

impl Work {
    pub fn terms(&self, key: &[u8]) -> Terms {
        Terms {
            labels: vec![node_label(key)],
            reserved: true,
            callers: self.callers.clone(),
        }
    }

    pub fn slot(&self, key: &[u8], program: &str) -> Slot {
        Slot {
            id: self.id,
            node: key.to_vec(),
            program: program.to_owned(),
            folder: None,
            by: self.by,
            since: self.since,
        }
    }
}

/// A computer as it stands, with what each program that runs there is handed.
#[derive(Clone, Default)]
pub(crate) struct Stands {
    pub computer: Option<Machine>,
    running: BTreeMap<String, Vec<Capability>>,
}

pub(crate) fn stands(ctx: &QueryCtx, key: &Vec<u8>) -> Result<Stands, Error> {
    let Some(computer) = COMPUTERS.get(ctx, key)? else {
        return Ok(Stands::default());
    };
    let mut running = BTreeMap::new();
    let at_work = computer.apps.iter().filter(|(_, app)| app.work.is_some());
    for (program, _) in at_work {
        let permits = PROGRAMS.get(ctx, program)?.unwrap_or_default();
        if computer.lacks(&permits).is_empty() {
            running.insert(program.clone(), computer.hands(&permits));
        }
    }
    Ok(Stands {
        computer: Some(computer),
        running,
    })
}

impl Stands {
    pub fn listed(&self, key: &[u8]) -> Result<Machine, Error> {
        let listed = self.computer.clone();
        listed.ok_or_else(|| not_found(format!("no computer is listed as {}", abi::hex(key))))
    }

    /// The slot of `program` where it runs, and what it is handed.
    pub fn runs(&self, program: &str) -> Option<(&Work, &[Capability])> {
        let grants = self.running.get(program)?;
        let app = self.computer.as_ref()?.apps.get(program)?;
        Some((app.work.as_ref()?, grants.as_slice()))
    }

    pub fn running(&self) -> impl Iterator<Item = &String> {
        self.running.keys()
    }

    /// Whom `program` answers there and what it is handed, as bytes to compare.
    fn as_run(&self, key: &[u8], program: &str) -> Option<Vec<u8>> {
        let (work, grants) = self.runs(program)?;
        let terms = work.terms(key);
        let run = (work.id, grants, terms, &work.cannot);
        Some(encode(&run))
    }
}

/// Keeps `now` of a computer that stood as `was`, writes every row anew that says something of it, and
/// answers the programs that ran there otherwise until now.
pub(crate) fn kept(
    ctx: &ExecCtx,
    key: &Vec<u8>,
    was: &Stands,
    now: Option<Machine>,
) -> Result<Vec<String>, Error> {
    match &now {
        Some(computer) => COMPUTERS.put(ctx, key, computer),
        None => COMPUTERS.remove(ctx, key),
    }
    let now = stands(ctx, key)?;
    written(ctx, key, was, false);
    written(ctx, key, &now, true);
    let otherwise = |program: &&String| was.as_run(key, program) != now.as_run(key, program);
    Ok(was.running().filter(otherwise).cloned().collect())
}

fn written(ctx: &ExecCtx, key: &Vec<u8>, of: &Stands, stands: bool) {
    let Some(computer) = &of.computer else {
        return;
    };
    row(ctx, &NODES, key, &computer.owner, stands);
    row(ctx, &TAKES, key, &computer.takes(), stands);
    if let Some(owner) = computer.owner {
        named(ctx, &OWNED, &(owner, key.clone()), stands);
    }
    for (program, app) in &computer.apps {
        if let Some(work) = &app.work {
            named(ctx, &WORKS_AT, &(program.clone(), key.clone()), stands);
            let slot_of = (key.clone(), program.clone());
            row(ctx, &SLOT_OF, &work.id, &slot_of, stands);
        }
        for (name, approval) in &app.commands {
            let at = (key.clone(), program.clone(), name.clone());
            row(ctx, &APPROVED, &at, &approval.proven(), stands);
        }
    }
    for program in of.running() {
        if let Some((work, _)) = of.runs(program) {
            let slot = work.slot(key, program);
            row(ctx, &SLOTS, &(key.clone(), work.id), &slot, stands);
        }
    }
}

fn row<K: KeyCodec, V: Row>(
    ctx: &ExecCtx,
    table: &Map<K, V>,
    key: &K,
    value: &V::Value,
    stands: bool,
) {
    match stands {
        true => table.put(ctx, key, value),
        false => table.remove(ctx, key),
    }
}

fn named<K: KeyCodec>(ctx: &ExecCtx, table: &Set<K>, key: &K, stands: bool) {
    match stands {
        true => table.insert(ctx, key),
        false => table.remove(ctx, key),
    }
}

impl Approval {
    fn proven(&self) -> Approved {
        let Command {
            file,
            words,
            parts,
            sha256,
            folder,
            connect,
        } = self.command.clone();
        Approved {
            file,
            words,
            parts,
            sha256,
            folder,
            connect,
            by: self.by,
        }
    }
}
