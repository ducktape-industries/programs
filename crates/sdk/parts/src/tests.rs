use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use borsh_json::Interface;
use borsh_json::tools::{check, read, section};
use program::schema::interface;
use program::tools::{Described as _, Tools};
use program::{Error, Program, QueryCtx};
use serde_json::json;

mod examples {
    use super::PollOp;

    pub fn open() -> PollOp {
        PollOp::Open {
            id: "lunch".into(),
            choices: vec!["noodles".into(), "rice".into()],
        }
    }

    pub fn shut() -> PollOp {
        PollOp::Close(7)
    }
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema, program::Described)]
#[tool_about("Polls anyone opens and closes.")]
enum PollOp {
    #[tool_op(
        ends = at_once,
        description = "Open a poll with its choices.",
        returns = u64,
        example = examples::open
    )]
    Open { id: String, choices: Vec<String> },
    #[tool_op(ends = at_once, description = "Close a poll by number.", example = PollOp::Close(3))]
    Close(u64),
    #[tool_op(ends = at_once, description = "Vote.", example = examples::shut)]
    Vote,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema, program::Described)]
enum PollQuery {
    #[tool_query(description = "One poll by id.")]
    Poll {
        id: String,
    },
    Polls,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum PollReply {
    Poll(Option<u64>),
}

struct Poll;

impl Program for Poll {
    const NAME: &'static str = "poll";
    type Op = PollOp;
    type Query = PollQuery;
    type Reply = PollReply;
    const ENDS: &'static str = PollOp::ENDS;
    const TABLES: &'static [program::schema::Table] = &[];

    fn query(_: &QueryCtx, _: PollQuery) -> Result<PollReply, Error> {
        Ok(PollReply::Poll(None))
    }

    fn tools() -> Tools {
        Tools::of::<PollOp, PollQuery>()
    }
}

fn poll() -> Interface {
    Interface::read(&borsh::to_vec(&interface::<Poll>()).unwrap()).unwrap()
}

#[test]
fn the_derive_lists_every_variant_in_order_with_what_its_attribute_tells() {
    let tools = Poll::tools();
    assert_eq!(tools.about, "Polls anyone opens and closes.");
    let ops: Vec<(&str, &str)> = tools
        .ops
        .iter()
        .map(|tool| (tool.variant, tool.description))
        .collect();
    assert_eq!(
        ops,
        [
            ("Open", "Open a poll with its choices."),
            ("Close", "Close a poll by number."),
            ("Vote", "Vote."),
        ]
    );
    assert_eq!(
        tools.ops[1].example,
        Some(borsh::to_vec(&PollOp::Close(3)).unwrap())
    );
    assert_eq!(tools.queries[1].description, "");
    let returned = poll().returns.unwrap();
    assert_eq!(returned, [("Open".to_owned(), "u64".to_owned())]);
}

#[test]
fn the_section_writes_each_example_as_json_and_each_return_as_its_shape() {
    let written = section(&poll(), &Poll::tools()).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&written).unwrap();
    assert_eq!(
        value["ops"]["Open"],
        json!({
            "description": "Open a poll with its choices.",
            "example": { "open": { "id": "lunch", "choices": ["noodles", "rice"] } },
            "returns": { "returns": "u64", "types": {} },
        })
    );
    assert_eq!(value["ops"]["Close"]["example"], json!({ "close": 3 }));
    assert_eq!(value["queries"]["Polls"], json!({ "example": "polls" }));
    assert_eq!(
        check(&poll(), &read(&written).unwrap()),
        [
            "op Vote's example is a Close",
            "query Polls has no description",
        ]
    );
    assert_eq!(section(&poll(), &Tools::default()).unwrap(), b"{}");
}

#[test]
fn a_query_returns_the_reply_variant_its_ask_names() {
    #[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema, program::Described)]
    enum Asked {
        #[tool_query(description = "One poll.")]
        #[ask(PollReply::Poll(Option<u64>))]
        Poll { id: String },
    }
    let told = Asked::tools();
    assert_eq!(told[0].reply, "Poll");
    let reply = borsh_json::variant_shape(&poll().schema, &poll().reply, "poll").unwrap();
    assert_eq!(
        reply,
        json!({ "returns": { "poll": { "option": "u64" } }, "types": {} })
    );
}

#[test]
fn a_program_is_not_packed_while_an_op_of_it_does_not_say_when_its_work_is_over() {
    struct Mute;

    impl Program for Mute {
        const NAME: &'static str = "mute";
        type Op = PollOp;
        type Query = PollQuery;
        type Reply = PollReply;
        const ENDS: &'static str = "Open at_once\nClose later";
        const TABLES: &'static [program::schema::Table] = &[];

        fn query(_: &QueryCtx, _: PollQuery) -> Result<PollReply, Error> {
            Ok(PollReply::Poll(None))
        }

        fn tools() -> Tools {
            Tools::of::<PollOp, PollQuery>()
        }
    }

    let why = crate::of::<Mute>("").unwrap_err();
    assert!(why.ends_with(": Vote"), "{why}");
}
