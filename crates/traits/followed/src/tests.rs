//! A question followed by the rows its answer was read from, while they move in each program it is read
//! in, and what an answer that no row says is told apart by.
use std::collections::BTreeMap;
use std::path::Path;

use abi::BlobId;
use abi::role::halo::{Event, FOLLOW, FollowAsk, QUERY, QueryAsk};
use borsh::{BorshDeserialize, BorshSerialize};
use program::followed::answered_in;
use program::implements::Implements;
use program::within::{Sealed, Within, record};
use program::{
    Awaiting, Ctx, Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx, Range, not_found,
};
use programs_role::{Filled, Query as Programs, Reply as Told};

use crate as followed;
use crate::{Answered, Op, Query, Rows, follow, follow_of, is_of};

const ROOMS: &str = "rooms";
const OTHER: &str = "other-rooms";
const PEOPLE: &str = "people";
const CUPS: &str = "cups";
const ROSTER: &str = "roster";
const HALL: &str = "hall";

#[test]
fn each_version_grows_only_at_its_end_and_the_newest_is_the_trait() {
    let versions = Path::new(env!("CARGO_MANIFEST_DIR")).join("versions");
    pack::records::hold(Op::records(), &record::<Op>(), &versions);
}

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
struct Seat {
    room: String,
    who: u64,
}

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
enum Seating {
    /// The name of whoever has a room.
    Who(String),
    /// How many rooms are taken.
    Taken,
    Cups,
    Blob,
}

type Said = Option<String>;

fn renames(who: u64, name: &str) -> (u64, String) {
    (who, name.to_owned())
}

fn named(ctx: &QueryCtx, who: u64) -> Result<Said, Error> {
    ctx.query(PEOPLE, &who)
}

/// Keeps a row for each room.
struct Rooms;

impl Program for Rooms {
    const NAME: &'static str = ROOMS;
    const IMPLEMENTS: Option<Implements> = Some(program::implements!(Rooms: followed));
    type Op = Seat;
    type Query = Seating;
    type Reply = Said;

    fn execute(ctx: &ExecCtx, Seat { room, who }: Seat) -> Result<(), Error> {
        ctx.put(format!("seat/{room}"), &who);
        Ok(())
    }

    fn query(ctx: &QueryCtx, asked: Seating) -> Result<Said, Error> {
        match asked {
            Seating::Who(room) => match ctx.record(format!("seat/{room}"))? {
                Some(who) => named(ctx, who),
                None => Err(not_found(format!("nobody has {room}"))),
            },
            Seating::Taken => Ok(Some(ctx.scan(Range::prefix("seat/")).len().to_string())),
            Seating::Cups => ctx.query(CUPS, &()),
            Seating::Blob => {
                let blob = ctx.blob_stat(BlobId::Sha256([7; 32]));
                Ok(blob.map(|blob| blob.kind))
            }
        }
    }
}

/// The same questions of a program that keeps all it knows in one row.
struct OtherRooms;

impl Program for OtherRooms {
    const NAME: &'static str = OTHER;
    const IMPLEMENTS: Option<Implements> = Some(program::implements!(OtherRooms: followed));
    type Op = Seat;
    type Query = Seating;
    type Reply = Said;

    fn execute(ctx: &ExecCtx, Seat { room, who }: Seat) -> Result<(), Error> {
        let plan: Option<BTreeMap<String, u64>> = ctx.record("plan")?;
        let mut plan = plan.unwrap_or_default();
        plan.insert(room, who);
        ctx.put("plan", &plan);
        Ok(())
    }

    fn query(ctx: &QueryCtx, asked: Seating) -> Result<Said, Error> {
        let plan: Option<BTreeMap<String, u64>> = ctx.record("plan")?;
        let plan = plan.unwrap_or_default();
        match asked {
            Seating::Who(room) => match plan.get(&room) {
                Some(who) => named(ctx, *who),
                None => Err(not_found(format!("nobody has {room}"))),
            },
            Seating::Taken => Ok(Some(plan.len().to_string())),
            Seating::Cups | Seating::Blob => Ok(None),
        }
    }
}

struct People;

impl Program for People {
    const NAME: &'static str = PEOPLE;
    const IMPLEMENTS: Option<Implements> = Some(program::implements!(People: followed));
    type Op = (u64, String);
    type Query = u64;
    type Reply = Said;

    fn execute(ctx: &ExecCtx, (who, name): (u64, String)) -> Result<(), Error> {
        ctx.put(format!("name/{who}"), &name);
        Ok(())
    }

    fn query(ctx: &QueryCtx, who: u64) -> Result<Said, Error> {
        ctx.record(format!("name/{who}"))
    }
}

/// Implements no trait.
struct Cups;

impl Program for Cups {
    const NAME: &'static str = CUPS;
    type Op = ();
    type Query = ();
    type Reply = Said;

    fn query(_: &QueryCtx, (): ()) -> Result<Said, Error> {
        Ok(Some("nine".into()))
    }
}

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
enum Changes {
    Fills { role: String, program: String },
    Runs { program: String, code: u8 },
}

/// Fills the role `programs`.
struct Roster;

impl Program for Roster {
    const NAME: &'static str = ROSTER;
    const IMPLEMENTS: Option<Implements> = Some(program::implements!(Roster: followed));
    type Op = Changes;
    type Query = Programs;
    type Reply = Told;

    fn execute(ctx: &ExecCtx, change: Changes) -> Result<(), Error> {
        match change {
            Changes::Fills { role, program } => ctx.put(format!("role/{role}"), &program),
            Changes::Runs { program, code } => ctx.put(format!("code/{program}"), &code),
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, asked: Programs) -> Result<Told, Error> {
        match asked {
            Programs::Filled => {
                let roles = ctx.records::<String>(Range::prefix("role/"))?.into_iter();
                let filled = roles.map(|(key, program)| Filled {
                    role: String::from_utf8_lossy(&key["role/".len()..]).into_owned(),
                    program,
                    office: true,
                });
                Ok(Told::Filled(filled.collect()))
            }
            Programs::Roster => {
                ctx.records::<u8>(Range::prefix("code/"))?;
                Ok(Told::Roster {
                    height: ctx.env().height,
                    programs: Vec::new(),
                    views: Vec::new(),
                })
            }
            other => panic!("the roster was asked {other:?}"),
        }
    }
}

const SEATED: u32 = 4;
const NAMED: u32 = 5;

/// Code on a computer that keeps the name of whoever has the hall: as whichever program fills the role says,
/// or, placed as `NAMED`, as the one of that name does.
struct Reader;

impl Program for Reader {
    const NAME: &'static str = "reader";
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for Reader {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        let starts = matches!(event, Event::Placed { .. });
        let by_name =
            matches!(event, Event::Placed { id } if id == u64::from(NAMED)) || is_of(&event, NAMED);
        assert!(starts || by_name || is_of(&event, SEATED));
        let asked = Seating::Who(HALL.into());
        let has = match by_name {
            true => follow_of::<Rooms>(&ctx, NAMED, ROOMS, &asked).await?,
            false => follow::<Rooms>(&ctx, SEATED, &asked).await?,
        };
        ctx.set_return_data(abi::encode(&has));
        Ok(())
    }
}

/// The network and what the reader's computer follows of it.
struct Node {
    chain: MockChain,
    follows: BTreeMap<u32, FollowAsk>,
}

type State = BTreeMap<(&'static str, Vec<u8>), Vec<u8>>;

impl Node {
    fn founded() -> Node {
        let mut chain = MockChain::default();
        chain.seat::<Rooms>(ROOMS);
        chain.seat::<OtherRooms>(OTHER);
        chain.seat::<People>(PEOPLE);
        chain.seat::<Cups>(CUPS);
        chain.seat::<Roster>(ROSTER);
        let mut node = Node {
            chain,
            follows: BTreeMap::new(),
        };
        node.does(ROSTER, &fills(ROOMS));
        for (who, name) in [(1, "ada"), (2, "bo")] {
            node.does(PEOPLE, &renames(who, name));
        }
        node.does(ROOMS, &seat(1));
        node
    }

    fn does(&mut self, program: &str, op: &impl BorshSerialize) {
        self.chain.submit(Origin::Root, program, op).unwrap();
    }

    fn runs(&mut self, event: Event) -> Said {
        let host = MockHost::placed();
        let Node { chain, follows } = self;
        let (ran, _) = host.run_placed::<Reader>(&event, |call| match call.target.as_str() {
            QUERY => {
                let QueryAsk { program, query } = abi::decode(&call.payload).unwrap();
                let asks_the_roster = program == MockHost::role(abi::role::PROGRAMS);
                let program = if asks_the_roster {
                    ROSTER
                } else {
                    program.as_str()
                };
                chain.query_bytes(program, &query)
            }
            FOLLOW => {
                let ask: FollowAsk = abi::decode(&call.payload).unwrap();
                follows.insert(ask.id, ask);
                Ok(Vec::new())
            }
            other => panic!("the reader called {other}"),
        });
        ran.unwrap();
        abi::decode(&host.take_output()).unwrap()
    }

    fn state(&self) -> State {
        let programs = [ROOMS, OTHER, PEOPLE, ROSTER].into_iter();
        let rows = programs.flat_map(|program| {
            let ctx = self.chain.host(program).query(MockHost::env(program));
            let entries = ctx.scan(Range::new(Vec::new(), None)).into_iter();
            entries.map(move |entry| ((program, entry.key), entry.value))
        });
        rows.collect()
    }

    /// What the reader says once an op moved a row it follows; none where it hears nothing.
    fn hears(&mut self, program: &str, op: &impl BorshSerialize) -> Option<Said> {
        let before = self.state();
        self.does(program, op);
        let after = self.state();
        let rows = before.keys().chain(after.keys());
        let moved: Vec<_> = rows
            .filter(|row| before.get(row) != after.get(row))
            .collect();
        let is_heard = |ask: &&FollowAsk| {
            let under = |key: &[u8]| ask.prefixes.iter().any(|prefix| key.starts_with(prefix));
            let mut of_it = moved.iter().filter(|(program, _)| *program == ask.program);
            of_it.any(|(_, key)| under(key))
        };
        let id = self.follows.values().find(is_heard)?.id;
        Some(self.runs(Event::Changed {
            id,
            since: 1,
            height: 2,
            writes: Vec::new(),
        }))
    }
}

fn seat(who: u64) -> Seat {
    Seat {
        room: HALL.into(),
        who,
    }
}

fn fills(program: &str) -> Changes {
    Changes::Fills {
        role: ROOMS.into(),
        program: program.into(),
    }
}

fn is(name: &str) -> Option<Said> {
    Some(Some(name.to_owned()))
}

#[test]
fn an_answer_is_heard_to_change_wherever_the_rows_it_is_read_from_move_to() {
    let mut node = Node::founded();
    let starts = node.runs(Event::Placed { id: 1 });
    assert_eq!(starts.as_deref(), Some("ada"));
    assert_eq!(node.hears(PEOPLE, &renames(1, "ada l.")), is("ada l."));
    assert_eq!(node.hears(ROOMS, &seat(2)), is("bo"));
    assert_eq!(node.hears(PEOPLE, &renames(2, "bob")), is("bob"));
    assert_eq!(node.hears(PEOPLE, &renames(1, "ada")), None);
}

#[test]
fn a_different_program_in_the_role_is_followed_by_the_rows_it_keeps() {
    let mut node = Node::founded();
    node.runs(Event::Placed { id: 1 });
    assert_eq!(node.hears(OTHER, &seat(2)), None);
    assert_eq!(node.hears(ROSTER, &fills(OTHER)), is("bo"));
    assert_eq!(node.hears(OTHER, &seat(1)), is("ada"));
    assert_eq!(node.hears(ROOMS, &seat(2)), None);
    let runs = Changes::Runs {
        program: OTHER.into(),
        code: 2,
    };
    assert_eq!(node.hears(ROSTER, &runs), is("ada"));
}

#[test]
fn a_program_asked_by_its_name_is_asked_again_when_a_role_it_may_have_asked_goes_to_another() {
    let mut node = Node::founded();
    node.runs(Event::Placed { id: NAMED.into() });
    assert_eq!(node.hears(ROSTER, &fills(OTHER)), is("ada"));
    assert_eq!(node.hears(ROOMS, &seat(2)), is("bo"));
    assert_eq!(node.hears(OTHER, &seat(1)), None);
}

fn asked(node: &Node, of: Vec<u8>) -> Answered {
    let ask = Sealed::of::<Op>(&Query::Ask { of }).bytes();
    answered_in(&node.chain.query_bytes(ROOMS, &ask).unwrap()).unwrap()
}

#[test]
fn an_answer_names_the_rows_it_was_read_from_a_refusal_too() {
    let node = Node::founded();
    let rows = |program: &str, under: &str| Rows {
        program: program.into(),
        under: vec![under.as_bytes().to_vec()],
    };
    let taken = asked(&node, abi::encode(&Seating::Taken));
    assert_eq!(taken.answer, Ok(abi::encode(&Some("1".to_owned()))));
    assert_eq!(taken.from, Ok(vec![rows(ROOMS, "seat/")]));
    let hall = asked(&node, abi::encode(&Seating::Who(HALL.into())));
    let both = vec![rows(PEOPLE, "name/1"), rows(ROOMS, "seat/hall")];
    assert_eq!(hall.from, Ok(both));
    let attic = asked(&node, abi::encode(&Seating::Who("attic".into())));
    assert!(attic.answer.is_err());
    assert_eq!(attic.from, Ok(vec![rows(ROOMS, "seat/attic")]));
}

#[test]
fn an_answer_read_from_what_no_row_says_names_that() {
    let node = Node::founded();
    let cups = asked(&node, abi::encode(&Seating::Cups));
    assert_eq!(cups.answer, Ok(abi::encode(&Some("nine".to_owned()))));
    assert!(cups.from.unwrap_err().contains(CUPS));
    let blob = asked(&node, abi::encode(&Seating::Blob));
    assert_eq!(blob.answer, Ok(abi::encode(&None::<String>)));
    assert!(blob.from.unwrap_err().contains("blob"));
    let of = abi::encode(&Seating::Taken);
    let within = asked(&node, Sealed::of::<Op>(&Query::Ask { of }).bytes());
    assert!(within.answer.is_err());
}
