//! A typed provider's actual wire replies and the routes a reader can rely on.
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
}

#[derive(Debug, PartialEq, BorshDeserialize, BorshSerialize)]
pub enum Reply {
    Count(u64),
    Latest { id: u64 },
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
