//! The crashes in this placement's own folder: each in `crashes/<number>`, which number a fault has in
//! `faults/<digest>`, and in `state` the newest number and the first that nobody has read. Whether anything is
//! unread is said here alone: a read's answer carries it, and the network's mark goes by that word.
use abi::open::Open;
use abi::role::halo::{Contents, WORKDIR, WorkdirAsk};
use borsh::{BorshDeserialize, BorshSerialize};
use crashes_contract::{Crash, FRAME_REFUSED, MOST_KEPT, MOST_READ, Op, Page, Ran, Report};
use program::{Ctx, Error, code, decoded};

use crate::land;
use crate::sent::Sending;

const STATE: &str = "state";

#[derive(Default, BorshSerialize, BorshDeserialize)]
struct State {
    newest: u64,
    unread: Option<u64>,
}

fn crash_at(number: u64) -> String {
    format!("crashes/{number}")
}

/// The fault a report is of: whose code stopped, the commit that code was built from, how and where in it. Lines
/// move from one commit to the next, so nothing here says that two builds have the same fault. A code's id
/// would not do for the commit: one commit is packed anew for a release, a founding and a deploy.
fn fault_at(ctx: &Ctx, report: &Report) -> String {
    let ran: Option<Ran> = report.program.as_ref().and_then(Open::read);
    let at = match report.refusal.0.as_ref().and_then(Open::read) {
        Some(refusal) => format!("{FRAME_REFUSED} {} {:?}", refusal.reason as u8, refusal.at),
        None => trap_site(report, ran.as_ref()),
    };
    let fault = match ran {
        Some(ran) => (ran.program, ran.commit, at),
        None => (String::new(), report.app.clone(), at),
    };
    format!("faults/{}", abi::hex(&ctx.sha256(abi::encode(&fault))))
}

fn trap_site(report: &Report, ran: Option<&Ran>) -> String {
    let place = report.place.clone().unwrap_or_else(|| {
        let code = ran.map(|ran| abi::hex(ran.code.digest()));
        let build = code.or_else(|| report.binary.clone()).unwrap_or_default();
        let top = report.stack.first().and_then(Open::read);
        let function = top.and_then(|frame| frame.function).unwrap_or_default();
        let offset = top.and_then(|frame| frame.offset).unwrap_or_default();
        format!("{function} {offset} {build}")
    });
    format!("{} {place}", report.trap)
}

async fn asked(ctx: &Ctx, ask: &WorkdirAsk) -> Result<Vec<u8>, Error> {
    ctx.call_raw(WORKDIR, abi::encode(ask)).await
}

async fn read<T: BorshDeserialize>(ctx: &Ctx, path: String) -> Result<Option<T>, Error> {
    let read = match asked(ctx, &WorkdirAsk::Read { path }).await {
        Err(error) if error.code == code::NOT_FOUND => return Ok(None),
        read => read?,
    };
    let contents: Contents = decoded(WORKDIR, "Contents", &read)?;
    decoded("the folder", &contents.path, &contents.bytes).map(Some)
}

async fn keep(ctx: &Ctx, path: String, value: &impl BorshSerialize) -> Result<(), Error> {
    let bytes = abi::encode(value);
    asked(ctx, &WorkdirAsk::Keep { path, bytes })
        .await
        .map(drop)
}

async fn crash(ctx: &Ctx, number: u64) -> Result<Option<Crash>, Error> {
    let kept: Option<Open<Crash>> = read(ctx, crash_at(number)).await?;
    Ok(kept.as_ref().and_then(Open::read))
}

/// The crash a fault was kept as, unless it went meanwhile to make room.
async fn known(ctx: &Ctx, fault: &str) -> Result<Option<Crash>, Error> {
    match read(ctx, fault.to_owned()).await? {
        Some(number) => crash(ctx, number).await,
        None => Ok(None),
    }
}

async fn state(ctx: &Ctx) -> Result<State, Error> {
    Ok(read(ctx, STATE.into()).await?.unwrap_or_default())
}

/// Tells the network again what it was told, since it forgets that where this placement stood off for a while.
pub(crate) async fn tell_again(ctx: &Ctx) -> Result<(), Error> {
    match state(ctx).await?.unread {
        Some(from) => land(ctx, &Op::Arrived { from }).await,
        None => Ok(()),
    }
}

async fn forget(ctx: &Ctx, number: u64) -> Result<(), Error> {
    let report = crash(ctx, number)
        .await?
        .and_then(|crash| crash.report.read());
    let fault = report.map(|report| fault_at(ctx, &report));
    for path in fault.into_iter().chain([crash_at(number)]) {
        asked(ctx, &WorkdirAsk::Delete { path }).await?;
    }
    Ok(())
}

/// Counts a report, or keeps the crash it opens. The network is told of that one first, unless it was told
/// already that something is unread: what it wasn't told of is not here, and whoever sent it hears so. One that is
/// sent again came the first time where the crash is known from such a device, so it counts no second time.
pub(crate) async fn take(ctx: &Ctx, Sending { report, again }: Sending) -> Result<(), Error> {
    let now = ctx.env().time;
    let fault = fault_at(ctx, &report);
    if let Some(mut crash) = known(ctx, &fault).await? {
        let came_before = again && crash.on.contains(&report.on);
        if came_before {
            return Ok(());
        }
        crash.count += 1;
        crash.last = now;
        if !crash.on.contains(&report.on) {
            crash.on.push(report.on);
        }
        return keep(ctx, crash_at(crash.number), &Open::from(crash)).await;
    }
    let state = state(ctx).await?;
    let number = state.newest + 1;
    if state.unread.is_none() {
        land(ctx, &Op::Arrived { from: number }).await?;
    }
    let crash = Crash {
        number,
        count: 1,
        first: now,
        last: now,
        on: vec![report.on.clone()],
        report: Open::from(report),
    };
    keep(ctx, crash_at(number), &Open::from(crash)).await?;
    let state = State {
        newest: number,
        unread: state.unread.or(Some(number)),
    };
    keep(ctx, STATE.into(), &state).await?;
    keep(ctx, fault, &number).await?;
    match number.checked_sub(MOST_KEPT) {
        Some(gone @ 1..) => forget(ctx, gone).await,
        Some(0) | None => Ok(()),
    }
}

/// The crashes from `from` on. What was unread is read as far as they reach where the first unread one is among
/// them; one read from further on leaves it so.
pub(crate) async fn page(ctx: &Ctx, from: u64) -> Result<Page, Error> {
    let state = state(ctx).await?;
    let oldest = (state.newest + 1).saturating_sub(MOST_KEPT).max(1);
    let first = from.max(oldest);
    let last = first.saturating_add(MOST_READ - 1).min(state.newest);
    let mut crashes = Vec::new();
    for number in first..=last {
        crashes.extend(crash(ctx, number).await?.map(Open::from));
    }
    let next = (last < state.newest).then_some(last + 1);
    let unread = match state.unread.map(|unread| unread.max(oldest)) {
        Some(unread) if (first..=last).contains(&unread) => next,
        unread => unread,
    };
    if unread != state.unread {
        keep(ctx, STATE.into(), &State { unread, ..state }).await?;
    }
    Ok(Page {
        crashes,
        next,
        unread,
    })
}
