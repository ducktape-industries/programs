use std::collections::BTreeSet;

use super::*;
use crate::placed::{rows_of_carriages, rows_of_halos, rows_of_link, rows_of_links};

const LINK: LinkId = 7;

const WAKE_NO_RELAY: [&str; 73] = [
    "allows/",
    "asked-whole",
    "asked/",
    "asks/",
    "away/",
    "beginning",
    "by-called/",
    "by-name/",
    "by-network/",
    "called-here-whole",
    "called-here/",
    "called/",
    "cards/",
    "carriages/",
    "chosen/",
    "closing",
    "door",
    "ended-first/",
    "every-link/",
    "given-to/",
    "given/",
    "goes-on/",
    "heard/",
    "holder",
    "home",
    "introduction",
    "joined-roles/",
    "knocks/",
    "later/",
    "line/",
    "low/",
    "next-carriage",
    "next-link",
    "next-look",
    "next-request",
    "offered/",
    "offers/",
    "open-to-noted",
    "out/",
    "paired/",
    "people/",
    "ports/",
    "position",
    "pruned-below/",
    "reaching/",
    "reads",
    "receipts/",
    "records/",
    "refused/",
    "relayed/",
    "replies/",
    "requests/",
    "said-away/",
    "said/",
    "sent/",
    "settled/",
    "spoken/",
    "statuses/",
    "stuck/",
    "takes/",
    "telling/",
    "tells/",
    "theirs/",
    "trust-period/",
    "trusted-since/",
    "unanswered/",
    "unrecorded/",
    "unspoken/",
    "unwritten/",
    "watch/",
    "welcomes/",
    "written-at/",
    "wrote/",
];

#[test]
fn each_table_wakes_the_relay_that_reads_it_or_is_named_as_waking_none() {
    let node = [1; 32];
    let followed = [
        rows_of_halos(),
        rows_of_links(),
        rows_of_carriages(&node),
        rows_of_link(LINK),
    ]
    .concat();
    let wakes = |table: &str| followed.iter().any(|row| row.starts_with(table.as_bytes()));
    let moving: Vec<&str> = moves::TABLES.iter().map(|table| table.name).collect();
    let tables = crate::kept::TABLES.iter().map(|table| table.name);
    let read = tables.filter(|table| !moving.contains(table));
    let quiet: BTreeSet<&str> = read.filter(|table| !wakes(table)).collect();
    assert_eq!(
        quiet,
        BTreeSet::from(WAKE_NO_RELAY),
        "a relay decides from rows it follows: name the table in placed's tables_of_links, or here when a row that is followed moves with it"
    );
}
