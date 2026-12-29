//! What is over over a MockHost whose rooms say how each of them stands: one that ends leaves every
//! list and what still goes on under it is listed in its place, at any depth and in its order; going on
//! again it is back where it was; and what is over still counts where it would be shown to others.
use ::program::implements::Called;
use ::program::{Error, ExecCtx, MockHost, Program, QueryCtx, Sibling, code};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use hierarchy_trait::{Made, Op as Tells};
use identity_contract::mock::{HostIdentity as _, Roster};
use store::standings::{LinkStandings, Stage, Standing, Standings, Tone};
use store::things::{LinkThings, Thing, Things};

use crate::tests::{all_answer_as, all_are_quiet, file, filed, host, level, make, send};
use crate::*;

const TECH: u64 = 21;
const ORTHORY: u64 = 15;
const ROOMS: &str = "chat";

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Asked {
    LinkThings(LinkThings),
    LinkStandings(LinkStandings),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Told {
    LinkThings(Things),
    LinkStandings(Standings),
}

/// How one of the program's rooms stands, and with it what the two questions answer of it.
#[derive(Clone, Copy, Debug, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Stands {
    GoesOn,
    Finished,
    PutAway,
    NotToldToWhoeverAsks,
}

/// A program the workspace knows nothing of but the questions every program answers alike. Its op names
/// a room and how that stands.
struct Rooms;

impl Rooms {
    fn stands(ctx: &QueryCtx, path: &[String]) -> Stands {
        let kept = ctx.get(path.join("/").as_bytes());
        kept.map_or(Stands::GoesOn, |kept| abi::decode(&kept).unwrap())
    }

    fn standing(ctx: &QueryCtx, path: &[String]) -> Option<Standing> {
        let is_finished = Rooms::stands(ctx, path) == Stands::Finished;
        is_finished.then(|| Standing {
            stage: Stage::Over {
                word: "Done".into(),
                tone: Tone::Good,
            },
            since: 0,
        })
    }

    fn thing(ctx: &QueryCtx, path: &[String]) -> Thing {
        let named = Thing::named(path.to_vec(), "general");
        match Rooms::stands(ctx, path) {
            Stands::GoesOn | Stands::Finished => named,
            Stands::PutAway => named.leaves_lists(),
            Stands::NotToldToWhoeverAsks => Thing::named(path.to_vec(), "").leaves_lists(),
        }
    }
}

impl Program for Rooms {
    const NAME: &'static str = "rooms";
    const TABLES: &'static [::program::schema::Table] = &[];
    type Op = (String, Stands);
    type Query = Asked;
    type Reply = Told;

    fn execute(ctx: &ExecCtx, (room, stands): (String, Stands)) -> Result<(), Error> {
        ctx.set(room.as_bytes(), abi::encode(&stands));
        Ok(())
    }

    fn query(ctx: &QueryCtx, asked: Asked) -> Result<Told, Error> {
        match asked {
            Asked::LinkThings(ask) => {
                let thing = |path: &[String]| Ok(Some(Rooms::thing(ctx, path)));
                store::things::answer(ctx, ask, thing).map(Told::LinkThings)
            }
            Asked::LinkStandings(ask) => {
                let standing = |path: &[String]| Ok(Rooms::standing(ctx, path));
                store::standings::answer(ctx, ask, standing).map(Told::LinkStandings)
            }
        }
    }
}

struct Network {
    host: MockHost,
    rooms: MockHost,
}

/// What the rooms' program answers: that each room is whoever asks' alone, and how it stands.
fn answering(rooms: MockHost) -> Sibling {
    Box::new(move |env, request| {
        let by_trait = Called::opened::<personal_trait::Op, personal_trait::Query>(request);
        if by_trait.is_some() {
            return Ok(abi::encode(&personal_trait::Reply::Alone(true)));
        }
        let asked: Asked = abi::decode(request).expect("a question of its own contract");
        Rooms::query(&rooms.query(env), asked).map(|told| abi::encode(&told))
    })
}

fn network() -> Network {
    let network = Network {
        host: host(),
        rooms: MockHost::default(),
    };
    let answers = answering(network.rooms.clone());
    (network.host.borrow_mut().siblings).insert(ROOMS.into(), answers);
    all_answer_as::<Rooms>(&network.host);
    Hierarchy::init(&network.host.exec(MockHost::env(PROGRAM)), &[]).unwrap();
    network
}

fn entry(room: &str) -> Child {
    Child::Entry(room.into())
}

fn under(room: &str) -> Parent {
    Parent::Entry(room.into())
}

fn first_page() -> PageRequest {
    PageRequest::first(50)
}

impl Network {
    fn says(&self, op: Tells) -> Result<(), Error> {
        let env = MockHost::env(PROGRAM).from_program(ROOMS, None);
        self.host
            .attempt(|| hierarchy_trait::take::<Hierarchy>(&self.host.exec(env), op))
    }

    fn tells(&self, rooms: &[&str]) {
        let made = rooms.iter().map(|room| Made {
            address: (*room).into(),
            members: Vec::new(),
            under: None,
            by: None,
        });
        self.says(Tells::Made(made.collect())).unwrap();
    }

    fn is_from_now_on(&self, room: &str, stands: Stands) {
        let (_, item) = room.split_once('/').unwrap();
        let ctx = self.rooms.exec(MockHost::env(ROOMS));
        Rooms::execute(&ctx, (item.to_owned(), stands)).unwrap();
    }

    fn ends(&self, room: &str) {
        self.is_from_now_on(room, Stands::PutAway);
        self.tells(&[room]);
    }

    fn goes_on(&self, room: &str) {
        self.is_from_now_on(room, Stands::GoesOn);
        self.tells(&[room]);
    }

    fn filed(&self, tree: &[(&str, Parent)]) {
        for (room, parent) in tree {
            self.tells(&[*room]);
            file(&self.host, room, parent.clone(), Spot::Last).unwrap();
        }
    }

    fn lists(&self, parent: &Parent) -> Vec<String> {
        level(&self.host, parent.clone())
    }

    fn asked(&self, query: Query) -> Reply {
        Hierarchy::query(&self.host.query(MockHost::env(PROGRAM)), query).unwrap()
    }

    fn whole(&self, parent: Parent) -> Vec<(String, bool)> {
        let page = first_page();
        let Reply::WholeLevel(rows) = self.asked(Query::WholeLevel { parent, page }) else {
            panic!("whole_level answers another reply");
        };
        let rows = rows.items.into_iter().map(|row| match row.placed {
            Placed::Folder(folder) => (folder.name, row.is_over),
            Placed::Entry(entry) => (entry.address, row.is_over),
        });
        rows.collect()
    }

    fn holds(&self, room: &str) -> bool {
        let addresses = vec![room.into()];
        let Reply::Holds(answers) = self.asked(Query::Holds { addresses }) else {
            panic!("holds answers another reply");
        };
        answers[0].1
    }

    fn ungrouped(&self) -> Vec<String> {
        let (program, page) = (ROOMS.to_owned(), first_page());
        let Reply::Ungrouped(rows) = self.asked(Query::Ungrouped { program, page }) else {
            panic!("ungrouped answers another reply");
        };
        rows.items
    }

    fn is_ungrouped(&self, room: &str) -> bool {
        let addresses = vec![room.into()];
        let Reply::IsUngrouped(answers) = self.asked(Query::IsUngrouped { addresses }) else {
            panic!("is_ungrouped answers another reply");
        };
        answers[0].1
    }
}

/// A folder of three rooms, the second with one under it that holds another, and one beside that.
fn filed_deep() -> (Network, Parent) {
    let network = network();
    let feat = Parent::Folder(make(&network.host, "feat", None, Spot::Last));
    network.filed(&[
        ("chat/a", feat.clone()),
        ("chat/b", feat.clone()),
        ("chat/c", feat.clone()),
        ("chat/b1", under("chat/b")),
        ("chat/b2", under("chat/b")),
        ("chat/b11", under("chat/b1")),
    ]);
    (network, feat)
}

#[test]
fn a_thing_is_over_once_its_program_says_it_is_finished_or_put_away_and_not_when_it_may_not_tell() {
    let (network, feat) = filed_deep();
    for (stands, listed) in [
        (Stands::Finished, &["chat/b", "chat/c"][..]),
        (Stands::GoesOn, &["chat/a", "chat/b", "chat/c"]),
        (Stands::PutAway, &["chat/b", "chat/c"]),
        (
            Stands::NotToldToWhoeverAsks,
            &["chat/a", "chat/b", "chat/c"],
        ),
    ] {
        network.is_from_now_on("chat/a", stands);
        network.tells(&["chat/a"]);
        assert_eq!(network.lists(&feat), listed, "{stands:?}");
    }
}

#[test]
fn what_goes_on_under_what_is_over_is_listed_in_its_place_at_any_depth_and_goes_back() {
    let (network, feat) = filed_deep();
    let steps: [(&str, bool, &[&str]); 10] = [
        ("chat/b", true, &["chat/a", "chat/b1", "chat/b2", "chat/c"]),
        (
            "chat/b1",
            true,
            &["chat/a", "chat/b11", "chat/b2", "chat/c"],
        ),
        ("chat/b11", true, &["chat/a", "chat/b2", "chat/c"]),
        ("chat/b2", true, &["chat/a", "chat/c"]),
        ("chat/a", true, &["chat/c"]),
        ("chat/b11", false, &["chat/b11", "chat/c"]),
        ("chat/a", false, &["chat/a", "chat/b11", "chat/c"]),
        (
            "chat/b2",
            false,
            &["chat/a", "chat/b11", "chat/b2", "chat/c"],
        ),
        ("chat/b", false, &["chat/a", "chat/b", "chat/c"]),
        ("chat/b1", false, &["chat/a", "chat/b", "chat/c"]),
    ];
    for (room, is_over, listed) in steps {
        match is_over {
            true => network.ends(room),
            false => network.goes_on(room),
        }
        assert_eq!(network.lists(&feat), listed, "{room} is over: {is_over}");
    }
    assert_eq!(network.lists(&under("chat/b")), ["chat/b1", "chat/b2"]);
    assert_eq!(network.lists(&under("chat/b1")), ["chat/b11"]);
    assert_eq!(filed(&network.host, "chat/b11"), Some(under("chat/b1")));
}

#[test]
fn a_page_is_as_long_as_it_was_asked_to_be_however_much_is_over() {
    let network = network();
    let feat = make(&network.host, "feat", None, Spot::Last);
    let rooms: Vec<String> = (0..40).map(|at| format!("chat/{at:02}")).collect();
    let mut goes_on = Vec::new();
    for (at, room) in rooms.iter().enumerate() {
        let (above, below) = (format!("{room}-above"), format!("{room}-below"));
        let tree = [
            (above.as_str(), Parent::Folder(feat)),
            (room.as_str(), under(&above)),
            (below.as_str(), under(&above)),
        ];
        network.filed(&tree);
        network.ends(&above);
        match at % 9 {
            0 => goes_on.extend([room.clone(), below]),
            _ => {
                network.ends(room);
                network.ends(&below);
            }
        }
    }
    for limit in 1..=6 {
        let mut read = Vec::new();
        let mut after = None;
        loop {
            let page = PageRequest::resume(after, limit);
            let parent = Parent::Folder(feat);
            let Reply::Level(rows) = network.asked(Query::Level { parent, page }) else {
                panic!("level answers another reply");
            };
            let is_last = rows.next.is_none();
            assert!(is_last | (rows.items.len() as u64 == limit));
            assert!(!rows.items.is_empty());
            read.extend(rows.items.into_iter().map(|row| match row {
                Placed::Entry(entry) => entry.address,
                Placed::Folder(folder) => folder.name,
            }));
            after = rows.next;
            if is_last {
                break;
            }
        }
        assert_eq!(read, goes_on, "{limit} a page");
    }
}

#[test]
fn whole_level_and_a_trail_name_what_is_over_and_holds_counts_only_what_goes_on() {
    let (network, feat) = filed_deep();
    network.ends("chat/b");
    let marked = |rows: &[(&str, bool)]| -> Vec<(String, bool)> {
        let rows = rows.iter().map(|(room, over)| ((*room).to_owned(), *over));
        rows.collect()
    };
    let whole = marked(&[("chat/a", false), ("chat/b", true), ("chat/c", false)]);
    assert_eq!(network.whole(feat.clone()), whole);
    assert!(network.holds("chat/b"));
    network.ends("chat/b2");
    network.ends("chat/b1");
    assert!(network.holds("chat/b"), "chat/b11 goes on under it");
    network.ends("chat/b11");
    assert!(!network.holds("chat/b"));
    assert_eq!(network.whole(feat), whole);
    let below = marked(&[("chat/b1", true), ("chat/b2", true)]);
    assert_eq!(network.whole(under("chat/b")), below);
    let addresses = vec!["chat/b11".into()];
    let Reply::Trails(trails) = network.asked(Query::Trails { addresses }) else {
        panic!("trails answers another reply");
    };
    let steps = trails[0].1.as_ref().unwrap();
    let over = ["chat/b", "chat/b1"].map(|room| Step::Entry(room.into()));
    assert_eq!(steps[1..], over);
}

#[test]
fn a_room_filed_nowhere_leaves_ungrouped_as_it_ends_and_what_goes_on_under_it_is_listed_there() {
    let network = network();
    network.tells(&["chat/a", "chat/b"]);
    network.filed(&[("chat/b1", under("chat/b")), ("chat/b2", under("chat/b"))]);
    assert_eq!(network.ungrouped(), ["chat/a", "chat/b"]);
    network.ends("chat/a");
    assert_eq!(network.ungrouped(), ["chat/b"]);
    network.ends("chat/b");
    assert_eq!(network.ungrouped(), ["chat/b1", "chat/b2"]);
    for room in ["chat/a", "chat/b", "chat/b1"] {
        assert!(!network.is_ungrouped(room), "{room}");
    }
    network.ends("chat/b1");
    network.ends("chat/b2");
    assert!(network.ungrouped().is_empty());
    network.goes_on("chat/b2");
    assert_eq!(network.ungrouped(), ["chat/b2"]);
    network.goes_on("chat/b");
    network.goes_on("chat/a");
    assert_eq!(network.ungrouped(), ["chat/a", "chat/b"]);
    assert!(network.is_ungrouped("chat/a"));
}

#[test]
fn a_row_listed_in_anothers_place_takes_others_beside_it_under_what_holds_it() {
    let (network, feat) = filed_deep();
    network.ends("chat/b");
    network.tells(&["chat/x", "chat/y"]);
    let beside = |parent: &Parent| {
        let spot = Spot::Before(entry("chat/b2"));
        file(&network.host, "chat/x", parent.clone(), spot)
    };
    let refused = beside(&feat).unwrap_err();
    assert_eq!(refused.code, code::STALE);
    beside(&under("chat/b")).unwrap();
    let after_it = Spot::After(entry("chat/b"));
    file(&network.host, "chat/y", feat.clone(), after_it).unwrap();
    let listed = ["chat/a", "chat/b1", "chat/x", "chat/b2", "chat/y", "chat/c"];
    assert_eq!(network.lists(&feat), listed);
    let elsewhere = Parent::Folder(make(&network.host, "ops", None, Spot::Last));
    for room in ["chat/b1", "chat/x", "chat/b2"] {
        file(&network.host, room, elsewhere.clone(), Spot::Last).unwrap();
    }
    assert_eq!(network.lists(&feat), ["chat/a", "chat/y", "chat/c"]);
    file(&network.host, "chat/x", under("chat/b"), Spot::Last).unwrap();
    let back_in_its_place = ["chat/a", "chat/x", "chat/y", "chat/c"];
    assert_eq!(network.lists(&feat), back_in_its_place);
}

#[test]
fn what_is_over_is_filed_removed_and_brought_back_as_anything_is() {
    let (network, feat) = filed_deep();
    network.ends("chat/b");
    let elsewhere = Parent::Folder(make(&network.host, "ops", None, Spot::Last));
    file(&network.host, "chat/b", elsewhere.clone(), Spot::Last).unwrap();
    assert_eq!(network.lists(&feat), ["chat/a", "chat/c"]);
    assert_eq!(network.lists(&elsewhere), ["chat/b1", "chat/b2"]);
    network.says(Tells::Ended(vec!["chat/b".into()])).unwrap();
    assert!(network.lists(&elsewhere).is_empty());
    assert_eq!(network.ungrouped(), ["chat/b1", "chat/b2"]);
    network.says(Tells::BroughtBack("chat/b".into())).unwrap();
    assert_eq!(network.lists(&elsewhere), ["chat/b1", "chat/b2"]);
    assert!(network.ungrouped().is_empty());
    let moved = vec![("chat/b".to_owned(), "chat/z".to_owned())];
    network.says(Tells::Moved(moved)).unwrap();
    assert_eq!(network.lists(&elsewhere), ["chat/b1", "chat/b2"]);
    assert_eq!(
        network.whole(elsewhere.clone()),
        [("chat/z".to_owned(), true)]
    );
    network.tells(&["chat/z"]);
    assert_eq!(network.lists(&elsewhere), ["chat/z"]);
}

#[test]
fn a_personal_folder_that_looks_empty_says_what_is_over_in_it_before_it_goes() {
    let network = network();
    let keys = [ORTHORY, TECH].map(|who| (format!("key-{who}").into_bytes(), who));
    network.host.identity(Roster {
        keys: keys.into_iter().collect(),
        profiles: Default::default(),
    });
    network.tells(&["chat/a", "chat/b"]);
    let orthory = |op: Op| send(&network.host, ORTHORY, op);
    let name = "Personal Workspace".into();
    let description = String::new();
    let spot = Spot::Last;
    orthory(Op::CreateKept {
        name,
        description,
        spot,
    })
    .unwrap();
    let folder: FolderId = abi::decode(&network.host.borrow().output).unwrap();
    let goes = |room: &str, parent: Parent| {
        let filings = vec![Filing {
            address: room.into(),
            parent,
            spot: Spot::Last,
        }];
        orthory(Op::File { filings })
    };
    goes("chat/a", Parent::Folder(folder)).unwrap();
    goes("chat/b", under("chat/a")).unwrap();
    network.ends("chat/b");
    let refused = goes("chat/a", Parent::Top).unwrap_err();
    assert!(
        refused.message.contains("chat/a holds chat/b"),
        "{refused:?}"
    );
    network.ends("chat/a");
    let refused = orthory(Op::DeleteFolder { folder }).unwrap_err();
    assert!(
        refused.message.contains("still holds chat/a"),
        "{refused:?}"
    );
}

#[test]
fn an_upgrade_asks_once_after_everything_registered_and_who_does_not_answer_holds_up_no_other() {
    let pages = "ducktape-industries/pages";
    let page = "@ducktape-industries/pages/7";
    let (network, feat) = filed_deep();
    let host = &network.host;
    let no_answer: Sibling = Box::new(|_, _| Err(::program::wrong_state("not now")));
    host.borrow_mut().siblings.insert(pages.into(), no_answer);
    all_are_quiet(host);
    let env = MockHost::env(PROGRAM).from_program(pages, None);
    let made = Made {
        address: page.into(),
        members: Vec::new(),
        under: None,
        by: None,
    };
    let op = Tells::Made(vec![made]);
    hierarchy_trait::take::<Hierarchy>(&host.exec(env), op).unwrap();
    file(host, page, feat.clone(), Spot::First).unwrap();
    for room in ["chat/a", "chat/b", "chat/b2"] {
        network.is_from_now_on(room, Stands::Finished);
    }
    all_answer_as::<Rooms>(host);
    assert_eq!(network.lists(&feat), [page, "chat/a", "chat/b", "chat/c"]);

    moves::walked(|| host.exec(MockHost::env(PROGRAM)), crate::upgrade::MOVES);
    assert_eq!(network.lists(&feat), [page, "chat/b1", "chat/c"]);
}
