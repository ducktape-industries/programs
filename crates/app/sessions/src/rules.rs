//! The sessions role's rules: a room program declares its rooms' sessions, a member node claims
//! one and commits its periods or says why it cannot, anyone shows the kernel a forged tick, which
//! voids it and what came after, and the validators' word settles a commit for good.
use ::program::kernel::error_from;
use ::program::{
    Error, ExecCtx, HashKind, QueryCtx, invalid, not_found, unauthorized, unexpected_reply,
    wrong_state,
};

use abi::session::{
    Commit, Committed, Declared, Event, Failure, Log, Replay, Row, Session, Standing, Tick, Tip,
    again, input_statement, inputs_leaf, merkle, root_leaf, state_root,
};

use abi::view_sign::VIEW_SIGN;
use abi::{BlobId, Root};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use identity_role::Ground;
use identity_role::ask::ActsAs;
use programs_role as roster;
use store::{Map, MoveReached, REACHED, Set};

use validators_role::WhichComputers;

pub const LOG_KIND: &str = "session-log";

const RELEASED_AT_ONCE: u64 = 64;

type Key = (String, String);

pub const SESSIONS: Map<Key, Row> = Map::new("session/");
pub const COMMITS: Map<(Key, u64), Committed> = Map::new("commit/");
pub const BARRED: Set<Vec<u8>> = Set::new("barred/");
const WROTE: Map<(Key, u64), Vec<u8>> = Map::new("wrote/");
pub const FAILURES: Map<Key, Failed> = Map::new("failure/");
const OPENINGS: Map<(Key, u64), u64> = Map::new("opening/");
pub const CHECKED: Map<(Key, Vec<u8>), u64> = Map::new("checked/");
pub const SETTLED: Map<Key, u64> = Map::new("settled/");
pub(crate) const VOIDED: Map<(Key, u64), VoidedRun> = Map::new("voided/");
/// The tick a room let go of goes on from if its name is declared again, by a hash of the name, so
/// that what a removed program leaves doesn't name it. A player signs an input for a room's name and
/// tick, so ticks that began again would let the old room's inputs run in the new one.
const CLOCKS: Map<[u8; 32], u64> = Map::new("clock/");
const CODE_LINES: &[u8] = b"code/";
pub(crate) const VOIDED_ALONE: &str = "commits voided one by one";

pub(crate) const TABLES: &[::program::schema::Table] = &[
    SESSIONS.table(),
    COMMITS.table(),
    BARRED.table(),
    WROTE.table(),
    FAILURES.table(),
    OPENINGS.table(),
    CHECKED.table(),
    SETTLED.table(),
    VOIDED.table(),
    CLOCKS.table(),
    moves::TABLES[0],
    moves::TABLES[1],
    moves::TABLES[2],
    moves::TABLES[3],
    moves::TABLES[4],
];

/// The last failure to lead a session, and the nodes that failed on its code since it was opened.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Failed {
    pub last: Failure,
    pub tried: Vec<Vec<u8>>,
}

/// Commits in a row up to `end` that commit `by`'s settlement voided; none up to `none_stands_below` stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct VoidedRun {
    by: u64,
    end: u64,
    none_stands_below: u64,
}

fn key_of(session: &Session) -> Key {
    (session.program.clone(), session.room.clone())
}

fn clock_of(ctx: &QueryCtx, key: &Key) -> [u8; 32] {
    ctx.sha256(SESSIONS.key(key))
}

fn hash_with(ctx: &QueryCtx) -> impl FnMut(&[u8]) -> [u8; 32] + '_ {
    move |bytes: &[u8]| ctx.sha256(bytes.to_vec())
}

fn empty_root(ctx: &QueryCtx) -> Root {
    state_root(std::iter::empty(), &mut hash_with(ctx))
}

pub fn row(ctx: &QueryCtx, session: &Session) -> Result<Row, Error> {
    SESSIONS.get(ctx, &key_of(session))?.ok_or_else(|| {
        not_found(format!(
            "{} declares no session for room {}",
            session.program, session.room
        ))
    })
}

fn members(ctx: &QueryCtx) -> Result<Vec<Vec<u8>>, Error> {
    let all = validators_role::computers(ctx, WhichComputers::All)?;
    Ok(all.into_iter().map(|computer| computer.key).collect())
}

fn running_code(ctx: &QueryCtx, program: &str) -> Result<Option<abi::BlobId>, Error> {
    let role = ctx.env().role(abi::role::PROGRAMS)?.clone();
    match ctx.query(
        role.clone(),
        &programs_role::Query::Program(program.to_owned()),
    )? {
        programs_role::Reply::Program { entry, .. } => {
            Ok(entry.map(|entry: roster::Entry| entry.code))
        }
        other => Err(unexpected_reply(&role, "Program", &other)),
    }
}

fn standing(ctx: &QueryCtx, session: &Session, row: Row) -> Result<Row, Error> {
    let program_runs = running_code(ctx, &session.program)?.is_some();
    let ended = row.ended || !program_runs;
    Ok(Row { ended, ..row })
}

pub fn session(ctx: &QueryCtx, session: &Session) -> Result<Option<Row>, Error> {
    SESSIONS
        .get(ctx, &key_of(session))?
        .map(|row| standing(ctx, session, row))
        .transpose()
}

pub fn declare(ctx: &ExecCtx, room: String, declared: Option<Declared>) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    let session = Session { program, room };
    let key = key_of(&session);
    let Some(declared) = declared else {
        FAILURES.remove(ctx, &key);
        if let Some(row) = SESSIONS.get(ctx, &key)? {
            let ended = Row {
                leader: None,
                since: ctx.env().height,
                ended: true,
                ..row
            };
            SESSIONS.put(ctx, &key, &ended);
        }
        return Ok(());
    };
    let ticks_and_commits = declared.tick_micros > 0 && declared.commit_every > 0;
    if !ticks_and_commits {
        return Err(invalid(
            "a session's tick and commit period are each above zero",
        ));
    }
    let row = match SESSIONS.get(ctx, &key)? {
        Some(row) => {
            let since = match unled(ctx, &session)? {
                Some(failed) if turns_over(ctx, &row, &failed.tried)? => {
                    let tried = Vec::new();
                    FAILURES.put(ctx, &key, &Failed { tried, ..failed });
                    ctx.env().height
                }
                _ => row.since,
            };
            Row {
                declared,
                since,
                ended: false,
                ..row
            }
        }
        None => {
            let clock = clock_of(ctx, &key);
            let next = CLOCKS.get(ctx, &clock)?.unwrap_or(0);
            CLOCKS.remove(ctx, &clock);
            Row {
                declared,
                leader: None,
                since: ctx.env().height,
                commits: 0,
                tip: Tip {
                    next,
                    root: empty_root(ctx),
                    present: Vec::new(),
                },
                redo: Vec::new(),
                ended: false,
            }
        }
    };
    SESSIONS.put(ctx, &key, &row);
    Ok(())
}

fn turns_over(ctx: &QueryCtx, row: &Row, tried: &[Vec<u8>]) -> Result<bool, Error> {
    let members = members(ctx)?;
    let none_left = members
        .iter()
        .all(|node| tried.contains(node) || BARRED.has(ctx, node));
    let periods = (members.len() as u64).saturating_sub(1);
    let last_turn = row
        .since
        .saturating_add(row.declared.commit_every.saturating_mul(periods));
    let over_after = match none_left {
        true => row.since,
        false => last_turn,
    };
    Ok(ctx.env().height > over_after)
}

fn lapsed(row: &Row, height: u64) -> bool {
    let deadline = row
        .since
        .saturating_add(row.declared.commit_every.saturating_mul(2));
    height > deadline
}

fn leading_node(ctx: &ExecCtx) -> Result<Vec<u8>, Error> {
    let node = ctx.env().signer()?;
    if BARRED.has(ctx, &node) {
        return Err(unauthorized(
            "this node key forged a session's tick or an input, and leads no session until the validators' vote lifts that",
        ));
    }
    if !members(ctx)?.contains(&node) {
        return Err(unauthorized("only a member node leads a session"));
    }
    Ok(node)
}

pub fn claim(ctx: &ExecCtx, session: Session) -> Result<(), Error> {
    let node = leading_node(ctx)?;
    let mut row = row(ctx, &session)?;
    if standing(ctx, &session, row.clone())?.ended {
        return Err(wrong_state(
            "this session ended: its program ended it or no longer runs",
        ));
    }
    let height = ctx.env().height;
    let leads_already = row.leader.as_ref() == Some(&node);
    let open = row.leader.is_none() || lapsed(&row, height);
    if !(leads_already || open) {
        return Err(wrong_state(format!(
            "another node leads this session until height {} passes with no commit from it",
            row.since + row.declared.commit_every * 2
        )));
    }
    let key = key_of(&session);
    OPENINGS.put(ctx, &(key.clone(), row.commits), &row.since);
    row.leader = Some(node);
    row.since = height;
    SESSIONS.put(ctx, &key, &row);
    Ok(())
}

fn released(ctx: &ExecCtx, session: &Session) -> Result<(Vec<u8>, Row), Error> {
    let node = ctx.env().signer()?;
    let mut row = row(ctx, session)?;
    if row.leader.as_ref() != Some(&node) {
        return Err(unauthorized("only the node leading a session releases it"));
    }
    row.leader = None;
    Ok((node, row))
}

pub fn release(ctx: &ExecCtx, session: Session) -> Result<(), Error> {
    let (_, row) = released(ctx, &session)?;
    SESSIONS.put(ctx, &key_of(&session), &row);
    Ok(())
}

pub fn fail(
    ctx: &ExecCtx,
    session: Session,
    code: BlobId,
    reason: String,
    detail: String,
) -> Result<(), Error> {
    let (by, mut row) = released(ctx, &session)?;
    let height = ctx.env().height;
    row.since = height;
    let key = key_of(&session);
    let mut tried = match FAILURES.get(ctx, &key)? {
        Some(failed) if failed.last.code == code => failed.tried,
        _ => Vec::new(),
    };
    if !tried.contains(&by) {
        tried.push(by.clone());
    }
    let last = Failure {
        code,
        by,
        height,
        reason,
        detail,
    };
    FAILURES.put(ctx, &key, &Failed { last, tried });
    SESSIONS.put(ctx, &key, &row);
    Ok(())
}

fn unled(ctx: &QueryCtx, session: &Session) -> Result<Option<Failed>, Error> {
    let Some(failed) = FAILURES.get(ctx, &key_of(session))? else {
        return Ok(None);
    };
    let led = row(ctx, session)?.leader.is_some();
    let of_the_code_now = running_code(ctx, &session.program)? == Some(failed.last.code);
    Ok((!led && of_the_code_now).then_some(failed))
}

pub fn failure(ctx: &QueryCtx, session: &Session) -> Result<Option<Failure>, Error> {
    Ok(unled(ctx, session)?.map(|failed| failed.last))
}

fn sorted(mut accounts: Vec<u64>) -> Vec<u64> {
    accounts.sort_unstable();
    accounts.dedup();
    accounts
}

fn present_after(log: &Log) -> Vec<u64> {
    let mut present = sorted(log.present.clone());
    for input in log.ticks.iter().flat_map(|tick| &tick.inputs) {
        match input.event {
            Event::Joined => present.push(input.account),
            Event::Left => present.retain(|account| *account != input.account),
            Event::Sent(_) => {}
        }
    }
    sorted(present)
}

fn ticks_in_order(log: &Log) -> bool {
    let within = log
        .ticks
        .iter()
        .all(|tick| (log.from..=log.to).contains(&tick.tick));
    let rising = log.ticks.windows(2).all(|pair| pair[0].tick < pair[1].tick);
    log.from <= log.to && within && rising
}

fn roots_of(ctx: &QueryCtx, ticks: &[Tick]) -> (Root, Root) {
    let mut hash = hash_with(ctx);
    let inputs: Vec<[u8; 32]> = ticks
        .iter()
        .map(|tick| inputs_leaf(tick.tick, &tick.inputs, &mut hash))
        .collect();
    let roots: Vec<[u8; 32]> = ticks
        .iter()
        .map(|tick| root_leaf(tick.tick, &tick.root, &mut hash))
        .collect();
    (
        Root(merkle::root(&inputs, &mut hash)),
        Root(merkle::root(&roots, &mut hash)),
    )
}

pub fn commit(ctx: &ExecCtx, log: Log) -> Result<u64, Error> {
    let node = leading_node(ctx)?;
    let key = key_of(&log.session);
    let mut row = row(ctx, &log.session)?;
    if row.leader.as_ref() != Some(&node) {
        return Err(unauthorized(
            "only the node leading a session commits to it",
        ));
    }
    if running_code(ctx, &log.session.program)? != Some(log.code) {
        return Err(invalid(format!(
            "{} does not run the code this log names",
            log.session.program
        )));
    }
    if log.from != row.tip.next {
        return Err(invalid(format!(
            "this session's next commit starts at tick {}",
            row.tip.next
        )));
    }
    if !ticks_in_order(&log) {
        return Err(invalid(
            "a log's ticks rise, each within the range it commits",
        ));
    }
    let snapshot_root = state_root(
        log.snapshot.iter().map(|(key, value)| (key, value)),
        &mut hash_with(ctx),
    );
    if snapshot_root != row.tip.root {
        return Err(invalid(
            "the log's snapshot is not the state the session's commits end at",
        ));
    }
    if sorted(log.present.clone()) != row.tip.present {
        return Err(invalid(
            "the log's presence is not where the session's commits end",
        ));
    }
    let (inputs_root, roots_root) = roots_of(ctx, &log.ticks);
    let taken_since = OPENINGS.get(ctx, &(key.clone(), row.commits))?.unwrap_or(0);
    match row.redo.first() {
        Some(&voided) => {
            let original = COMMITS
                .get(ctx, &(key.clone(), voided))?
                .ok_or_else(|| not_found(format!("commit {voided} is not kept")))?;
            let same_ticks = original.commit.from == log.from && original.commit.to == log.to;
            let same_inputs = inputs_again(ctx, &original)? == inputs_root;
            if !(same_ticks && same_inputs) {
                return Err(invalid(format!(
                    "commit {voided} was voided and is committed again first, with its same ticks and inputs, or only who joined and left where its node took an unsigned one"
                )));
            }
            let wrote = wrote(ctx, &key, voided, &original)?;
            WROTE.put(ctx, &(key.clone(), row.commits), &wrote);
        }
        None => keys_acted(ctx, &log, taken_since)?,
    }
    row.redo = after_the_next(ctx, &key, std::mem::take(&mut row.redo))?;
    let index = row.commits;
    OPENINGS.put(ctx, &(key.clone(), index + 1), &row.since);
    let end_root = log.ticks.last().map_or(row.tip.root, |tick| tick.root);
    let present = present_after(&log);
    let to = log.to;
    let body = abi::encode(&log);
    let line = COMMITS.key(&(key.clone(), index));
    ctx.blob_hold_on(log.code, [CODE_LINES, line.as_slice()].concat())?;
    let blob = ctx.blob_put_on(HashKind::Sha256, LOG_KIND, body, line)?;
    let committed = Committed {
        commit: Commit {
            session: log.session,
            code: log.code,
            from: log.from,
            to,
            prev_root: row.tip.root,
            inputs_root,
            roots_root,
            end_root,
            log: blob,
        },
        by: node,
        height: ctx.env().height,
        standing: Standing::Standing,
    };
    COMMITS.put(ctx, &(key.clone(), index), &committed);
    row.commits += 1;
    row.since = ctx.env().height;
    row.tip = Tip {
        next: to + 1,
        root: end_root,
        present,
    };
    FAILURES.remove(ctx, &key);
    SESSIONS.put(ctx, &key, &row);
    Ok(index)
}

fn wrote(ctx: &QueryCtx, key: &Key, index: u64, commit: &Committed) -> Result<Vec<u8>, Error> {
    let first = WROTE.get(ctx, &(key.clone(), index))?;
    Ok(first.unwrap_or_else(|| commit.by.clone()))
}

/// The inputs root a voided commit is committed again with: its own, or, for one settled
/// unsigned, that of what [`again`] leaves of its log.
fn inputs_again(ctx: &QueryCtx, original: &Committed) -> Result<Root, Error> {
    if !matches!(original.standing, Standing::Unsigned { .. }) {
        return Ok(original.commit.inputs_root);
    }
    let log = log_of(ctx, &original.commit)?;
    let mut hash = hash_with(ctx);
    let leaves: Vec<[u8; 32]> = again(&log, &original.standing)
        .iter()
        .map(|(tick, inputs)| inputs_leaf(*tick, inputs, &mut hash))
        .collect();
    Ok(Root(merkle::root(&leaves, &mut hash)))
}

fn keys_acted(ctx: &QueryCtx, log: &Log, since: u64) -> Result<(), Error> {
    let mut signers: Vec<(u64, Vec<u8>)> = log
        .ticks
        .iter()
        .flat_map(|tick| &tick.inputs)
        .filter_map(|input| match &input.event {
            Event::Sent(sent) => Some((input.account, sent.key.clone())),
            Event::Joined | Event::Left => None,
        })
        .collect();
    signers.sort_unstable();
    signers.dedup();
    if signers.is_empty() {
        return Ok(());
    }
    for (account, key) in signers {
        let on = Ground::Key { key, since };
        let among = vec![account];
        if ctx.ask_role(ActsAs { among, on })?.is_empty() {
            return Err(invalid(format!(
                "a key that signed an input of account {account} was not its key as the input was taken"
            )));
        }
    }
    Ok(())
}

fn log_of(ctx: &QueryCtx, commit: &Commit) -> Result<Log, Error> {
    let blob = ctx
        .blob_get(commit.log)
        .ok_or_else(|| not_found("the commit's log blob is not held"))?;
    abi::decode(&blob.body).map_err(error_from)
}

fn disputed(ctx: &QueryCtx, key: &Key, row: &Row, index: u64) -> Result<Committed, Error> {
    let settled = SETTLED.get(ctx, key)?.unwrap_or(0);
    let over = index < settled && !waits_to_be_committed_again(ctx, key, row, index)?;
    if over {
        return Err(wrong_state(format!(
            "commit {index} is settled for good: more than two thirds of the validators checked it"
        )));
    }
    let kept = COMMITS
        .get(ctx, &(key.clone(), index))?
        .ok_or_else(|| not_found(format!("commit {index} is not kept")))?;
    as_it_stands(ctx, key, index, kept)
}

pub fn settle(
    ctx: &ExecCtx,
    session: Session,
    index: u64,
    position: u64,
    state: Vec<(Vec<u8>, Vec<u8>)>,
) -> Result<(), Error> {
    let key = key_of(&session);
    let row = row(ctx, &session)?;
    let settled = disputed(ctx, &key, &row, index)?;
    if settled.standing != Standing::Standing {
        return Err(wrong_state(format!(
            "commit {index} is already settled or voided"
        )));
    }
    let Log { ticks, present, .. } = log_of(ctx, &settled.commit)?;
    let before = position.checked_sub(1).map(|before| before as usize);
    let prev_root = before
        .and_then(|before| ticks.get(before))
        .map_or(settled.commit.prev_root, |tick| tick.root);
    let Some(Tick { tick, inputs, root }) = ticks.into_iter().nth(position as usize) else {
        return Err(invalid(format!(
            "commit {index}'s log holds no tick at {position}"
        )));
    };
    let replayed = ctx.replay(Replay {
        program: session.program.clone(),
        code: settled.commit.code,
        state,
        prev_root,
        tick,
        inputs,
    })?;
    if replayed == root {
        return Err(invalid(
            "the kernel runs this tick to the root its node signed",
        ));
    }
    let forged = Standing::Forged { position, replayed };
    BARRED.insert(ctx, &settled.by);
    void(ctx, &key, row, index, settled, present, forged)
}

pub fn unsigned(
    ctx: &ExecCtx,
    session: Session,
    index: u64,
    position: u64,
    input: u64,
) -> Result<(), Error> {
    let key = key_of(&session);
    let mut row = row(ctx, &session)?;
    let settled = disputed(ctx, &key, &row, index)?;
    let waits = waits_to_be_committed_again(ctx, &key, &row, index)?;
    let voided = match settled.standing {
        Standing::Standing => false,
        Standing::Forged { .. } | Standing::Voided { .. } if waits => true,
        Standing::Forged { .. } | Standing::Voided { .. } | Standing::Unsigned { .. } => {
            return Err(wrong_state(format!(
                "commit {index} is already found unsigned, or committed again"
            )));
        }
    };
    let log = log_of(ctx, &settled.commit)?;
    let sent = log
        .ticks
        .get(position as usize)
        .and_then(|tick| tick.inputs.get(input as usize))
        .and_then(|input| match &input.event {
            Event::Sent(sent) => Some(sent),
            Event::Joined | Event::Left => None,
        });
    let Some(sent) = sent else {
        return Err(invalid(format!(
            "commit {index}'s log holds no sent input {input} at tick {position}"
        )));
    };
    let statement = input_statement(&session, sent.seq, &sent.body);
    let signed = ctx.verify(
        sent.scheme,
        sent.key.clone(),
        VIEW_SIGN.as_bytes(),
        statement,
        sent.proof.clone(),
    )?;
    if signed {
        return Err(invalid("the input's proof is its key's"));
    }
    let unsigned = Standing::Unsigned { position, input };
    let writer = wrote(ctx, &key, index, &settled)?;
    BARRED.insert(ctx, &writer);
    if !voided {
        return void(ctx, &key, row, index, settled, log.present, unsigned);
    }
    let found = Committed {
        standing: unsigned,
        ..settled
    };
    COMMITS.put(ctx, &(key.clone(), index), &found);
    if row.leader.as_ref() == Some(&writer) {
        row.leader = None;
        SESSIONS.put(ctx, &key, &row);
    }
    Ok(())
}

fn voided_run_of(ctx: &QueryCtx, key: &Key, index: u64) -> Result<Option<(u64, VoidedRun)>, Error> {
    let mut range = VOIDED.prefix_of(key);
    range.end = Some(VOIDED.key(&(key.clone(), index + 1)));
    let nearest = VOIDED.scan(ctx, range.reverse().limit(1))?;
    let mut runs = nearest.into_iter().map(|((_, first), run)| (first, run));
    Ok(runs.find(|(_, run)| index < run.end))
}

fn next_voided_run(
    ctx: &QueryCtx,
    key: &Key,
    from: u64,
) -> Result<Option<(u64, VoidedRun)>, Error> {
    let mut range = VOIDED.prefix_of(key);
    range.start = VOIDED.key(&(key.clone(), from));
    let next = VOIDED.scan(ctx, range.limit(1))?;
    let mut runs = next.into_iter().map(|((_, first), run)| (first, run));
    Ok(runs.next())
}

fn standing_runs(
    ctx: &QueryCtx,
    key: &Key,
    from: u64,
    commits: u64,
) -> Result<Vec<(u64, u64)>, Error> {
    let mut runs = Vec::new();
    let mut first = from;
    while first < commits {
        let (end, goes_on_at) = match next_voided_run(ctx, key, first)? {
            Some((voided, run)) => (voided, run.none_stands_below),
            None => (commits, commits),
        };
        if first < end {
            runs.push((first, end));
        }
        first = goes_on_at;
    }
    Ok(runs)
}

fn as_it_stands(
    ctx: &QueryCtx,
    key: &Key,
    index: u64,
    kept: Committed,
) -> Result<Committed, Error> {
    if kept.standing != Standing::Standing {
        return Ok(kept);
    }
    let standing = match voided_run_of(ctx, key, index)? {
        Some((_, run)) => Standing::Voided { by: run.by },
        None => Standing::Standing,
    };
    Ok(Committed { standing, ..kept })
}

fn waits_to_be_committed_again(
    ctx: &QueryCtx,
    key: &Key,
    row: &Row,
    index: u64,
) -> Result<bool, Error> {
    let first = voided_run_of(ctx, key, index)?.map_or(index, |(first, _)| first);
    Ok(row.redo.iter().any(|next| (first..=index).contains(next)))
}

fn after_the_next(ctx: &QueryCtx, key: &Key, mut redo: Vec<u64>) -> Result<Vec<u64>, Error> {
    let Some(next) = redo.first_mut() else {
        return Ok(redo);
    };
    let run = voided_run_of(ctx, key, *next)?;
    let after = *next + 1;
    match run.is_some_and(|(_, run)| after < run.end) {
        true => *next = after,
        false => {
            redo.remove(0);
        }
    }
    Ok(redo)
}

pub(crate) fn voided_alone_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
) -> Result<Option<Vec<u8>>, Error> {
    let batch = COMMITS.batch(ctx, after.as_deref(), 100)?;
    a_run_for_each_voided(ctx, batch.rows)?;
    Ok(batch.next)
}

fn a_run_for_each_voided(
    ctx: &ExecCtx,
    commits: Vec<((Key, u64), Committed)>,
) -> Result<(), Error> {
    for ((key, index), committed) in commits {
        let by = match committed.standing {
            Standing::Standing => continue,
            Standing::Voided { by } => by,
            Standing::Forged { .. } | Standing::Unsigned { .. } => index,
        };
        if voided_run_of(ctx, &key, index)?.is_some() {
            continue;
        }
        let end = index + 1;
        let alone = VoidedRun {
            by,
            end,
            none_stands_below: end,
        };
        VOIDED.put(ctx, &(key, index), &alone);
    }
    Ok(())
}

fn before_that_walk_ends(ctx: &ExecCtx, key: &Key, from: u64) -> Result<(), Error> {
    let walked = REACHED.get(ctx, &VOIDED_ALONE.to_owned())?;
    if walked == Some(MoveReached::End) {
        return Ok(());
    }
    let mut range = COMMITS.prefix_of(key);
    range.start = COMMITS.key(&(key.clone(), from));
    a_run_for_each_voided(ctx, COMMITS.scan(ctx, range)?)
}

fn void(
    ctx: &ExecCtx,
    key: &Key,
    mut row: Row,
    index: u64,
    mut settled: Committed,
    present: Vec<u64>,
    standing: Standing,
) -> Result<(), Error> {
    settled.standing = standing;
    before_that_walk_ends(ctx, key, index)?;
    let runs = standing_runs(ctx, key, index, row.commits)?;
    for (first, end) in &runs {
        let run = VoidedRun {
            by: index,
            end: *end,
            none_stands_below: row.commits,
        };
        VOIDED.put(ctx, &(key.clone(), *first), &run);
    }
    let firsts = runs.into_iter().map(|(first, _)| first);
    row.redo = firsts.chain(row.redo).collect();
    match OPENINGS.get(ctx, &(key.clone(), index))? {
        Some(opening) => OPENINGS.put(ctx, &(key.clone(), row.commits), &opening),
        None => OPENINGS.remove(ctx, &(key.clone(), row.commits)),
    }
    row.tip = Tip {
        next: settled.commit.from,
        root: settled.commit.prev_root,
        present: sorted(present),
    };
    row.leader = None;
    COMMITS.put(ctx, &(key.clone(), index), &settled);
    SESSIONS.put(ctx, key, &row);
    Ok(())
}

fn passed_by_enough(mut each: Vec<u64>, validators: usize) -> u64 {
    each.sort_unstable_by(|one, other| other.cmp(one));
    let two_thirds = validators * 2 / 3;
    each.get(two_thirds).copied().unwrap_or(0)
}

pub fn checked(ctx: &ExecCtx, session: Session, commits: u64) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    let key = key_of(&session);
    let row = row(ctx, &session)?;
    let validators = validators_role::validators(ctx)?;
    if !validators.contains(&node) {
        return Err(unauthorized(
            "only a validator says how far it checked a session's commits",
        ));
    }
    if commits > row.commits {
        return Err(invalid(format!(
            "this session holds {} commits",
            row.commits
        )));
    }
    let said = CHECKED.get(ctx, &(key.clone(), node.clone()))?.unwrap_or(0);
    if commits <= said {
        return Err(wrong_state(format!(
            "this validator already said it checked {said} commits"
        )));
    }
    CHECKED.put(ctx, &(key.clone(), node), &commits);
    let mut each = Vec::new();
    for ((_, node), commits) in CHECKED.scan(ctx, CHECKED.prefix_of(&key))? {
        match validators.contains(&node) {
            true => each.push(commits),
            false => CHECKED.remove(ctx, &(key.clone(), node)),
        }
    }
    let before = SETTLED.get(ctx, &key)?.unwrap_or(0);
    let settled = passed_by_enough(each, validators.len()).max(before);
    SETTLED.put(ctx, &key, &settled);
    let_settled_go(ctx, &key, &row, settled)
}

fn let_settled_go(ctx: &ExecCtx, key: &Key, row: &Row, settled: u64) -> Result<(), Error> {
    let last = row.commits.saturating_sub(1);
    let committed_again = row.redo.iter().min().copied().unwrap_or(last);
    let kept_from = settled.min(last).min(committed_again);
    let_commits_go(ctx, key, kept_from)?;
    Ok(())
}

pub fn let_go(ctx: &ExecCtx, session: &Session) -> Result<(), Error> {
    let key = key_of(session);
    let row = row(ctx, session)?;
    if running_code(ctx, &session.program)?.is_some() {
        return Err(wrong_state(format!(
            "{} runs, so its rooms stay: a room is let go once its program was removed",
            session.program
        )));
    }
    let ran_until = let_commits_go(ctx, &key, row.commits)?.max(row.tip.next);
    let clock = clock_of(ctx, &key);
    let ran_until = CLOCKS.get(ctx, &clock)?.unwrap_or(0).max(ran_until);
    CLOCKS.put(ctx, &clock, &ran_until);
    if !COMMITS
        .scan(ctx, COMMITS.prefix_of(&key).limit(1))?
        .is_empty()
    {
        return Ok(());
    }
    for (row, _) in OPENINGS.scan(ctx, OPENINGS.prefix_of(&key))? {
        OPENINGS.remove(ctx, &row);
    }
    for (row, _) in CHECKED.scan(ctx, CHECKED.prefix_of(&key))? {
        CHECKED.remove(ctx, &row);
    }
    SETTLED.remove(ctx, &key);
    FAILURES.remove(ctx, &key);
    SESSIONS.remove(ctx, &key);
    Ok(())
}

/// Lets go of the lowest commits below `kept_from`, and answers the tick after all that they ran.
fn let_commits_go(ctx: &ExecCtx, key: &Key, kept_from: u64) -> Result<u64, Error> {
    let lowest = COMMITS.prefix_of(key).limit(RELEASED_AT_ONCE);
    let kept = COMMITS.scan(ctx, lowest)?.into_iter();
    let let_go: Vec<(u64, u64)> = kept
        .map(|((_, index), kept)| (index, kept.commit.to + 1))
        .take_while(|(index, _)| *index < kept_from)
        .collect();
    for (index, _) in &let_go {
        let row = (key.clone(), *index);
        let line = COMMITS.key(&row);
        ctx.blob_release_lines([CODE_LINES, line.as_slice()].concat());
        ctx.blob_release_lines(line);
        OPENINGS.remove(ctx, &row);
        WROTE.remove(ctx, &row);
        COMMITS.remove(ctx, &row);
    }
    let Some((last, _)) = let_go.last() else {
        return Ok(0);
    };
    let lowest = VOIDED.prefix_of(key).limit(RELEASED_AT_ONCE);
    let runs = VOIDED.scan(ctx, lowest)?.into_iter();
    for (row, _) in runs.take_while(|(_, run)| run.end <= last + 1) {
        VOIDED.remove(ctx, &row);
    }
    Ok(let_go
        .iter()
        .map(|(_, ran_until)| *ran_until)
        .max()
        .unwrap_or(0))
}

pub fn lift(ctx: &ExecCtx, node: Vec<u8>) -> Result<(), Error> {
    if ctx.env().authority().is_err() {
        return Err(unauthorized(
            "only the validators' vote lets a barred node lead again",
        ));
    }
    if !BARRED.has(ctx, &node) {
        return Err(not_found("this node key is not barred"));
    }
    BARRED.remove(ctx, &node);
    Ok(())
}

pub fn barred(ctx: &QueryCtx, after: Option<Vec<u8>>, limit: u32) -> Result<Vec<Vec<u8>>, Error> {
    let mut range = BARRED.prefix_of(&());
    if let Some(after) = after {
        let mut start = BARRED.key(&after);
        start.push(0);
        range.start = start;
    }
    BARRED.scan(ctx, range.limit(u64::from(limit)))
}

pub fn commits(
    ctx: &QueryCtx,
    session: &Session,
    after: Option<u64>,
    limit: u32,
) -> Result<Vec<(u64, Committed)>, Error> {
    let key = key_of(session);
    let start = after.map_or(0, |after| after + 1);
    let mut range = COMMITS.prefix_of(&key);
    range.start = COMMITS.key(&(key.clone(), start));
    let rows = COMMITS.scan(ctx, range.limit(u64::from(limit)))?;
    rows.into_iter()
        .map(|((_, index), kept)| Ok((index, as_it_stands(ctx, &key, index, kept)?)))
        .collect()
}

pub fn sessions(
    ctx: &QueryCtx,
    after: Option<&Session>,
    limit: u32,
) -> Result<Vec<(Session, Row)>, Error> {
    let mut range = SESSIONS.prefix_of(&());
    if let Some(after) = after {
        let mut start = SESSIONS.key(&key_of(after));
        start.push(0);
        range.start = start;
    }
    let rows = SESSIONS.scan(ctx, range.limit(u64::from(limit)))?;
    rows.into_iter()
        .map(|((program, room), row)| {
            let session = Session { program, room };
            let row = standing(ctx, &session, row)?;
            Ok((session, row))
        })
        .collect()
}
