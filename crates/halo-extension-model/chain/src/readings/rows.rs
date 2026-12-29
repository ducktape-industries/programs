//! What is kept of an account's readings, apart by what changes it: what its windows say changes as its
//! provider says otherwise, while how that became known changes at every answer. So a question that
//! stands on the windows alone (`panels.rs`) is asked again as one of them says otherwise.
use super::*;

pub(crate) const WINDOWS_READ: Map<Key, Vec<UsageWindow>> = Map::new("windows-read/");
pub(crate) const HEARD: Map<Key, Heard> = Map::new("heard/");
pub(crate) const TOGETHER: Map<Key, Observations> = Map::new("observations/");

/// `Observations` without what each window says, whose place in `WINDOWS_READ` is its place here.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Heard {
    revision: u64,
    periods: Vec<HeardOf>,
    inherited_full_until: Option<u64>,
    needs_check: Option<u64>,
    last_use: Option<u64>,
    last_uncertain: Option<u64>,
    refusal_revision: Option<u64>,
    last_unclear_limit: Option<u64>,
    successful_uses: u64,
    refusals: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct HeardOf {
    source: OriginOfReading,
    at: u64,
    revision: u64,
    disputed: bool,
    restricts: bool,
}

impl HeardOf {
    fn of(self, window: UsageWindow) -> Observation {
        Observation {
            window,
            source: self.source,
            at: self.at,
            revision: self.revision,
            disputed: self.disputed,
            restricts: self.restricts,
        }
    }
}

impl Heard {
    fn of(self, windows: Vec<UsageWindow>) -> Observations {
        let periods = self.periods.into_iter().zip(windows);
        Observations {
            revision: self.revision,
            periods: periods.map(|(heard, window)| heard.of(window)).collect(),
            inherited_full_until: self.inherited_full_until,
            needs_check: self.needs_check,
            last_use: self.last_use,
            last_uncertain: self.last_uncertain,
            refusal_revision: self.refusal_revision,
            last_unclear_limit: self.last_unclear_limit,
            successful_uses: self.successful_uses,
            refusals: self.refusals,
        }
    }
}

fn parted(observations: Observations) -> (Vec<UsageWindow>, Heard) {
    let periods = observations.periods.into_iter().map(|period| {
        let heard = HeardOf {
            source: period.source,
            at: period.at,
            revision: period.revision,
            disputed: period.disputed,
            restricts: period.restricts,
        };
        (period.window, heard)
    });
    let (windows, periods) = periods.unzip();
    let heard = Heard {
        revision: observations.revision,
        periods,
        inherited_full_until: observations.inherited_full_until,
        needs_check: observations.needs_check,
        last_use: observations.last_use,
        last_uncertain: observations.last_uncertain,
        refusal_revision: observations.refusal_revision,
        last_unclear_limit: observations.last_unclear_limit,
        successful_uses: observations.successful_uses,
        refusals: observations.refusals,
    };
    (windows, heard)
}

pub(super) fn get(ctx: &QueryCtx, key: &Key) -> Result<Option<Observations>, Error> {
    let Some(heard) = HEARD.get(ctx, key)? else {
        return Ok(None);
    };
    let windows = WINDOWS_READ.get(ctx, key)?.unwrap_or_default();
    Ok(Some(heard.of(windows)))
}

pub(super) fn put(ctx: &ExecCtx, key: &Key, observations: Observations) {
    let (windows, heard) = parted(observations);
    WINDOWS_READ.put(ctx, key, &windows);
    HEARD.put(ctx, key, &heard);
}

pub(crate) fn remove(ctx: &ExecCtx, key: &Key) {
    WINDOWS_READ.remove(ctx, key);
    HEARD.remove(ctx, key);
}

pub(crate) fn revision(ctx: &QueryCtx, key: &Key) -> Result<u64, Error> {
    Ok(HEARD.get(ctx, key)?.map_or(0, |heard| heard.revision))
}

pub(crate) fn moved_apart(ctx: &ExecCtx, _: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    for (key, observations) in TOGETHER.all(ctx)? {
        TOGETHER.remove(ctx, &key);
        put(ctx, &key, observations);
    }
    Ok(None)
}
