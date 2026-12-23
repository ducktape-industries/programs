//! Every table the program keeps, named in its interface with the row it holds.

use crate::rules::{
    ASKED, BILLED, BILLED_TOTAL, BUDGET, CONFIG, OPEN, OPENERS, RINGS, RUNG, SERVING, SESSIONS,
    SETUP,
};
use ::program::schema::{Table, joined};

pub(crate) const TABLES: &[Table] =
    &joined::<{ OWN.len() + halo_queue::TABLES.len() }>(&[OWN, halo_queue::TABLES]);

const OWN: &[Table] = &[
    CONFIG.table(),
    SETUP.table(),
    SESSIONS.table(),
    ASKED.table(),
    RINGS.table(),
    BILLED.table(),
    BILLED_TOTAL.table(),
    BUDGET.table(),
    RUNG.table(),
    OPENERS.table(),
    SERVING.table(),
    OPEN.table(),
];
