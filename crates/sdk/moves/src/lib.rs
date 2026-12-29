//! The work a program's old rows need from its new code, one page a run: the first page in the
//! block the code lands in, or once what that work asks has landed too, and each next one as the
//! program's own run when its turn comes among the programs that have such work.
use borsh::{BorshDeserialize, BorshSerialize};
use program::schema::Table;
use program::{BlobId, Entry, Error, ExecCtx, Range, Reply};
use programs_contract::{Change, Pending, Query, Reply as Programs};
use store::{Item, MoveReached, PageRequest, PageResponse, REACHED};

mod again;
#[cfg(test)]
mod tests;

use again::{AGAIN, CLEARED_TO, CONSIDERED};

/// One page of a move: the cursor the page before it answered, and the next one, none at the end.
pub type Page = fn(&ExecCtx, Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error>;

/// One walk over old rows, under a name its program never gives to another, with what tells it to
/// walk again once a network that went back to older code takes this code again.
pub struct Move {
    pub name: &'static str,
    pub page: Page,
    into: &'static [Table],
    whole: Option<Whole>,
    clears: &'static [Table],
    out_of: &'static [&'static str],
    is_part_of_landing: bool,
}

struct Whole {
    mark: Table,
    written: fn(&ExecCtx),
}

impl Move {
    pub const fn new(name: &'static str, page: Page) -> Move {
        Move {
            name,
            page,
            into: &[],
            whole: None,
            clears: &[],
            out_of: &[],
            is_part_of_landing: false,
        }
    }

    /// Its one page moves in the block the code lands in, whatever other programs still run there: the
    /// new code can't answer a frame right before it, and it asks no other program.
    pub const fn part_of_landing(self) -> Move {
        Move {
            is_part_of_landing: true,
            ..self
        }
    }

    pub const fn into(self, into: &'static [Table]) -> Move {
        Move { into, ..self }
    }

    /// The one row that says everything is walked, which readers ask before they trust `into`, and
    /// `written`, which writes it as the walk's own end does: a founding has nothing to walk, so
    /// `founded` writes it at once.
    pub const fn whole_at(self, mark: Table, written: fn(&ExecCtx)) -> Move {
        Move {
            whole: Some(Whole { mark, written }),
            ..self
        }
    }

    pub const fn out_of(self, out_of: &'static [&'static str]) -> Move {
        Move { out_of, ..self }
    }

    pub const fn clearing(self, clears: &'static [Table]) -> Move {
        Move { clears, ..self }
    }

    pub const fn refilling(self, tables: &'static [Table]) -> Move {
        self.into(tables).clearing(tables)
    }
}

pub const fn names<const N: usize>(moves: &[Move]) -> [&'static str; N] {
    let mut names = [""; N];
    let mut at = 0;
    while at < N {
        names[at] = moves[at].name;
        at += 1;
    }
    assert!(at == moves.len(), "N is how many walks there are");
    names
}

pub fn cursor<C: BorshDeserialize>(after: Option<Vec<u8>>) -> Result<Option<C>, Error> {
    let read = |bytes: Vec<u8>| program::decoded("moves", "a page's cursor", &bytes);
    row(after).map(read).transpose()
}

/// The row a page goes on after: none also where it, or an earlier build of it, answered `more`.
pub fn row(after: Option<Vec<u8>>) -> Option<Vec<u8>> {
    after.filter(|row| !row.is_empty())
}

pub fn more(more: bool) -> Option<Vec<u8>> {
    more.then(Vec::new)
}

/// A page of old rows, each with the table it was in, and the last one's key while more may be left.
pub struct Taken<'t> {
    pub rows: Vec<(&'t str, Entry)>,
    pub next: Option<Vec<u8>>,
}

pub fn take<'t>(
    ctx: &ExecCtx,
    tables: &[&'t str],
    after: Option<Vec<u8>>,
    limit: u64,
) -> Taken<'t> {
    let after = after.unwrap_or_default();
    let reached = |table: &&str| rows_of(table).admits(&after);
    let at = tables.iter().position(reached).unwrap_or(0);
    let mut rows = Vec::new();
    for table in &tables[at..] {
        let range = match reached(table) {
            true => rows_of(table).after(&after),
            false => rows_of(table),
        };
        let left = limit - rows.len() as u64;
        let (taken, next) = remove(ctx, range, left);
        rows.extend(taken.into_iter().map(|row| (*table, row)));
        if next.is_some() {
            return Taken { rows, next };
        }
    }
    Taken { rows, next: None }
}

pub fn clear(
    ctx: &ExecCtx,
    tables: &[&str],
    after: Option<Vec<u8>>,
    limit: u64,
) -> Option<Vec<u8>> {
    take(ctx, tables, after, limit).next
}

pub fn clear_range(
    ctx: &ExecCtx,
    range: Range,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Option<Vec<u8>> {
    let left = match row(after) {
        Some(row) => range.after(row),
        None => range,
    };
    remove(ctx, left, limit).1
}

fn remove(ctx: &ExecCtx, range: Range, limit: u64) -> (Vec<Entry>, Option<Vec<u8>>) {
    let rows = ctx.scan(range.limit(limit));
    let full = rows.len() as u64 == limit;
    for row in &rows {
        ctx.delete(row.key.clone());
    }
    let next = rows.last().filter(|_| full).map(|row| row.key.clone());
    (rows, next)
}

fn rows_of(table: &str) -> Range {
    let one_row = !table.ends_with('/');
    match one_row {
        true => Range::new(table, Some([table.as_bytes(), &[0]].concat())),
        false => Range::prefix(table),
    }
}

/// The next block, once a run is booked for it: by work that waits for another program to land, or that
/// came with an op.
const BOOKED: Item<u64> = Item::new("moves_booked");

pub const TABLES: &[Table] = &[
    REACHED.table(),
    BOOKED.table(),
    AGAIN.table(),
    CLEARED_TO.table(),
    CONSIDERED.table(),
];

pub fn founded(ctx: &ExecCtx, moves: &[Move]) {
    CONSIDERED.put(ctx, &ctx.env().time);
    for each in moves {
        REACHED.put(ctx, &each.name.to_owned(), &MoveReached::End);
        if let Some(whole) = &each.whole {
            (whole.written)(ctx);
        }
    }
}

pub fn upgraded(ctx: &ExecCtx, moves: &[Move], from: BlobId) -> Result<(), Error> {
    again::this_landing(ctx, moves, from)?;
    for each in moves.iter().filter(|each| each.is_part_of_landing) {
        let is_ahead = REACHED.get(ctx, &each.name.to_owned())?.is_none();
        if is_ahead {
            page(ctx, each, None)?;
        }
    }
    Ok(())
}

pub fn begin_again(ctx: &ExecCtx, moves: &[Move], name: &str) {
    again::from_the_start(ctx, moves.iter().filter(|each| each.name == name));
}

pub fn land<Op: BorshSerialize>(
    ctx: &ExecCtx,
    asks: &[&str],
    next_run: &Op,
    work: impl FnOnce(&ExecCtx) -> Result<(), Error>,
) -> Result<(), Error> {
    let a_role_may_come = !unfilled(ctx, asks).is_empty();
    let is_founding = ctx.env().height == 0;
    let may_meet_older_code = !is_founding && lands_one_by_one(ctx);
    let waits = a_role_may_come || may_meet_older_code;
    work_or_wait(ctx, waits, next_run, work)
}

pub fn after_landing<Op: BorshSerialize>(
    ctx: &ExecCtx,
    asks: &[&str],
    next_run: &Op,
    work: impl FnOnce(&ExecCtx) -> Result<(), Error>,
) -> Result<(), Error> {
    let unfilled = unfilled(ctx, asks);
    let brings_a_role =
        !unfilled.is_empty() && a_due_change(ctx, |change| brings(change, &unfilled));
    let waits = brings_a_role || lands_one_by_one(ctx) && a_due_change(ctx, |_| true);
    work_or_wait(ctx, waits, next_run, work)
}

pub fn carry_on<Op: BorshSerialize>(
    ctx: &ExecCtx,
    moves: &[Move],
    next_run: &Op,
) -> Result<(), Error> {
    again::after_each_landing(ctx, moves)?;
    let Some(unfinished) = first_unfinished(ctx, moves)? else {
        return Ok(());
    };
    let may_meet_older_code = a_due_change(ctx, |_| true);
    work_or_wait(ctx, may_meet_older_code, next_run, |ctx| {
        walk_on(ctx, moves, unfinished, next_run)
    })
}

fn walk_on<Op: BorshSerialize>(
    ctx: &ExecCtx,
    moves: &[Move],
    (each, after): Unfinished<'_>,
    next_run: &Op,
) -> Result<(), Error> {
    page(ctx, each, after)?;
    let goes_on = first_unfinished(ctx, moves)?.is_some();
    if goes_on {
        scheduler_contract::again_in_turn(ctx, next_run);
    }
    Ok(())
}

pub fn are_done(ctx: &ExecCtx, moves: &[Move]) -> Result<bool, Error> {
    Ok(first_unfinished(ctx, moves)?.is_none())
}

// Read as a test runs, so a program that adds a walk doesn't have every crate above this one built again.
#[cfg(not(target_arch = "wasm32"))]
const WALKS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/walks.txt");

#[cfg(not(target_arch = "wasm32"))]
pub fn listed(program: &str, moves: &[Move]) {
    let program = program.rsplit('/').next().unwrap_or(program);
    let walks = std::fs::read_to_string(WALKS).expect("crates/sdk/moves/walks.txt reads");
    let walks: Vec<&str> = (walks.lines())
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once(": "))
        .filter(|(of, _)| *of == program)
        .map(|(_, walk)| walk)
        .collect();
    let built: Vec<&str> = moves.iter().map(|each| each.name).collect();
    assert_eq!(
        built, walks,
        "{program}'s moves are not the walks crates/sdk/moves/walks.txt lists: \
         its first lines say when one may go"
    );
}

#[cfg(not(target_arch = "wasm32"))]
pub fn walked(mut run: impl FnMut() -> ExecCtx, moves: &[Move]) {
    let ctx = run();
    listed(&ctx.env().program, moves);
    for (at, each) in moves.iter().enumerate() {
        let taken = moves[..at].iter().any(|other| other.name == each.name);
        assert!(!taken, "two moves are named {}", each.name);
        REACHED.remove(&ctx, &each.name.to_owned());
        again::not_whole(&ctx, each);
    }
    drop(ctx);
    walked_unlisted(run, moves);
}

#[cfg(not(target_arch = "wasm32"))]
fn walked_unlisted(mut run: impl FnMut() -> ExecCtx, moves: &[Move]) {
    walk_to_the_end(&mut run, moves);
    let once = rows(&run());
    again::from_the_start(&run(), moves);
    walk_to_the_end(&mut run, moves);
    let twice = rows(&run());
    let keys = once.keys().chain(twice.keys());
    let mut changed = keys.filter(|key| once.get(*key) != twice.get(*key));
    if let Some(key) = changed.next() {
        panic!(
            "walking again over rows already walked leaves {:?} other than it was",
            String::from_utf8_lossy(key)
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn walk_to_the_end(run: &mut impl FnMut() -> ExecCtx, moves: &[Move]) {
    loop {
        let ctx = run();
        let unfinished = first_unfinished(&ctx, moves).expect("the places kept read");
        let Some((each, after)) = unfinished else {
            return;
        };
        let refused = page_beside_owned_rows(&ctx, each, after).err();
        assert!(refused.is_none(), "{} refused: {refused:?}", each.name);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn rows(ctx: &ExecCtx) -> std::collections::BTreeMap<Vec<u8>, Vec<u8>> {
    let mock = ctx.mock_host().borrow();
    let kept = mock.state.iter();
    kept.filter(|(key, _)| !key.starts_with(b"moves"))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn page_beside_owned_rows(ctx: &ExecCtx, each: &Move, after: Option<Vec<u8>>) -> Result<(), Error> {
    let owned = owned_rows(ctx);
    page(ctx, each, after)?;
    assert!(
        owned_rows(ctx) == owned,
        "{} writes or removes a row someone owns: a page runs as the program's own account, \
         which ownership refuses there",
        each.name
    );
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn owned_rows(ctx: &ExecCtx) -> std::collections::BTreeMap<Vec<u8>, Option<Vec<u8>>> {
    let mock = ctx.mock_host().borrow();
    let claimed = (mock.touched.iter()).filter(|(_, touch)| touch.claimed.is_some());
    claimed
        .map(|(key, _)| (key.clone(), mock.state.get(key).cloned()))
        .collect()
}

fn page(ctx: &ExecCtx, each: &Move, after: Option<Vec<u8>>) -> Result<(), Error> {
    let has_rows_to_clear = again::clears(ctx, each)?;
    if has_rows_to_clear {
        return Ok(());
    }
    let reached = match (each.page)(ctx, after)? {
        Some(cursor) => MoveReached::Cursor(cursor),
        None => MoveReached::End,
    };
    REACHED.put(ctx, &each.name.to_owned(), &reached);
    Ok(())
}

fn unfilled<'a>(ctx: &ExecCtx, asks: &[&'a str]) -> Vec<&'a str> {
    let filled = &ctx.env().roles;
    let empty = asks.iter().filter(|role| filled.get(role).is_none());
    empty.copied().collect()
}

/// Whether changes that need each other land each by itself, as soon as its code is ready: what one of
/// them asks another as it lands may then meet the code from before. A programs role that can't say
/// lands none as one, and beside one that lists no changes there is nothing to meet.
fn lands_one_by_one(ctx: &ExecCtx) -> bool {
    let as_one = matches!(programs_contract::land_as_one(ctx), Ok(true));
    !as_one && scheduled(ctx, None).is_some()
}

fn a_due_change(ctx: &ExecCtx, is_one: impl Fn(&Change) -> bool) -> bool {
    let mut after = None;
    while let Some(changes) = scheduled(ctx, after) {
        for pending in &changes.items {
            if pending.height > ctx.env().height {
                return false;
            }
            if is_one(&pending.change) {
                return true;
            }
        }
        if changes.next.is_none() {
            return false;
        }
        after = changes.next;
    }
    false
}

/// A page of the changes still to land, soonest first, none where the programs role gives no answer.
fn scheduled(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Option<PageResponse<Pending>> {
    let env = ctx.env();
    let programs = env.roles.get(abi::role::PROGRAMS)?;
    let page = PageRequest { after, limit: None };
    match ctx.query(programs.clone(), &Query::Scheduled { page }) {
        Ok(Programs::Scheduled(changes)) => Some(changes),
        _ => None,
    }
}

fn brings(change: &Change, unfilled: &[&str]) -> bool {
    match change {
        Change::Publish { roles, .. } => roles.iter().any(|role| unfilled.contains(&role.as_str())),
        _ => false,
    }
}

fn work_or_wait<Op: BorshSerialize>(
    ctx: &ExecCtx,
    waits: bool,
    next_run: &Op,
    work: impl FnOnce(&ExecCtx) -> Result<(), Error>,
) -> Result<(), Error> {
    let books = ctx.env().roles.get(abi::role::SCHEDULER).is_some();
    match waits && books {
        true => book(ctx, next_run),
        false => work(ctx),
    }
}

/// A move that has rows left, and the cursor its next page starts after.
type Unfinished<'m> = (&'m Move, Option<Vec<u8>>);

fn first_unfinished<'m>(ctx: &ExecCtx, moves: &'m [Move]) -> Result<Option<Unfinished<'m>>, Error> {
    for each in moves {
        match REACHED.get(ctx, &each.name.to_owned())? {
            Some(MoveReached::End) => {}
            Some(MoveReached::Cursor(cursor)) => return Ok(Some((each, Some(cursor)))),
            None => return Ok(Some((each, None))),
        }
    }
    Ok(None)
}

fn book<Op: BorshSerialize>(ctx: &ExecCtx, next_run: &Op) -> Result<(), Error> {
    book_told(ctx, next_run, Reply::None)
}

pub fn book_apart<Op: BorshSerialize>(ctx: &ExecCtx, next_run: &Op) -> Result<(), Error> {
    book_told(ctx, next_run, Reply::Wanted)
}

fn book_told<Op: BorshSerialize>(
    ctx: &ExecCtx,
    next_run: &Op,
    refusal: Reply,
) -> Result<(), Error> {
    let env = ctx.env();
    let Some(scheduler) = env.roles.get(abi::role::SCHEDULER).cloned() else {
        return Ok(());
    };
    let next = env.height + 1;
    let already_booked = BOOKED.get(ctx)? == Some(next);
    if already_booked {
        return Ok(());
    }
    let schedule = scheduler_contract::Op::Schedule {
        height: next,
        target: env.program.clone(),
        payload: abi::encode(next_run),
    };
    ctx.emit(scheduler, &schedule, refusal);
    BOOKED.put(ctx, &next);
    Ok(())
}
