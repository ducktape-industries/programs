//! One check in flight per registration. Readings side by side are ordered by the provider's own reset
//! and share, never a clock. Identified periods persist independently, extra fields travel as one
//! snapshot, and what was reset since, or never said when, stands only while its provider names it.
use super::*;

pub(super) mod rows;

pub const CHECKS: Map<(Vec<u8>, Key), Check> = Map::new("measure/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Check {
    pub account: Registered,
    pub since: u64,
    pub height: u64,
}

pub(super) fn observations(ctx: &QueryCtx, key: &Key) -> Result<Observations, Error> {
    if let Some(record) = rows::get(ctx, key)? {
        return Ok(record);
    }
    let window = Window::of(ctx, key)?;
    let mut record = Observations {
        inherited_full_until: window.full_until,
        ..Observations::default()
    };
    let Some(LastRead {
        reading: Reading::Windows(periods),
        at,
    }) = USAGE.get(ctx, key)?
    else {
        return Ok(record);
    };
    for period in periods {
        let until = usage::full_until(std::slice::from_ref(&period), 0);
        let restricts = until.is_some() && window.full_until.is_some_and(|end| Some(end) >= until);
        if until == window.full_until {
            record.inherited_full_until = None;
        }
        record.periods.push(Observation {
            window: period,
            at,
            source: OriginOfReading::BeforeRegistrationIds,
            revision: 0,
            disputed: false,
            restricts,
        });
    }
    Ok(record)
}

pub(super) fn windows(ctx: &QueryCtx, key: &Key) -> Result<Vec<UsageWindow>, Error> {
    if let Some(windows) = rows::WINDOWS_READ.get(ctx, key)? {
        return Ok(windows);
    }
    let periods = observations(ctx, key)?.periods.into_iter();
    Ok(periods.map(|period| period.window).collect())
}

pub(super) fn nearly_full(ctx: &QueryCtx, key: &Key) -> Result<bool, Error> {
    let windows = windows(ctx, key)?;
    let left = usage::left(windows.iter(), None, ctx.env().time);
    let last_percent = usage::FULL_IN_MILLIONTHS / 100;
    Ok(left.is_some_and(|left| u64::from(left.part) <= last_percent))
}

fn advance(record: &mut Observations) -> Result<u64, Error> {
    record.revision = record
        .revision
        .checked_add(1)
        .ok_or_else(|| wrong_state("no observation revision remains"))?;
    Ok(record.revision)
}

pub(super) fn renewed(ctx: &ExecCtx, key: &Key) -> Result<u64, Error> {
    let mut record = observations(ctx, key)?;
    let revision = advance(&mut record)?;
    rows::put(ctx, key, record);
    Ok(revision)
}

pub(super) fn request(ctx: &ExecCtx, key: &Key, kept: &Kept) -> Result<(), Error> {
    if kept.kind != Kind::Grant {
        return Ok(());
    }
    check(ctx, key, kept)
}

pub(super) fn request_begun_now(ctx: &ExecCtx, key: &Key, kept: &Kept) -> Result<(), Error> {
    let mut record = observations(ctx, key)?;
    record.needs_check = Some(advance(&mut record)?);
    save(ctx, key, record, None)?;
    request(ctx, key, kept)
}

fn check(ctx: &ExecCtx, key: &Key, kept: &Kept) -> Result<(), Error> {
    let is_in_use = kept.state == State::Ready || lapses::awaits_its_renewal(ctx, key)?;
    let is_checked = is_in_use && VERIFIED.has(ctx, key);
    if !is_checked {
        return Ok(());
    }
    let index = (kept.node.clone(), key.clone());
    if CHECKS.get(ctx, &index)?.is_none() {
        let check = Check {
            account: registered(key, number(ctx, key)?),
            since: rows::revision(ctx, key)?,
            height: ctx.env().height,
        };
        CHECKS.put(ctx, &index, &check);
    }
    Ok(())
}

pub(super) fn request_all(ctx: &ExecCtx) -> Result<(), Error> {
    USAGE_ASKED.put(ctx, &ctx.env().height);
    for (key, kept) in ACCOUNTS.all(ctx)? {
        check(ctx, &key, &kept)?;
    }
    Ok(())
}

fn accept(
    record: &mut Observations,
    since: u64,
    at: u64,
    source: OriginOfReading,
    windows: Vec<UsageWindow>,
) -> bool {
    let mut needs_check = false;
    let recorded = record.revision;
    let concurrent = |revision: u64| since < revision && revision < recorded;
    let additional = |period: &Observation| !usage::identified(&period.window);
    let ours = |period: &Observation| additional(period) && period.source == source;
    let newer_set = record
        .periods
        .iter()
        .any(|period| ours(period) && concurrent(period.revision));
    let replaces_set = !newer_set && windows.iter().any(|window| !usage::identified(window));
    if replaces_set {
        record.periods.retain(|period| !ours(period));
    }
    let is_direct_reading = matches!(source, OriginOfReading::Direct);
    let names: Vec<String> = windows.iter().map(|window| window.name.clone()).collect();
    let is_over = |period: &Observation| {
        let is_an_extra_with_no_end = ours(period) && period.window.reset == 0;
        !names.is_empty() && (is_an_extra_with_no_end || usage::has_reset(&period.window, at))
    };
    record.periods.retain(|period| {
        let of_a_family = period.window.name.contains('/');
        let left_out = is_over(period) || (is_direct_reading && !of_a_family);
        !left_out || names.contains(&period.window.name) || concurrent(period.revision)
    });
    for window in windows {
        let passed_over = newer_set && !usage::identified(&window);
        if passed_over {
            continue;
        }
        let current = record
            .periods
            .iter_mut()
            .find(|prior| prior.window.name == window.name);
        let place = match &current {
            Some(prior) if concurrent(prior.revision) => placed(&prior.window, &window),
            _ => Placed::Replaces,
        };
        let restricts = usage::full_until(std::slice::from_ref(&window), 0).is_some();
        let observation = Observation {
            window,
            source,
            at,
            revision: recorded,
            disputed: false,
            restricts,
        };
        match current {
            None => record.periods.push(observation),
            Some(prior) => match place {
                Placed::Replaces => *prior = observation,
                Placed::Older => (),
                Placed::Unplaced => {
                    prior.disputed = true;
                    needs_check = true;
                }
            },
        }
    }
    needs_check
}

enum Placed {
    Replaces,
    Older,
    Unplaced,
}

fn placed(prior: &UsageWindow, read: &UsageWindow) -> Placed {
    use std::cmp::Ordering::{Equal, Greater};
    let dated = prior.reset.min(read.reset) != 0;
    match (read.reset.cmp(&prior.reset), read.used.cmp(&prior.used)) {
        (Equal, Equal) => Placed::Older,
        _ if !dated => Placed::Unplaced,
        (Greater, _) | (Equal, Greater) => Placed::Replaces,
        _ => Placed::Older,
    }
}

fn shows_room_since_the_refusal(
    record: &Observations,
    since: u64,
    item: Option<&str>,
    windows: &[UsageWindow],
) -> bool {
    let begun_after = record
        .refusal_revision
        .is_none_or(|refused| refused <= since);
    let refused_by_a_full_window = record.last_unclear_limit.is_none();
    let refusing: Vec<&UsageWindow> = windows
        .iter()
        .filter(|window| match item {
            Some(item) => window.name == item,
            None => usage::account_wide(window),
        })
        .collect();
    let has_room = !refusing.is_empty() && !refusing.into_iter().any(usage::spent);
    begun_after && refused_by_a_full_window && has_room
}

fn end_refusal(ctx: &ExecCtx, key: &Key, record: &mut Observations) {
    LIMITS.remove(ctx, key);
    REASONS.remove(ctx, key);
    record.refusal_revision = None;
    record.last_unclear_limit = None;
}

/// Whether what is read now tells of a limit from before readings were kept: a window that fills up
/// again sooner than that limit ends is another one. A limit that named no end is any window's.
fn covers(record: &Observations, inherited: u64) -> bool {
    record.periods.iter().any(|period| {
        let window = &period.window;
        let is_read = usage::account_wide(window) && period.revision != 0 && !period.disputed;
        is_read && (window.reset >= inherited || inherited == u64::MAX)
    })
}

fn save(
    ctx: &ExecCtx,
    key: &Key,
    mut record: Observations,
    reported: Option<u64>,
) -> Result<(), Error> {
    let mut window = Window::of(ctx, key)?;
    if let Some(height) = reported {
        window.reported = height;
    }
    let until = record
        .periods
        .iter()
        .filter(|entry| entry.restricts)
        .filter_map(|entry| usage::full_until(std::slice::from_ref(&entry.window), 0))
        .max();
    record.inherited_full_until = record
        .inherited_full_until
        .filter(|inherited| !covers(&record, *inherited));
    window.full_until = until.max(record.inherited_full_until);
    WINDOWS.put(ctx, key, &window);
    rows::put(ctx, key, record);
    Ok(())
}

pub(super) fn measured(ctx: &ExecCtx, readings: Vec<Measurement>) -> Result<(), Error> {
    one_page(&readings)?;
    let node = ctx.env().signer()?;
    if halo_queue::placed_on(ctx, &node)?.is_none() {
        return Err(unauthorized("a model node returns its own readings"));
    }
    for measurement in readings {
        let key = measurement.account.key();
        let index = (node.clone(), key.clone());
        let Some(check) = CHECKS.get(ctx, &index)? else {
            continue;
        };
        if check.account != measurement.account || check.since != measurement.since {
            continue;
        }
        CHECKS.remove(ctx, &index);
        let mut record = observations(ctx, &key)?;
        let mut again = record.needs_check.is_some_and(|rev| rev > check.since);
        let observed = LastRead {
            reading: measurement.reading,
            at: measurement.at,
        };
        advance(&mut record)?;
        if let Reading::Windows(windows) = &observed.reading {
            one_page(windows)?;
            UNREACHED.remove(ctx, &key);
            let item = REASONS.get(ctx, &key)?.and_then(|limit| limit.item);
            if shows_room_since_the_refusal(&record, check.since, item.as_deref(), windows) {
                end_refusal(ctx, &key, &mut record);
            }
            again |= accept(
                &mut record,
                check.since,
                observed.at,
                OriginOfReading::Direct,
                windows.clone(),
            );
        }
        record.needs_check = None;
        save(ctx, &key, record, Some(ctx.env().height))?;
        USAGE.put(ctx, &key, &observed);
        if again {
            request(ctx, &key, &kept(ctx, &key)?)?;
        }
    }
    Ok(())
}

pub(super) fn heard(
    ctx: &ExecCtx,
    assignment: &Assignment,
    evidence: Evidence,
    refusal: Option<(u64, Option<Limit>)>,
) -> Result<(), Error> {
    let account = &assignment.attempt.account;
    one_page(&evidence.windows)?;
    let key = account.key();
    if number(ctx, &key)? != account.number {
        return Ok(());
    }
    let Some(kept) = ACCOUNTS.get(ctx, &key)? else {
        return Ok(());
    };
    if evidence.outcome == Use::None && evidence.windows.is_empty() && refusal.is_none() {
        return Ok(());
    }
    let unanswered = matches!(evidence.outcome, Use::None | Use::Unconfirmed);
    let told_nothing = evidence.windows.is_empty() & refusal.is_none();
    if !(unanswered & told_nothing) {
        UNREACHED.remove(ctx, &key);
    }
    let mut record = observations(ctx, &key)?;
    let revision = advance(&mut record)?;
    let since = assignment.since;
    let mut check = false;
    match evidence.outcome {
        Use::Completed => {
            count(ctx, &key, |counts| counts.answered += 1)?;
            record.successful_uses += 1;
            if kept.kind == Kind::Grant {
                lapses::accepted(ctx, &key, since)?;
            }
            record.inherited_full_until = None;
            if record.refusal_revision.is_none_or(|rev| rev <= since) {
                end_refusal(ctx, &key, &mut record);
            }
            for period in &mut record.periods {
                if period.revision <= since {
                    period.restricts = false;
                }
            }
            check = !evidence.windows.iter().any(usage::account_wide);
        }
        Use::Unconfirmed => {
            record.last_uncertain = Some(revision);
            check = true;
        }
        Use::LimitUnclear => check = true,
        Use::None => (),
    }
    if let Some((until, reason)) = refusal {
        count(ctx, &key, |counts| counts.limited += 1)?;
        record.refusals += 1;
        let current = LIMITS.get(ctx, &key)?;
        let a_reading_settles_it = evidence.outcome != Use::LimitUnclear;
        let older = a_reading_settles_it && record.last_use.is_some_and(|rev| rev > since);
        if older {
            check = true;
        } else {
            let overlap = record.refusal_revision.is_some_and(|rev| rev > since);
            let held = current.filter(|held| overlap && *held > until);
            if held.is_none() {
                LIMITS.put(ctx, &key, &until);
                match reason {
                    Some(reason) => REASONS.put(ctx, &key, &reason),
                    None => REASONS.remove(ctx, &key),
                }
                record.last_unclear_limit = (!a_reading_settles_it).then_some(ctx.env().time);
            }
            record.refusal_revision = Some(revision);
        }
    }
    check |= accept(
        &mut record,
        since,
        evidence.at,
        OriginOfReading::ProviderReply,
        evidence.windows,
    );
    if evidence.outcome == Use::Completed {
        record.last_use = Some(revision);
    }
    if check {
        record.needs_check = Some(revision);
    }
    save(ctx, &key, record, None)?;
    if check {
        request(ctx, &key, &kept)?;
    }
    Ok(())
}
