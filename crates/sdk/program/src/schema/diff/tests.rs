#![allow(dead_code)]

use borsh::BorshSchema;
use borsh::schema::BorshSchemaContainer;

use super::{Change, Direction, agrees, protocol};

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

mod carried {
    use abi::open::Open;
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub struct Page {
        rows: Vec<Open<Row>>,
        why: Why,
    }

    #[derive(BorshSchema)]
    pub struct Row {
        id: u64,
        kind: Kind,
    }

    #[derive(BorshSchema)]
    pub enum Kind {
        Plain,
        Named { name: String },
    }

    abi::words! {
        pub enum Why {
            Left = 0,
        }
    }

    pub mod grown {
        use abi::open::{Later, Open};
        use borsh::BorshSchema;

        #[derive(BorshSchema)]
        pub struct Page {
            rows: Vec<Open<Row>>,
            why: Why,
        }

        #[derive(BorshSchema)]
        pub struct Row {
            id: u64,
            kind: Kind,
            note: Later<String>,
        }

        #[derive(BorshSchema)]
        pub enum Kind {
            Plain,
            Named { name: String },
            Drawn(Vec<u8>),
        }

        abi::words! {
            pub enum Why {
                Left = 0,
                Cut = 1,
            }
        }
    }

    pub mod misgrown {
        use abi::open::{Later, Open};
        use borsh::BorshSchema;

        #[derive(BorshSchema)]
        pub struct Page {
            rows: Vec<Open<Row>>,
            why: super::Why,
        }

        #[derive(BorshSchema)]
        pub struct Row {
            id: u64,
            kind: Kind,
            note: String,
        }

        #[derive(BorshSchema)]
        pub enum Kind {
            Plain,
            Named { name: String, note: Later<u8> },
        }
    }

    #[derive(BorshSchema)]
    pub enum DerivedWhy {
        Left,
    }
}

#[test]
fn what_a_reader_built_earlier_passes_over_is_no_break_and_leaves_it_reading() {
    let grown = protocol(&of::<carried::Page>(), &of::<carried::grown::Page>());
    let marks: Vec<Change> = grown.iter().map(|found| found.change).collect();
    assert_eq!(marks, [Change::Grown; 3], "{grown:?}");
}

#[test]
fn a_field_that_is_not_last_in_its_open_or_no_later_breaks() {
    let misgrown = protocol(&of::<carried::Page>(), &of::<carried::misgrown::Page>());
    let broken: Vec<&str> = misgrown
        .iter()
        .filter(|found| found.change == Change::Breaking)
        .map(|found| found.at.as_str())
        .collect();
    assert_eq!(
        broken,
        ["record.rows[].kind::Named", "record.rows[]"],
        "{misgrown:?}"
    );
}

#[test]
fn an_enum_made_words_moves_no_byte() {
    let made = protocol(&of::<carried::DerivedWhy>(), &of::<carried::Why>());
    assert!(
        made.iter().all(|found| found.change == Change::Grown),
        "{made:?}"
    );
}

#[derive(BorshSchema)]
struct Untold(crate::within::Nothing);

#[derive(BorshSchema)]
struct Told(u64);

#[derive(BorshSchema)]
enum First {
    Asks { at: u64 },
}

#[test]
fn the_first_op_of_a_trait_that_had_none_is_an_append_and_one_in_place_of_a_value_breaks() {
    let changed = |was| {
        let found = protocol(&was, &of::<First>()).into_iter();
        found.map(|found| found.change).collect::<Vec<_>>()
    };
    assert_eq!(changed(of::<Untold>()), [Change::Appended]);
    assert_eq!(changed(of::<Told>()), [Change::Breaking]);
}
