// Finding an account by its name, and showing a few of many: neither reads the accounts it does
// not answer, and both answer the same on a network whose accounts are not listed by name yet.
use abi::open::Open;
use identity_contract::{Being, Face, Known, Reference, Sort};

use super::renames::{follow, register};
use super::*;

pub(super) fn founded() -> MockHost {
    let store = memory();
    Identity::init(&store.exec(root()), &[]).unwrap();
    store
}

fn page(store: &MockHost, starts: &str, limit: u64) -> Vec<Vec<String>> {
    let mut pages = Vec::new();
    let mut after = None;
    loop {
        let asked = Query::Named {
            starts: starts.into(),
            programs: true,
            page: PageRequest {
                after,
                limit: Some(limit),
            },
        };
        let Reply::Found(page) = query(store, asked) else {
            panic!("Named answers a page of faces");
        };
        let faces = page.items.iter().map(|face| face.read().unwrap().name);
        pages.push(faces.collect());
        after = page.next;
        if after.is_none() {
            return pages;
        }
    }
}

fn found(store: &MockHost, starts: &str) -> Vec<String> {
    page(store, starts, 20).concat()
}

fn holder(store: &MockHost, name: &str) -> Option<u64> {
    let references = vec![Reference::Name(name.into())];
    match query(store, Query::Resolve { references }) {
        Reply::Resolved(numbers) => numbers[0],
        other => panic!("{other:?}"),
    }
}

fn faces(store: &MockHost, accounts: &[u64]) -> Vec<Option<Face>> {
    let accounts = accounts.to_vec();
    match query(store, Query::Faces { accounts }) {
        Reply::Faces(faces) => (faces.iter())
            .map(|face| face.as_ref().and_then(Open::read))
            .collect(),
        other => panic!("{other:?}"),
    }
}

fn reads(store: &MockHost, asked: Query) -> u64 {
    store.borrow_mut().work = Default::default();
    query(store, asked);
    let work = store.borrow().work;
    work.gets + work.scanned
}

#[test]
fn an_account_is_found_by_the_start_of_any_word_of_the_name_it_has_now() {
    for store in [founded(), memory()] {
        let ada = create(&store, ALICE, "Ada Lovelace");
        let bot = create_agent(&store, ALICE, "ada-bot");
        create(&store, BOB, "Alan");
        assert_eq!(found(&store, "a"), ["Ada Lovelace", "ada-bot", "Alan"]);
        assert_eq!(found(&store, "LOVE"), ["Ada Lovelace"]);
        assert_eq!(found(&store, "bot"), ["ada-bot"]);
        assert_eq!(found(&store, "ace"), Vec::<String>::new());
        assert_eq!(found(&store, "").len(), 3, "every account");
        let renamed = Op::SetName {
            account: ada,
            name: "Countess".into(),
        };
        run(&store, &signed(&store, ALICE), renamed).unwrap();
        assert_eq!(found(&store, "love"), Vec::<String>::new());
        assert_eq!(found(&store, "count"), ["Countess"]);
        let revoked = Op::Revoke { account: bot };
        run(&store, &signed(&store, ALICE), revoked).unwrap();
        assert_eq!(found(&store, "ada"), Vec::<String>::new());
    }
}

#[test]
fn a_name_whose_words_all_match_is_found_once_across_pages() {
    for store in [founded(), memory()] {
        create(&store, ALICE, "ana ana ana");
        create(&store, BOB, "ana b");
        let pages = page(&store, "ana", 1);
        assert_eq!(pages.concat().len(), 2, "{pages:?}");
        assert!(pages.iter().all(|page| page.len() <= 1), "{pages:?}");
    }
}

#[test]
fn a_whole_name_stands_for_the_one_account_that_goes_by_it() {
    for store in [founded(), memory()] {
        let goose = create(&store, ALICE, "Goose");
        assert_eq!(holder(&store, "goose"), Some(goose));
        assert_eq!(holder(&store, "goo"), None, "a start is not the name");
        let other = create_agent(&store, ALICE, "gray goose");
        assert_eq!(holder(&store, "goose"), Some(goose), "a later word is not");
        let same = Op::SetName {
            account: other,
            name: "GOOSE".into(),
        };
        run(&store, &signed(&store, ALICE), same).unwrap();
        assert_eq!(holder(&store, "goose"), None, "two go by it");
        run(
            &store,
            &signed(&store, ALICE),
            Op::Revoke { account: other },
        )
        .unwrap();
        assert_eq!(holder(&store, "goose"), Some(goose));
    }
}

fn run_by_program(store: &MockHost, program: &str) -> Vec<u64> {
    let asked = Query::RunBy {
        program: program.into(),
        page: PageRequest::first(20),
    };
    match query(store, asked) {
        Reply::Found(page) => {
            let faces = page.items.iter();
            faces.map(|face| face.read().unwrap().number).collect()
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_accounts_a_program_runs_are_found_under_every_id_it_had() {
    for store in [founded(), memory()] {
        create(&store, ALICE, "Alice");
        register(&store, "harness");
        let [goose, crow] = ["goose", "crow"].map(|name| create_agent(&store, ALICE, name));
        for agent in [goose, crow] {
            run(
                &store,
                &signed(&store, ALICE),
                run_by(agent, Some("harness")),
            )
            .unwrap();
        }
        assert_eq!(run_by_program(&store, "harness"), [goose, crow]);
        run(&store, &signed(&store, ALICE), run_by(crow, None)).unwrap();
        assert_eq!(run_by_program(&store, "harness"), [goose]);
        follow(&store, "harness", "o/harness");
        for id in ["harness", "o/harness"] {
            assert_eq!(run_by_program(&store, id), [goose], "{id}");
        }
        run(
            &store,
            &signed(&store, ALICE),
            run_by(crow, Some("o/harness")),
        )
        .unwrap();
        assert_eq!(run_by_program(&store, "o/harness"), [goose, crow]);
    }
}

const LISTS: [&[u8]; 6] = [
    b"by-name/",
    b"run-by/",
    b"among/",
    b"among-count/",
    b"accounts-listed",
    b"accounts-called",
];

pub(super) fn among(store: &MockHost, sort: Sort) -> Vec<u64> {
    let page = PageRequest::first(20);
    let Reply::Found(page) = query(store, Query::Among { sort, page }) else {
        panic!("Among answers a page of faces");
    };
    let faces = page.items.iter().map(|face| face.read().unwrap().number);
    let faces: Vec<u64> = faces.collect();
    assert_eq!(
        query(store, Query::Count { sort }),
        Reply::Count(faces.len() as u64)
    );
    faces
}

#[test]
fn a_networks_people_and_its_agents_are_listed_and_counted_apart_a_revoked_one_in_neither() {
    for store in [founded(), memory()] {
        let alice = create(&store, ALICE, "Alice");
        let [goose, crow] = ["goose", "crow"].map(|name| create_agent(&store, ALICE, name));
        assert_eq!(among(&store, Sort::Person), [alice]);
        assert_eq!(among(&store, Sort::Agent), [goose, crow]);
        let gone = Op::Revoke { account: goose };
        run(&store, &signed(&store, ALICE), gone).unwrap();
        assert_eq!(among(&store, Sort::Agent), [crow]);
    }
}

#[test]
fn the_accounts_from_before_are_listed_a_page_at_a_time() {
    let store = founded();
    create(&store, ALICE, "Ada");
    create(&store, BOB, "Alan");
    let bot = create_agent(&store, ALICE, "Grace Hopper");
    register(&store, "harness");
    run(&store, &signed(&store, ALICE), run_by(bot, Some("harness"))).unwrap();
    let written = store.borrow().state.clone();
    let listed = |key: &[u8]| LISTS.iter().any(|list| key.starts_with(list));
    store.borrow_mut().state.retain(|key, _| !listed(key));
    let answers = || {
        assert_eq!(found(&store, "hop"), ["Grace Hopper"]);
        assert_eq!(run_by_program(&store, "harness"), [bot]);
        assert_eq!(among(&store, Sort::Agent), [bot]);
        assert_eq!(among(&store, Sort::Person).len(), 2);
    };
    answers();
    let anyone = signed(&store, SPARE);
    let list = |limit| {
        let ctx = store.exec(anyone.clone());
        let is_listed = crate::finding::list_page(&ctx, limit).unwrap();
        crate::finding::name_page(&ctx, limit).unwrap() & is_listed
    };
    assert!(!list(3));
    answers();
    assert!(list(3));
    assert!(list(3), "nothing is left");
    answers();
    assert_eq!(store.borrow().state, written);
}

#[test]
fn a_face_says_what_a_screen_shows_and_carries_no_key() {
    let store = founded();
    let alice = create(&store, ALICE, "Alice");
    let bot = create_agent(&store, ALICE, "bot");
    let mine = Op::SetOwnership {
        account: bot,
        ownership: Ownership::Owner,
    };
    run(&store, &signed(&store, ALICE), mine).unwrap();
    let [Some(person), None, Some(agent)] = &faces(&store, &[alice, 99, bot])[..] else {
        panic!("two faces, and none for an account that does not exist");
    };
    assert_eq!((person.number, person.name.as_str()), (alice, "Alice"));
    assert_eq!(person.being, Some(Being::Person));
    assert_eq!(person.answers, None);
    assert_eq!(agent.kind, get(&store, bot).kind());
    assert_eq!(agent.answers, answers(&store, bot));
    assert!(!agent.revoked);
    run(&store, &signed(&store, ALICE), Op::Revoke { account: bot }).unwrap();
    assert!(faces(&store, &[bot])[0].as_ref().unwrap().revoked);
}

#[test]
fn a_reader_that_narrows_those_found_lists_them_as_the_program_does() {
    for store in [founded(), memory()] {
        let ada = create(&store, ALICE, "Ada King");
        let kim = create(&store, BOB, "Kim Lee");
        let agents = ["The King", "king", "Lee Kimball", "king-kim"];
        let agents = agents.map(|name| create_agent(&store, ALICE, name));
        let numbers = [vec![ada, kim], agents.to_vec()].concat();
        let every = numbers
            .iter()
            .map(|number| Known::of(&get(&store, *number)));
        let every: Vec<Known> = every.collect();
        for starts in ["k", "K", "ki", "kim", "king", "l", "lee k", "nobody"] {
            let narrowed = identity_contract::name::found(every.clone(), starts);
            let narrowed: Vec<String> = narrowed.into_iter().map(|known| known.name).collect();
            assert_eq!(narrowed, found(&store, starts), "{starts}");
        }
    }
}

#[test]
fn finding_and_showing_a_few_reads_no_more_on_a_larger_network() {
    let store = founded();
    let alice = create(&store, ALICE, "Alice");
    let asked = || {
        [
            Query::Faces {
                accounts: vec![alice],
            },
            Query::Named {
                starts: "ali".into(),
                programs: false,
                page: PageRequest::first(5),
            },
            Query::Resolve {
                references: vec![Reference::Name("alice".into())],
            },
        ]
    };
    let alone = asked().map(|asked| reads(&store, asked));
    for other in 0..30 {
        create_agent(&store, ALICE, &format!("other {other}"));
    }
    assert_eq!(asked().map(|asked| reads(&store, asked)), alone);
}

#[test]
fn a_page_of_who_may_be_called_is_filled_past_the_programs_own_accounts() {
    for store in [founded(), memory()] {
        create(&store, ALICE, "Ada");
        for program in ["aa", "ab", "ac"] {
            let program = program.into();
            kernel(
                &store,
                abi::kernel::identity::Ask::RegisterProgram { program },
            )
            .unwrap();
        }
        create(&store, BOB, "Alan");
        let first = |programs| {
            let asked = Query::Named {
                starts: "a".into(),
                programs,
                page: PageRequest::first(2),
            };
            let Reply::Found(page) = query(&store, asked) else {
                panic!("Named answers a page of faces");
            };
            let names = page.items.iter().map(|face| face.read().unwrap().name);
            names.collect::<Vec<_>>()
        };
        assert_eq!(first(true), ["aa", "ab"]);
        assert_eq!(first(false), ["Ada", "Alan"]);
    }
}

pub(super) fn links(store: &MockHost, text: &str) -> Vec<(String, String, String)> {
    let mut links = Vec::new();
    let mut after = None;
    loop {
        let asked = Query::LinksFound(store::found::LinksFound {
            text: text.into(),
            page: PageRequest {
                after,
                limit: Some(1),
            },
        });
        let Reply::LinksFound(page) = query(store, asked) else {
            panic!("LinksFound answers links");
        };
        let found = page.items.iter().map(|link| link.read().unwrap());
        links.extend(found.map(|link| (link.address, link.name, link.beside)));
        after = page.next;
        if after.is_none() {
            return links;
        }
    }
}

#[test]
fn whoever_looks_for_a_name_finds_the_people_and_agents_any_part_of_whose_name_it_is() {
    for store in [founded(), memory()] {
        let person = create(&store, ALICE, "김철수");
        let agent = create_agent(&store, ALICE, "chart maker");
        register(&store, "chart");
        let row = |number: u64, name: &str, beside: &str| {
            let address = ducklink::path(identity_contract::PROGRAM, &[&number.to_string()]);
            (address.unwrap(), name.to_owned(), beside.to_owned())
        };
        for part in ["김", "철수", " 수 "] {
            assert_eq!(links(&store, part), [row(person, "김철수", "Person")]);
        }
        for part in ["CHART", "make"] {
            assert_eq!(links(&store, part), [row(agent, "chart maker", "Agent")]);
        }
        for nothing in ["art", "", "-"] {
            assert_eq!(links(&store, nothing), [], "{nothing}");
        }
    }
}
