#![allow(dead_code)]

use borsh::BorshSchema;
use borsh::schema::BorshSchemaContainer;

use super::{Change, Direction, agrees};

mod ours {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub enum Node {
        File { size: u64 },
        Dir { entries: u64 },
        Symlink { target: String },
    }

    #[derive(BorshSchema)]
    pub enum Query {
        Commit {
            message: String,
        },
        Stat {
            path: String,
            at: Option<u64>,
        },
        List {
            path: String,
            after: Option<Vec<u8>>,
        },
        Grep {
            pattern: String,
        },
    }

    #[derive(BorshSchema)]
    pub enum Reply {
        Done,
        Stat { entry: Option<Node> },
        Listing { entries: Vec<Node> },
    }
}

mod older {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub enum Node {
        File { size: u64 },
        Dir { entries: u64 },
    }

    #[derive(BorshSchema)]
    pub enum Query {
        Commit {
            message: String,
        },
        Stat {
            path: String,
            at: Option<u64>,
        },
        List {
            path: String,
            after: Option<Vec<u8>>,
        },
    }

    #[derive(BorshSchema)]
    pub enum Reply {
        Done,
        Stat { entry: Option<Node> },
        Listing { entries: Vec<Node> },
    }
}

mod newer {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub enum Node {
        File { size: u64 },
        Dir { entries: u64 },
        Symlink { target: String },
        Sealed { epoch: u64 },
    }

    #[derive(BorshSchema)]
    pub enum Query {
        Commit {
            message: String,
        },
        Stat {
            path: String,
            at: Option<u64>,
        },
        List {
            path: String,
            after: Option<Vec<u8>>,
        },
        Grep {
            pattern: String,
        },
        History {
            limit: u32,
        },
    }

    #[derive(BorshSchema)]
    pub enum Reply {
        Done,
        Stat { entry: Option<Node> },
        Listing { entries: Vec<Node> },
        Snapshot { id: u64 },
    }
}

mod chat {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub enum Query {
        Channel { id: String },
        Stat { path: String, at: Option<u64> },
        Members { id: String, after: Option<Vec<u8>> },
    }

    #[derive(BorshSchema)]
    pub enum Reply {
        Channel { name: String },
        Stat { entry: Option<String> },
    }
}

mod swapped {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub enum Query {
        Commit {
            message: String,
        },
        Stat {
            at: Option<u64>,
            path: String,
        },
        List {
            path: String,
            after: Option<Vec<u8>>,
        },
    }
}

fn of<T: BorshSchema>() -> BorshSchemaContainer {
    BorshSchemaContainer::for_type::<T>()
}

fn breaking(
    ours: &BorshSchemaContainer,
    theirs: &BorshSchemaContainer,
    variants: &[&str],
    direction: Direction,
) -> Vec<String> {
    agrees(
        ours,
        ours.declaration(),
        theirs,
        theirs.declaration(),
        variants,
        direction,
    )
    .into_iter()
    .filter(|difference| difference.change == Change::Breaking)
    .map(|difference| difference.to_string())
    .collect()
}

const SENT: &[&str] = &["Stat", "List"];
const READ: &[&str] = &["Stat", "Listing"];

#[test]
fn the_same_contract_agrees_both_ways() {
    let query = of::<ours::Query>();
    let reply = of::<ours::Reply>();
    assert_eq!(
        breaking(&query, &query, SENT, Direction::Sends),
        Vec::<String>::new()
    );
    assert_eq!(
        breaking(&reply, &reply, READ, Direction::Reads),
        Vec::<String>::new()
    );
}

#[test]
fn an_older_program_agrees_on_what_it_declares_and_lacks_only_what_is_not_sent() {
    let (query, reply) = (of::<ours::Query>(), of::<ours::Reply>());
    let (their_query, their_reply) = (of::<older::Query>(), of::<older::Reply>());
    assert_eq!(
        breaking(&query, &their_query, SENT, Direction::Sends),
        Vec::<String>::new()
    );
    assert_eq!(
        breaking(&reply, &their_reply, READ, Direction::Reads),
        Vec::<String>::new()
    );
    let grep = breaking(&query, &their_query, &["Grep"], Direction::Sends);
    assert_eq!(grep.len(), 1, "{grep:?}");
}

#[test]
fn a_newer_program_agrees_and_what_only_it_writes_is_an_append() {
    let (query, reply) = (of::<ours::Query>(), of::<ours::Reply>());
    let (their_query, their_reply) = (of::<newer::Query>(), of::<newer::Reply>());
    assert_eq!(
        breaking(&query, &their_query, SENT, Direction::Sends),
        Vec::<String>::new()
    );
    let read = agrees(
        &reply,
        reply.declaration(),
        &their_reply,
        their_reply.declaration(),
        READ,
        Direction::Reads,
    );
    assert!(
        read.iter().all(|found| found.change != Change::Breaking),
        "{read:?}"
    );
    assert!(
        read.iter().any(|found| found.change == Change::Appended),
        "{read:?}"
    );
}

#[test]
fn a_nested_variant_sent_that_the_program_does_not_read_breaks() {
    let reply = of::<ours::Reply>();
    let older = of::<older::Reply>();
    let sent = breaking(&reply, &older, READ, Direction::Sends);
    assert!(
        sent.iter().any(|found| found.contains("Symlink")),
        "{sent:?}"
    );
}

#[test]
fn another_program_at_the_same_tags_does_not_agree() {
    let (query, reply) = (of::<ours::Query>(), of::<ours::Reply>());
    let (their_query, their_reply) = (of::<chat::Query>(), of::<chat::Reply>());
    assert!(!breaking(&query, &their_query, SENT, Direction::Sends).is_empty());
    assert!(!breaking(&reply, &their_reply, READ, Direction::Reads).is_empty());
}

#[test]
fn fields_in_another_order_do_not_agree() {
    let query = of::<ours::Query>();
    let swapped = of::<swapped::Query>();
    let sent = breaking(&query, &swapped, &["Stat"], Direction::Sends);
    assert!(!sent.is_empty());
    assert_eq!(
        breaking(&query, &swapped, &["List"], Direction::Sends),
        Vec::<String>::new()
    );
}

#[test]
fn a_variant_the_client_does_not_declare_or_a_type_that_is_no_enum_does_not_agree() {
    let query = of::<ours::Query>();
    assert_eq!(
        breaking(&query, &query, &["Pin"], Direction::Sends).len(),
        1
    );
    let plain = of::<u64>();
    assert_eq!(breaking(&query, &plain, SENT, Direction::Sends).len(), 1);
}
