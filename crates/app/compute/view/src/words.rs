//! How the view says what was measured, how a run ended and how long it took.
use view::design::Tone;
use view::prelude::*;

use crate::used::{How, Limits, Past, Uses};
use crate::went::Kind;

const SECOND: u64 = 1_000;
const MINUTE: u64 = 60 * SECOND;
const HOUR: u64 = 60 * MINUTE;

pub fn cpus(hundredths: u64) -> String {
    say!(count_cpus, count = design::measured(hundredths))
}

pub fn gb(bytes: u64) -> String {
    say!(count_gb, count = design::measured(design::gigabytes(bytes)))
}

pub fn took(ms: u64) -> String {
    match ms {
        0..MINUTE => say!(count_seconds, count = ms / SECOND),
        MINUTE..HOUR => say!(count_minutes, count = ms / MINUTE),
        _ => say!(
            hours_and_minutes,
            hours = design::grouped(ms / HOUR),
            minutes = ms % HOUR / MINUTE
        ),
    }
}

impl How {
    pub fn said(self) -> (&'static str, Tone) {
        match self {
            How::Passed => (say!(passed), Tone::Good),
            How::Failed => (say!(failed), Tone::Danger),
            How::OutOfMemory => (say!(out_of_memory), Tone::Warning),
            How::Unfinished => (say!(did_not_finish), Tone::Warning),
            How::Cancelled => (say!(cancelled), Tone::Quiet),
        }
    }
}

/// `one`, `other`, or both joined by `both`.
fn together(
    one: Option<String>,
    other: Option<String>,
    both: impl Fn(String, String) -> String,
) -> Option<String> {
    match (one, other) {
        (Some(one), Some(other)) => Some(both(one, other)),
        (one, other) => one.or(other),
    }
}

impl Uses {
    pub fn in_short(&self) -> Option<String> {
        let memory = self.memory.map(gb);
        together(self.cpus.map(cpus), memory, |cpus, memory| {
            format!("{cpus} · {memory}")
        })
    }

    pub fn said(&self) -> Option<String> {
        let memory = self
            .memory
            .map(|memory| say!(gb_of_memory, gb = gb(memory)));
        together(self.cpus.map(cpus), memory, |cpus, memory| {
            say!(one_and_other, one = cpus, other = memory)
        })
    }
}

impl Past {
    pub fn used(&self) -> Option<String> {
        let cpus = self
            .cpus()
            .map(|average| say!(cpus_on_average, cpus = cpus(average)));
        let most = |memory| say!(gb_of_memory_at_most, gb = gb(memory));
        together(cpus, self.memory.map(most), |cpus, memory| {
            format!("{cpus}, {memory}")
        })
    }

    /// What of the computer the run could have used, and how many others it shared that with.
    pub fn had(&self) -> String {
        let could = could_use(&self.limits);
        match self.others {
            Some(others) if others > 0 => say!(
                could_shared_on_average,
                could,
                others = design::measured(others)
            ),
            _ => could,
        }
    }
}

impl Limits {
    /// Those of `kinds` that are known.
    pub fn listed(&self, kinds: &[Kind]) -> String {
        let known = kinds.iter().filter_map(|kind| {
            let limit = kind.limit(self)?;
            Some(match kind {
                Kind::Cpus => say!(count_cpus, count = design::chosen(limit)),
                Kind::Memory => say!(gb_of_memory, gb = kind.chosen(limit)),
                Kind::Disk => say!(gb_of_disk, gb = kind.chosen(limit)),
            })
        });
        design::listed(&known.collect::<Vec<_>>())
    }
}

/// What of a computer a run there can use: all that no other run does, up to `limits`.
pub fn could_use(limits: &Limits) -> String {
    let most = limits.listed(&[Kind::Cpus, Kind::Memory]);
    match most.is_empty() {
        true => say!(what_is_free_on_it).to_owned(),
        false => say!(what_is_free_of_most, most),
    }
}

impl Kind {
    pub fn title(self) -> &'static str {
        match self {
            Kind::Cpus => say!(cpus),
            Kind::Memory => say!(memory),
            Kind::Disk => say!(disk),
        }
    }

    pub fn measured(self, hundredths: u64) -> String {
        self.with_its_unit(design::measured(hundredths))
    }

    pub fn chosen(self, hundredths: u64) -> String {
        self.with_its_unit(design::chosen(hundredths))
    }

    pub fn now_of(self, now: u64, limit: Option<u64>) -> String {
        match limit {
            Some(limit) => say!(
                now_of_most,
                now = design::measured(now),
                most = self.chosen(limit)
            ),
            None => self.measured(now),
        }
    }

    fn with_its_unit(self, count: String) -> String {
        match self {
            Kind::Cpus => count,
            Kind::Memory | Kind::Disk => say!(count_gb, count),
        }
    }
}
