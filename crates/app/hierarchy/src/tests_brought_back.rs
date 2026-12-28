//! What a program ends and brings back over a MockHost: the resource and what it held sit where they
//! sat, whichever of two comes back first; a place somebody chose since stands; and whoever read it
//! before is who reads it after, wherever its old place has gone.
use ::program::{Error, MockHost, Program};

use crate::state::{ENDED, KEPT_BY};
use crate::tests_kept::{
    BESIDE_IT, MINE, ORTHORY, PAGES, TECH, UNDER_MINE, UNDER_THAT, file, filed, from, from_pages,
    held_by, host, kept_folder, kept_for, pages_ended, pages_keeps, pages_made, send, shared, told,
    top,
};
use crate::*;

const PAGE: &str = "@ducktape-industries/pages/8";
const FIRST_UNDER_IT: &str = "@ducktape-industries/pages/83";
const THEN_UNDER_IT: &str = "@ducktape-industries/pages/82";
const LAST_UNDER_IT: &str = "@ducktape-industries/pages/81";
const UNDER_THE_LAST: &str = "@ducktape-industries/pages/811";
const BEFORE_IT: &str = "@ducktape-industries/pages/80";
const AFTER_IT: &str = "@ducktape-industries/pages/89";
const NEWCOMER: &str = "@ducktape-industries/pages/88";
const FILES: &str = "ducktape-industries/files";
const A_FILE: &str = "@ducktape-industries/files/home/plan";
const THE_FILE_MOVED: &str = "@ducktape-industries/files/home/old/plan";
const THE_FOLDER: &str = "@ducktape-industries/files/home";
const THE_FOLDER_MOVED: &str = "@ducktape-industries/files/house";
const THE_FILE_IN_IT: &str = "@ducktape-industries/files/house/plan";

fn entry(address: &str) -> Child {
    Child::Entry(address.into())
}

fn under(address: &str) -> Parent {
    Parent::Entry(address.into())
}

fn brought_back(host: &MockHost, address: &str) -> Result<(), Error> {
    let address = address.into();
    from_pages(host, Op::BringBack { address })
}

fn made(host: &MockHost, tree: &[(&str, Parent)]) {
    for (page, parent) in tree {
        pages_made(host, page, ORTHORY, parent.clone()).unwrap();
    }
}

fn put(host: &MockHost, address: &str, parent: Parent, spot: Spot) {
    let filings = vec![Filing {
        address: address.into(),
        parent,
        spot,
    }];
    send(host, TECH, Op::File { filings }).unwrap();
}

fn made_ungrouped(host: &MockHost, address: &str) {
    let resources = vec![Registration {
        address: address.into(),
        members: Vec::new(),
        under: None,
    }];
    from_pages(host, Op::Register { resources }).unwrap();
}

fn files_ended(host: &MockHost, address: &str) {
    let addresses = vec![address.into()];
    from(host, FILES, Op::End { addresses }).unwrap();
}

fn files_moved(host: &MockHost, was: &str, now: &str) {
    let moves = vec![(was.into(), now.into())];
    from(host, FILES, Op::Moved { moves }).unwrap();
}

fn is_ungrouped(host: &MockHost, address: &str) -> bool {
    let addresses = vec![address.into()];
    let env = MockHost::env(PROGRAM);
    match Hierarchy::query(&host.query(env), Query::IsUngrouped { addresses }).unwrap() {
        Reply::IsUngrouped(answers) => answers[0].1,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_page_brought_back_sits_where_it_sat_and_holds_what_it_held_in_its_order() {
    let host = host();
    let plans = Parent::Folder(shared(&host, "Plans"));
    let tree = [
        (BEFORE_IT, plans.clone()),
        (PAGE, plans.clone()),
        (AFTER_IT, plans.clone()),
        (FIRST_UNDER_IT, under(PAGE)),
        (THEN_UNDER_IT, under(PAGE)),
        (LAST_UNDER_IT, under(PAGE)),
        (UNDER_THE_LAST, under(LAST_UNDER_IT)),
    ];
    made(&host, &tree);

    pages_ended(&host, PAGE).unwrap();
    assert!(is_ungrouped(&host, LAST_UNDER_IT));
    brought_back(&host, PAGE).unwrap();

    let in_the_folder = [BEFORE_IT, PAGE, AFTER_IT].map(entry);
    assert_eq!(held_by(&host, TECH, plans), in_the_folder);
    let under_it = [FIRST_UNDER_IT, THEN_UNDER_IT, LAST_UNDER_IT].map(entry);
    assert_eq!(held_by(&host, TECH, under(PAGE)), under_it);
    let under_the_last = [entry(UNDER_THE_LAST)];
    assert_eq!(held_by(&host, TECH, under(LAST_UNDER_IT)), under_the_last);
    for (page, _) in tree {
        assert!(!is_ungrouped(&host, page), "{page}");
    }
}

#[test]
fn what_somebody_placed_since_stays_where_they_put_it() {
    let host = host();
    let plans = Parent::Folder(shared(&host, "Plans"));
    made(
        &host,
        &[
            (BEFORE_IT, plans.clone()),
            (AFTER_IT, plans.clone()),
            (PAGE, plans.clone()),
            (THEN_UNDER_IT, under(PAGE)),
            (LAST_UNDER_IT, under(PAGE)),
        ],
    );
    let between_them = || Spot::After(entry(BEFORE_IT));
    put(&host, PAGE, plans.clone(), between_them());

    pages_ended(&host, PAGE).unwrap();
    made(&host, &[(NEWCOMER, Parent::Top)]);
    put(&host, NEWCOMER, plans.clone(), between_them());
    put(&host, LAST_UNDER_IT, Parent::Top, Spot::Last);
    brought_back(&host, PAGE).unwrap();

    let in_the_folder = [BEFORE_IT, NEWCOMER, PAGE, AFTER_IT].map(entry);
    assert_eq!(held_by(&host, TECH, plans), in_the_folder);
    assert_eq!(held_by(&host, TECH, under(PAGE)), [entry(THEN_UNDER_IT)]);
    assert_eq!(filed(&host, TECH, LAST_UNDER_IT), Some(Parent::Top));

    pages_ended(&host, PAGE).unwrap();
    brought_back(&host, PAGE).unwrap();
    assert_eq!(
        filed(&host, TECH, LAST_UNDER_IT),
        Some(Parent::Top),
        "it was not under the page as the page ended again"
    );
}

#[derive(Clone, Copy, Debug)]
enum Upper {
    InAFolder,
    Ungrouped,
    InAPersonalWorkspace,
}

const ORDERS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];

fn three_in_one_another(host: &MockHost, upper: Upper) -> [&'static str; 3] {
    let pages = match upper {
        Upper::InAPersonalWorkspace => [MINE, UNDER_MINE, UNDER_THAT],
        Upper::InAFolder | Upper::Ungrouped => [PAGE, LAST_UNDER_IT, UNDER_THE_LAST],
    };
    let [above, middle, low] = pages;
    match upper {
        Upper::InAPersonalWorkspace => {
            let home = Parent::Folder(kept_folder(host, ORTHORY));
            made(host, &[(above, home)]);
        }
        Upper::InAFolder => {
            let home = Parent::Folder(shared(host, "Plans"));
            made(host, &[(above, home)]);
        }
        Upper::Ungrouped => made_ungrouped(host, above),
    }
    made(host, &[(middle, under(above)), (low, under(middle))]);
    pages
}

#[test]
fn pages_one_under_another_come_back_in_any_order() {
    for upper in [
        Upper::InAFolder,
        Upper::Ungrouped,
        Upper::InAPersonalWorkspace,
    ] {
        let reader = matches!(upper, Upper::InAPersonalWorkspace).then_some(ORTHORY);
        for ending in ORDERS {
            for returning in ORDERS {
                let host = host();
                pages_keeps(&host);
                let pages = three_in_one_another(&host, upper);
                let tree = || pages.map(|page| filed(&host, ORTHORY, page));
                let before = tree();
                host.take_emitted();
                let read_by_the_same = |when: &str| {
                    for page in pages {
                        assert_eq!(kept_for(&host, page), reader, "{page} {when}");
                    }
                };

                for at in ending {
                    pages_ended(&host, pages[at]).unwrap();
                    read_by_the_same("once one ended");
                }
                for at in returning {
                    brought_back(&host, pages[at]).unwrap();
                    read_by_the_same("once one came back");
                }

                let said = format!("{upper:?} ended {ending:?}, back {returning:?}");
                assert_eq!(tree(), before, "{said}");
                assert_eq!(
                    is_ungrouped(&host, pages[0]),
                    matches!(upper, Upper::Ungrouped),
                    "{said}"
                );
                assert!(told(&host).is_empty(), "no page changed hands: {said}");
            }
        }
    }
}

#[test]
fn a_page_whose_own_was_deleted_first_goes_back_where_the_second_deletion_took_it_from() {
    let two_deleted = || {
        let host = host();
        pages_keeps(&host);
        let home = Parent::Folder(kept_folder(&host, ORTHORY));
        let tree = [
            (MINE, home),
            (UNDER_MINE, under(MINE)),
            (UNDER_THAT, under(UNDER_MINE)),
            (BESIDE_IT, under(MINE)),
        ];
        made(&host, &tree);
        pages_ended(&host, UNDER_MINE).unwrap();
        pages_ended(&host, MINE).unwrap();
        host
    };
    let holds = |host: &MockHost, page: &str| held_by(host, ORTHORY, under(page));
    let as_it_was_made = |host: &MockHost| {
        assert_eq!(holds(host, MINE), [UNDER_MINE, BESIDE_IT].map(entry));
        assert_eq!(holds(host, UNDER_MINE), [entry(UNDER_THAT)]);
    };

    let host = two_deleted();
    brought_back(&host, MINE).unwrap();
    assert_eq!(holds(&host, MINE), [UNDER_THAT, BESIDE_IT].map(entry));
    brought_back(&host, UNDER_MINE).unwrap();
    as_it_was_made(&host);

    let host = two_deleted();
    brought_back(&host, UNDER_MINE).unwrap();
    assert_eq!(holds(&host, UNDER_MINE), [entry(UNDER_THAT)]);
    brought_back(&host, MINE).unwrap();
    as_it_was_made(&host);

    let host = two_deleted();
    let elsewhere = Parent::Folder(kept_folder(&host, ORTHORY));
    file(&host, ORTHORY, UNDER_THAT, elsewhere.clone()).unwrap();
    brought_back(&host, MINE).unwrap();
    brought_back(&host, UNDER_MINE).unwrap();
    assert_eq!(filed(&host, ORTHORY, UNDER_THAT), Some(elsewhere));
}

#[test]
fn what_ended_by_itself_stays_ended_as_what_it_was_under_comes_back() {
    let host = host();
    let ended_alone = format!("{PAGE}/11");
    let ended_with_it = format!("{PAGE}/12");
    made(&host, &[(PAGE, Parent::Top)]);
    for block in [&ended_alone, &ended_with_it] {
        put(&host, block, Parent::Top, Spot::Last);
    }
    pages_ended(&host, &ended_alone).unwrap();
    pages_ended(&host, PAGE).unwrap();

    brought_back(&host, PAGE).unwrap();
    assert_eq!(filed(&host, TECH, &ended_with_it), Some(Parent::Top));
    assert_eq!(filed(&host, TECH, &ended_alone), None);

    brought_back(&host, &ended_alone).unwrap();
    assert_eq!(filed(&host, TECH, &ended_alone), Some(Parent::Top));
}

#[test]
fn a_shared_page_whose_place_is_gone_is_ungrouped_and_never_in_someones_personal_workspace() {
    let host = host();
    pages_keeps(&host);
    let plans = shared(&host, "Plans");
    made(
        &host,
        &[
            (PAGE, Parent::Folder(plans)),
            (MINE, Parent::Top),
            (LAST_UNDER_IT, under(MINE)),
        ],
    );
    pages_ended(&host, PAGE).unwrap();
    pages_ended(&host, LAST_UNDER_IT).unwrap();
    send(&host, TECH, Op::DeleteFolder { folder: plans }).unwrap();
    let mine = Parent::Folder(kept_folder(&host, ORTHORY));
    file(&host, ORTHORY, MINE, mine).unwrap();

    for page in [PAGE, LAST_UNDER_IT] {
        brought_back(&host, page).unwrap();
        assert!(is_ungrouped(&host, page), "{page}");
        assert_eq!(kept_for(&host, page), None, "{page}");
    }
}

#[test]
fn a_private_page_whose_place_is_gone_goes_into_its_owners_own_personal_workspace() {
    let host = host();
    pages_keeps(&host);
    let first = kept_folder(&host, ORTHORY);
    let mine = Parent::Folder(first);
    made(&host, &[(MINE, mine.clone()), (UNDER_MINE, under(MINE))]);
    pages_ended(&host, UNDER_MINE).unwrap();
    file(&host, ORTHORY, MINE, Parent::Top).unwrap();
    brought_back(&host, UNDER_MINE).unwrap();
    assert_eq!(filed(&host, ORTHORY, UNDER_MINE), Some(mine));
    assert_eq!(filed(&host, TECH, UNDER_MINE), None);

    pages_ended(&host, UNDER_MINE).unwrap();
    send(&host, ORTHORY, Op::DeleteFolder { folder: first }).unwrap();
    brought_back(&host, UNDER_MINE).unwrap();
    let Some(Parent::Folder(another)) = filed(&host, ORTHORY, UNDER_MINE) else {
        panic!("a private page with no Personal Workspace left is given one");
    };
    assert_ne!(another, first);
    assert_eq!(kept_for(&host, UNDER_MINE), Some(ORTHORY));
    assert_eq!(top(&host, TECH), [entry(MINE)]);
}

#[test]
fn a_personal_workspace_an_older_build_made_is_found_once_the_upgrade_has_walked() {
    let host = host();
    pages_keeps(&host);
    let first = kept_folder(&host, ORTHORY);
    let run = || host.exec(MockHost::env(PROGRAM));
    let within = Op::CreateFolder {
        name: "Drafts".into(),
        description: String::new(),
        parent: Some(first),
        spot: Spot::Last,
    };
    send(&host, ORTHORY, within).unwrap();
    let drafts = abi::decode(&host.borrow().output).unwrap();
    made(&host, &[(MINE, Parent::Folder(drafts))]);
    KEPT_BY.remove(&run(), &(ORTHORY, first));

    moves::walked(run, crate::upgrade::MOVES);
    pages_ended(&host, MINE).unwrap();
    send(&host, ORTHORY, Op::DeleteFolder { folder: drafts }).unwrap();
    brought_back(&host, MINE).unwrap();
    assert_eq!(filed(&host, ORTHORY, MINE), Some(Parent::Folder(first)));
}

#[test]
fn nothing_goes_back_under_itself() {
    let host = host();
    let above = under(AFTER_IT);
    made(
        &host,
        &[
            (AFTER_IT, Parent::Top),
            (PAGE, above.clone()),
            (LAST_UNDER_IT, under(PAGE)),
        ],
    );
    pages_ended(&host, PAGE).unwrap();
    put(&host, AFTER_IT, under(LAST_UNDER_IT), Spot::Last);
    brought_back(&host, PAGE).unwrap();

    assert_eq!(filed(&host, TECH, PAGE), Some(above));
    assert_eq!(filed(&host, TECH, AFTER_IT), Some(under(LAST_UNDER_IT)));
    assert_eq!(filed(&host, TECH, LAST_UNDER_IT), None);
}

#[test]
fn only_its_own_program_brings_a_resource_back_and_one_that_stands_stays_as_it_is() {
    let host = host();
    made(&host, &[(PAGE, Parent::Top)]);
    pages_ended(&host, PAGE).unwrap();
    let back = || Op::BringBack {
        address: PAGE.into(),
    };
    assert!(send(&host, ORTHORY, back()).is_err());
    assert!(from(&host, FILES, back()).is_err());
    assert_eq!(filed(&host, TECH, PAGE), None);

    brought_back(&host, PAGE).unwrap();
    let plans = Parent::Folder(shared(&host, "Plans"));
    put(&host, PAGE, plans.clone(), Spot::Last);
    brought_back(&host, PAGE).unwrap();
    assert_eq!(filed(&host, TECH, PAGE), Some(plans));

    let ended_before_places_were_kept = NEWCOMER;
    brought_back(&host, ended_before_places_were_kept).unwrap();
    assert!(is_ungrouped(&host, ended_before_places_were_kept));
}

#[test]
fn a_filed_block_comes_back_with_its_page_and_a_moved_file_under_its_new_path() {
    let host = host();
    let a_block = format!("{PAGE}/11");
    made(&host, &[(PAGE, Parent::Top)]);
    put(&host, &a_block, Parent::Top, Spot::Last);
    put(&host, A_FILE, under(PAGE), Spot::Last);

    pages_ended(&host, PAGE).unwrap();
    assert_eq!(filed(&host, TECH, &a_block), None);
    files_moved(&host, A_FILE, THE_FILE_MOVED);
    brought_back(&host, PAGE).unwrap();

    assert_eq!(filed(&host, TECH, &a_block), Some(Parent::Top));
    assert_eq!(held_by(&host, TECH, under(PAGE)), [entry(THE_FILE_MOVED)]);

    pages_ended(&host, PAGE).unwrap();
    files_ended(&host, THE_FILE_MOVED);
    brought_back(&host, PAGE).unwrap();
    assert!(
        held_by(&host, TECH, under(PAGE)).is_empty(),
        "a deleted file"
    );
}

#[test]
fn a_page_goes_back_under_the_file_it_was_under_where_that_was_moved_or_made_again() {
    let host = host();
    made(&host, &[(PAGE, under(A_FILE))]);
    pages_ended(&host, PAGE).unwrap();
    files_moved(&host, THE_FOLDER, THE_FOLDER_MOVED);
    brought_back(&host, PAGE).unwrap();
    assert_eq!(filed(&host, TECH, PAGE), Some(under(THE_FILE_IN_IT)));

    files_ended(&host, THE_FILE_IN_IT);
    assert_eq!(filed(&host, TECH, PAGE), None);
    put(&host, PAGE, under(THE_FILE_IN_IT), Spot::Last);
    pages_ended(&host, PAGE).unwrap();
    brought_back(&host, PAGE).unwrap();
    assert_eq!(filed(&host, TECH, PAGE), Some(under(THE_FILE_IN_IT)));
}

#[test]
fn a_page_whose_file_was_deleted_is_ungrouped_wherever_the_files_folder_went_since() {
    let host = host();
    made(&host, &[(PAGE, under(A_FILE))]);
    files_ended(&host, A_FILE);
    assert!(is_ungrouped(&host, PAGE));
    files_moved(&host, THE_FOLDER, THE_FOLDER_MOVED);
    pages_ended(&host, PAGE).unwrap();
    brought_back(&host, PAGE).unwrap();
    assert_eq!(filed(&host, TECH, PAGE), None);
    assert!(is_ungrouped(&host, PAGE));
}

#[test]
fn a_deleted_path_the_workspace_held_nothing_of_leaves_no_row() {
    let host = host();
    files_ended(&host, A_FILE);
    put(&host, THE_FILE_MOVED, Parent::Top, Spot::Last);
    files_ended(&host, THE_FILE_MOVED);
    let ended = ENDED.all(&host.query(MockHost::env(PROGRAM))).unwrap();
    let ended: Vec<String> = ended.into_iter().map(|((_, rest), _)| rest).collect();
    assert_eq!(ended, ["home/old/plan"]);
}

#[test]
fn a_resource_registered_anew_has_no_place_to_go_back_to() {
    let host = host();
    made(&host, &[(PAGE, Parent::Top)]);
    pages_ended(&host, PAGE).unwrap();
    made_ungrouped(&host, PAGE);
    pages_ended(&host, PAGE).unwrap();
    brought_back(&host, PAGE).unwrap();
    assert!(is_ungrouped(&host, PAGE));
}

#[test]
fn a_place_is_found_again_after_its_program_was_renamed() {
    let host = host();
    made(&host, &[(PAGE, Parent::Top), (LAST_UNDER_IT, under(PAGE))]);
    pages_ended(&host, PAGE).unwrap();
    let env = MockHost::env(PROGRAM);
    host.attempt(|| Hierarchy::renamed(&host.exec(env), PAGES, "pages"))
        .unwrap();
    let back = Op::BringBack {
        address: "pages/8".into(),
    };
    from(&host, "pages", back).unwrap();
    assert_eq!(filed(&host, TECH, "pages/81"), Some(under("pages/8")));
}
