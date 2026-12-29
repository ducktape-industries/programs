//! What answers a query is what its contract says, whether the handlers are typed or written by hand.
use borsh::{BorshDeserialize, BorshSerialize};
use program::{Ask, Error, MockHost, Program, QueryCtx, abi, answers, code};

pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = "inbox";
    type Op = ();
    type Query = Query;
    type Reply = Reply;
}

pub struct Inbox;

#[derive(Debug, BorshDeserialize, BorshSerialize, Ask)]
#[ask(Contract)]
#[answers]
pub enum Query {
    #[ask(Reply::Count(u64))]
    Total,
    #[ask(Reply::Count(u64))]
    Unread(u64),
    #[ask(Reply::Latest { id: u64 })]
    Last { id: u64 },
    #[ask(Reply::Recent { height: u64, ids: Vec<u64> })]
    Recent,
}

#[derive(Debug, PartialEq, BorshDeserialize, BorshSerialize)]
pub enum Reply {
    Count(u64),
    Latest { id: u64 },
    Recent { height: u64, ids: Vec<u64> },
}

impl Program for Inbox {
    const NAME: &'static str = "inbox";
    type Op = ();
    type Query = Query;
    type Reply = Reply;

    program::answers!(Query);

    fn answer(_: &QueryCtx, _: Query) -> Result<Vec<u8>, Error> {
        Ok(abi::encode(&Reply::Latest { id: 9 }))
    }
}

program::respond! {
    Inbox;
    Total(_ctx, _) => Ok(5),
    Unread(_ctx, request) => Ok(request.0),
    Last(_ctx, request) => match request.id {
        0 => Err(program::not_found("no messages")),
        id => Ok((id,)),
    },
    Recent(_ctx, _) => Ok((9, vec![4, 3])),
}

#[test]
fn an_answer_read_at_another_block_says_the_same() {
    let same = ask::Recent::says_the_same;
    assert!(same(&(9, vec![4, 3]), &(10, vec![4, 3])));
    assert!(!same(&(9, vec![4, 3]), &(10, vec![5, 4])));
    assert!(ask::Total::says_the_same(&5, &5));
    assert!(!ask::Total::says_the_same(&5, &6));
}

#[test]
fn a_query_asked_alone_knows_the_route_its_program_says_of_it() {
    let routes = str::from_utf8(answers::routes::<Inbox>()).unwrap();
    let asked = [ask::Total::ROUTE, ask::Unread::ROUTE, ask::Last::ROUTE];
    assert_eq!(asked, ["Total Count", "Unread Count", "Last Latest"]);
    assert!(routes.starts_with(&asked.join("\n")));
}

#[test]
fn the_dispatch_that_owns_the_section_also_owns_the_wire() {
    const LEN: usize = answers::routes::<Inbox>().len();
    const SECTION: [u8; LEN] = answers::section::<Inbox, LEN>();
    let routes = std::str::from_utf8(&SECTION).unwrap();
    let host = MockHost::default();
    let ctx = host.query(MockHost::env("inbox"));
    for (query, expected, route) in [
        (Query::Total, Reply::Count(5), "Total Count"),
        (Query::Unread(3), Reply::Count(3), "Unread Count"),
        (
            Query::Last { id: 4 },
            Reply::Latest { id: 4 },
            "Last Latest",
        ),
    ] {
        program::query::<Inbox>(&ctx, &abi::encode(&query)).unwrap();
        assert_eq!(host.take_response(), abi::encode(&expected));
        assert_eq!(Inbox::query(&ctx, query).unwrap(), expected);
        assert!(routes.lines().any(|line| line == route));
    }
    let missing = abi::encode(&Query::Last { id: 0 });
    let error = program::query::<Inbox>(&ctx, &missing).unwrap_err();
    assert_eq!(error.code, code::NOT_FOUND);
}

mod by_hand {
    use borsh::{BorshDeserialize, BorshSerialize};
    use program::answers::{Answers, Routes};
    use program::{Ask, Error, MockHost, Program, QueryCtx, abi, answers, code};

    use super::Reply;

    pub struct Contract;

    impl program::Interface for Contract {
        const NAME: &'static str = "inbox";
        type Op = ();
        type Query = Query;
        type Reply = Reply;
    }

    #[derive(Debug, BorshDeserialize, BorshSerialize, Ask)]
    #[ask(Contract)]
    pub enum Query {
        #[ask(Reply::Count(u64), Reply::Latest)]
        Newest { counted: bool },
        #[ask(Reply::Count(u64))]
        Unread { mistaken: bool },
        #[ask(bytes)]
        Picture,
        #[ask(as query)]
        As { reader: u64, query: Vec<u8> },
    }

    pub struct Inbox;

    impl Program for Inbox {
        const NAME: &'static str = "inbox";
        type Op = ();
        type Query = Query;
        type Reply = Reply;
        const ANSWERS: Option<Answers<Query, Reply>> = Some(Query::ANSWERS);

        fn answer(ctx: &QueryCtx, query: Query) -> Result<Vec<u8>, Error> {
            match query {
                Query::Picture => Ok(b"a picture".to_vec()),
                query => Ok(abi::encode(&Self::query(ctx, query)?)),
            }
        }

        fn query(_: &QueryCtx, query: Query) -> Result<Reply, Error> {
            let asked = match query {
                Query::As { query, .. } => abi::decode(&query).unwrap(),
                query => query,
            };
            match asked {
                Query::Newest { counted: false } | Query::Unread { mistaken: true } => {
                    Ok(Reply::Latest { id: 9 })
                }
                Query::Newest { .. } | Query::Unread { .. } => Ok(Reply::Count(5)),
                Query::As { .. } | Query::Picture => Err(program::invalid("no reply answers it")),
            }
        }
    }

    fn asked(query: &Query) -> Result<Vec<u8>, Error> {
        let host = MockHost::default();
        let ctx = host.query(MockHost::env("inbox"));
        program::query::<Inbox>(&ctx, &abi::encode(query))?;
        Ok(host.take_response())
    }

    fn as_another(query: &Query) -> Query {
        Query::As {
            reader: 3,
            query: abi::encode(query),
        }
    }

    #[test]
    fn a_handler_gives_each_reply_its_contract_names_and_bytes_where_it_says_bytes() {
        let count = abi::encode(&Reply::Count(5));
        let latest = abi::encode(&Reply::Latest { id: 9 });
        let picture = b"a picture".to_vec();
        for (query, answer) in [
            (Query::Newest { counted: true }, &count),
            (Query::Newest { counted: false }, &latest),
            (Query::Unread { mistaken: false }, &count),
            (Query::Picture, &picture),
            (as_another(&Query::Newest { counted: false }), &latest),
        ] {
            assert_eq!(asked(&query).unwrap(), *answer, "{query:?}");
        }
    }

    #[test]
    fn a_reply_the_contract_does_not_name_for_the_query_is_refused() {
        let mistaken = Query::Unread { mistaken: true };
        for query in [as_another(&mistaken), mistaken] {
            let error = asked(&query).unwrap_err();
            assert_eq!(error.code, code::UNEXPECTED_REPLY, "{query:?}");
        }
    }

    #[test]
    fn the_section_a_program_exports_reads_back_as_what_its_contract_says() {
        const LEN: usize = answers::routes::<Inbox>().len();
        const SECTION: [u8; LEN] = answers::section::<Inbox, LEN>();
        let said: Routes = [
            ("Newest", vec!["Count", "Latest"]),
            ("Unread", vec!["Count"]),
            ("Picture", vec![]),
            ("As", vec![]),
        ]
        .into_iter()
        .map(|(query, replies)| {
            let replies = replies.into_iter().map(str::to_owned).collect();
            (query.to_owned(), replies)
        })
        .collect();
        assert_eq!(answers::read(&SECTION).unwrap(), said);
        for unread in ["Total Count\nTotal Latest\n", " Count\n"] {
            assert!(answers::read(unread.as_bytes()).is_err(), "{unread:?}");
        }
    }
}
