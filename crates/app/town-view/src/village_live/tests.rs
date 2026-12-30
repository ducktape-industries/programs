use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use abi::open::Open;
use files_trait::{BlobId, EntryInfo, Guard, Guards, Held, Node, Piece};
use view::methods::BlobGet;
use view::testing::TestAppContext;

use super::*;
use crate::phaser::tests::joined;
use crate::resident::{Manifest, SeatId};
use crate::tests::residents_at;

const FILE: BlobId = BlobId::Sha256([7; 32]);
const CHUNK: BlobId = BlobId::Sha256([8; 32]);
const HOME: &str = "/home/real21";
const TOWN: &str = "/home/real21/town";
const RESIDENT: &str = "/home/real21/town/resident.json";
const WORKSHOP: Point = Point::new(1360, 672);

#[derive(Clone)]
struct World {
    run: Vec<u64>,
    revoked: Vec<u64>,
    record: Option<Vec<u8>>,
    others: Vec<u64>,
    home: &'static str,
    linked: Option<&'static str>,
    guard: Option<&'static str>,
    /// Whose guard stands over 21's record.
    guards: u64,
    write: ownership::Writers,
    bound: Vec<(u64, messaging_trait::Address)>,
    page: usize,
}

impl Default for World {
    fn default() -> Self {
        Self {
            run: vec![21, 42],
            revoked: Vec::new(),
            record: Some(record(21)),
            others: Vec::new(),
            home: HOME,
            linked: None,
            guard: Some(TOWN),
            guards: 21,
            write: ownership::Writers::Owner,
            bound: Vec::new(),
            page: 20,
        }
    }
}

fn record(owner: u64) -> Vec<u8> {
    let manifest = Manifest {
        format_version: 1,
        owner,
        greeting: Some("The bench is open.".into()),
        seat: Some(SeatId::Workshop),
    };
    serde_json::to_vec(&manifest).unwrap()
}

fn guard(path: String) -> Guard {
    Guard {
        item: format!("guard of {path}").into_bytes(),
        path,
    }
}

fn account(number: u64, world: &World) -> identity::Account {
    let control = match number {
        18 => identity::mock::user(number),
        _ => identity::Control::Program {
            manager: 17,
            category: identity::Category::Agent,
            life: match world.revoked.contains(&number) {
                true => identity::Life::Revoked,
                false => identity::Life::Active { keys: vec![] },
            },
            script: None,
        },
    };
    identity::Account {
        number,
        card: identity::Card {
            name: format!("real{number}"),
            avatar: None,
            bio: None,
            updated_at: 0,
        },
        control,
    }
}

fn room(id: &str) -> messaging_trait::Resource {
    rooms_trait::room(rooms_trait::NAME, id)
}

fn work((conversation, at): &(u64, messaging_trait::Address)) -> agents_trait::Work {
    agents_trait::Work {
        conversation: *conversation,
        agent: 21,
        at: Some(agents_trait::Stood {
            at: at.clone(),
            is_a_room: true,
        }),
        topic: None,
        asked: None,
    }
}

fn town_of(account: u64) -> String {
    format!("/home/real{account}/town")
}

// Whose home holds `path`, of the agents beside 21 that wrote a record.
fn other(world: &World, path: &str) -> Option<u64> {
    let home = path.strip_prefix("/home/real")?.split('/').next()?;
    let account = home.parse().ok()?;
    world.others.contains(&account).then_some(account)
}

fn folder() -> Node {
    Node::Dir {
        tree: BlobId::Sha256([9; 32]),
        entries: 1,
    }
}

fn entry(world: &World, path: String) -> Option<EntryInfo> {
    let record = world.record.as_ref()?;
    let is_other = other(world, &path).is_some();
    let node = match path.as_str() {
        RESIDENT => Node::File {
            file: FILE,
            size: record.len() as u64,
            exec: false,
        },
        path if world.linked == Some(path) => Node::Symlink {
            target: "/home/elsewhere".into(),
        },
        HOME | TOWN => folder(),
        path if is_other => match path.ends_with("resident.json") {
            true => Node::File {
                file: FILE,
                size: record.len() as u64,
                exec: false,
            },
            false => folder(),
        },
        _ => return None,
    };
    Some(EntryInfo {
        path,
        node,
        meta: BTreeMap::new(),
    })
}

fn lived_in(world: World) -> (TestAppContext, Entity<Town>, Rc<RefCell<World>>) {
    let (mut cx, town) = joined(26);
    let host = cx.host();
    let kept = Rc::new(RefCell::new(world));
    let world = kept.clone();
    host.handle::<Query<identity::Identity>>(move |query| {
        let world = world.borrow();
        let accounts = std::iter::once(&18).chain(&world.run);
        let accounts: Vec<_> = accounts.map(|number| account(*number, &world)).collect();
        let answer = identity::mock::held(&accounts, &query);
        Ok(answer.unwrap_or_else(|| panic!("unexpected identity query {query:?}")))
    });
    let world = kept.clone();
    host.handle::<Query<agents_trait::Asked>>(move |query| {
        let world = world.borrow();
        let agents_trait::Query::Works {
            of: agents_trait::Whose::Agents(21),
            page: asked,
        } = query
        else {
            panic!("only what 21's conversations are held for is asked: {query:?}");
        };
        let before = asked.after.map_or(u8::MAX, |after| after[0]);
        let open = world.bound.iter().rev();
        let open: Vec<_> = open.filter(|(id, _)| *id < u64::from(before)).collect();
        let shown = &open[..open.len().min(world.page)];
        let next = shown.last().filter(|_| shown.len() < open.len());
        let works = shown.iter().map(|bound| Open::of(&work(bound)));
        Ok(agents_trait::Reply::Works(agents_trait::PageRows {
            items: works.collect(),
            next: next.map(|(id, _)| vec![*id as u8]),
        }))
    });
    host.never::<Query<rooms_trait::Asked>>();
    let world = kept.clone();
    host.handle::<Query<files_trait::Asked>>(move |query| {
        let world = world.borrow();
        Ok(match query {
            files_trait::Query::Home { account } => files_trait::Reply::Home(Some(match account {
                21 => world.home.to_owned(),
                other => format!("/home/real{other}"),
            })),
            files_trait::Query::Stands { path } => files_trait::Reply::Stood(files_trait::Stood {
                snapshot: None,
                entry: entry(&world, path),
            }),
            files_trait::Query::Guards { path } => {
                let others = other(&world, &path).map(town_of);
                let counts = others.or(world.guard.map(str::to_owned));
                files_trait::Reply::Guards(Guards {
                    own: guard(path),
                    counts: counts.map(guard),
                })
            }
            files_trait::Query::Held { file: FILE } => {
                files_trait::Reply::Held(world.record.as_ref().map(|record| {
                    let size = record.len() as u64;
                    Held {
                        size,
                        meta: Default::default(),
                        pieces: vec![Piece {
                            blob: CHUNK,
                            len: size,
                        }],
                        sealed: false,
                    }
                }))
            }
            query => panic!("unexpected files query {query:?}"),
        })
    });
    let world = kept.clone();
    host.handle::<Query<ownership::Ownership>>(move |query| {
        let ownership::Query::Effective { program, key } = query else {
            panic!("unexpected ownership query {query:?}");
        };
        let mut agents = std::iter::once(21).chain(world.borrow().others.clone());
        let guarded = agents.find(|agent| guard(town_of(*agent)).item == key);
        let guarded = guarded.expect("the guard of a home's town");
        assert_eq!(program, files_trait::NAME);
        Ok(ownership::Reply::Policy(Some(ownership::Policy {
            id: 1,
            owner: ownership::Party::Account(match guarded {
                21 => world.borrow().guards,
                other => other,
            }),
            name: "owner".into(),
            write: world.borrow().write.clone(),
            retired: false,
            switched_to: None,
        })))
    });
    let world = kept.clone();
    host.handle::<BlobGet>(move |id| {
        assert_eq!(id, view::pictures::blob_get_id(&CHUNK));
        Ok(world.borrow().record.clone())
    });
    host.stand::<identity::Identity>().moved();
    cx.run_until_parked();
    (cx, town, kept)
}

fn standing(town: &Entity<Town>) -> Vec<(String, Point)> {
    town.read(|town| {
        let residents = town.runtime.stay.residents.iter();
        residents.map(|r| (r.name.clone(), r.feet)).collect()
    })
}

#[test]
fn every_agent_of_the_network_stands_until_its_account_is_revoked() {
    let (mut cx, town, world) = lived_in(World::default());
    let names = |town: &Entity<Town>| {
        let standing = standing(town).into_iter();
        standing.map(|(name, _)| name).collect::<Vec<_>>()
    };
    assert_eq!(names(&town), ["real21 · #21", "real42 · #42"]);
    world.borrow_mut().revoked = vec![42];
    cx.host().stand::<identity::Identity>().moved();
    cx.run_until_parked();
    assert_eq!(names(&town), ["real21 · #21"]);
    world.borrow_mut().run = vec![21, 77];
    cx.host().stand::<identity::Identity>().moved();
    cx.run_until_parked();
    assert_eq!(
        names(&town),
        ["real21 · #21", "real77 · #77"],
        "a person never stands"
    );
}

#[test]
fn a_village_whose_agents_cannot_be_read_says_so_and_keeps_the_ones_it_has() {
    let (mut cx, town, _) = lived_in(World::default());
    let status = || town.read(|town| town.status_line());
    assert!(!status().contains("could not be read"));
    let before = standing(&town);
    cx.host()
        .refuse::<Query<identity::Identity>>("unavailable", "identity is not answering");
    cx.host().stand::<identity::Identity>().moved();
    cx.run_until_parked();
    assert_eq!(status(), "The village's agents could not be read.");
    assert_eq!(standing(&town), before);
}

#[test]
fn a_record_seats_its_agent_until_its_guard_lets_others_write() {
    let (mut cx, town, world) = lived_in(World::default());
    assert_eq!(standing(&town)[0].1, WORKSHOP);
    let greeting = |town: &Entity<Town>| town.read(|town| town.greeting(21));
    assert_eq!(greeting(&town).as_deref(), Some("The bench is open."));
    for (write, taken) in [
        (ownership::Writers::Anyone, false),
        (ownership::Writers::Owner, true),
    ] {
        world.borrow_mut().write = write;
        cx.host().stand::<ownership::Ownership>().moved();
        cx.run_until_parked();
        assert_eq!(standing(&town)[0].1 == WORKSHOP, taken);
        assert_eq!(greeting(&town).is_some(), taken);
    }
    world.borrow_mut().record = None;
    cx.host().stand::<files_trait::Asked>().moved();
    cx.run_until_parked();
    assert_ne!(standing(&town)[0].1, WORKSHOP);
}

#[test]
fn a_block_that_left_every_record_as_it_was_asks_and_draws_nothing() {
    let (mut cx, _, _) = lived_in(World::default());
    let asked = |cx: &TestAppContext| {
        (
            cx.host().requests::<Query<files_trait::Asked>>().len(),
            cx.host().requests::<BlobGet>().len(),
            cx.renders(),
        )
    };
    let before = asked(&cx);
    cx.host().stand::<files_trait::Asked>().moved();
    cx.run_until_parked();
    assert_eq!(asked(&cx), before);
}

#[test]
fn a_village_where_many_wrote_a_record_stands_as_soon_as_one_where_one_did() {
    let waited = |others: &[u64]| {
        let (cx, _, _) = lived_in(World {
            run: vec![21, 42, 77],
            others: others.to_vec(),
            ..World::default()
        });
        cx.reports().len()
    };
    assert_eq!(
        waited(&[]),
        waited(&[42, 77]),
        "each record is read while the others are"
    );
}

#[test]
fn a_record_is_taken_only_from_a_real_file_its_account_guards() {
    let world = World::default;
    for (world, taken) in [
        (world(), true),
        (
            World {
                guards: 77,
                ..world()
            },
            false,
        ),
        (
            World {
                linked: Some(TOWN),
                ..world()
            },
            false,
        ),
        (
            World {
                linked: Some(HOME),
                ..world()
            },
            false,
        ),
        (
            World {
                guard: None,
                ..world()
            },
            false,
        ),
        (
            World {
                guard: Some("/home"),
                ..world()
            },
            false,
        ),
    ] {
        let (cx, town, _) = lived_in(world);
        assert_eq!(standing(&town)[0].1 == WORKSHOP, taken);
        let read = cx.host().requests::<BlobGet>().len();
        assert_eq!(read, usize::from(taken), "no bytes of a record not taken");
    }
    let foreign = World {
        record: Some(record(42)),
        ..world()
    };
    let (_, town, _) = lived_in(foreign);
    assert_ne!(standing(&town)[0].1, WORKSHOP, "it names another owner");
}

#[test]
fn a_record_is_looked_for_in_the_home_files_keeps_for_its_account_and_not_under_its_name() {
    let elsewhere = World {
        home: "/home/older21",
        ..World::default()
    };
    let (mut cx, town, world) = lived_in(elsewhere);
    assert_ne!(standing(&town)[0].1, WORKSHOP, "another account's folder");
    world.borrow_mut().home = HOME;
    cx.host().stand::<files_trait::Asked>().moved();
    cx.run_until_parked();
    assert_eq!(standing(&town)[0].1, WORKSHOP);
}

#[test]
fn a_dialogue_offers_the_dm_and_the_three_latest_places_the_walker_may_open() {
    let in_a_room = |id: &str| messaging_trait::Address::of(room(id));
    let release = messaging_trait::Address::in_thread(room("release"), Some(14));
    let page = messaging_trait::Resource::new("acme/pages", "page", "3");
    let bound = vec![
        (1, in_a_room("workshop")),
        (2, release),
        (3, in_a_room("general")),
        (4, in_a_room("dm-17-21")),
        (6, in_a_room("dm-21-98")),
        (7, messaging_trait::Address::of(page)),
    ];
    let (mut cx, town, _) = lived_in(World {
        bound,
        page: 2,
        ..World::default()
    });
    let asked = |cx: &TestAppContext| cx.host().requests::<Query<agents_trait::Asked>>().len();
    assert_eq!(asked(&cx), 0, "nobody is near");
    residents_at(&mut cx, &town, &[(21, 960, 700)]);
    assert_eq!(asked(&cx), 3, "pages of two until three places are found");
    let offered: Vec<_> = town.read(|town| {
        let actions = town.actions(&town.runtime.stay.residents[0]).into_iter();
        actions.map(|(label, _)| label).collect()
    });
    assert_eq!(
        offered,
        [
            "Talk",
            "Conversation 6 · dm-21-98",
            "Conversation 3 · general",
            "Conversation 2 · release/14"
        ]
    );
}
