//! Every table the program keeps, named in its interface with the row it holds.

use ::program::schema::{Table, joined};
use egress_contract::state::{
    CODED, ELECTED, ENDPOINTS, RESERVED_NODES, RETIRED, SERVERS, SERVICES,
};

pub(crate) const TABLES: &[Table] = &joined::<
    { OWN.len() + halo_queue::TABLES.len() + moves::TABLES.len() },
>(&[OWN, halo_queue::TABLES, moves::TABLES]);

const OWN: &[Table] = &[
    SERVICES.table(),
    RETIRED.table(),
    ELECTED.table(),
    ENDPOINTS.table(),
    CODED.table(),
    RESERVED_NODES.table(),
    SERVERS.table(),
];
