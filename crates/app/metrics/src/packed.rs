//! The totals of a shelf as its rows hold them: a variable-length number each, place after place, and
//! after what stands or is a mean how many it is of. A row begins with how much of the time until then was
//! read, and ends at the last place there was as it was written, so a place made later is not in it.
use crate::state::{Keeps, Place};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Total {
    pub(crate) sum: u64,
    pub(crate) count: u64,
}

/// One row of a shelf: how many slots of all until then were read, and the totals at its places.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) covered: u32,
    pub(crate) totals: Vec<Total>,
}

const LOW: u64 = 0x7F;
const MORE: u8 = 0x80;
const BITS: u32 = 7;

pub(crate) fn put(out: &mut Vec<u8>, mut number: u64) {
    while number > LOW {
        out.push((number & LOW) as u8 | MORE);
        number >>= BITS;
    }
    out.push(number as u8);
}

pub(crate) fn take(bytes: &mut &[u8]) -> Option<u64> {
    let mut number = 0;
    let mut shift = 0;
    loop {
        let (byte, rest) = bytes.split_first()?;
        *bytes = rest;
        number |= (u64::from(*byte) & LOW).checked_shl(shift)?;
        if byte & MORE == 0 {
            return Some(number);
        }
        shift += BITS;
    }
}

pub(crate) fn pack(places: &[Place], totals: &[Total]) -> Vec<u8> {
    let mut out = Vec::new();
    for (place, total) in places.iter().zip(totals) {
        put(&mut out, total.sum);
        match place.keeps {
            Keeps::Growing => {}
            Keeps::Standing | Keeps::Mean => put(&mut out, total.count),
        }
    }
    out
}

pub(crate) fn unpack(places: &[Place], mut row: &[u8]) -> Vec<Total> {
    let mut totals = Vec::with_capacity(places.len());
    for place in places {
        let Some(sum) = take(&mut row) else {
            break;
        };
        let count = match place.keeps {
            Keeps::Growing => 0,
            Keeps::Standing | Keeps::Mean => take(&mut row).unwrap_or(0),
        };
        totals.push(Total { sum, count });
    }
    totals
}

impl Row {
    pub(crate) fn pack(&self, places: &[Place]) -> Vec<u8> {
        let mut out = Vec::new();
        put(&mut out, u64::from(self.covered));
        out.extend(pack(places, &self.totals));
        out
    }

    pub(crate) fn unpack(places: &[Place], mut row: &[u8]) -> Row {
        let covered = take(&mut row).and_then(|covered| u32::try_from(covered).ok());
        Row {
            covered: covered.unwrap_or(0),
            totals: unpack(places, row),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Row, Total, pack, unpack};
    use crate::state::{Keeps, Place};

    fn place(keeps: Keeps) -> Place {
        Place {
            figure: "f".into(),
            thing: String::new(),
            keeps,
            from: 0,
        }
    }

    #[test]
    fn a_row_reads_back_and_ends_before_a_place_made_later() {
        let mut places = vec![
            place(Keeps::Growing),
            place(Keeps::Mean),
            place(Keeps::Standing),
        ];
        let total = |sum, count| Total { sum, count };
        let totals = vec![total(300, 0), total(u64::MAX, 2), total(0, 1)];
        let row = pack(&places, &totals);
        assert_eq!(unpack(&places, &row), totals);
        let row_of_seven = Row {
            covered: 7,
            totals: totals.clone(),
        };
        assert_eq!(
            Row::unpack(&places, &row_of_seven.pack(&places)),
            row_of_seven
        );
        places.push(place(Keeps::Growing));
        assert_eq!(unpack(&places, &row), totals);
    }
}
