//! How much of a computer its owner lets the network use, as it is being changed: a field for each kind
//! the computer can be held to, and what is typed there read as a limit.
use halo_contract::Share;
use view::TextField;
use view::prelude::*;

use crate::Nodes;
use crate::computers::Asked;

const GIGABYTE: u128 = 1 << 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Cpus,
    Memory,
    Disk,
}

pub(crate) const KINDS: [Kind; 3] = [Kind::Cpus, Kind::Memory, Kind::Disk];

impl Kind {
    /// In hundredths of a CPU, or in bytes.
    pub(crate) fn of(self, share: &Share) -> Option<u64> {
        match self {
            Kind::Cpus => share.cpu.map(u64::from),
            Kind::Memory => share.memory,
            Kind::Disk => share.disk,
        }
    }

    /// `limit` as its owner would write it, a gigabyte the 2^30 bytes memory is counted in.
    pub(crate) fn written(self, limit: u64) -> String {
        design::chosen(match self {
            Kind::Cpus => limit,
            Kind::Memory | Kind::Disk => design::gigabytes(limit),
        })
    }

    /// The limit that so many hundredths of a CPU or of a gigabyte are.
    fn limit(self, hundredths: u64) -> Option<u64> {
        match self {
            Kind::Cpus => u32::try_from(hundredths).ok().map(u64::from),
            Kind::Memory | Kind::Disk => {
                u64::try_from(u128::from(hundredths) * GIGABYTE / 100).ok()
            }
        }
    }

    fn set(self, share: &mut Share, limit: Option<u64>) {
        match self {
            Kind::Cpus => share.cpu = limit.and_then(|limit| u32::try_from(limit).ok()),
            Kind::Memory => share.memory = limit,
            Kind::Disk => share.disk = limit,
        }
    }
}

/// One limit as it is being typed. Left empty it is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) kind: Kind,
    pub(crate) typed: TextField,
    pub(crate) problem: Option<&'static str>,
}

impl Entry {
    fn standing(kind: Kind, share: &Share) -> Entry {
        let stands = kind.of(share).map(|limit| kind.written(limit));
        Entry {
            kind,
            typed: TextField::new(stands.unwrap_or_default()),
            problem: None,
        }
    }

    /// The limit that is typed. One nobody changed is as it `stood`, to the byte, where the field shows it
    /// rounded.
    fn read(&self, stood: Option<u64>) -> Result<Option<u64>, &'static str> {
        let typed = self.typed.text();
        let typed = typed.trim();
        let is_unchanged = |limit: &u64| self.kind.written(*limit) == typed;
        if typed.is_empty() | stood.as_ref().is_some_and(is_unchanged) {
            return Ok(stood.filter(|_| !typed.is_empty()));
        }
        let limit = hundredths(typed).and_then(|hundredths| self.kind.limit(hundredths));
        match limit {
            None => Err(say!(enter_number_or_leave_empty)),
            Some(0) => Err(say!(with_zero_nothing_could_run)),
            Some(limit) => Ok(Some(limit)),
        }
    }
}

/// A number with two decimals at most, its thousands apart by commas or not.
fn hundredths(typed: &str) -> Option<u64> {
    let (whole, part) = typed.split_once('.').unwrap_or((typed, ""));
    let is_plain = part.len() <= 2 && part.chars().all(|each| each.is_ascii_digit());
    let is_grouped = whole.split(',').skip(1).all(|group| group.len() == 3);
    if !(is_plain && is_grouped) {
        return None;
    }
    let whole: u64 = whole.replace(',', "").parse().ok()?;
    let part: u64 = format!("{part:0<2}").parse().ok()?;
    whole.checked_mul(100)?.checked_add(part)
}

impl Nodes {
    pub(crate) fn ask_limits(&mut self, key: &[u8], cx: &mut Context<Self>) {
        let computer = self.owned().and_then(|read| read.computers.of(key));
        let limits = computer.map(|computer| &computer.limits);
        let Some((share, most)) =
            limits.and_then(|limits| Some((&limits.share, limits.most.as_ref()?)))
        else {
            return;
        };
        let kept = KINDS.into_iter().filter(|kind| kind.of(most).is_some());
        let entries = kept.map(|kind| Entry::standing(kind, share)).collect();
        self.owned.refused = None;
        self.owned.asked = Some(Asked::Limits(entries));
        cx.notify();
    }

    pub(crate) fn save_limits(&mut self, key: Vec<u8>, cx: &mut Context<Self>) {
        let computer = self.owned().and_then(|read| read.computers.of(&key));
        let Some(stood) = computer.map(|computer| computer.limits.share.clone()) else {
            return;
        };
        let Some(Asked::Limits(entries)) = &mut self.owned.asked else {
            return;
        };
        let mut share = Share::default();
        for entry in entries.iter_mut() {
            let read = entry.read(entry.kind.of(&stood));
            entry.problem = read.err();
            entry.kind.set(&mut share, read.ok().flatten());
        }
        cx.notify();
        if entries.iter().any(|entry| entry.problem.is_some()) {
            return;
        }
        let node = key.clone();
        let sets = move |host| crate::hosting::limit_use(host, node, share);
        self.sends(key, None, sets, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_is_typed_as_people_write_numbers() {
        let numbers = ["16", "19.2", "19.25", "1,000", "0.5", "0"];
        let read = numbers.map(hundredths);
        let hundredths_of = [1600, 1920, 1925, 100_000, 50, 0];
        assert_eq!(read, hundredths_of.map(Some));
        for typed in [
            "",
            "a lot",
            "19,2",
            "1.234",
            "-3",
            "16 GB",
            ".5",
            "99999999999999999999",
        ] {
            assert_eq!(hundredths(typed), None, "{typed}");
        }
    }

    #[test]
    fn a_limit_nobody_changed_stays_to_the_byte_and_an_empty_one_is_none() {
        let stood = 1_000_000_000;
        let share = Share {
            memory: Some(stood),
            ..Share::default()
        };
        let entry = Entry::standing(Kind::Memory, &share);
        assert_eq!(entry.typed.text(), "0.93");
        assert_eq!(entry.read(Some(stood)), Ok(Some(stood)));
        let typed = |typed: &str| Entry {
            typed: TextField::new(typed),
            ..entry.clone()
        };
        assert_eq!(typed("1.5").read(Some(stood)), Ok(Some(3 << 29)));
        assert_eq!(typed(" ").read(Some(stood)), Ok(None));
        assert!(typed("0").read(Some(stood)).is_err());
    }
}
