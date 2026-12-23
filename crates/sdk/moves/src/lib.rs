//! The work a program's old rows need from its new code, one page a run: the first page in the
//! block the code lands in, each next one as the program's own run a block later.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::schema::Table;
use program::{Error, ExecCtx, Reply};
use store::{Item, Map};

#[cfg(test)]
mod tests;

/// One page of a move: the cursor the page before it answered, and the next one, none at the end.
pub type Page = fn(&ExecCtx, Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error>;

/// One walk over old rows, under a name its program never gives to another.
pub struct Move {
    pub name: &'static str,
    pub page: Page,
}

/// How far a move has come on this network.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum MoveReached {
    /// The pages before this cursor are moved.
    Cursor(Vec<u8>),
    /// Every row is moved.
    End,
}

pub fn cursor<C: BorshDeserialize>(after: Option<Vec<u8>>) -> Result<Option<C>, Error> {
    let read = |bytes: Vec<u8>| program::decoded("moves", "a page's cursor", &bytes);
    after.map(read).transpose()
}

pub fn more(more: bool) -> Option<Vec<u8>> {
    more.then(Vec::new)
}

pub fn clear(ctx: &ExecCtx, prefix: &str, limit: u64) -> Option<Vec<u8>> {
    let rows = ctx.scan(program::Range::prefix(prefix).limit(limit));
    let left = rows.len() as u64 == limit;
    for row in rows {
        ctx.delete(row.key);
    }
    more(left)
}

const REACHED: Map<String, MoveReached> = Map::new("moves/");
const BOOKED: Item<u64> = Item::new("moves_booked");

pub const TABLES: &[Table] = &[REACHED.table(), BOOKED.table()];

pub fn founded(ctx: &ExecCtx, moves: &[Move]) {
    for each in moves {
        REACHED.put(ctx, &each.name.to_owned(), &MoveReached::End);
    }
}

pub fn carry_on<Op: BorshSerialize>(
    ctx: &ExecCtx,
    moves: &[Move],
    next_run: &Op,
) -> Result<(), Error> {
    let Some((each, after)) = first_unfinished(ctx, moves)? else {
        return Ok(());
    };
    page(ctx, each, after)?;
    match first_unfinished(ctx, moves)? {
        Some(_) => book(ctx, next_run),
        None => Ok(()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
const WALKS: &str = include_str!("../walks.txt");

#[cfg(not(target_arch = "wasm32"))]
pub fn listed(program: &str, moves: &[Move]) {
    let program = program.rsplit('/').next().unwrap_or(program);
    let walks: Vec<&str> = (WALKS.lines())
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
    }
    loop {
        let ctx = run();
        let unfinished = first_unfinished(&ctx, moves).expect("the places kept read");
        let Some((each, after)) = unfinished else {
            return;
        };
        let refused = page(&ctx, each, after).err();
        assert!(refused.is_none(), "{} refused: {refused:?}", each.name);
    }
}

fn page(ctx: &ExecCtx, each: &Move, after: Option<Vec<u8>>) -> Result<(), Error> {
    let reached = match (each.page)(ctx, after)? {
        Some(cursor) => MoveReached::Cursor(cursor),
        None => MoveReached::End,
    };
    REACHED.put(ctx, &each.name.to_owned(), &reached);
    Ok(())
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
    ctx.emit(scheduler, &schedule, Reply::None);
    BOOKED.put(ctx, &next);
    Ok(())
}
