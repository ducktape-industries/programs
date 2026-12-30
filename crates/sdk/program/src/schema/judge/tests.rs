use borsh::{BorshSchema, BorshSerialize};

use super::{
    BuiltAgainst, Call, NoWayBack, Read, Reason, Runs, RunsAgain, Unmet, asks, breaks, callee,
    calls, needs, no_way_back, since, stops,
};
use crate::answers;
use crate::requires::{self, Stated};
use crate::schema::{Callee, Table, table};

fn meets(callee: &str, built_against: &[u8], runs: Option<&Runs>) -> Option<Unmet> {
    super::meets(callee, &BuiltAgainst::read(built_against), runs)
}

#[test]
fn live_code_without_an_interface_is_named_as_what_stops_the_judgment() {
    let found = breaks(Ok(None), Ok(None), "the new code");
    assert_eq!(
        found,
        Some(Reason::unchecked(
            "the live code carries no ducktape.schema section".to_owned()
        ))
    );
    let found = breaks(Ok(Some(vec![7, 7])), Ok(None), "the new code");
    assert_eq!(
        found,
        Some(Reason::unchecked(
            "the live code's ducktape.schema section is no interface".to_owned()
        ))
    );
    let found = breaks(
        Err("the node holds no such blob".to_owned()),
        Ok(None),
        "the new code",
    );
    assert_eq!(
        found,
        Some(Reason::unchecked(
            "the live code could not be read: the node holds no such blob".to_owned()
        ))
    );
}

#[allow(dead_code)]
mod was {
    #[derive(borsh::BorshSchema)]
    pub enum Asked {
        One(u32),
    }

    #[derive(borsh::BorshSchema)]
    pub enum Kind {
        Page,
    }

    #[derive(borsh::BorshSchema)]
    pub enum Said {
        Kinds(Vec<Kind>),
    }
}

#[allow(dead_code)]
mod grew {
    #[derive(borsh::BorshSchema)]
    pub enum Kind {
        Page,
        Board,
    }

    #[derive(borsh::BorshSchema)]
    pub enum Said {
        Kinds(Vec<Kind>),
    }

    #[derive(borsh::BorshSchema)]
    pub enum Retyped {
        One(u64),
    }
}

fn code<Asked: BorshSchema, Said: BorshSchema>() -> super::Read {
    let interface = abi::section::schema::interface::<Asked, Asked, Said>("fake", &[], &[]);
    Ok(Some(borsh::to_vec(&interface).unwrap()))
}

#[test]
fn an_answer_that_grew_past_earlier_readers_holds_no_new_code_and_a_retyped_op_does() {
    let live = code::<was::Asked, was::Said>;
    assert_eq!(breaks(live(), live(), "the new code"), None);
    let grew = code::<was::Asked, grew::Said>();
    assert_eq!(breaks(live(), grew, "the new code"), None);
    let retyped = code::<grew::Retyped, was::Said>();
    let found = breaks(live(), retyped, "the new code").unwrap();
    let shows = found.shows.unwrap();
    assert!(shows.contains("! op::One"), "{shows}");
}

fn accounts() -> Callee {
    Callee::Program("identity".to_owned())
}

#[test]
fn what_new_code_calls_is_read_from_its_calls_section_or_named_unknown() {
    let section = borsh::to_vec(&vec![(accounts(), vec![1u8, 2, 3])]).unwrap();
    let call = Call {
        callee: accounts(),
        built_against: vec![1, 2, 3],
        by_its_view: false,
    };
    assert_eq!(calls(Ok(Some(section)), "the new code"), Ok(vec![call]));
    assert_eq!(
        calls(Ok(None), "the new code"),
        Err(
            "the new code carries no ducktape.calls section, so what it calls is unknown"
                .to_owned()
        )
    );
    assert_eq!(
        calls(Err("gone".to_owned()), "the released code"),
        Err("the released code could not be read: gone".to_owned())
    );
    assert_eq!(
        calls(Ok(Some(vec![9])), "the new code"),
        Err("its ducktape.calls section names no programs and interfaces".to_owned())
    );
}

#[test]
fn whom_a_view_asks_is_read_from_its_code_and_nobody_where_the_code_does_not_say() {
    let section = borsh::to_vec(&vec![(accounts(), vec![1u8, 2, 3])]).unwrap();
    let ask = Call {
        callee: accounts(),
        built_against: vec![1, 2, 3],
        by_its_view: true,
    };
    assert_eq!(asks(Ok(Some(section)), "the new code"), Ok(vec![ask]));
    assert_eq!(asks(Ok(None), "the new code"), Ok(Vec::new()));
    let garbled = asks(Ok(Some(vec![9])), "the new code").unwrap_err();
    assert!(garbled.contains(crate::asks::SECTION), "{garbled}");
}

#[test]
fn a_called_role_is_the_program_that_fills_it_here() {
    let fills = |role: &str| (role == "egress").then(|| "ducktape-industries/egress".to_owned());
    let named = Callee::Program("files".to_owned());
    assert_eq!(callee(&named, fills), Ok("files".to_owned()));
    let filled = Callee::Role("egress".to_owned());
    assert_eq!(
        callee(&filled, fills),
        Ok("ducktape-industries/egress".to_owned())
    );
    let empty = Callee::Role("push".to_owned());
    assert_eq!(
        callee(&empty, fills),
        Err(Reason::says(
            "A program that fills the role push has to run here first."
        ))
    );
}

#[allow(dead_code)]
mod library {
    #[derive(borsh::BorshSchema)]
    pub enum Op {
        Lend,
    }

    #[derive(borsh::BorshSchema)]
    pub enum Query {
        Title,
    }

    #[derive(borsh::BorshSchema)]
    pub enum Reply {
        Title(String),
    }

    pub mod since_it_counts {
        #[derive(borsh::BorshSchema)]
        pub enum Query {
            Title,
            Count,
        }

        #[derive(borsh::BorshSchema)]
        pub enum Reply {
            Title(String),
            Count(u64),
        }
    }
}

#[test]
fn a_reply_is_met_where_it_answers_a_query_the_caller_knows_or_code_does_not_say_what_does() {
    use library::since_it_counts;
    let interface = |interface| borsh::to_vec(&interface).unwrap();
    let built_against = interface(abi::section::schema::interface::<
        library::Op,
        library::Query,
        library::Reply,
    >("library", &[], &[]));
    let counts = interface(abi::section::schema::interface::<
        library::Op,
        since_it_counts::Query,
        since_it_counts::Reply,
    >("library", &[], &[]));
    let met = |answers| {
        let runs = Runs::of("library", Ok(Some(counts.clone())), answers);
        meets("library", &built_against, Some(&runs))
    };
    let said = |routes: &str| Ok(Some(routes.as_bytes().to_vec()));
    assert_eq!(met(said("Title Title\nCount Count\n")), None);
    for answers in [said("Title Title Count\nCount Count\n"), Ok(None)] {
        let why = met(answers);
        let is_newer =
            matches!(&why, Some(Unmet::Newer(shows)) if shows.starts_with("query Title: "));
        assert!(is_newer, "{why:?}");
    }
    let why = met(said("Title Title\nTitle Count\n"));
    let is_unread = matches!(&why, Some(Unmet::Unlike(why)) if why.contains(answers::SECTION));
    assert!(is_unread, "{why:?}");
    let gone = "the code library runs could not be read: gone";
    assert_eq!(
        met(Err("gone".to_owned())),
        Some(Unmet::Unlike(gone.to_owned()))
    );
}

#[test]
fn a_callee_that_does_not_run_or_an_unreadable_built_against_interface_is_a_finding() {
    assert_eq!(meets("identity", &[], None), Some(Unmet::Absent));
    let mut garbage = Vec::new();
    7u8.serialize(&mut garbage).unwrap();
    let runs = Runs::of("identity", Ok(None), Ok(None));
    assert_eq!(
        meets("identity", &garbage, Some(&runs)),
        Some(Unmet::Unlike(
            "the interface of identity it was built against is no interface".to_owned()
        ))
    );
}

#[allow(dead_code)]
#[derive(borsh::BorshSchema)]
enum Asks {
    One(u8),
}

#[allow(dead_code)]
#[derive(borsh::BorshSchema)]
enum Answers {
    One(u8),
}

mod first {
    #[allow(dead_code)]
    #[derive(borsh::BorshSchema)]
    pub enum Op {
        Add(u64),
        Drop(u64),
    }
}

mod grown {
    #[allow(dead_code)]
    #[derive(borsh::BorshSchema)]
    pub enum Op {
        Add(u64),
        Drop(u64),
        Block(u64),
    }
}

mod apart {
    #[allow(dead_code)]
    #[derive(borsh::BorshSchema)]
    pub enum Op {
        Add(u64),
        Rename(String),
    }
}

#[allow(dead_code)]
#[derive(borsh::BorshSchema)]
enum MoreAnswers {
    One(u8),
    Two(u8),
}

fn speaks<O: borsh::BorshSchema, A: borsh::BorshSchema>() -> Vec<u8> {
    let interface = abi::section::schema::interface::<O, Asks, A>("identity", &[], &[]);
    borsh::to_vec(&interface).unwrap()
}

#[test]
fn a_callee_from_before_what_code_was_built_against_comes_first_and_one_from_after_does_not() {
    let met = |built: Vec<u8>, running: Vec<u8>| {
        let runs = Runs::of("identity", Ok(Some(running)), Ok(None));
        meets("identity", &built, Some(&runs))
    };
    let first = speaks::<first::Op, Answers>;
    let grown = speaks::<grown::Op, Answers>;
    assert_eq!(met(first(), first()), None);
    assert_eq!(met(first(), grown()), None);
    let older = met(grown(), first()).unwrap();
    assert!(matches!(older, Unmet::Older(_)));
    assert!(older.comes_first() & older.ends_with_an_update());
    let older = older.reason("Accounts");
    assert_eq!(older.says, "Accounts has to be updated first.");
    let newer = met(first(), speaks::<first::Op, MoreAnswers>()).unwrap();
    assert!(matches!(newer, Unmet::Newer(_)));
    assert!(!newer.comes_first() & newer.ends_with_an_update());
    let unlike = met(first(), speaks::<apart::Op, Answers>()).unwrap();
    assert!(matches!(unlike, Unmet::Unlike(_)));
    assert!(
        ![unlike, Unmet::Absent]
            .iter()
            .any(Unmet::ends_with_an_update)
    );
}

#[test]
fn a_callee_that_lacks_a_trait_comes_first_unless_it_is_another_program() {
    let taking = |interface: Vec<u8>, traits: &[&str]| {
        let interface = borsh::from_slice(&interface).unwrap();
        borsh::to_vec(&crate::schema::taking(interface, traits)).unwrap()
    };
    let met = |built: Vec<u8>, running: Vec<u8>| {
        let runs = Runs::of("identity", Ok(Some(running)), Ok(None));
        meets("identity", &built, Some(&runs))
    };
    let first = speaks::<first::Op, Answers>;
    let grown = || taking(speaks::<grown::Op, Answers>(), &["bells"]);
    for older in [first(), taking(first(), &["horns"])] {
        let unmet = met(grown(), older).unwrap();
        assert!(matches!(unmet, Unmet::Older(_)), "{unmet:?}");
    }
    let lacks_that_alone = met(taking(first(), &["bells"]), first()).unwrap();
    assert!(matches!(lacks_that_alone, Unmet::Older(_)));
    let another = taking(speaks::<apart::Op, Answers>(), &["horns"]);
    let unlike = met(taking(first(), &["bells"]), another).unwrap();
    assert!(matches!(unlike, Unmet::Unlike(_)), "{unlike:?}");
}

#[allow(dead_code)]
mod lending {
    #[derive(borsh::BorshSchema)]
    pub struct Place {
        shelf: u32,
    }

    #[derive(borsh::BorshSchema)]
    pub enum Op<Book> {
        Look(Place),
        Lend(Book),
        Keep(Vec<Book>),
        Move(Place, Place),
    }

    pub mod by_number {
        #[derive(borsh::BorshSchema)]
        pub struct Book {
            place: super::Place,
            number: u64,
        }
    }

    pub mod by_title {
        #[derive(borsh::BorshSchema)]
        pub struct Book {
            place: super::Place,
            number: String,
        }
    }
}

#[test]
fn a_type_that_differs_is_told_of_each_request_that_carries_it() {
    use lending::{Op, by_number, by_title};
    let built = speaks::<Op<by_number::Book>, Answers>();
    let running = speaks::<Op<by_title::Book>, Answers>();
    let runs = Runs::of("library", Ok(Some(running)), Ok(None));
    let differs = "was u64 (a fixed-size value), is String (a sequence)";
    let shows = [
        format!("op Lend: ! op::Lend.0.number: {differs}"),
        format!("op Keep: ! op::Keep.0[].number: {differs}"),
    ];
    assert_eq!(
        meets("library", &built, Some(&runs)),
        Some(Unmet::Unlike(shows.join("; ")))
    );
}

#[test]
fn what_code_needs_is_read_from_its_requires_section_and_none_where_it_carries_none() {
    let stated = Stated {
        programs: vec!["ducktape-industries/files".to_owned()],
        roles: vec!["scheduler".to_owned()],
        ..Stated::default()
    };
    let read = |stated: &Stated| needs(Ok(Some(requires::write(stated))), "the new code");
    assert_eq!(read(&stated), Ok(Some(stated.clone())));
    assert_eq!(read(&Stated::default()), Ok(Some(Stated::default())));
    assert_eq!(needs(Ok(None), "the new code"), Ok(None));
    assert_eq!(
        needs(Err("gone".to_owned()), "the new code"),
        Err("the new code could not be read: gone".to_owned())
    );
}

#[test]
fn the_version_code_runs_since_is_read_from_its_section_and_none_where_every_version_runs_it() {
    let read = |section| since(section, "the new code");
    assert_eq!(read(Ok(Some(abi::encode(&8u64)))), Ok(Some(8)));
    assert_eq!(read(Ok(None)), Ok(None));
    assert!(read(Ok(Some(vec![8]))).is_err());
}

#[test]
fn an_absent_callee_stops_code_that_needs_it_or_states_no_needs_and_never_for_its_view() {
    let files = "ducktape-industries/files".to_owned();
    let rank = Callee::Program("ducktape-industries/rank".to_owned());
    let named = Callee::Program(files.clone());
    let role = Callee::Role("push".to_owned());
    let states = |programs: &[&String], roles: &[&str]| Stated {
        programs: programs.iter().map(|id| (*id).clone()).collect(),
        roles: roles.iter().map(|role| (*role).to_owned()).collect(),
        ..Stated::default()
    };
    let stops = |callee: &Callee, needs: Option<&Stated>, lacks_one| {
        assert!(!stops(callee, true, needs, lacks_one), "a view draws");
        stops(callee, false, needs, lacks_one)
    };
    let by_id = states(&[&files], &[]);
    let needs = Some(&by_id);
    for callee in [&rank, &named, &role] {
        assert!(stops(callee, None, false));
    }
    assert!(stops(&named, needs, true));
    assert!(!stops(&rank, needs, true));
    assert!(stops(&role, needs, true));
    assert!(!stops(&role, needs, false));
    let by_role = states(&[], &["push"]);
    assert!(stops(&role, Some(&by_role), false));
    let another = states(&[], &["scheduler"]);
    assert!(!stops(&role, Some(&another), false));
}

#[allow(dead_code)]
#[derive(borsh::BorshSchema)]
struct Row {
    title: String,
}

#[allow(dead_code)]
#[derive(borsh::BorshSchema)]
struct LongerRow {
    title: String,
    drafts: u64,
}

fn keeping(tables: &[Table], walks: &[&str]) -> Read {
    let interface =
        abi::section::schema::interface::<first::Op, Asks, Answers>("chat", &[], tables);
    let walked = crate::schema::walking(interface, "chat", walks);
    Ok(Some(borsh::to_vec(&walked).unwrap()))
}

fn from_before_walks_were_named(tables: &[Table]) -> Read {
    let interface =
        abi::section::schema::interface::<first::Op, Asks, Answers>("chat", &[], tables);
    Ok(Some(borsh::to_vec(&interface).unwrap()))
}

#[test]
fn the_version_before_comes_back_only_over_the_same_rows_nobody_moved() {
    let rows = || table::<Row>("rooms");
    let before = || keeping(&[rows()], &["rooms by name"]);

    let same = keeping(&[rows()], &["rooms by name"]);
    assert_eq!(no_way_back(same, before()), None);
    let let_a_walk_go = keeping(&[rows()], &[]);
    assert_eq!(no_way_back(let_a_walk_go, before()), None);

    let walks = keeping(&[rows()], &["rooms by name", "drafts"]);
    let moves = NoWayBack::Moves(vec!["drafts".to_owned()]);
    assert_eq!(no_way_back(walks, before()), Some(moves));

    let longer = vec![table::<LongerRow>("rooms")];
    let more = vec![rows(), table::<u64>("drafts")];
    for tables in [longer, more, Vec::new()] {
        let found = no_way_back(keeping(&tables, &[]), before());
        assert!(matches!(found, Some(NoWayBack::Keeps(_))), "{found:?}");
    }
}

#[test]
fn walks_nobody_can_name_leave_no_way_back_but_code_that_keeps_no_place_of_one_makes_none() {
    let rows = || table::<Row>("rooms");
    let places = || table::<u64>(crate::schema::WALKED);
    let walks = || keeping(&[rows(), places()], &["rooms by name"]);
    let from_before = || from_before_walks_were_named(&[rows(), places()]);
    let unsaid = Some(NoWayBack::Unsaid);
    assert_eq!(no_way_back(walks(), from_before()), unsaid);
    assert_eq!(no_way_back(from_before(), walks()), unsaid);
    let walks_nothing = keeping(&[rows(), places()], &[]);
    assert_eq!(no_way_back(walks_nothing, from_before()), None);

    let keeps_no_place = || from_before_walks_were_named(&[rows()]);
    assert_eq!(no_way_back(keeps_no_place(), keeps_no_place()), None);
    let first_walk = no_way_back(keeping(&[rows()], &["rooms by name"]), keeps_no_place());
    let moves = NoWayBack::Moves(vec!["rooms by name".to_owned()]);
    assert_eq!(first_walk, Some(moves));

    let found = no_way_back(walks(), Err("gone".to_owned()));
    assert!(matches!(found, Some(NoWayBack::Unread(_))), "{found:?}");
}

fn runs_again(before: Read, newer: Read) -> RunsAgain {
    let interface = |code| super::interface(code, "the code").unwrap();
    super::runs_again(&interface(before), &interface(newer)).unwrap()
}

#[allow(dead_code)]
mod take {
    use abi::open::Later;
    use borsh::BorshSchema;

    #[derive(BorshSchema)]
    pub struct Take {
        kind: Kind,
        why: Why,
    }

    #[derive(BorshSchema)]
    pub enum Kind {
        Plain,
        Named(String),
    }

    abi::words! {
        pub enum Why {
            Left = 0,
        }
    }

    #[derive(BorshSchema)]
    pub struct Pinned {
        title: String,
        pinned: Later<bool>,
    }

    pub mod newer {
        use borsh::BorshSchema;

        #[derive(BorshSchema)]
        pub struct Take {
            kind: Kind,
            why: Why,
            note: String,
        }

        #[derive(BorshSchema)]
        pub enum Kind {
            Plain,
            Named(String),
            Drawn(Vec<u8>),
        }

        abi::words! {
            pub enum Why {
                Left = 0,
                Cut = 1,
            }
        }
    }
}

#[test]
fn the_code_before_runs_again_where_it_passes_over_what_the_newer_one_added_to_a_row() {
    use abi::open::Open;
    let grown = [
        (
            table::<Open<take::Take>>("takes"),
            table::<Open<take::newer::Take>>("takes"),
        ),
        (
            table::<take::Why>("whys"),
            table::<take::newer::Why>("whys"),
        ),
        (table::<take::Pinned>("rooms"), table::<Row>("rooms")),
    ];
    for (was, is) in grown {
        let found = runs_again(keeping(&[was], &["whys"]), keeping(&[is], &["whys"]));
        assert_eq!(found, RunsAgain::Yes { unseen: Vec::new() });
    }
    let found = runs_again(
        keeping(&[table::<Row>("rooms")], &[]),
        keeping(&[table::<Row>("rooms"), table::<u64>("drafts")], &[]),
    );
    assert_eq!(
        found.to_string(),
        "yes: the code before reads every row the newer one writes in the tables it keeps, and doesn't know drafts"
    );
}

#[test]
fn the_code_before_stops_at_a_row_with_a_field_or_a_kind_it_does_not_read() {
    let grown = [
        (
            table::<Row>("rooms"),
            table::<LongerRow>("rooms"),
            "tables::rooms: field drafts added",
        ),
        (
            table::<Row>("rooms"),
            table::<take::Pinned>("rooms"),
            "tables::rooms: field pinned added",
        ),
        (
            table::<take::Kind>("kinds"),
            table::<take::newer::Kind>("kinds"),
            "tables::kinds: variant 2 Drawn can be written, and the reader doesn't read it",
        ),
    ];
    for (was, is, unread) in grown {
        let found = runs_again(keeping(&[was], &[]), keeping(&[is], &["rooms by name"]));
        let unread = vec![unread.to_owned()];
        assert_eq!(found, RunsAgain::No { unread });
    }
}

#[test]
fn a_new_walk_a_table_let_go_or_code_that_says_neither_leaves_it_unknown() {
    let rows = || table::<Row>("rooms");
    let places = || table::<u64>(crate::schema::WALKED);
    let before = || keeping(&[rows(), places()], &["rooms by name"]);
    let left_open = [
        (
            keeping(&[rows(), places()], &["rooms by name", "drafts"]),
            "unknown: the newer code moves older rows (drafts)",
        ),
        (
            from_before_walks_were_named(&[rows(), places()]),
            "unknown: one of the two doesn't say which older rows it moves",
        ),
        (
            keeping(&[places()], &["rooms by name"]),
            "unknown: the newer code no longer keeps rooms, which the code before reads",
        ),
        (
            keeping(&[], &["rooms by name"]),
            "unknown: one of the two doesn't say which tables it keeps",
        ),
    ];
    for (newer, says) in left_open {
        assert_eq!(runs_again(before(), newer).to_string(), says);
    }
}
