//! A working value of each query of the role, as `#[tool_query]` names them: what an agent edits rather than
//! build one from the schema.
use crate::{PageRequest, Query};

pub fn keys() -> Query {
    Query::Keys {
        accounts: vec![15, 18],
    }
}

pub fn stand() -> Query {
    Query::Stand {
        keys: vec![(15, 4), (18, 1)],
    }
}

pub fn words() -> Query {
    Query::Words {
        words: vec![7; 32],
        account: 15,
        page: PageRequest::first(20),
    }
}
