//! What each op does to the book, and who may.
use abi::kernel::programs::{Ask, Genesis};
use abi::{BlobId, Refusal};
use awaits_role::{Several, Unhindered, WorkEnd, WorkWent};
use program::kernel::refusal_from;
use program::{
    AccountNumber, Error, ExecCtx, Principal, ProgramId, QueryCtx, already_exists, invalid,
    not_found, unauthorized, wrong_state,
};
use programs_role::{
    Asked, Came, Change, ChangeEnded, Course, ENDED_KIND, Holder, LET_UPDATE_KIND, NOTICE, Pending,
    SCHEDULED_KIND, Scheduled, Step, Why, address_of, asked_of_the_holder, held_code, holds,
    own_address, role_bound, the_votes_alone,
};
use scheduler_role::run_apart;
use subscriptions_trait::{Announced, announcement};

use crate::answers::provenance;
use crate::book::{BOOK, Book, Made, has_landed};

/// The calls that wait for changes they made, each until the last of them is over.
pub const TOGETHER: Several = Several::new("together/", "one-of/");

pub fn read(ctx: &QueryCtx) -> Result<Book, Error> {
    Ok(BOOK.get(ctx)?.unwrap_or_default())
}

pub fn found(ctx: &ExecCtx, genesis: Genesis) {
    let mut book = Book::default();
    for entry in genesis.programs {
        let line = book.hold(&entry.program.clone(), Holder::Vote);
        line.program = Some(entry);
    }
    for stored in genesis.blobs {
        book.hold(&stored.name, Holder::Vote).view = Some(stored.blob);
    }
    for hook in genesis.hooks {
        book.hold(&hook, Holder::Vote).hears_all = true;
    }
    let roles = genesis.roles.iter();
    book.roles = roles
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .collect();
    BOOK.put(ctx, &book);
}

/// Who sends an op: an account, or none for the vote.
fn sender(ctx: &QueryCtx, name: &str) -> Result<Option<AccountNumber>, Error> {
    let env = ctx.env();
    if env.authority().is_ok() {
        return Ok(None);
    }
    let account = env.sender.as_ref().and_then(Principal::account);
    account.map(Some).ok_or_else(|| {
        unauthorized(format!(
            "only an account, or the validators' vote, changes {name}"
        ))
    })
}

fn must_hold(ctx: &QueryCtx, holder: &Holder, name: &str, by: AccountNumber) -> Result<(), Error> {
    match holds(ctx, holder, by)? {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "{name} is held by {holder}. {}",
            asked_of_the_holder(ctx, holder)
        ))),
    }
}

pub fn own(ctx: &ExecCtx, program: ProgramId, to: Holder) -> Result<(), Error> {
    let by = sender(ctx, &program)?;
    if to == Holder::Accounts(Vec::new()) {
        return Err(invalid("a list of no accounts holds nothing"));
    }
    let mut book = read(ctx)?;
    if let Some(by) = by {
        let line = book.under(&program);
        let line = line.ok_or_else(|| not_found(format!("nobody holds {program}")))?;
        must_hold(ctx, &line.holder, &program, by)?;
    }
    let is_the_votes = the_votes_alone(&book.roles.clone().into_iter().collect(), &program);
    if is_the_votes & (to != Holder::Vote) {
        return Err(unauthorized(format!(
            "{program} sends as other accounts and stays the vote's"
        )));
    }
    book.hold(&program, Holder::Vote).holder = to;
    BOOK.put(ctx, &book);
    Ok(())
}

pub fn let_update(ctx: &ExecCtx, account: AccountNumber, may: bool) -> Result<(), Error> {
    let env = ctx.env();
    let by_the_vote = env.authority().is_ok();
    let by_itself = env.sender.as_ref().and_then(Principal::account) == Some(account);
    let mut book = read(ctx)?;
    let asked = book.lets.get(&account).copied();
    match (by_the_vote, by_itself, may) {
        (true, _, true) => {
            if asked.is_none() {
                return Err(wrong_state(format!(
                    "account {account} asks to update nothing"
                )));
            }
            for at in book.waiting() {
                let course = &book.made[at].course;
                let its_own = acts_as(ctx, &course.change, account)?;
                if its_own & course.by.is_some() {
                    return Err(wrong_state(format!(
                        "an account changes the program that acts as account {account}: let that land or cancel it first"
                    )));
                }
            }
            let is_new = book.lets.insert(account, true) == Some(false);
            if is_new {
                announce_let(ctx, account);
            }
        }
        (true, _, false) => {
            if asked.is_some() {
                book.lets.insert(account, false);
            }
        }
        (false, true, true) => {
            book.lets.insert(account, asked.unwrap_or(false));
        }
        (false, true, false) => {
            book.lets.remove(&account);
        }
        (false, false, _) => {
            return Err(unauthorized(format!(
                "account {account} asks for itself, and only the validators' vote lets it"
            )));
        }
    }
    BOOK.put(ctx, &book);
    Ok(())
}

fn acts_as(ctx: &QueryCtx, change: &Change, account: AccountNumber) -> Result<bool, Error> {
    for name in change.names() {
        if identity_role::account_of(ctx, &name)? == Some(account) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether an account may make a change, over the book as it stands once what waits has landed.
fn may(ctx: &QueryCtx, then: &Book, change: &Change, by: AccountNumber) -> Result<(), Error> {
    let name = change.program();
    let line = then.under(name);
    let fills = role_bound(&then.roles.clone().into_iter().collect(), name);
    let hears = line.is_some_and(|line| line.hears_all);
    let is_the_votes = match change {
        Change::SetHook(_) | Change::RemoveHook(_) => true,
        Change::Publish { roles, .. } => fills | !roles.is_empty(),
        Change::Set(_) => the_votes_alone(&then.roles.clone().into_iter().collect(), name),
        Change::Remove(_) => fills | hears,
        Change::SetView(_) | Change::RemoveView(_) | Change::Rename { .. } => fills,
    };
    if is_the_votes {
        return Err(unauthorized(format!(
            "only the validators' vote does this to {name}. {}",
            ctx.env().ask_the_vote()
        )));
    }
    let runs = line.and_then(|line| line.program.as_ref());
    let new_code_alone = match change {
        Change::Set(entry) => runs.is_some_and(|runs| runs.params == entry.params),
        Change::SetView(_) => line.is_some_and(|line| line.view.is_some()),
        _ => false,
    };
    if new_code_alone & (then.lets.get(&by) == Some(&true)) {
        return Ok(());
    }
    if let Some(line) = line {
        must_hold(ctx, &line.holder, name, by)?;
    }
    for (account, _) in then.lets.iter().filter(|(_, lets)| **lets) {
        if acts_as(ctx, change, *account)? {
            return Err(unauthorized(format!(
                "{name} may put new code under every name: only the validators' vote changes it while it may"
            )));
        }
    }
    Ok(())
}

fn has_a_name_of_its_own(book: &Book, id: &str) -> Result<(), Error> {
    if abi::owned_by_the_kernel(id) {
        return Err(invalid(format!("{id} is under the kernel's own owner")));
    }
    if !program::is_id(id) {
        return Err(invalid(format!("{id:?} is no program id")));
    }
    let mut had = book.lines.iter().flat_map(|line| &line.names);
    if had.any(|had| program::slug(had) == program::slug(id)) {
        return Err(already_exists(format!(
            "{id} is, or is written as, the name of another"
        )));
    }
    match id.contains('/') {
        true => Ok(()),
        false => Err(invalid(format!(
            "{id} is a new id, and a new id names its owner: <owner>/{id}"
        ))),
    }
}

/// What a change acts on is there, and nothing stands where it lands.
fn has_its_place(then: &Book, change: &Change) -> Result<(), Error> {
    let name = change.program();
    let line = then.under(name);
    let runs = line.is_some_and(|line| line.program.is_some());
    let shows = line.is_some_and(|line| line.view.is_some());
    let hears = line.is_some_and(|line| line.hears_all);
    let acts_on_something = match change {
        Change::Set(_) | Change::Publish { .. } => !shows,
        Change::SetView(_) => !runs,
        Change::Remove(_) | Change::SetHook(_) => runs,
        Change::RemoveView(_) => shows,
        Change::RemoveHook(_) => hears,
        Change::Rename { .. } => runs | shows,
    };
    if !acts_on_something {
        return Err(not_found(format!(
            "{name} has nothing this change could act on"
        )));
    }
    let lands_anew = change.lands().filter(|id| then.under(id).is_none());
    match (lands_anew, change) {
        (Some(id), _) => has_a_name_of_its_own(then, id),
        (None, Change::Rename { to, .. }) => {
            Err(already_exists(format!("{to} is somebody's already")))
        }
        (None, _) => Ok(()),
    }
}

/// A change among those that wait: whether it was put there now, and which others the vote ends by it.
struct Put {
    at: usize,
    is_new: bool,
    overruled: Vec<usize>,
}

/// Puts one change among those that wait, or finds the very same there.
fn put(
    ctx: &ExecCtx,
    book: &mut Book,
    scheduled: Scheduled,
    expected: Option<BlobId>,
    after: Option<Vec<ProgramId>>,
) -> Result<Put, Error> {
    let Scheduled { height, change } = scheduled;
    let env = ctx.env();
    let by = sender(ctx, change.program())?;
    let names = change.names();
    if after.iter().flatten().any(|name| name == change.program()) {
        return Err(invalid(format!(
            "{} cannot land after itself",
            change.program()
        )));
    }
    let mut touching = book.waiting();
    touching.retain(|at| names.iter().any(|name| book.moves(*at, name)));
    if let Some(at) = touching.last().copied()
        && book.made[at].course.change == change
    {
        if let Some(by) = by {
            may(ctx, &book.with(&book.waiting()), &change, by)?;
        }
        if let Some(after) = after {
            book.made[at].course.came = Came::Waits { after };
        }
        return Ok(Put {
            at,
            is_new: false,
            overruled: Vec::new(),
        });
    }
    let mut overruled = touching.clone();
    overruled.retain(|at| by.is_none() & book.made[*at].course.by.is_some());
    touching.retain(|at| !overruled.contains(at));

    let mut standing = book.waiting();
    standing.retain(|at| !overruled.contains(at));
    let then = book.with(&standing);
    let stands = then.code(change.program());
    if stands != expected {
        return Err(wrong_state(format!(
            "{} has other code than expected once what waits has landed: read changes again",
            change.program()
        )));
    }
    if let Some(code) = change.code() {
        held_code(ctx, code)?;
    }
    if height <= env.height {
        return Err(invalid(format!("block {height} is over or running")));
    }
    has_its_place(&then, &change)?;
    if let Some(by) = by {
        may(ctx, &then, &change, by)?;
        if height < env.height.saturating_add(NOTICE) {
            return Err(invalid(format!(
                "an account's change lands at least {NOTICE} blocks after the one that carries it"
            )));
        }
        let is_the_votes = |at: &usize| book.made[*at].course.by.is_none();
        if touching.iter().any(is_the_votes) {
            return Err(wrong_state(
                "the validators' vote changes this name: wait until that landed",
            ));
        }
    }
    let is_due_later = |at: &usize| book.made[*at].course.height >= height;
    if touching.iter().any(is_due_later) {
        return Err(already_exists(format!(
            "{} already changes at that block or a later one",
            change.program()
        )));
    }
    if let Some(code) = change.code() {
        ctx.blob_hold_on(code, abi::encode(&code))?;
    }
    let kept = stands.filter(|code| ctx.blob_stat(*code).is_some());
    if let Some(code) = kept {
        ctx.blob_hold_on(code, abi::encode(&code))?;
    }
    book.hold(change.program(), by.map_or(Holder::Vote, Holder::Account));
    book.made.push(Made {
        course: Course {
            height,
            change,
            by,
            asked: Some(Asked {
                height: env.height,
                time: env.time,
            }),
            source: None,
            came: Came::Waits {
                after: after.unwrap_or_default(),
            },
        },
        over: expected,
        taken_up: false,
        closed: None,
    });
    Ok(Put {
        at: book.made.len() - 1,
        is_new: true,
        overruled,
    })
}

pub fn schedule_over(
    ctx: &ExecCtx,
    scheduled: Scheduled,
    expected: Option<BlobId>,
) -> Result<(), Error> {
    let mut book = read(ctx)?;
    let put = put(ctx, &mut book, scheduled, expected, None)?;
    let at = put.at;
    settle(ctx, &mut book, vec![put])?;
    BOOK.put(ctx, &book);
    let piece = piece(&book.made[at].course);
    let about = address_of(&ctx.env().program, &piece.1);
    TOGETHER.ending(&Unhindered(ctx), &[piece], about)
}

/// Says of each change what it did to those that waited.
fn settle(ctx: &ExecCtx, book: &mut Book, made: Vec<Put>) -> Result<(), Error> {
    for Put {
        at,
        is_new,
        overruled,
    } in made
    {
        for at in overruled {
            end(ctx, book, at, Why::Overruled)?;
        }
        if is_new {
            announce_scheduled(ctx, book.pending(at));
        }
    }
    Ok(())
}

/// A change that an op of several left out.
struct LeftOut {
    scheduled: Scheduled,
    why: Error,
}

impl LeftOut {
    fn name(&self) -> &str {
        self.scheduled.change.program()
    }

    fn said(&self) -> String {
        did_not_change(self.name(), &self.why.message)
    }
}

fn did_not_change(name: &str, why: &str) -> String {
    format!("{name} did not change: {why}")
}

/// Tries all the changes in turn; whatever the first refusal is of goes, and the rest are tried anew.
pub fn schedule(ctx: &ExecCtx, blocks: u64, changes: Vec<Step>) -> Result<(), Error> {
    let names: Vec<&str> = changes.iter().map(|step| step.change.program()).collect();
    let twice = (names.iter().enumerate()).find(|(at, name)| names[..*at].contains(name));
    if let Some((_, name)) = twice {
        return Err(invalid(format!("{name} is changed twice in one op")));
    }
    let height = ctx.env().height.checked_add(blocks);
    let height = height.ok_or_else(|| invalid(format!("{blocks} blocks is past the last one")))?;
    let mut book = read(ctx)?;
    let then = book.with(&book.waiting());
    for step in &changes {
        if let Some(by) = sender(ctx, step.change.program())? {
            may(ctx, &then, &step.change, by)?;
        }
    }
    let mut left_out = Vec::new();
    let mut steps = changes;
    let made = loop {
        let mut tried = book.clone();
        match put_all(ctx, &mut tried, height, &steps, &left_out) {
            Ok(made) => {
                book = tried;
                break made;
            }
            Err((at, why)) => {
                let change = steps.remove(at).change;
                let scheduled = Scheduled { height, change };
                left_out.push(LeftOut { scheduled, why });
            }
        }
    };
    if made.is_empty() {
        return Err(none_goes_on(&left_out));
    }
    let pieces: Vec<_> = made
        .iter()
        .map(|put| piece(&book.made[put.at].course))
        .collect();
    settle(ctx, &mut book, made)?;
    for one in &left_out {
        list(ctx, &mut book, one)?;
    }
    BOOK.put(ctx, &book);
    let over = left_out.iter().map(|one| (WorkWent::Failed, one.said()));
    let about = match pieces.as_slice() {
        [(_, name)] => address_of(&ctx.env().program, name),
        _ => None,
    };
    TOGETHER.ending_beside(&Unhindered(ctx), &pieces, over.collect(), about)?;
    let names: Vec<ProgramId> = left_out.iter().map(|one| one.name().to_owned()).collect();
    ctx.set_return_data(abi::encode(&names));
    Ok(())
}

/// Puts every change among those that wait, or says which the first is that cannot be, and why.
fn put_all(
    ctx: &ExecCtx,
    book: &mut Book,
    height: u64,
    steps: &[Step],
    left_out: &[LeftOut],
) -> Result<Vec<Put>, (usize, Error)> {
    let mut made = Vec::new();
    for (at, step) in steps.iter().enumerate() {
        let needs = |one: &&LeftOut| step.after.iter().any(|name| name == one.name());
        if let Some(needed) = left_out.iter().find(needs) {
            let name = needed.name();
            let why = format!("it needs the change of {name}, which was left out");
            return Err((at, wrong_state(why)));
        }
        let change = step.change.clone();
        let scheduled = Scheduled { height, change };
        let put = put(
            ctx,
            book,
            scheduled,
            step.expected,
            Some(step.after.clone()),
        );
        made.push(put.map_err(|why| (at, why))?);
    }
    Ok(made)
}

fn none_goes_on(left_out: &[LeftOut]) -> Error {
    match left_out {
        [] => invalid("no change to schedule"),
        [one] => one.why.clone(),
        [first, ..] => {
            let each: Vec<String> = left_out.iter().map(LeftOut::said).collect();
            Error::new(&first.why.code, each.join("; "))
        }
    }
}

/// Keeps a change that was left out among those that did not land, with who sent it.
fn list(ctx: &ExecCtx, book: &mut Book, left_out: &LeftOut) -> Result<(), Error> {
    let Scheduled { height, change } = left_out.scheduled.clone();
    let env = ctx.env();
    let now = Asked {
        height: env.height,
        time: env.time,
    };
    let stays = book.code(change.program());
    let source = change.code().map(|code| provenance(ctx, code));
    let by = sender(ctx, change.program())?;
    book.made.push(Made {
        course: Course {
            height,
            change,
            by,
            asked: Some(now),
            source,
            came: Came::Waits { after: Vec::new() },
        },
        over: stays,
        taken_up: false,
        closed: None,
    });
    let why = Why::Refused(refusal_from(left_out.why.clone()));
    let came = Came::Unlanded {
        ended: now,
        stays,
        why,
    };
    book.close(book.made.len() - 1, came);
    Ok(())
}

pub fn cancel(ctx: &ExecCtx, height: u64, program: ProgramId) -> Result<(), Error> {
    let by = sender(ctx, &program)?;
    let mut book = read(ctx)?;
    if let (Some(by), Some(line)) = (by, book.under(&program)) {
        must_hold(ctx, &line.holder, &program, by)?;
    }
    let is_it = |course: &Course| (course.height == height) & (course.change.program() == program);
    let waiting = book.waiting().into_iter();
    let Some(at) = waiting.rev().find(|at| is_it(&book.made[*at].course)) else {
        let mut over = book.over().into_iter().filter(|course| is_it(course));
        return match over.next().map(|course| &course.came) {
            Some(Came::Landed { .. }) => Err(wrong_state(format!(
                "the change to {program} at {height} landed"
            ))),
            Some(Came::Unlanded {
                why: Why::Cancelled { .. } | Why::Overruled,
                ..
            }) => Ok(()),
            _ => Err(not_found(format!("{program} does not change at {height}"))),
        };
    };
    let is_the_votes = book.made[at].course.by.is_none();
    if by.is_some() & is_the_votes {
        return Err(unauthorized(format!(
            "the validators' vote changes {program}: only the vote takes that back"
        )));
    }
    end(ctx, &mut book, at, Why::Cancelled { by })?;
    end_what_cannot_stand(ctx, &mut book)?;
    BOOK.put(ctx, &book);
    Ok(())
}

pub fn prepared(ctx: &ExecCtx, code: BlobId) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    if !validators_role::validates(ctx, &key)? {
        return Err(unauthorized(
            "only a validator's node says what it prepared",
        ));
    }
    let mut book = read(ctx)?;
    if !brings(&book, code) {
        return Err(not_found("no change that waits brings this code"));
    }
    book.prepared.entry(code).or_default().insert(key);
    BOOK.put(ctx, &book);
    Ok(())
}

pub fn brings(book: &Book, code: BlobId) -> bool {
    let waiting = book.waiting();
    let mut changes = waiting.iter().map(|at| &book.made[*at].course.change);
    changes.any(|change| brought(change) == Some(code))
}

/// The code of a program that a change brings, which nodes prepare before it runs.
pub fn brought(change: &Change) -> Option<BlobId> {
    match change {
        Change::Set(entry) | Change::Publish { entry, .. } => Some(entry.code),
        _ => None,
    }
}

/// What became of the changes a block took in, as the kernel tells it.
pub fn told(ctx: &ExecCtx, told: Ask) -> Result<(), Error> {
    ctx.env().kernel()?;
    let env = ctx.env();
    let mut book = read(ctx)?;
    let ready = book.ready(env.height);
    book.told = env.height;
    for at in ready {
        let change = book.made[at].course.change.clone();
        match came_to(&book, at, &change, &told)? {
            Fate::Waits => book.made[at].taken_up = true,
            Fate::Ends(refusal) => end(ctx, &mut book, at, Why::Refused(refusal))?,
            Fate::Lands => {
                let before = book.code(change.program());
                let height = book.made[at].course.height;
                book.apply(&change, height, env.time);
                let source = change.code().map(|code| provenance(ctx, code));
                book.made[at].course.source = source;
                let time = env.time;
                book.close(at, Came::Landed { time, before });
                over(ctx, &book.made[at].course)?;
            }
        }
    }
    meet_needs(&mut book);
    end_what_cannot_stand(ctx, &mut book)?;
    BOOK.put(ctx, &book);
    Ok(())
}

enum Fate {
    Lands,
    Waits,
    Ends(Refusal),
}

fn came_to(book: &Book, at: usize, change: &Change, told: &Ask) -> Result<Fate, Error> {
    let name = change.program();
    match told {
        Ask::Landed {
            refused,
            roles,
            waits,
        } => {
            if let Some((_, why)) = refused.iter().find(|(refused, _)| refused == name) {
                return Ok(Fate::Ends(why.clone()));
            }
            if waits.iter().any(|waits| waits == name) {
                return Ok(Fate::Waits);
            }
            let given = |role: &str| match change {
                Change::Publish { roles, .. } => roles.iter().any(|given| given == role),
                _ => false,
            };
            let stays = roles.iter().find(|(role, _)| given(role));
            Ok(stays.map_or(Fate::Lands, |(_, why)| Fate::Ends(why.clone())))
        }
        Ask::Refused(why) => match book.made[at].taken_up {
            true => Ok(Fate::Waits),
            false => Ok(Fate::Ends(why.clone())),
        },
        other => Err(program::kernel_unasked(other)),
    }
}

/// What landed is needed no more by those that still wait.
fn meet_needs(book: &mut Book) {
    let waiting = book.waiting();
    let still_to_come = |name: &str| waiting.iter().any(|other| book.moves(*other, name));
    let left: Vec<(usize, Vec<ProgramId>)> = waiting
        .iter()
        .filter_map(|at| match &book.made[*at].course.came {
            Came::Waits { after } => {
                let mut after = after.clone();
                after.retain(|name| still_to_come(name) | !lately_landed(book, name));
                Some((*at, after))
            }
            _ => None,
        })
        .collect();
    for (at, after) in left {
        book.made[at].course.came = Came::Waits { after };
    }
}

/// Whether the change of a name that ended last landed.
fn lately_landed(book: &Book, name: &str) -> bool {
    let moves = |course: &&Course| course.change.names().iter().any(|moved| moved == name);
    let last = book.over().into_iter().find(moves);
    last.is_some_and(has_landed)
}

/// Ends each change that needs one which did not land, or was made over code that will not be there.
fn end_what_cannot_stand(ctx: &ExecCtx, book: &mut Book) -> Result<(), Error> {
    loop {
        let waiting = book.waiting();
        let still_to_come = |name: &str| waiting.iter().any(|other| book.moves(*other, name));
        let lost = |at: usize| match &book.made[at].course.came {
            Came::Waits { after } => {
                let mut gone = after.iter().filter(|name| !still_to_come(name));
                gone.find(|name| fell(book, at, name)).cloned()
            }
            _ => None,
        };
        let moved = |place: usize, at: usize| {
            let made = &book.made[at];
            let then = book.with(&waiting[..place]);
            then.code(made.course.change.program()) != made.over
        };
        let faulty = waiting.iter().enumerate().find_map(|(place, at)| {
            if let Some(name) = lost(*at) {
                return Some((
                    *at,
                    format!("it needs the change of {name}, which did not land"),
                ));
            }
            let why = "it was made over code that is not there now: schedule it again";
            moved(place, *at).then(|| (*at, why.to_owned()))
        });
        let Some((at, why)) = faulty else {
            return Ok(());
        };
        let refusal = refusal_from(wrong_state(why));
        end(ctx, book, at, Why::Refused(refusal))?;
    }
}

/// Whether a change that `at` needs ended without landing since `at` was made.
fn fell(book: &Book, at: usize, name: &str) -> bool {
    let since = book.made[at].course.asked.map_or(0, |asked| asked.height);
    let mut ended = book.over().into_iter();
    ended.any(|course| {
        let moves = course.change.names().iter().any(|moved| moved == name);
        let late = matches!(&course.came, Came::Unlanded { ended, .. } if ended.height >= since);
        moves & late
    })
}

fn end(ctx: &ExecCtx, book: &mut Book, at: usize, why: Why) -> Result<(), Error> {
    let env = ctx.env();
    let ended = Asked {
        height: env.height,
        time: env.time,
    };
    let change = &book.made[at].course.change;
    let stays = book.code(change.program());
    let source = change.code().map(|code| provenance(ctx, code));
    book.made[at].course.source = source;
    book.close(at, Came::Unlanded { ended, stays, why });
    over(ctx, &book.made[at].course)
}

fn over(ctx: &ExecCtx, course: &Course) -> Result<(), Error> {
    let name = course.change.program();
    let (by, unlanded) = match &course.came {
        Came::Unlanded { why, .. } => match why {
            Why::Cancelled { by } => (*by, Some(why.clone())),
            Why::Overruled => (None, Some(why.clone())),
            Why::Refused(_) => (course.by, Some(why.clone())),
        },
        _ => (course.by, None),
    };
    let outcome = match &unlanded {
        None => WorkEnd::done(format!("the change of {name} landed")),
        Some(Why::Refused(why)) => WorkEnd::failed(did_not_change(name, &why.sentence)),
        Some(_) => WorkEnd::withdrawn(format!("the change of {name} was taken back")),
    };
    let ended = ChangeEnded {
        height: course.height,
        program: name.to_owned(),
        unlanded,
    };
    let said = outcome.said.clone();
    announce(
        ctx,
        &course.change,
        ENDED_KIND,
        by,
        said,
        abi::encode(&ended),
    );
    TOGETHER.over(&Unhindered(ctx), &piece(course), outcome)?;
    Ok(())
}

fn piece(course: &Course) -> (u64, ProgramId) {
    (course.height, course.change.program().to_owned())
}

fn announce_scheduled(ctx: &ExecCtx, pending: Pending) {
    let Pending { height, change, by } = &pending;
    let said = format!("{} changes at {height}", change.program());
    let event = abi::encode(&pending);
    announce(ctx, change, SCHEDULED_KIND, *by, said, event);
}

fn announce_let(ctx: &ExecCtx, account: AccountNumber) {
    let here = own_address(&ctx.env().program).into_iter().collect();
    let said = format!("account {account} may update every name");
    say(
        ctx,
        here,
        LET_UPDATE_KIND,
        None,
        said,
        abi::encode(&account),
    );
}

fn announce(
    ctx: &ExecCtx,
    change: &Change,
    kind: &str,
    by: Option<AccountNumber>,
    text: String,
    event: Vec<u8>,
) {
    let programs = &ctx.env().program;
    let names = change.names().into_iter();
    let addresses = names.filter_map(|name| address_of(programs, &name));
    say(ctx, addresses.collect(), kind, by, text, event);
}

fn say(
    ctx: &ExecCtx,
    addresses: Vec<String>,
    kind: &str,
    by: Option<AccountNumber>,
    text: String,
    event: Vec<u8>,
) {
    let announced = Announced {
        addresses,
        kind: kind.to_owned(),
        by,
        text,
        settles: kind == ENDED_KIND,
        asks: false,
        closed: false,
        related: Vec::new(),
        event,
    };
    if let Some((subscriptions, op)) = announcement(ctx, announced) {
        run_apart(ctx, subscriptions, op);
    }
}
