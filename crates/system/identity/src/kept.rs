//! Every table the program keeps, named in its interface with the row it holds.

use crate::agreed::AGREED;
use crate::asking::{ASKING, ASKING_ANSWERS, ASKING_AT, NEXT_REQUEST};
use crate::devices::{DEVICES_OF, KEYS_GONE, STOPPED};
use crate::entrusted::{ACTS, CARRIED, DONE, DONE_AT, ENTRUSTED, ENTRUSTED_TO};
use crate::ephemeral::{EPHEMERAL, EPHEMERAL_OF};
use crate::finding::{AMONG, BY_NAME, LISTED, NAMED, RUN_BY};
use crate::groups::{COULD_OPEN, LEFT, SHARES};
use crate::guests::GUESTS_ANSWERED_BY;
use crate::invites::{NODE_INVITES, UNTIL, UNUSED};
use crate::let_in::LET_IN;
use crate::line::LINES_MADE;
use crate::recovery::{KEYS, SEALS};
use crate::rules::{
    BOUND_TO, FIRST_ACCOUNT, FOREIGN_NAMED, FOUNDER, GENERATION, LOOKS, MANAGED, NAMES, NEXT,
    NEXT_FOREIGN, OF_FOREIGN, OF_PROGRAM, OF_RESOURCE, READER_KEYS, READER_KEYS_BY, READER_KEYS_OF,
    REMOVAL_AGREEMENTS, STATUSES, SUSPENDED, WANTED,
};
use crate::stand_ins::{COUNT, STAND_INS};
use ::program::schema::{Table, joined};
use identity_contract::tables::{
    ACCOUNT_MLS_KEYS, ACCOUNTS, ANSWERS, BLOCKS, CROSSINGS, DEPARTED, DEVICE_GROUP_CHAINS,
    DEVICE_GROUP_GENERATIONS, DEVICE_OFFERS, DEVICES, INVITES, OF_KEY,
};

pub(crate) const TABLES: &[Table] = &joined::<
    { OWN.len() + mls_groups::TABLES.len() + moves::TABLES.len() },
>(&[OWN, mls_groups::TABLES, moves::TABLES]);

const OWN: &[Table] = &[
    ACCOUNTS.table(),
    ANSWERS.table(),
    CROSSINGS.table(),
    DEPARTED.table(),
    DEVICE_GROUP_GENERATIONS.table(),
    DEVICE_GROUP_CHAINS.table(),
    ACCOUNT_MLS_KEYS.table(),
    DEVICE_OFFERS.table(),
    INVITES.table(),
    NODE_INVITES.table(),
    LINES_MADE.table(),
    DEVICES.table(),
    DEVICES_OF.table(),
    STOPPED.table(),
    KEYS_GONE.table(),
    SUSPENDED.table(),
    BLOCKS.table(),
    SHARES.table(),
    COULD_OPEN.table(),
    LEFT.table(),
    UNTIL.table(),
    UNUSED.table(),
    EPHEMERAL.table(),
    EPHEMERAL_OF.table(),
    ASKING.table(),
    ASKING_AT.table(),
    ASKING_ANSWERS.table(),
    NEXT_REQUEST.table(),
    OF_KEY.table(),
    FIRST_ACCOUNT.table(),
    OF_PROGRAM.table(),
    GENERATION.table(),
    MANAGED.table(),
    STATUSES.table(),
    LOOKS.table(),
    GUESTS_ANSWERED_BY.table(),
    STAND_INS.table(),
    COUNT.table(),
    NEXT.table(),
    FOUNDER.table(),
    OF_FOREIGN.table(),
    NEXT_FOREIGN.table(),
    FOREIGN_NAMED.table(),
    OF_RESOURCE.table(),
    BOUND_TO.table(),
    REMOVAL_AGREEMENTS.table(),
    KEYS.table(),
    SEALS.table(),
    LET_IN.table(),
    READER_KEYS.table(),
    READER_KEYS_OF.table(),
    READER_KEYS_BY.table(),
    NAMES.table(),
    BY_NAME.table(),
    RUN_BY.table(),
    AMONG.pairs_table(),
    AMONG.counts_table(),
    LISTED.table(),
    NAMED.table(),
    ENTRUSTED.table(),
    ENTRUSTED_TO.table(),
    DONE.table(),
    DONE_AT.table(),
    CARRIED.table(),
    ACTS.table(),
    AGREED.table(),
    WANTED.table(),
    crate::guards::GUARDS.table(),
];
