//! Programs that say of their own things what the sidebar asks any program by name: what a link belongs
//! to, what they list, what a link reads as, what they find and what stands in them. Each is known by
//! its schema alone, and what one was not told to say it says nothing of.
use std::cell::RefCell;
use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::found::{Found, LinksFound};
use store::glance::{Glance, Glances, LinkGlances};
use store::labels::{Labels, LinkPreviews};
use store::things::{LinkThings, LinksListed, Listed, Thing, Things};
use store::{PageResponse, PageRows};
use view::methods::{BlobSection, Call, NamedQuery, Sectioned};
use view::testing::FakeHost;
use view::wire::manifest::MANIFEST_SECTION;

use super::glances::{Does, Quiet};
use super::*;

/// Its first variants are the whole query of a program asked less, so each reads here.
#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Asks {
    LinkPreviews(LinkPreviews),
    LinkThings(LinkThings),
    LinksFound(LinksFound),
    LinkGlances(LinkGlances),
    LinksListed(LinksListed),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Answers {
    LinkPreviews(Labels),
    LinkThings(Things),
    LinksFound(Found),
    LinkGlances(Glances),
    LinksListed(Listed),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum AsksOfNoList {
    LinkPreviews(LinkPreviews),
    LinkThings(LinkThings),
    LinksFound(LinksFound),
    LinkGlances(LinkGlances),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum AnswersOfNoList {
    LinkPreviews(Labels),
    LinkThings(Things),
    LinksFound(Found),
    LinkGlances(Glances),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum AsksOfLabels {
    LinkPreviews(LinkPreviews),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum AnswersOfLabels {
    LinkPreviews(Labels),
}

struct Says;

/// A program that says the same of its things and keeps no list of them.
struct SaysNoList;

/// A program that labels its links and says nothing else of them.
struct Labelling;

impl program::Program for Says {
    const NAME: &'static str = "says";
    type Op = Does;
    type Query = Asks;
    type Reply = Answers;
    const TABLES: &'static [program::schema::Table] = &[];

    fn query(_: &program::QueryCtx, _: Asks) -> Result<Answers, program::Error> {
        Err(program::Error::new(
            "unsupported",
            "only its schema is read",
        ))
    }
}

impl program::Program for SaysNoList {
    const NAME: &'static str = "says-no-list";
    type Op = Does;
    type Query = AsksOfNoList;
    type Reply = AnswersOfNoList;
    const TABLES: &'static [program::schema::Table] = &[];

    fn query(_: &program::QueryCtx, _: AsksOfNoList) -> Result<AnswersOfNoList, program::Error> {
        Err(program::Error::new(
            "unsupported",
            "only its schema is read",
        ))
    }
}

impl program::Program for Labelling {
    const NAME: &'static str = "labelling";
    type Op = Does;
    type Query = AsksOfLabels;
    type Reply = AnswersOfLabels;
    const TABLES: &'static [program::schema::Table] = &[];

    fn query(_: &program::QueryCtx, _: AsksOfLabels) -> Result<AnswersOfLabels, program::Error> {
        Err(program::Error::new(
            "unsupported",
            "only its schema is read",
        ))
    }
}

type Told<T> = BTreeMap<(String, String), T>;

#[derive(Default)]
pub(super) struct Held {
    things: Told<Thing>,
    local_titles: std::collections::BTreeSet<(String, String)>,
    lists: BTreeMap<String, Vec<Thing>>,
    labels: Told<String>,
    glances: BTreeMap<String, Glance>,
    manifest: Option<Vec<u8>>,
    pub(super) refuses_to_list: Option<String>,
    refuses_things: bool,
}

#[derive(Clone)]
pub(super) struct Network {
    host: FakeHost,
    pub(super) held: Rc<RefCell<Held>>,
}

const SAYS: [u8; 32] = [0xc1; 32];
const LABELS: [u8; 32] = [0xc2; 32];

pub(super) fn thing(path: &str, title: &str) -> Thing {
    Thing::named(path.split('/').map(str::to_owned).collect(), title)
}

pub(super) fn rooms(named: &[&str]) -> Vec<Thing> {
    let rooms = named.iter().map(|room| thing(room, &format!("#{room}")));
    rooms.collect()
}

impl Network {
    pub(super) fn question(&self, program: &str, path: &str, clear: &str) -> Thing {
        let key = (program.to_owned(), path.to_owned());
        self.held.borrow_mut().local_titles.insert(key);
        thing(path, clear)
    }

    /// It runs `says`, which are asked everything above, and `labels`, which are asked labels alone.
    pub(super) fn of(
        cx: &TestAppContext,
        says: &[&'static str],
        labels: &[&'static str],
    ) -> Network {
        let entry = |program: &&'static str, code| programs_role::Entry {
            program: (*program).to_owned(),
            code: BlobId::Sha256(code),
            params: Vec::new(),
        };
        let says = says.iter().map(|program| entry(program, SAYS));
        let labels = labels.iter().map(|program| entry(program, LABELS));
        let running: Vec<programs_role::Entry> = says.chain(labels).collect();
        cx.host().handle::<Asked<Programs>>(move |query| {
            Ok(match query {
                programs_role::Query::Roster => programs_role::Reply::Roster {
                    height: 1,
                    programs: running.clone(),
                    views: Vec::new(),
                },
                programs_role::Query::Renames(_) => programs_role::Reply::Renames(Vec::new()),
                programs_role::Query::Program(program) => programs_role::Reply::Program {
                    height: 1,
                    entry: running.iter().find(|one| one.program == program).cloned(),
                },
                programs_role::Query::Names { names, .. } => programs_role::mock::held(names, None),
                other => panic!("unexpected query: {other:?}"),
            })
        });
        cx.host().handle::<BlobManifest>(|_| Ok(None));
        let network = Network::answering(cx, vec![SAYS], Vec::new());
        cx.host().answer_held::<Asked<Programs>>();
        network
    }

    /// The programs that run the code of one of `says` are asked everything above, and those that run
    /// one of `keep_no_list` everything but a list.
    pub(super) fn answering(
        cx: &TestAppContext,
        says: Vec<[u8; 32]>,
        keep_no_list: Vec<[u8; 32]>,
    ) -> Network {
        let network = Network {
            host: cx.host(),
            held: Rc::default(),
        };
        let held = network.held.clone();
        cx.host().handle::<BlobSection>(move |ask| {
            if ask.name == MANIFEST_SECTION {
                let section = held.borrow().manifest.clone();
                return Ok(Some(Sectioned { section }));
            }
            let runs = |code: &[u8; 32]| ask.id.contains(&abi::hex(code));
            let interface = if says.iter().any(runs) {
                program::schema::interface::<Says>()
            } else if keep_no_list.iter().any(runs) {
                program::schema::interface::<SaysNoList>()
            } else if runs(&LABELS) {
                program::schema::interface::<Labelling>()
            } else {
                program::schema::interface::<Quiet>()
            };
            Ok(Some(Sectioned {
                section: Some(abi::encode(&interface)),
            }))
        });
        let held = network.held.clone();
        cx.host()
            .handle::<NamedQuery>(move |call: Call| held.borrow().answer(&call));
        network
    }

    /// `program` says of each of `things`, by its own path, that it is that thing, and nothing of any
    /// other.
    pub(super) fn says(&self, program: &str, things: Vec<Thing>) {
        let mut held = self.held.borrow_mut();
        held.things.retain(|(of, _), _| of != program);
        let by_path = things
            .into_iter()
            .map(|thing| ((program.to_owned(), thing.path.join("/")), thing));
        held.things.extend(by_path);
        drop(held);
        self.host.landed();
    }

    /// `program` says that the link at `item` belongs to `thing`.
    pub(super) fn belongs(&self, program: &str, item: &str, thing: Thing) {
        let id = (program.to_owned(), item.to_owned());
        self.held.borrow_mut().things.insert(id, thing);
        self.host.landed();
    }

    pub(super) fn lists(&self, program: &str, things: Vec<Thing>) {
        let mut held = self.held.borrow_mut();
        held.lists.insert(program.to_owned(), things);
        held.refuses_to_list = None;
        drop(held);
        self.host.landed();
    }

    pub(super) fn refuses_to_list(&self, why: &str) {
        self.held.borrow_mut().refuses_to_list = Some(why.to_owned());
        self.host.landed();
    }

    pub(super) fn refuses_things(&self) {
        self.held.borrow_mut().refuses_things = true;
        self.host.landed();
    }

    pub(super) fn labels(&self, program: &str, labels: &[(&str, &str)]) {
        let labels = labels.iter().map(|(item, label)| {
            let id = (program.to_owned(), (*item).to_owned());
            (id, (*label).to_owned())
        });
        self.held.borrow_mut().labels.extend(labels);
        self.host.landed();
    }

    /// The view of each program is called `name` and offers `screens`, each a route and its name.
    pub(super) fn views(&self, name: &str, screens: &[(&str, &str)]) {
        let manifest = view::testing::manifest_naming(name, screens);
        self.held.borrow_mut().manifest = Some(manifest);
        self.host.landed();
    }

    pub(super) fn glances(&self, said: Vec<(&'static str, Glance)>) {
        let said = said
            .into_iter()
            .map(|(program, glance)| (program.to_owned(), glance));
        self.held.borrow_mut().glances.extend(said);
        self.host.landed();
    }
}

impl Held {
    fn answer(&self, call: &Call) -> Result<Vec<u8>, view::prelude::Error> {
        let id = |path: &[String]| (call.target.clone(), path.join("/"));
        use sealed_questions_trait::{Op, Query, Reply};
        if let Some(Query::LocalTitles { paths, page }) =
            program::implements::Called::opened::<Op, Query>(&call.body)
        {
            let start = page
                .after
                .map_or(0, |after| usize::from_le_bytes(after.try_into().unwrap()));
            let end = (start + 1).min(paths.len());
            let items = paths[start..end]
                .iter()
                .map(|path| self.local_titles.contains(&id(path)))
                .collect();
            let next = (end < paths.len()).then(|| end.to_le_bytes().to_vec());
            return Ok(abi::encode(&Reply::LocalTitles(PageRows { items, next })));
        }
        let asked = abi::decode::<Asks>(&call.body).expect("a question of a program that says");
        let answer = match asked {
            Asks::LinkPreviews(asked) => Answers::LinkPreviews(PageResponse {
                height: 1,
                items: said(asked.paths, |path| self.labels.get(&id(path)).cloned()),
                next: None,
            }),
            Asks::LinkThings(_) if self.refuses_things => {
                return Err(view::prelude::Error::new(
                    "unavailable",
                    "its index is behind",
                ));
            }
            Asks::LinkThings(asked) => Answers::LinkThings(PageRows {
                items: said(asked.paths, |path| self.things.get(&id(path)).map(Open::of)),
                next: None,
            }),
            Asks::LinksListed(asked) => {
                if let Some(why) = &self.refuses_to_list {
                    return Err(view::prelude::Error::new("unavailable", why));
                }
                let all = self.lists.get(&call.target).map_or(&[][..], Vec::as_slice);
                let from = asked.page.after.map_or(0, |after| usize::from(after[0]));
                let limit = asked.page.limit.unwrap_or(u64::MAX) as usize;
                let to = all.len().min(from.saturating_add(limit));
                Answers::LinksListed(PageRows {
                    items: all[from..to].iter().map(Open::of).collect(),
                    next: (to < all.len()).then(|| vec![to as u8]),
                })
            }
            Asks::LinksFound(_) => Answers::LinksFound(PageResponse {
                height: 1,
                items: Vec::new(),
                next: None,
            }),
            Asks::LinkGlances(asked) => Answers::LinkGlances(PageResponse {
                height: 1,
                items: said(asked.paths, |path| {
                    let glance = self.glances.get(&call.target);
                    glance.filter(|_| path.is_empty()).map(Open::of)
                }),
                next: None,
            }),
        };
        Ok(abi::encode(&answer))
    }
}

fn said<T>(
    paths: Vec<Vec<String>>,
    of: impl Fn(&[String]) -> Option<T>,
) -> Vec<(Vec<String>, Option<T>)> {
    let said = paths.into_iter().map(|path| {
        let answer = of(&path);
        (path, answer)
    });
    said.collect()
}

fn asks_of(cx: &TestAppContext, program: &str) -> Vec<Asks> {
    let calls = cx.host().requests::<NamedQuery>().into_iter();
    let to_it = calls.filter(|call| call.target == program);
    to_it
        .filter_map(|call| abi::decode(&call.body).ok())
        .collect()
}

/// The items `program` was asked the things of, each time it was.
pub(super) fn things_asked(cx: &TestAppContext, program: &str) -> Vec<Vec<String>> {
    let asks = asks_of(cx, program).into_iter();
    asks.filter_map(|asked| match asked {
        Asks::LinkThings(asked) => Some(asked.paths.iter().map(|path| path.join("/")).collect()),
        _ => None,
    })
    .collect()
}

/// How many of its list `program` was asked for, each time it was.
pub(super) fn lists_asked(cx: &TestAppContext, program: &str) -> Vec<u64> {
    let asks = asks_of(cx, program).into_iter();
    asks.filter_map(|asked| match asked {
        Asks::LinksListed(asked) => asked.page.limit,
        _ => None,
    })
    .collect()
}
