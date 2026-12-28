//! Every table the program keeps, named in its interface with the row it holds.

use ::program::schema::{Table, joined};
use files_contract::tables::{
    APPLIED, BESIDE, BY_EXTENSION, CHAIN, CHANGED, COMMITS, COUNT, DATED_TO, DIFFS, ESTABLISHED,
    EXTENSION_OF, EXTENSION_WALK, FILE_LIMIT, FOLDER_UPDATES, GRANTS, GUARDED, HEAD, HISTORY,
    HOME_OF, HOMES, HOMES_RECORDED, LEAVING, LINED_AGAIN, NAMED, NAMED_BY_PATH,
    NAMED_BY_PATH_WHOLE, NAMES_WALK, PERSONAL, PERSONAL_BEFORE, PERSONAL_OF, PROGRAM_PERSONAL_OF,
    RECORDED_FROM, REQUESTS, SEALED, SNAPSHOTS, SWEEPING, TOUCHED, WATCHERS, WITHIN_A_WORD,
};

pub(crate) const TABLES: &[Table] = &joined::<
    { OWN.len() + mls_groups::TABLES.len() + moves::TABLES.len() },
>(&[OWN, mls_groups::TABLES, moves::TABLES]);

const OWN: &[Table] = &[
    HEAD.table(),
    HISTORY.table(),
    COMMITS.table(),
    SNAPSHOTS.table(),
    GUARDED.table(),
    COUNT.table(),
    CHANGED.table(),
    TOUCHED.table(),
    DIFFS.table(),
    RECORDED_FROM.table(),
    WATCHERS.table(),
    SEALED.table(),
    BESIDE.table(),
    FOLDER_UPDATES.table(),
    APPLIED.table(),
    PERSONAL_OF.table(),
    PROGRAM_PERSONAL_OF.table(),
    PERSONAL.table(),
    PERSONAL_BEFORE.table(),
    ESTABLISHED.table(),
    REQUESTS.table(),
    GRANTS.table(),
    CHAIN.table(),
    EXTENSION_OF.table(),
    BY_EXTENSION.table(),
    EXTENSION_WALK.table(),
    DATED_TO.table(),
    NAMED.table(),
    NAMED_BY_PATH.table(),
    NAMED_BY_PATH_WHOLE.table(),
    WITHIN_A_WORD.table(),
    NAMES_WALK.table(),
    FILE_LIMIT.table(),
    HOMES.table(),
    HOME_OF.table(),
    HOMES_RECORDED.table(),
    LEAVING.table(),
    LINED_AGAIN.table(),
    SWEEPING.table(),
];
