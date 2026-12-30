//! A program that tells the workspace by the `hierarchy` trait: it is asked and told by the
//! `personal` one from then on, whatever hooks an earlier build of it named, and one that keeps
//! nothing for one account has its resources stay out of a kept folder. What somebody makes under
//! nothing is at the top level at once, and what is only told of moves nowhere. A screen reads the whole
//! tree by it, and arranges it.
use ::program::implements::Called;
use ::program::{Error, MockHost, Program, Sibling, code};
use hierarchy_trait::{
    Child as It, Level, Listed, Made, Op as Tells, Place, Query as Asks, Reply as Kept, Spot as At,
    Stands, Step as Within, Which,
};

use crate::state::KEEPING;
use crate::tests::{filed, level};
use crate::tests_kept::{MINE, ORTHORY, TECH, file, host, kept_folder, key, pages_keeps};
use crate::*;

const PAGES: &str = "ducktape-industries/pages";
const UNDER_MINE: &str = "@ducktape-industries/pages/71";
const ELSEWHERE: &str = "@ducktape-industries/pages/8";

fn beside_pages(
    answers: impl Fn(&personal_trait::Query) -> Result<bool, Error> + 'static,
) -> MockHost {
    let host = host();
    let pages: Sibling = Box::new(move |_, request| {
        let asked = Called::opened::<personal_trait::Op, personal_trait::Query>(request);
        let asked = asked.expect("a program that tells by trait is asked by trait");
        answers(&asked).map(|is_alone| abi::encode(&personal_trait::Reply::Alone(is_alone)))
    });
    host.borrow_mut().siblings.insert(PAGES.into(), pages);
    host
}

fn orthorys_alone(asked: &personal_trait::Query) -> Result<bool, Error> {
    let personal_trait::Query::Alone { resource, account } = asked;
    Ok(resource.starts_with('7') && *account == ORTHORY)
}

fn tells(host: &MockHost, op: Tells) -> Result<(), Error> {
    tells_as(host, PAGES, op)
}

pub(crate) fn tells_as(host: &MockHost, program: &str, op: Tells) -> Result<(), Error> {
    let env = MockHost::env(PROGRAM).from_program(program, None);
    host.attempt(|| hierarchy_trait::take::<Hierarchy>(&host.exec(env), op))
}

pub(crate) fn made(address: &str, under: Option<&str>, by: u64) -> Tells {
    Tells::Made(vec![Made {
        address: address.into(),
        members: Vec::new(),
        under: under.map(str::to_owned),
        by: Some(by),
    }])
}

fn kept_for(host: &MockHost, addresses: &[&str]) -> Vec<Option<u64>> {
    let ctx = host.query(MockHost::env(PROGRAM).from_program(PAGES, None));
    let addresses = addresses.iter().map(|at| (*at).to_owned()).collect();
    match hierarchy_trait::answer::<Hierarchy>(&ctx, Asks::Kept { addresses }) {
        Ok(Kept::Kept(kept)) => kept,
        other => panic!("whom each is kept for, not {other:?}"),
    }
}

fn told(host: &MockHost) -> Vec<(String, Option<u64>)> {
    let to_pages = (host.take_emissions().into_iter()).filter(|sent| sent.target == PAGES);
    let told = to_pages.map(|sent| {
        let op = Called::opened::<personal_trait::Op, personal_trait::Op>(&sent.payload);
        let Some(personal_trait::Op::Kept { resource, owner }) = op else {
            panic!("a program that tells by trait is told by trait");
        };
        (resource, owner)
    });
    told.collect()
}

#[test]
fn a_program_that_tells_by_trait_is_asked_and_told_by_it_though_an_earlier_build_named_hooks() {
    let host = beside_pages(orthorys_alone);
    pages_keeps(&host);
    tells(&host, made(MINE, None, ORTHORY)).unwrap();
    let ctx = host.query(MockHost::env(PROGRAM));
    assert!(!KEEPING.has(&ctx, &PAGES.to_owned()));
    let folder = Parent::Folder(kept_folder(&host, ORTHORY));
    told(&host);
    file(&host, ORTHORY, MINE, folder).unwrap();
    assert_eq!(told(&host), [("7".to_owned(), Some(ORTHORY))]);
    tells(&host, made(UNDER_MINE, Some(MINE), ORTHORY)).unwrap();
    assert_eq!(told(&host), [("71".to_owned(), Some(ORTHORY))]);
    let theirs = tells(&host, made(UNDER_MINE, Some(MINE), TECH));
    assert_eq!(theirs.unwrap_err().code, code::UNAUTHORIZED);
    let kept = kept_for(&host, &[MINE, ELSEWHERE, UNDER_MINE]);
    assert_eq!(kept, [Some(ORTHORY), None, Some(ORTHORY)]);
}

fn told_of(address: &str) -> Tells {
    Tells::Made(vec![Made {
        address: address.into(),
        members: Vec::new(),
        under: None,
        by: None,
    }])
}

fn ungrouped(host: &MockHost) -> Vec<String> {
    let asked = Query::Ungrouped {
        program: PAGES.into(),
        page: PageRequest::first(50),
    };
    let ctx = host.query(MockHost::env(PROGRAM));
    let Reply::Ungrouped(rows) = Hierarchy::query(&ctx, asked).unwrap() else {
        panic!("ungrouped answers another reply");
    };
    rows.items
}

#[test]
fn what_somebody_makes_under_nothing_goes_last_at_the_top_whoever_makes_it() {
    let host = host();
    tells(&host, made(MINE, None, ORTHORY)).unwrap();
    tells(&host, made(UNDER_MINE, None, TECH)).unwrap();
    assert_eq!(level(&host, Parent::Top), [MINE, UNDER_MINE]);
    assert!(ungrouped(&host).is_empty());

    let from_a_linked_network = made(ELSEWHERE, None, abi::FOREIGN | TECH);
    tells(&host, from_a_linked_network).unwrap();
    assert_eq!(level(&host, Parent::Top), [MINE, UNDER_MINE]);
    assert_eq!(ungrouped(&host), [ELSEWHERE]);
}

#[test]
fn what_is_told_of_with_no_maker_or_for_its_members_alone_moves_nowhere() {
    let host = host();
    for _ in ["as it was made before", "as it ends", "as it goes on again"] {
        tells(&host, told_of(MINE)).unwrap();
        assert!(level(&host, Parent::Top).is_empty());
        assert_eq!(ungrouped(&host), [MINE]);
    }
    let for_two_alone = Tells::Made(vec![Made {
        address: ELSEWHERE.into(),
        members: vec![ORTHORY, TECH],
        under: None,
        by: Some(ORTHORY),
    }]);
    tells(&host, for_two_alone).unwrap();
    assert!(level(&host, Parent::Top).is_empty());
    assert_eq!(ungrouped(&host), [MINE]);

    tells(&host, made(UNDER_MINE, Some(MINE), TECH)).unwrap();
    tells(&host, told_of(UNDER_MINE)).unwrap();
    let its_place = Some(Parent::Entry(MINE.into()));
    assert_eq!(filed(&host, UNDER_MINE), its_place);
}

#[test]
fn a_program_that_keeps_nothing_for_one_account_has_its_resources_stay_out() {
    let host = beside_pages(|_| Err(Error::new(code::UNSUPPORTED, "pages keeps nothing so")));
    tells(&host, made(MINE, None, ORTHORY)).unwrap();
    let folder = Parent::Folder(kept_folder(&host, ORTHORY));
    let refused = file(&host, ORTHORY, MINE, folder).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert_eq!(kept_for(&host, &[MINE]), [None]);
}

fn sends(host: &MockHost, account: u64, op: Tells) -> Result<(), Error> {
    let env = MockHost::env(PROGRAM).signed(key(account), Some(account));
    host.attempt(|| hierarchy_trait::take::<Hierarchy>(&host.exec(env), op))
}

fn it(address: &str) -> It {
    It::Resource(address.into())
}

fn files_as(host: &MockHost, account: u64, address: &str, place: Place) -> Result<(), Error> {
    let op = Tells::File {
        child: it(address),
        place,
        shown: false,
    };
    sends(host, account, op)
}

fn under(above: &str, spot: At) -> Place {
    Place::Under {
        above: Some(it(above)),
        spot,
    }
}

fn makes(host: &MockHost, account: u64, name: &str, within: Option<u64>) -> u64 {
    let op = Tells::Word {
        folder: Which::New {
            within,
            kept: false,
        },
        name: Some(name.into()),
        description: None,
    };
    sends(host, account, op).unwrap();
    let level = within.map_or(Level::Top, |folder| Level::Under(It::Folder(folder)));
    let listed = listed(host, level);
    match listed.last() {
        Some(Listed::Folder(made)) if made.name == name => made.folder,
        other => panic!("{name} stands last where it was made, not {other:?}"),
    }
}

fn asks(host: &MockHost, query: Asks) -> Kept {
    asks_as(host, TECH, query)
}

fn asks_as(host: &MockHost, account: u64, query: Asks) -> Kept {
    let ctx = host.query(MockHost::env(PROGRAM).signed(key(account), None));
    hierarchy_trait::answer::<Hierarchy>(&ctx, query).unwrap()
}

fn listed(host: &MockHost, level: Level) -> Vec<Listed> {
    listed_to(host, TECH, level)
}

fn listed_to(host: &MockHost, account: u64, level: Level) -> Vec<Listed> {
    let asked = Asks::Beneath {
        levels: vec![level],
        page: PageRequest::first(10),
    };
    match asks_as(host, account, asked) {
        Kept::Beneath(mut levels) => levels.remove(0).items,
        other => panic!("what a level lists, not {other:?}"),
    }
}

fn addresses(listed: Vec<Listed>) -> Vec<String> {
    let address = |listed| match listed {
        Listed::Resource(address) => address,
        Listed::Folder(folder) => panic!("a resource, not {folder:?}"),
    };
    listed.into_iter().map(address).collect()
}

fn beneath(host: &MockHost, above: &str) -> Vec<String> {
    addresses(listed(host, Level::Under(it(above))))
}

fn stands(host: &MockHost, child: It) -> Stands {
    let children = vec![child];
    match asks(host, Asks::Located { children }) {
        Kept::Located(mut stands) => stands.remove(0),
        other => panic!("where it stands, not {other:?}"),
    }
}

fn names_over(host: &MockHost, child: It) -> Vec<String> {
    let sits = stands(host, child).sits().expect("it is filed");
    let name = |step| match step {
        Within::Folder { name, .. } => name,
        Within::Resource(address) => address,
    };
    sits.within.into_iter().map(name).collect()
}

#[test]
fn an_account_files_a_resource_in_folders_or_under_another_and_reads_where_it_sits() {
    let host = host();
    let folders = |names: &[&str]| Place::Folders(names.iter().map(|n| (*n).to_owned()).collect());
    files_as(&host, TECH, MINE, folders(&["work", "plans"])).unwrap();
    files_as(&host, TECH, ELSEWHERE, under(MINE, At::Last)).unwrap();
    files_as(
        &host,
        TECH,
        UNDER_MINE,
        under(MINE, At::Before(it(ELSEWHERE))),
    )
    .unwrap();
    assert_eq!(beneath(&host, MINE), [UNDER_MINE, ELSEWHERE]);

    assert_eq!(names_over(&host, it(UNDER_MINE)), ["work", "plans", MINE]);
    let position = |address| stands(&host, it(address)).sits().map(|sits| sits.position);
    assert!(
        position(UNDER_MINE) < position(ELSEWHERE),
        "it stands first"
    );

    let each = asks(
        &host,
        Asks::Beneath {
            levels: vec![Level::Under(it(MINE)), Level::Under(it(ELSEWHERE))],
            page: PageRequest::first(1),
        },
    );
    let Kept::Beneath(each) = each else {
        panic!("a level of each, not {each:?}");
    };
    let [mine, elsewhere] = each.as_slice() else {
        panic!("in the order asked: {each:?}");
    };
    assert_eq!(mine.items, [Listed::Resource(UNDER_MINE.into())]);
    assert_eq!((elsewhere.items.len(), &elsewhere.next), (0, &None));
    let rest = Asks::Beneath {
        levels: vec![Level::Under(it(MINE))],
        page: PageRequest::resume(mine.next.clone(), 1),
    };
    let Kept::Beneath(rest) = asks(&host, rest) else {
        panic!("the rest of one level");
    };
    assert_eq!(rest[0].items, [Listed::Resource(ELSEWHERE.into())]);

    files_as(&host, TECH, UNDER_MINE, Place::Out).unwrap();
    assert_eq!(
        stands(&host, it(UNDER_MINE)),
        Stands::Nowhere,
        "nobody told of it"
    );
    assert_eq!(beneath(&host, MINE), [ELSEWHERE]);
}

#[test]
fn folders_are_made_worded_and_moved_and_each_level_lists_what_it_holds() {
    let host = host();
    tells(&host, told_of(MINE)).unwrap();
    let loose = || addresses(listed(&host, Level::Loose(PAGES.into())));
    assert_eq!(loose(), [MINE]);
    assert_eq!(stands(&host, it(MINE)), Stands::Loose);

    let boats = makes(&host, TECH, "Boats", None);
    let plans = makes(&host, TECH, "Plans", None);
    let at_the_top = |spot| Place::Under { above: None, spot };
    files_as(&host, TECH, MINE, at_the_top(At::Before(It::Folder(plans)))).unwrap();
    assert!(loose().is_empty());
    let described = Tells::Word {
        folder: Which::Folder(boats),
        name: Some("Ships".into()),
        description: Some("What floats".into()),
    };
    sends(&host, TECH, described).unwrap();
    let folder = |folder, name: &str, description: &str| {
        Listed::Folder(hierarchy_trait::Folder {
            folder,
            name: name.into(),
            description: description.into(),
            kept: false,
        })
    };
    let top = [
        folder(boats, "Ships", "What floats"),
        Listed::Resource(MINE.into()),
        folder(plans, "Plans", ""),
    ];
    assert_eq!(listed(&host, Level::Top), top);

    let moves = |place| {
        let op = Tells::File {
            child: It::Folder(plans),
            place,
            shown: false,
        };
        sends(&host, TECH, op)
    };
    let refused = [Place::Out, under(MINE, At::Last), Place::Folders(vec![])];
    for place in refused {
        assert_eq!(moves(place).unwrap_err().code, code::INVALID_INPUT);
    }
    moves(Place::Under {
        above: Some(It::Folder(boats)),
        spot: At::First,
    })
    .unwrap();
    assert_eq!(names_over(&host, It::Folder(plans)), ["Ships"]);
    let deleted = It::Folder(plans + 1);
    assert_eq!(stands(&host, deleted), Stands::Nowhere, "there is none");
}

#[test]
fn a_folder_with_no_name_is_not_made_and_a_kept_one_only_at_the_top() {
    let host = host();
    let boats = makes(&host, TECH, "Boats", None);
    let made = |within, kept, name: Option<&str>| Tells::Word {
        folder: Which::New { within, kept },
        name: name.map(str::to_owned),
        description: None,
    };
    for op in [
        made(None, false, None),
        made(None, false, Some("  ")),
        made(Some(boats), true, Some("Mine")),
    ] {
        let refused = sends(&host, ORTHORY, op).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
    sends(&host, ORTHORY, made(None, true, Some("Mine"))).unwrap();
    assert_eq!(
        listed(&host, Level::Top).len(),
        1,
        "nobody else is told of it"
    );
    let top = listed_to(&host, ORTHORY, Level::Top);
    let kept = top.iter().map(|listed| match listed {
        Listed::Folder(folder) => (folder.name.as_str(), folder.kept),
        Listed::Resource(address) => panic!("a folder, not {address}"),
    });
    assert_eq!(kept.collect::<Vec<_>>(), [("Boats", false), ("Mine", true)]);
}

#[test]
fn what_deletes_a_folder_is_told_as_the_program_tells_it_itself() {
    let host = host();
    let pages: Sibling = Box::new(|_, _| Err(Error::new(code::UNSUPPORTED, "built before that")));
    host.borrow_mut().siblings.insert(PAGES.into(), pages);
    let boats = makes(&host, TECH, "Boats", None);
    let place = Place::Under {
        above: Some(It::Folder(boats)),
        spot: At::Last,
    };
    files_as(&host, TECH, MINE, place).unwrap();
    let asked = Asks::Emptying {
        folder: boats,
        by: TECH,
        page: PageRequest::first(10),
    };
    let Kept::Emptying(leaving) = asks(&host, asked) else {
        panic!("what leaves with the folder");
    };
    let deletes = |op: Op| {
        Some(vec![Sends {
            program: PROGRAM.into(),
            payload: abi::encode(&op),
        }])
    };
    let comes_out = deletes(Op::Unfile {
        addresses: vec![MINE.into()],
    });
    let goes = deletes(Op::DeleteFolder { folder: boats });
    let expected = [
        (it(MINE), Fate::Stays, comes_out),
        (It::Folder(boats), Fate::Gone, goes),
    ]
    .map(|(child, fate, sends)| hierarchy_trait::Leaving {
        child,
        fate,
        with_all: sends.clone(),
        alone: sends,
    });
    assert_eq!(leaving.items, expected);
}

#[test]
fn what_is_kept_for_one_account_is_never_shown_to_others_by_filing_it() {
    let host = beside_pages(orthorys_alone);
    tells(&host, made(MINE, None, ORTHORY)).unwrap();
    tells(&host, made(ELSEWHERE, None, TECH)).unwrap();
    let folder = Parent::Folder(kept_folder(&host, ORTHORY));
    file(&host, ORTHORY, MINE, folder).unwrap();
    let shown = [
        Place::Folders(vec!["work".into()]),
        under(ELSEWHERE, At::Last),
    ];
    for place in shown {
        let refused = files_as(&host, ORTHORY, MINE, place).unwrap_err();
        assert_eq!(refused.code, code::STALE);
        assert_eq!(kept_for(&host, &[MINE]), [Some(ORTHORY)]);
    }
    files_as(&host, ORTHORY, MINE, Place::Out).unwrap();
    assert_eq!(kept_for(&host, &[MINE]), [Some(ORTHORY)]);
    let said_so = Tells::File {
        child: it(MINE),
        place: under(ELSEWHERE, At::Last),
        shown: true,
    };
    sends(&host, ORTHORY, said_so).unwrap();
    assert_eq!(kept_for(&host, &[MINE]), [None]);
}

#[test]
fn filing_by_the_trait_reads_as_hierarchys_own_filing_does() {
    let said = |place: Place| {
        let op = Tells::File {
            child: it(ELSEWHERE),
            place,
            shown: false,
        };
        crate::describe_by_trait(&::program::within::Sealed::of::<Tells>(&op).bytes())
    };
    let folders = vec!["Boats".to_owned()];
    let by_path = Op::FileByPath {
        address: ELSEWHERE.into(),
        folders: folders.clone(),
    };
    assert_eq!(
        said(Place::Folders(folders)),
        Some(crate::describe(&by_path))
    );
    let out = Op::UnfileKept {
        addresses: vec![ELSEWHERE.into()],
    };
    assert_eq!(said(Place::Out), Some(crate::describe(&out)));
    assert!(crate::describe_by_trait(b"no op of a trait").is_none());
}
