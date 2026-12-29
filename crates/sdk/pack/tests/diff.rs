// The types here are never built: each is here for its schema alone.
#![allow(dead_code)]

use borsh::BorshSchema;
use borsh::schema::BorshSchemaContainer;
use pack::{Change, Difference};

#[derive(BorshSchema)]
struct Interface<O, Q, R> {
    op: O,
    query: Q,
    reply: R,
}

fn of<O: BorshSchema, Q: BorshSchema, R: BorshSchema>() -> BorshSchemaContainer {
    BorshSchemaContainer::for_type::<Interface<O, Q, R>>()
}

#[derive(BorshSchema)]
struct Returning<O, T> {
    op: O,
    query: before::Query,
    reply: u8,
    returns: T,
}

fn returning<O: BorshSchema, T: BorshSchema>() -> BorshSchemaContainer {
    BorshSchemaContainer::for_type::<Returning<O, T>>()
}

mod returns {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    #[allow(non_snake_case)]
    pub struct Deleted {
        pub Delete: u64,
    }

    #[derive(BorshSchema)]
    pub struct Nothing;
}

mod before {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub enum Op {
        Post { channel: String, text: String },
        Delete(u64),
    }

    #[derive(BorshSchema)]
    pub enum Query {
        Thread(Box<Node>),
    }

    #[derive(BorshSchema)]
    pub struct Node {
        pub replies: Vec<Node>,
    }
}

mod appended {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub enum Op {
        Post { channel: String, text: String },
        Delete(u64),
        React { seq: u64, emoji: String },
    }
}

mod retired {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    #[borsh(use_discriminant = true)]
    #[repr(u8)]
    pub enum Op {
        Post { channel: String, text: String },
        React { seq: u64, emoji: String } = 2,
    }
}

mod retired_then_appended {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    #[borsh(use_discriminant = true)]
    #[repr(u8)]
    pub enum Op {
        Post { channel: String, text: String },
        React { seq: u64, emoji: String } = 2,
        Pin(u64),
    }
}

mod reused {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub enum Op {
        Post { channel: String, text: String },
        Pin(u64),
        React { seq: u64, emoji: String },
    }
}

mod first_only {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub enum Op {
        Post { channel: String, text: String },
    }
}

mod broken {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub enum Op {
        Post {
            channel: String,
            body: String,
            at: u64,
        },
        Remove(u32),
    }
}

fn diff(old: &BorshSchemaContainer, new: &BorshSchemaContainer) -> Vec<String> {
    let found = pack::differences(old, new).unwrap();
    found.iter().map(Difference::to_string).collect()
}

#[test]
fn an_interface_read_against_itself_differs_nowhere() {
    let schema = of::<before::Op, before::Query, u8>();
    assert!(diff(&schema, &schema).is_empty());
}

#[test]
fn a_variant_added_at_the_end_reads_old_bytes_the_same() {
    let old = of::<before::Op, before::Query, u8>();
    let new = of::<appended::Op, before::Query, u8>();
    assert_eq!(diff(&old, &new), ["+ op: variant 2 React added at the end"]);
    let found = pack::differences(&new, &old).unwrap();
    assert_eq!(found[0].change, Change::Breaking);
    assert_eq!(
        found[0].to_string(),
        "! op: variant 2 React is gone from the end, where the next variant appended would take its tag"
    );
}

#[test]
fn an_op_that_is_gone_is_refused_though_its_tag_is_kept_and_the_next_append_counts_on_past_it() {
    let old = of::<appended::Op, before::Query, u8>();
    let gapped = of::<retired::Op, before::Query, u8>();
    assert_eq!(
        diff(&old, &gapped),
        [
            "! op: variant 1 Delete is gone, and whoever still sends it is not told what to use instead: keep it, deprecated"
        ]
    );
    let found = pack::differences(&old, &gapped).unwrap();
    assert_eq!(found[0].change, Change::Unanswered);
    assert!(found[0].change.is_refused());
    assert_eq!(program::schema::diff::grew(&old, &gapped, &old), Ok(true));
    let grown = of::<retired_then_appended::Op, before::Query, u8>();
    assert_eq!(
        diff(&gapped, &grown),
        ["+ op: variant 3 Pin added at the end"]
    );
}

#[test]
fn a_retired_tag_taken_again_or_the_last_variant_dropped_breaks_old_bytes() {
    let gapped = of::<retired::Op, before::Query, u8>();
    let reused = of::<reused::Op, before::Query, u8>();
    assert_eq!(
        diff(&gapped, &reused),
        [
            "! op: variant 1 Pin takes a tag at or below 2, the old last: a tag never means two things"
        ]
    );
    let shrunk = of::<first_only::Op, before::Query, u8>();
    let found = pack::differences(&gapped, &shrunk).unwrap();
    assert_eq!(found[0].change, Change::Breaking);
    assert_eq!(
        found[0].to_string(),
        "! op: variant 2 React is gone from the end, where the next variant appended would take its tag"
    );
}

#[test]
fn a_renamed_retyped_or_regrown_part_breaks_old_bytes() {
    let old = of::<before::Op, before::Query, u8>();
    let new = of::<broken::Op, before::Query, u16>();
    assert_eq!(
        diff(&old, &new),
        [
            "! op::Post: field 1 was text, is body",
            "! op::Post: field at added",
            "! op: variant 1 was Delete, is Remove",
            "! op::Remove.0: was u64 (a fixed-size value), is u32 (a fixed-size value)",
            "! reply: was u8 (a fixed-size value), is u16 (a fixed-size value)",
        ]
    );
}

#[test]
fn a_bare_type_is_no_interface() {
    let named = of::<before::Op, before::Query, u8>();
    let unnamed = BorshSchemaContainer::for_type::<u64>();
    assert!(pack::differences(&unnamed, &named).is_err());
}

#[test]
fn a_retired_op_takes_its_return_with_it_and_a_live_op_that_drops_its_return_breaks() {
    let old = returning::<appended::Op, returns::Deleted>();
    let gapped = returning::<retired::Op, returns::Nothing>();
    assert_eq!(
        diff(&old, &gapped),
        [
            "! op: variant 1 Delete is gone, and whoever still sends it is not told what to use instead: keep it, deprecated",
            "- returns: op Delete is gone, and what it returned with it",
        ]
    );
    let kept = returning::<appended::Op, returns::Nothing>();
    assert_eq!(
        diff(&old, &kept),
        ["! returns: op Delete no longer says it returns u64"]
    );
}

#[test]
fn an_op_that_now_says_what_it_returns_is_met_by_no_caller_built_before_it_did() {
    let silent = returning::<appended::Op, returns::Nothing>();
    let says = returning::<appended::Op, returns::Deleted>();
    assert_eq!(
        diff(&silent, &says),
        ["+ returns: op Delete now says it returns u64"]
    );
    assert_eq!(met(&silent, &says, &[]), Vec::<String>::new());
    assert_eq!(met(&says, &silent, &[]), ["op Delete"]);
}

#[test]
fn a_reader_of_replies_meets_a_type_shared_with_ops_where_its_replies_hold_it() {
    let old = of::<before::Op, before::Query, before::Op>();
    let new = of::<appended::Op, before::Query, appended::Op>();
    assert_eq!(
        diff(&old, &new),
        [
            "+ op: variant 2 React added at the end",
            "+ reply: variant 2 React added at the end",
        ]
    );
    let found = pack::decoded(&old, &new).unwrap();
    let found: Vec<String> = found.iter().map(Difference::to_string).collect();
    assert_eq!(found, ["+ reply: variant 2 React added at the end"]);
}

#[test]
fn a_reader_of_replies_meets_nothing_of_ops_or_queries_alone() {
    let old = of::<before::Op, before::Query, u8>();
    let new = of::<appended::Op, before::Query, u8>();
    assert!(pack::decoded(&old, &new).unwrap().is_empty());
}

#[derive(BorshSchema)]
struct Keeping<O, S> {
    op: O,
    query: before::Query,
    reply: u8,
    returns: returns::Nothing,
    tables: S,
}

fn keeping<O: BorshSchema, S: BorshSchema>() -> BorshSchemaContainer {
    BorshSchemaContainer::for_type::<Keeping<O, S>>()
}

mod rows {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub struct Ops<O> {
        pub ops: O,
    }
}

#[test]
fn a_variant_retired_from_a_type_a_program_keeps_rows_of_breaks_the_rows_written_with_it() {
    let old = keeping::<appended::Op, rows::Ops<appended::Op>>();
    let new = keeping::<retired::Op, rows::Ops<retired::Op>>();
    assert_eq!(
        diff(&old, &new),
        [
            "! op: variant 1 Delete is gone, and whoever still sends it is not told what to use instead: keep it, deprecated",
            "! tables::ops: variant 1 Delete is gone from a type the program keeps rows of, so a row written with it no longer reads",
        ]
    );
}

#[test]
fn a_table_declared_or_no_longer_declared_reads_no_old_row_otherwise() {
    let none = keeping::<before::Op, returns::Nothing>();
    let ops = keeping::<before::Op, rows::Ops<before::Op>>();
    assert_eq!(diff(&none, &ops), ["+ tables: table ops of Op declared"]);
    assert_eq!(
        diff(&ops, &none),
        ["- tables: table ops is no longer declared, so nothing reads its rows"]
    );
    let untabled = returning::<before::Op, returns::Nothing>();
    assert!(diff(&untabled, &ops).is_empty());
}

mod longer {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub struct Row {
        pub at: u64,
        pub text: String,
        pub op: super::before::Op,
    }

    #[derive(BorshSchema)]
    pub struct Head {
        pub at: u64,
        pub text: String,
    }

    #[derive(BorshSchema)]
    pub struct Renamed {
        pub at: u64,
        pub body: String,
    }

    #[derive(BorshSchema)]
    pub struct Rows<R> {
        pub rows: R,
    }
}

#[test]
fn a_table_that_reads_a_longer_row_leaves_the_fields_gone_from_its_end_unread() {
    use program::schema::ReadsALongerRow;
    let old = keeping::<before::Op, longer::Rows<longer::Row>>();
    let head = keeping::<before::Op, longer::Rows<ReadsALongerRow<longer::Head>>>();
    assert_eq!(
        diff(&old, &head),
        ["- tables::rows: field op is left unread: the table reads a longer row"]
    );
    assert!(diff(&head, &head).is_empty());
    let plain = keeping::<before::Op, longer::Rows<longer::Head>>();
    assert_eq!(diff(&old, &plain), ["! tables::rows: field op is gone"]);
    assert_eq!(
        diff(&head, &plain),
        ["! tables::rows: the table no longer reads a longer row"]
    );
    let renamed = keeping::<before::Op, longer::Rows<ReadsALongerRow<longer::Renamed>>>();
    assert_eq!(
        diff(&old, &renamed),
        [
            "- tables::rows: field op is left unread: the table reads a longer row",
            "! tables::rows: field 1 was text, is body",
        ]
    );
}

mod shared {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub struct Two<R> {
        pub first: R,
        pub second: R,
    }
}

#[test]
fn a_break_in_a_row_type_two_tables_share_is_named_under_each_table() {
    let old = keeping::<before::Op, shared::Two<longer::Row>>();
    let new = keeping::<before::Op, shared::Two<longer::Head>>();
    assert_eq!(
        diff(&old, &new),
        [
            "! tables::first: field op is gone",
            "! tables::second: field op is gone",
        ]
    );
}

mod asks {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub enum Op {
        Request { delivery: Delivery },
    }

    #[derive(BorshSchema)]
    pub enum Delivery {
        Whole,
        Events(u8),
    }
}

mod asks_in_batches {
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub enum Op {
        Request { delivery: Delivery },
    }

    #[derive(BorshSchema)]
    pub enum Delivery {
        Whole,
        Events(u8),
        Batches(u8),
    }
}

fn sent(view: &BorshSchemaContainer, live: &BorshSchemaContainer) -> Vec<String> {
    let found = pack::sent(view, live).unwrap();
    found.iter().map(Difference::to_string).collect()
}

#[test]
fn a_sender_breaks_on_a_variant_the_receiver_lacks_however_deep_it_sits() {
    let sender = of::<asks_in_batches::Op, before::Query, u8>();
    let receiver = of::<asks::Op, before::Query, u8>();
    assert_eq!(
        sent(&sender, &receiver),
        ["! op::Request.delivery: variant 2 Batches can be sent, and the receiver doesn't read it"]
    );
}

#[test]
fn a_receiver_ahead_of_its_sender_reads_all_it_sends() {
    let sender = of::<asks::Op, before::Query, u8>();
    let receiver = of::<asks_in_batches::Op, before::Query, u8>();
    let found = pack::sent(&sender, &receiver).unwrap();
    assert!(found.iter().all(|found| found.change != Change::Breaking));
    assert_eq!(
        sent(&sender, &receiver),
        ["+ op::Request.delivery: variant 2 Batches is read by the receiver and never sent"]
    );
}

#[test]
fn a_receiver_that_retired_a_variant_breaks_a_sender_that_still_has_it() {
    let sender = of::<before::Op, before::Query, u8>();
    let receiver = of::<retired::Op, before::Query, u8>();
    assert_eq!(
        sent(&sender, &receiver),
        [
            "! op: variant 1 Delete can be sent, and the receiver doesn't read it",
            "+ op: variant 2 React is read by the receiver and never sent",
        ]
    );
}

#[test]
fn a_sender_meets_nothing_of_replies() {
    let sender = of::<before::Op, before::Query, u16>();
    let receiver = of::<before::Op, before::Query, u8>();
    assert!(pack::sent(&sender, &receiver).unwrap().is_empty());
}

mod answers {
    use abi::open::Open;
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub enum Block {
        Text(String),
    }

    #[derive(BorshSchema)]
    pub enum Reply {
        Page(Vec<Block>),
        Hits(Vec<Open<Block>>),
    }

    pub mod grown {
        use abi::open::Open;
        use borsh::BorshSchema;

        #[derive(BorshSchema)]
        pub enum Block {
            Text(String),
            Table(Vec<String>),
        }

        #[derive(BorshSchema)]
        pub enum Reply {
            Page(Vec<Block>),
            Hits(Vec<Open<Block>>),
            Count(u64),
        }
    }

    pub mod apart {
        use super::grown::Block;
        use abi::open::Open;
        use borsh::BorshSchema;

        #[derive(BorshSchema)]
        pub enum Kept {
            Text(String),
        }

        #[derive(BorshSchema)]
        pub enum Reply {
            Page(Vec<Kept>),
            Hits(Vec<Open<Block>>),
        }
    }
}

#[test]
fn a_kind_added_inside_an_answer_breaks_unless_a_reader_built_earlier_passes_over_it() {
    let old = of::<answers::Block, before::Query, answers::Reply>();
    let new = of::<answers::grown::Block, before::Query, answers::grown::Reply>();
    let found = pack::differences(&old, &new).unwrap();
    let marks: Vec<(&str, Change)> = found
        .iter()
        .map(|found| (found.at.as_str(), found.change))
        .collect();
    assert_eq!(
        marks,
        [
            ("op", Change::Appended),
            ("reply::Page.0[]", Change::Outgrown),
            ("reply::Hits.0[]", Change::Grown),
            ("reply", Change::Appended),
        ],
        "{found:?}"
    );
}

#[test]
fn an_answer_kept_with_a_type_of_its_own_lets_the_living_one_gain_a_kind() {
    let old = of::<answers::Block, before::Query, answers::Reply>();
    let new = of::<answers::grown::Block, before::Query, answers::apart::Reply>();
    assert_eq!(
        diff(&old, &new),
        [
            "+ op: variant 1 Table added at the end",
            "~ reply::Hits.0[]: variant 1 Table added, which a reader built earlier passes over",
        ]
    );
}

mod library {
    use super::*;

    #[derive(BorshSchema)]
    pub enum Op {
        Lend { book: u64 },
        Return { book: u64 },
        Burn { book: u64 },
    }

    #[derive(BorshSchema)]
    pub enum Query {
        Book { book: u64 },
        Shelf { shelf: u64 },
        Open,
        Lent { to: u64 },
    }

    #[derive(BorshSchema)]
    pub struct Book {
        pub title: String,
    }

    #[derive(BorshSchema)]
    pub enum Reply {
        Book(Option<Book>),
        Shelf(Vec<Book>),
        Open(bool),
        Lent(Vec<u64>),
    }
}

mod grown_library {
    use super::*;

    #[derive(BorshSchema)]
    pub enum Op {
        Lend { book: u64 },
        Return { book: u64 },
    }

    #[derive(BorshSchema)]
    pub enum Query {
        Book { book: u64 },
        Shelf { shelf: u64 },
        Open,
        Lent { to: u64 },
        Fines,
    }

    #[derive(BorshSchema)]
    pub struct Book {
        pub title: String,
        pub author: String,
    }

    #[derive(BorshSchema)]
    pub enum Reply {
        Book(Option<Book>),
        Shelf(Vec<Book>),
        Open(bool),
        Lent(Vec<u64>),
        Fines(u64),
    }
}

fn met(
    view: &BorshSchemaContainer,
    live: &BorshSchemaContainer,
    routes: &[(&str, &[&str])],
) -> Vec<String> {
    let routes = routes
        .iter()
        .map(|(query, replies)| {
            let replies = replies.iter().map(|reply| (*reply).to_owned()).collect();
            ((*query).to_owned(), replies)
        })
        .collect();
    let met = pack::met(view, live, &routes).unwrap();
    met.iter().map(|(request, _)| request.to_string()).collect()
}

const ANSWERED: [(&str, &[&str]); 5] = [
    ("Book", &["Book"]),
    ("Shelf", &["Shelf"]),
    ("Open", &["Open"]),
    ("Lent", &["Lent"]),
    ("Fines", &["Fines"]),
];

#[test]
fn every_request_that_meets_a_difference_is_named_though_they_share_the_type() {
    let old = of::<library::Op, library::Query, library::Reply>();
    let new = of::<grown_library::Op, grown_library::Query, grown_library::Reply>();
    assert_eq!(met(&old, &old, &ANSWERED), Vec::<String>::new());
    assert_eq!(
        met(&old, &new, &ANSWERED),
        ["op Burn", "query Book", "query Shelf"]
    );
}

#[test]
fn a_query_whose_answers_are_not_said_may_be_answered_by_any_reply() {
    let old = of::<library::Op, library::Query, library::Reply>();
    let new = of::<grown_library::Op, grown_library::Query, grown_library::Reply>();
    let unsaid: Vec<_> = ANSWERED
        .into_iter()
        .filter(|(query, _)| *query != "Open")
        .collect();
    assert!(met(&old, &new, &unsaid).contains(&"query Open".to_owned()));
    let mut no_reply = unsaid;
    no_reply.push(("Open", &[]));
    assert!(!met(&old, &new, &no_reply).contains(&"query Open".to_owned()));
}

#[test]
fn a_caller_ahead_of_its_provider_meets_what_the_provider_does_not_read_yet() {
    let old = of::<library::Op, library::Query, library::Reply>();
    let new = of::<grown_library::Op, grown_library::Query, grown_library::Reply>();
    assert_eq!(
        met(&new, &old, &ANSWERED),
        ["query Book", "query Shelf", "query Fines"]
    );
}

mod notes {
    use super::*;
    use abi::open::Open;

    #[derive(BorshSchema)]
    pub enum Query {
        Note,
    }

    #[derive(BorshSchema)]
    pub struct Note {
        pub text: String,
    }

    #[derive(BorshSchema)]
    pub enum Reply {
        Note(Open<Note>),
    }

    pub mod grown {
        use super::*;
        use abi::open::Later;

        #[derive(BorshSchema)]
        pub struct Note {
            pub text: String,
            pub pinned: Later<bool>,
        }

        #[derive(BorshSchema)]
        pub enum Reply {
            Note(Open<Note>),
        }
    }
}

#[test]
fn a_caller_on_either_side_of_a_field_added_as_a_later_meets_nothing() {
    let old = of::<before::Op, notes::Query, notes::Reply>();
    let new = of::<before::Op, notes::Query, notes::grown::Reply>();
    for (caller, runs) in [(&old, &new), (&new, &old)] {
        assert!(met(caller, runs, &[("Note", &["Note"])]).is_empty());
    }
    let dropped = pack::differences(&new, &old).unwrap();
    assert_eq!(dropped[0].change, Change::Breaking, "{dropped:?}");
}
