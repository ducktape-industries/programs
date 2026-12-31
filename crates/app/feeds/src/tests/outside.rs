//! Things outside, linked from the boards of another program: what makes one, what is read and said of it, and
//! what ends it.
use ::program::within::Sealed;
use outside_trait::{
    Address, Op as Told, Page as Shown, Part, Query as Asks, Reply as Answers, Tail,
};
use resource_trait::{Access, Label, Level, Posting, Principal, Resources, To, What};
use store::found::LinksFound;
use store::labels::LinkPreviews;
use store::standings::{LinkStandings, Stage};

use super::*;
use crate::outside::kept;

const ISSUE: &str = "https://github.com/acme/shop/issues/7";
const ISSUE_AT: &str = "https://api.github.com/repos/acme/shop/issues/7";
const FILE: &str = "https://www.figma.com/design/AbC/Landing-page";

const STAND: Item<Vec<String>> = Item::new("stand");

/// What happens at a board, each of whose notes may link something.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(super) enum Happens {
    Opens(String),
    Goes(String),
    Links {
        board: String,
        note: u64,
        by: u64,
        links: Vec<String>,
    },
    Shows {
        address: String,
        title: String,
        by: u64,
    },
}

/// A program whose boards everyone reads for as long as they stand.
pub(super) struct Boards;

impl Program for Boards {
    const NAME: &'static str = BOARDS;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Boards: resource_trait));
    type Op = Happens;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, happens: Happens) -> Result<(), Error> {
        let mut stand = STAND.get(ctx)?.unwrap_or_default();
        match happens {
            Happens::Opens(board) => stand.push(board),
            Happens::Goes(board) => stand.retain(|one| *one != board),
            Happens::Links {
                board,
                note,
                by,
                links,
            } => {
                let note = Part::new("message", &note.to_string());
                let at = Address::at(
                    resource_trait::Resource::new(BOARDS, "board", &board),
                    vec![note],
                );
                outside_trait::tell(ctx, at, by, links);
            }
            Happens::Shows { address, title, by } => {
                let page = Shown {
                    title,
                    about: None,
                    picture: None,
                };
                outside_trait::show(ctx, address, page, by);
            }
        }
        STAND.put(ctx, &stand);
        Ok(())
    }

    fn reply(
        _: &ExecCtx,
        _: &::program::MessageId,
        said: &::program::Outcome,
    ) -> Result<(), Error> {
        match said {
            ::program::Outcome::Applied { .. } => Ok(()),
            ::program::Outcome::Rejected(refusal) => Err(refusal.clone()),
        }
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Resources for Boards {
    fn access(ctx: &QueryCtx, _: &str, id: &str) -> Result<Option<Access>, Error> {
        let stand = STAND.get(ctx)?.unwrap_or_default();
        Ok(stand.contains(&id.to_owned()).then_some(Access::OPEN))
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<resource_trait::Described>, Error> {
        let What::Object { kind, id, part } = what else {
            return Ok(None);
        };
        let stands = <Self as Resources>::access(ctx, &kind, &id)?.is_some();
        let is_there = stands && part.is_empty();
        Ok(is_there.then(|| resource_trait::Described {
            at: Address::of(resource_trait::Resource::new(BOARDS, &kind, &id)),
            seq: None,
            label: Some(Label {
                title: format!("Board {id}"),
                path: vec![id],
            }),
        }))
    }
}

fn account(world: &World, key: &[u8]) -> u64 {
    let of_key = identity::Query::OfKey { key: key.to_vec() };
    let reply: identity::Reply = world.chain.query(identity::PROGRAM, &of_key).unwrap();
    match reply {
        identity::Reply::Number(Some(account)) => account,
        other => panic!("OfKey answers an account: {other:?}"),
    }
}

impl World {
    fn happens(&self, happens: &Happens) {
        self.chain.submit(signed(MINA), BOARDS, happens).unwrap();
        self.settles();
    }

    fn with_boards(boards: &[&str]) -> World {
        let world = world();
        for board in boards {
            world.happens(&Happens::Opens((*board).to_owned()));
        }
        world
    }

    fn note(&self, (board, note): (&str, u64), key: &[u8], links: &[&str]) {
        self.happens(&Happens::Links {
            board: board.to_owned(),
            note,
            by: account(self, key),
            links: links.iter().map(|link| (*link).to_owned()).collect(),
        });
    }

    fn thing(&self, address: &str) -> Option<Thing> {
        let asked = Query::Thing {
            address: address.to_owned(),
        };
        match self.ask(&asked) {
            Reply::Thing(thing) => thing.map(|thing| thing.read().unwrap()),
            other => panic!("Thing answers a thing: {other:?}"),
        }
    }

    fn state(&self, address: &str) -> (String, bool) {
        let stands = self.thing(address).unwrap().stands.unwrap();
        (stands.state, stands.over)
    }

    /// Where a thing is linked: the board, and the note.
    fn linked(&self, address: &str) -> Vec<(String, String)> {
        let asked = Query::Linked {
            address: address.to_owned(),
            page: first_page(),
        };
        let Reply::Linked(page) = self.ask(&asked) else {
            panic!("Linked answers places");
        };
        let places = page.items.into_iter().map(|place| place.read().unwrap());
        places.map(|place| (place.title, place.at)).collect()
    }

    fn end_of(&self, path: &str) -> Option<WaitEnd> {
        let asked = LinkEnds {
            paths: vec![path.split('/').map(str::to_owned).collect()],
            page: first_page(),
        };
        let Reply::LinkEnds(mut ends) = self.ask(&Query::LinkEnds(asked)) else {
            panic!("LinkEnds answers ends");
        };
        ends.items.remove(0).1.map(|end| end.read().unwrap())
    }

    fn called(&self, path: &str) -> Option<String> {
        let asked = LinkPreviews {
            paths: vec![path.split('/').map(str::to_owned).collect()],
            page: first_page(),
        };
        let Reply::LinkPreviews(mut labels) = self.ask(&Query::LinkPreviews(asked)) else {
            panic!("LinkPreviews answers labels");
        };
        labels.items.remove(0).1
    }

    fn found(&self, text: &str) -> Vec<String> {
        let asked = LinksFound {
            text: text.to_owned(),
            page: first_page(),
        };
        let Reply::LinksFound(found) = self.ask(&Query::LinksFound(asked)) else {
            panic!("LinksFound answers links");
        };
        let found = found.items.into_iter().map(|link| link.read().unwrap());
        found
            .map(|link| format!("{} at {}", link.name, link.beside))
            .collect()
    }

    fn told(&self, key: &[u8], op: &Told) -> Result<Vec<u8>, Error> {
        let sealed = Sealed::of::<Told>(op);
        self.chain.submit(signed(key), PROGRAM, &sealed)
    }

    fn answers(&self, query: &Asks) -> Answers {
        self.chain
            .query(PROGRAM, &Sealed::of::<Told>(query))
            .unwrap()
    }

    fn card(&self, address: &str) -> outside_trait::Thing {
        let asked = Asks::Things {
            addresses: vec![address.to_owned()],
        };
        let Answers::Things(mut things) = self.answers(&asked) else {
            panic!("Things answers things");
        };
        things.remove(0).unwrap().read().unwrap()
    }

    fn talk(&self, query: &resource_trait::Query) -> resource_trait::Reply {
        let sealed = Sealed::of::<resource_trait::Op>(query);
        self.chain.query(PROGRAM, &sealed).unwrap()
    }
}

fn issue(state: &str) -> Oldest {
    let issue = format!(
        r#"{{"number": 7, "title": "The till prints twice", "state": "{state}",
            "html_url": "https://github.com/acme/shop/issues/7", "user": {{"login": "noor"}},
            "body": "Since Monday.", "created_at": "2026-12-28T09:00:00Z"}}"#
    );
    answer(200, &[], issue)
}

fn is_called(address: &str, title: &str, stands: Option<(&str, bool)>) -> Op {
    Op::Call {
        address: address.to_owned(),
        title: title.to_owned(),
        stands: stands.map(|(state, over)| crate::Called {
            state: state.to_owned(),
            over,
            due: None,
        }),
    }
}

const ISSUE_PATH: &str = "https:/github.com/acme/shop/issues/7";
const ISSUE_HEARD: &str = "/https%3A/github.com/acme/shop/issues/7";

#[test]
fn an_issue_linked_twice_is_one_thing_that_is_read_until_it_is_closed() {
    let world = World::with_boards(&["till", "week"]);
    world.hears(ISSUE_HEARD);
    assert_eq!(world.end_of(ISSUE_PATH), Some(WaitEnd::Comes));
    world.note(("till", 1), MINA, &[ISSUE]);
    let as_a_pull = "https://www.github.com/Acme/Shop/pull/7#issuecomment-3";
    world.note(("week", 4), OTHER, &[as_a_pull]);
    let asked: Vec<String> = world.asked().into_iter().map(|one| one.target).collect();
    assert_eq!(asked, [ISSUE_AT]);
    assert_eq!(world.thing(ISSUE).unwrap().title, "acme/shop 7");

    world.web(issue("open"));
    let thing = world.thing(as_a_pull).unwrap();
    assert_eq!(thing.title, "The till prints twice");
    assert_eq!(
        (thing.site.as_str(), thing.opens.as_str()),
        ("GitHub", as_a_pull)
    );
    assert_eq!(thing.by, account(&world, MINA));
    assert_eq!(world.state(ISSUE), ("open".to_owned(), false));
    let linked = world.linked(ISSUE);
    let titles: Vec<&str> = linked.iter().map(|(title, _)| title.as_str()).collect();
    assert_eq!(titles, ["Board till", "Board week"]);
    let notes: Vec<&str> = linked.iter().map(|(_, at)| at.as_str()).collect();
    let note = |board: &str, n: u64| {
        let board = Address::of(resource_trait::Resource::new(BOARDS, "board", board));
        let path = messaging_trait::link::path(&board, Some(n));
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        ducklink::path(BOARDS, &path).unwrap()
    };
    assert_eq!(notes, [note("till", 1), note("week", 4)]);
    assert_eq!(world.heard(), []);
    assert_eq!(world.under("https:"), Vec::<String>::new());

    world.minutes_later(240);
    world.web(issue("closed"));
    let closed = "The till prints twice: closed, was open".to_owned();
    assert_eq!(world.heard(), [(MOVED.to_owned(), closed)]);
    let came = WaitEnd::Came {
        text: "The till prints twice".to_owned(),
    };
    assert_eq!(world.end_of(ISSUE_PATH), Some(came));
    world.minutes_later(600);
    assert_eq!(world.asked(), []);
    assert_eq!(world.behind(), Vec::<String>::new());

    world.note(("week", 5), OTHER, &[ISSUE]);
    assert_eq!(
        world.asked().len(),
        1,
        "whoever links it anew has it read anew"
    );
    world.web(issue("open"));
    assert_eq!(world.state(ISSUE), ("open".to_owned(), false));
}

#[test]
fn a_thing_goes_with_the_last_spot_that_links_it() {
    let world = World::with_boards(&["till"]);
    world.hears(ISSUE_HEARD);
    world.note(("till", 1), MINA, &[ISSUE, FILE]);
    world.note(("till", 2), MINA, &[ISSUE]);
    world.note(("till", 1), MINA, &[FILE]);
    assert!(world.thing(ISSUE).is_some());
    world.note(("till", 2), MINA, &[]);
    assert_eq!(world.thing(ISSUE), None);
    assert_eq!(world.taken_back(), 1);
    let (kind, _) = world.last_heard();
    assert_eq!(kind, ENDED);
    assert_eq!(world.linked(ISSUE), []);
    assert_eq!(world.called(ISSUE_PATH).as_deref(), Some("acme/shop 7"));
    let rows = world.rows();
    assert_eq!(state::FEEDS.all(&rows).unwrap(), []);
    assert_eq!(kept::THINGS.all(&rows).unwrap().len(), 1);
    assert_eq!(kept::TALKS.all(&rows).unwrap().len(), 1);
    assert_eq!(kept::LINKERS.all(&rows).unwrap().len(), 1);
}

#[test]
fn a_service_is_asked_no_more_once_no_place_stands() {
    let world = World::with_boards(&["till", "week"]);
    world.hears(ISSUE_HEARD);
    world.note(("till", 1), MINA, &[ISSUE]);
    world.note(("week", 1), MINA, &[ISSUE]);
    world.web(issue("open"));
    world.happens(&Happens::Goes("till".to_owned()));
    world.minutes_later(240);
    world.web(issue("open"));
    assert_eq!(world.linked(ISSUE).len(), 1);
    assert!(!world.card(ISSUE).is_left);

    world.happens(&Happens::Goes("week".to_owned()));
    world.minutes_later(240);
    assert_eq!(world.asked(), []);
    assert!(world.card(ISSUE).is_left, "its row stands and nobody looks");
    let (kind, _) = world.last_heard();
    assert_eq!(kind, ENDED);
    world.minutes_later(600);
    assert_eq!(world.asked(), []);
    world.happens(&Happens::Opens("week".to_owned()));
    world.submit(MINA, &again(ISSUE)).unwrap();
    world.settles();
    assert_eq!(world.asked().len(), 1);
    assert!(!world.card(ISSUE).is_left);
}

fn again(address: &str) -> Op {
    Op::LookAgain {
        address: address.to_owned(),
    }
}

#[test]
fn many_places_are_asked_a_few_a_run_whether_they_stand() {
    let world = World::with_boards(&["z"]);
    for board in 0..45 {
        world.note((&format!("gone-{board}"), 1), MINA, &[ISSUE]);
    }
    world.note(("z", 1), MINA, &[ISSUE]);
    world.settles();
    assert_eq!(world.asked().len(), 1);
    assert_eq!(kept::PLACES_ASKED.all(&world.rows()).unwrap(), []);
}

#[test]
fn what_a_service_shows_to_nobody_ends_the_wait_and_whoever_links_it_says_how_it_stands() {
    let world = World::with_boards(&["till"]);
    world.hears(ISSUE_HEARD);
    world.note(("till", 1), MINA, &[ISSUE]);
    world.web(answer(404, &[], "{}"));
    let (kind, said) = world.last_heard();
    assert_eq!(kind, ENDED);
    assert!(
        said.starts_with("acme/shop 7: GitHub has no such thing"),
        "{said}"
    );
    assert_eq!(world.end_of(ISSUE_PATH), None);
    world.minutes_later(600);
    assert_eq!(world.asked(), []);

    let open = is_called(ISSUE, "The till prints twice", Some(("open", false)));
    let refused = world.submit(OTHER, &open).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    world.submit(MINA, &open).unwrap();
    world.settles();
    world.web(answer(404, &[], "{}"));
    assert_eq!(world.end_of(ISSUE_PATH), Some(WaitEnd::Comes));
    assert_eq!(
        world.heard().len(),
        1,
        "a wait at what somebody called open goes on"
    );
    let done = is_called(ISSUE, "The till prints twice", Some(("done", true)));
    world.submit(OWNER, &done).unwrap();
    world.settles();
    let (kind, said) = world.last_heard();
    assert_eq!(
        (kind.as_str(), said.as_str()),
        (MOVED, "The till prints twice: done, was open")
    );
    assert_eq!(
        world.thing(ISSUE).unwrap().called.unwrap().by,
        Some(account(&world, OWNER))
    );
}

#[test]
fn nobody_says_how_a_thing_stands_whose_service_does() {
    let world = World::with_boards(&["till"]);
    world.note(("till", 1), MINA, &[ISSUE]);
    world.web(issue("open"));
    let done = is_called(ISSUE, "Done", Some(("done", true)));
    let refused = world.submit(MINA, &done).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    let refused = world.submit(MINA, &again(FILE)).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
    world.note(("till", 2), MINA, &[FILE]);
    let refused = world.submit(MINA, &again(FILE)).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
}

#[test]
fn a_host_is_asked_for_things_thirty_times_an_hour() {
    let world = World::with_boards(&["till"]);
    let issues = |from: u64| -> Vec<String> {
        let numbers = from..from + 20;
        numbers
            .map(|n| format!("https://github.com/acme/shop/issues/{n}"))
            .collect()
    };
    for (note, from) in [(1, 100), (2, 200)] {
        let issues = issues(from);
        let issues: Vec<&str> = issues.iter().map(String::as_str).collect();
        world.note(("till", note), MINA, &issues);
    }
    assert_eq!(world.asked().len(), 30);
    for _ in 0..30 {
        world.web(issue("closed"));
    }
    for _ in 0..40 {
        world.submit(MINA, &again(&issues(200)[19])).unwrap();
        world.settles();
    }
    let later = issues(300);
    let later: Vec<&str> = later.iter().map(String::as_str).collect();
    world.note(("till", 3), MINA, &later);
    world.minutes_later(59);
    assert_eq!(world.asked(), []);
    world.minutes_later(1);
    assert_eq!(
        world.asked().len(),
        30,
        "asked for again and again, one that was put off keeps its turn and takes nobody's"
    );
}

#[test]
fn a_service_that_counts_is_asked_again_once_it_counts_anew() {
    let world = World::with_boards(&["till"]);
    world.note(("till", 1), MINA, &[ISSUE]);
    let resets = START / 1_000 + 300 * 60;
    let resets = resets.to_string();
    let counts = [
        ("x-ratelimit-remaining", "0"),
        ("x-ratelimit-reset", resets.as_str()),
    ];
    world.web(answer(403, &counts, "{}"));
    world.minutes_later(299);
    assert_eq!(world.asked(), []);
    assert_eq!(world.end_of(ISSUE_PATH), Some(WaitEnd::Comes));
    world.minutes_later(1);
    assert_eq!(world.asked().len(), 1);
}

fn shows(address: &str, title: &str) -> Told {
    let page = Shown {
        title: title.to_owned(),
        about: Some("Bread and cakes, every morning".to_owned()),
        picture: None,
    };
    Told::Shows {
        address: address.to_owned(),
        page: abi::open::Open::from(page),
        by: None,
    }
}

#[test]
fn a_thing_is_called_by_its_address_before_its_page() {
    let world = World::with_boards(&["till"]);
    let site = "https://example.org/bakery?utm_source=letter";
    world.note(("till", 1), MINA, &[FILE, site]);
    let card = |address: &str| world.card(address);
    assert_eq!(card(FILE).title, "Landing page");
    assert_eq!(card(site).title, "example.org/bakery?utm_source=letter");
    assert!(card(site).wants_page);
    let refused = world.told(OTHER, &shows(site, "Bakery")).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    world.told(MINA, &shows(site, " The\n Bakery ")).unwrap();
    world.told(MINA, &shows(FILE, "Figma")).unwrap();
    let of_the_file = card(FILE);
    assert_eq!(of_the_file.title, "Landing page");
    assert!(!of_the_file.wants_page);
    assert_eq!(of_the_file.about, None, "the page is the login's");
    let itself = shows(FILE, "Landing Page \u{2013} Figma");
    world.told(MINA, &itself).unwrap();
    assert!(card(FILE).about.is_some());
    assert_eq!(
        (card(FILE).site.as_str(), card(site).site.as_str()),
        ("Figma", "example.org")
    );
    assert_eq!(card(site).title, "The Bakery");
    assert_eq!(
        card(site).about.as_deref(),
        Some("Bread and cakes, every morning")
    );
    assert!(!card(site).wants_page);
    assert_eq!(world.found("bak"), ["The Bakery at example.org"]);
    assert_eq!(world.found("figma"), ["Landing page at Figma"]);
    world.submit(MINA, &is_called(site, "Bread", None)).unwrap();
    assert_eq!(world.found("bak"), Vec::<String>::new());
    assert_eq!(world.found("bread"), ["Bread at example.org"]);
    assert_eq!(world.end_of("https:/example.org/bakery"), None);
}

#[test]
fn a_program_shows_a_page_for_an_account_whose_link_it_told_of() {
    let world = World::with_boards(&["till"]);
    let site = "https://example.org/bakery";
    world.note(("till", 1), MINA, &[site]);
    let shown = |by: &[u8]| Happens::Shows {
        address: site.to_owned(),
        title: "The Bakery".to_owned(),
        by: account(&world, by),
    };
    let by_another = world.chain.submit(signed(MINA), BOARDS, &shown(OTHER));
    assert_eq!(by_another.unwrap_err().code, code::UNAUTHORIZED);
    world.happens(&shown(MINA));
    assert_eq!(world.thing(site).unwrap().title, "The Bakery");
    let as_a_program = Told::Shows {
        address: site.to_owned(),
        page: abi::open::Open::from(Shown {
            title: "Another".to_owned(),
            about: None,
            picture: None,
        }),
        by: Some(account(&world, MINA)),
    };
    assert!(world.told(OTHER, &as_a_program).is_err());
}

#[test]
fn a_link_of_a_thing_links_it_as_its_address_does() {
    let world = World::with_boards(&["till"]);
    let link = format!("@{PROGRAM}/https%3A/figma.com/design/AbC");
    world.note(("till", 1), MINA, &[&link]);
    assert_eq!(
        world.thing(FILE).unwrap().opens,
        "https://figma.com/design/AbC"
    );
    world.note(("till", 2), MINA, &[FILE]);
    world.note(("till", 3), MINA, &[&link]);
    assert_eq!(world.thing(&link).unwrap().opens, FILE);
    let unnamed = "https://figma.com/file/AbC?node-id=9-9";
    world.note(("till", 5), MINA, &[unnamed]);
    let file = world.thing(FILE).unwrap();
    assert_eq!(
        (file.title.as_str(), file.opens.as_str()),
        ("Landing page", unnamed)
    );
    let elsewhere = "@acme/other/https%3A/figma.com/design/XyZ";
    world.note(
        ("till", 4),
        MINA,
        &[elsewhere, "http://example.org/a", "till"],
    );
    assert_eq!(kept::THINGS.all(&world.rows()).unwrap().len(), 1);
}

#[test]
fn a_spot_brings_twenty_things_at_the_most() {
    let world = World::with_boards(&["till"]);
    let pages: Vec<String> = (0..25)
        .map(|n| format!("https://example.org/{n}"))
        .collect();
    let pages: Vec<&str> = pages.iter().map(String::as_str).collect();
    world.note(("till", 1), MINA, &pages);
    assert_eq!(kept::THINGS.all(&world.rows()).unwrap().len(), 20);
    world.note(("till", 1), MINA, &pages[24..]);
    let left = kept::THINGS.all(&world.rows()).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].0, "https:/example.org/24");
}

#[test]
fn an_address_too_long_for_a_link_has_a_hash_that_leads_back_while_it_is_linked() {
    let world = World::with_boards(&["till"]);
    let long = format!("https://example.org/{}", "a".repeat(300));
    let asked = Asks::Tails {
        addresses: vec![long.clone(), "http://example.org".to_owned()],
    };
    let Answers::Tails(tails) = world.answers(&asked) else {
        panic!("Tails answers tails");
    };
    let [Tail::Is { tail, is_a_hash }, Tail::Not { .. }] = tails.as_slice() else {
        panic!("only an https address has a link: {tails:?}");
    };
    assert!(is_a_hash);
    let path = tail.join("/");
    assert_eq!(world.called(&path), None);
    let link = ducklink::path(
        PROGRAM,
        &tail.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    let link = link.unwrap();
    world.note(("till", 1), MINA, &[&link]);
    assert_eq!(world.thing(&link), None, "nobody knows what it stands for");
    world.note(("till", 1), MINA, &[&long]);
    assert_eq!(world.thing(&link).unwrap().opens, long);
}

#[test]
fn people_talk_at_a_thing_while_something_links_it() {
    let world = World::with_boards(&["till"]);
    world.note(("till", 1), MINA, &[FILE]);
    let talk = world.thing(FILE).unwrap().talk;
    let mina = account(&world, MINA);
    let access = resource_trait::Query::Access {
        kind: crate::WEB.to_owned(),
        id: talk.clone(),
    };
    let admits = resource_trait::Query::Admits {
        kind: crate::WEB.to_owned(),
        id: talk,
        to: To::Post,
        who: vec![Principal::Account(mina)],
    };
    let resource_trait::Reply::Access(Some(said)) = world.talk(&access) else {
        panic!("everyone reads what is said at a thing");
    };
    assert_eq!((said.posting, said.threads), (Posting::Asked, false));
    let hearing = said.hearing.unwrap();
    assert_eq!((hearing.owner, hearing.level), (Some(mina), Level::All));
    let admitted = resource_trait::Reply::Admits(vec![Principal::Account(mina)]);
    assert_eq!(world.talk(&admits), admitted);
    world.note(("till", 1), MINA, &[]);
    assert_eq!(world.talk(&access), resource_trait::Reply::Access(None));
    assert_eq!(
        world.talk(&admits),
        resource_trait::Reply::Admits(Vec::new())
    );
}

#[test]
fn a_link_says_how_its_thing_stands() {
    let world = World::with_boards(&["till"]);
    world.note(("till", 1), MINA, &[ISSUE, FILE]);
    let stage = |path: &str| {
        let asked = LinkStandings {
            paths: vec![path.split('/').map(str::to_owned).collect()],
            page: first_page(),
        };
        let Reply::LinkStandings(mut standings) = world.ask(&Query::LinkStandings(asked)) else {
            panic!("LinkStandings answers standings");
        };
        standings.items.remove(0).1.map(|standing| standing.stage)
    };
    assert_eq!(stage(ISSUE_PATH), None);
    world.web(issue("open"));
    let open = Stage::Unstarted {
        word: "open".to_owned(),
    };
    assert_eq!(stage(ISSUE_PATH), Some(open));
    assert_eq!(stage("https:/figma.com/design/AbC"), None);
    world.minutes_later(240);
    world.web(issue("closed"));
    assert!(stage(ISSUE_PATH).unwrap().is_over());
}

#[test]
fn no_feed_has_the_name_of_a_thing() {
    let world = world();
    let refused = world
        .submit(MINA, &follow("https:/example.org/news"))
        .unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
}
