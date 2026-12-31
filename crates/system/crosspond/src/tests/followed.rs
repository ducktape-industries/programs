use std::collections::BTreeSet;

use super::*;
use crate::placed::{rows_of_carriages, rows_of_halos, rows_of_link, rows_of_links};

const LINK: LinkId = 7;

const WAKE_NO_RELAY: [&str; 61] = [
    "asked-whole",
    "asked/",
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
    "later/",
    "low/",
    "next-carriage",
    "next-link",
    "next-look",
    "offered/",
    "offers/",
    "open-to-noted",
    "out/",
    "paired/",
    "people/",
    "ports/",
    "pruned-below/",
    "reaching/",
    "reads",
    "receipts/",
    "records/",
    "relayed/",
    "replies/",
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
    "trust-period/",
    "trusted-since/",
    "unanswered/",
    "unrecorded/",
    "unspoken/",
    "unwritten/",
    "watch/",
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
