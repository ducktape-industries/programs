//! What a computer makes of an address: a run is driven from the look handed to it to what it lands,
//! over a host that answers as the services and the chain do, and each form, moment and rule is read
//! as services write them.
mod calendars;
mod forms;
mod looks;

use feeds::When;

/// Thu 7 January 2027, 18:00 in Auckland, and Christmas of the year before.
const OPEN_DAY: u64 = 1_799_298_000_000;
const NOW: u64 = 1_798_200_000_000;

fn said(when: Option<&When>) -> String {
    when.map(|when| when.said(2027)).unwrap_or_default()
}
