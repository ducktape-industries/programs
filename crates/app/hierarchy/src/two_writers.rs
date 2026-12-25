//! Two writers of the one hierarchy at the same moment, each acting on what both had just read, in
//! both orders: nothing leaves the tree, and the one who comes second hears what stands.
use ::program::{Error, MockHost, code};

use crate::tests::{file, filed, host, level, make, send, the_folder};
use crate::tests_kept as kept;
use crate::*;

const EDDY: u64 = 18;
const TECH: u64 = 21;
const PAGE: &str = "@ducktape-industries/pages/1796975457";
const OTHER_PAGE: &str = "@ducktape-industries/pages/1796975458";

fn moving(folder: FolderId, parent: Option<FolderId>) -> Op {
    Op::MoveFolder {
        folder,
        parent,
        spot: Spot::Last,
    }
}

fn named(folder: FolderId, name: &str) -> Op {
    Op::RenameFolder {
        folder,
        name: name.into(),
    }
}

fn described(folder: FolderId, description: &str) -> Op {
    Op::DescribeFolder {
        folder,
        description: description.into(),
    }
}

fn filing(address: &str, parent: Parent, spot: Spot) -> Op {
    Op::File {
        filings: vec![Filing {
            address: address.into(),
            parent,
            spot,
        }],
    }
}

fn made(host: &MockHost, account: u64, name: &str, parent: FolderId) -> Result<(), Error> {
    let op = Op::CreateFolder {
        name: name.into(),
        description: String::new(),
        parent: Some(parent),
        spot: Spot::Last,
    };
    send(host, account, op)
}

#[test]
fn two_who_move_folders_into_each_other_leave_one_tree() {
    for first_is_eddy in [true, false] {
        let host = host();
        let plans = make(&host, "Plans", None, Spot::Last);
        let notes = make(&host, "Notes", None, Spot::Last);
        let eddys = (EDDY, moving(plans, Some(notes)));
        let techs = (TECH, moving(notes, Some(plans)));
        let (first, second) = match first_is_eddy {
            true => (eddys, techs),
            false => (techs, eddys),
        };
        send(&host, first.0, first.1).unwrap();
        let refused = send(&host, second.0, second.1).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
        let (outer, inner) = match first_is_eddy {
            true => ("Notes", plans),
            false => ("Plans", notes),
        };
        assert_eq!(
            refused.message,
            format!("\"{outer}\" does not go into itself or a folder it holds")
        );
        assert_eq!(level(&host, Parent::Top), [format!("folder {outer}")]);
        let holding = the_folder(&host, inner).unwrap().parent.unwrap();
        assert_eq!(the_folder(&host, holding).unwrap().name, outer);
    }
}

#[test]
fn two_who_file_entries_under_each_other_leave_one_tree() {
    for (first, second) in [(PAGE, OTHER_PAGE), (OTHER_PAGE, PAGE)] {
        let host = host();
        file(&host, PAGE, Parent::Top, Spot::Last).unwrap();
        file(&host, OTHER_PAGE, Parent::Top, Spot::Last).unwrap();
        let under = |holder: &str| Parent::Entry(holder.to_owned());
        send(&host, EDDY, filing(first, under(second), Spot::Last)).unwrap();
        assert!(send(&host, TECH, filing(second, under(first), Spot::Last)).is_err());
        assert_eq!(level(&host, Parent::Top), [second]);
        assert_eq!(filed(&host, first), Some(under(second)));
    }
}

#[test]
fn two_who_delete_one_folder_both_find_it_deleted() {
    let host = host();
    let plans = make(&host, "Plans", None, Spot::Last);
    let deletion = Op::DeleteFolder { folder: plans };
    send(&host, EDDY, deletion.clone()).unwrap();
    send(&host, TECH, deletion).unwrap();
    assert_eq!(the_folder(&host, plans), None);
    for never_made in [0, plans + 1] {
        let refused = send(&host, TECH, Op::DeleteFolder { folder: never_made }).unwrap_err();
        assert_eq!(refused.code, code::NOT_FOUND);
    }
}

#[test]
fn a_folder_deleted_as_another_puts_something_in_it_loses_nothing() {
    let host = host();
    let plans = make(&host, "Plans", None, Spot::Last);
    let notes = make(&host, "Notes", None, Spot::Last);
    let deletion = Op::DeleteFolder { folder: plans };

    send(&host, EDDY, moving(notes, Some(plans))).unwrap();
    let refused = send(&host, TECH, deletion.clone()).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert_eq!(
        refused.message,
        "\"Plans\" holds folders: move or delete them first"
    );
    assert_eq!(the_folder(&host, notes).unwrap().parent, Some(plans));

    send(&host, EDDY, moving(notes, None)).unwrap();
    file(&host, PAGE, Parent::Folder(plans), Spot::Last).unwrap();
    send(&host, TECH, deletion).unwrap();
    assert_eq!(filed(&host, PAGE), None, "Ungrouped, not lost");

    let was_deleted = format!("workspace folder {plans} was deleted");
    let into_it = [
        send(&host, EDDY, moving(notes, Some(plans))),
        file(&host, PAGE, Parent::Folder(plans), Spot::Last),
        made(&host, EDDY, "Drafts", plans),
        send(&host, EDDY, named(plans, "Plans for spring")),
        send(&host, EDDY, described(plans, "What comes next")),
    ];
    for answer in into_it {
        let refused = answer.unwrap_err();
        assert_eq!(refused.code, code::NOT_FOUND);
        assert_eq!(refused.message, was_deleted);
    }
    assert_eq!(level(&host, Parent::Top), ["folder Notes"]);
}

#[test]
fn a_rename_beside_a_description_or_a_move_both_stand() {
    for name_first in [true, false] {
        let host = host();
        let plans = make(&host, "Plans", None, Spot::Last);
        let notes = make(&host, "Notes", None, Spot::Last);
        let mut ops = vec![
            (EDDY, named(notes, "Meeting notes")),
            (TECH, described(notes, "What we said")),
            (TECH, moving(notes, Some(plans))),
        ];
        if !name_first {
            ops.reverse();
        }
        for (account, op) in ops {
            send(&host, account, op).unwrap();
        }
        let row = the_folder(&host, notes).unwrap();
        assert_eq!(row.name, "Meeting notes");
        assert_eq!(row.description, "What we said");
        assert_eq!(row.parent, Some(plans));
        assert_eq!(
            level(&host, Parent::Folder(plans)),
            ["folder Meeting notes"]
        );
        assert_eq!(level(&host, Parent::Top), ["folder Plans"]);
    }
}

#[test]
fn the_later_of_two_places_stands_and_the_entry_sits_in_one_place() {
    let host = host();
    let plans = make(&host, "Plans", None, Spot::Last);
    let notes = make(&host, "Notes", None, Spot::Last);
    send(&host, EDDY, filing(PAGE, Parent::Folder(plans), Spot::Last)).unwrap();
    send(&host, TECH, filing(PAGE, Parent::Folder(notes), Spot::Last)).unwrap();
    assert!(level(&host, Parent::Folder(plans)).is_empty());
    assert_eq!(level(&host, Parent::Folder(notes)), [PAGE]);
}

#[test]
fn a_place_next_to_what_another_just_took_away_is_refused_as_stale() {
    let host = host();
    let plans = make(&host, "Plans", None, Spot::Last);
    let notes = make(&host, "Notes", None, Spot::Last);
    file(&host, PAGE, Parent::Top, Spot::Last).unwrap();
    file(&host, OTHER_PAGE, Parent::Top, Spot::Last).unwrap();

    send(&host, EDDY, moving(notes, Some(plans))).unwrap();
    let beside_notes = Spot::After(Child::Folder(notes));
    let refused = send(&host, TECH, filing(PAGE, Parent::Top, beside_notes)).unwrap_err();
    assert_eq!(refused.code, code::STALE);
    assert_eq!(
        refused.message,
        "\"Notes\" does not sit there now, so nothing goes next to it"
    );

    let drafts = make(&host, "Drafts", None, Spot::Last);
    let beside_notes = || Spot::Before(Child::Folder(notes));
    let moved_there = Op::MoveFolder {
        folder: drafts,
        parent: None,
        spot: beside_notes(),
    };
    let made_there = Op::CreateFolder {
        name: "Ideas".into(),
        description: String::new(),
        parent: None,
        spot: beside_notes(),
    };
    for op in [moved_there, made_there] {
        assert_eq!(send(&host, TECH, op).unwrap_err().code, code::STALE);
    }
    send(&host, TECH, Op::DeleteFolder { folder: drafts }).unwrap();

    let taken_out = Op::Unfile {
        addresses: vec![OTHER_PAGE.into()],
    };
    send(&host, EDDY, taken_out).unwrap();
    let beside_the_page = Spot::Before(Child::Entry(OTHER_PAGE.into()));
    let refused = send(&host, TECH, filing(PAGE, Parent::Top, beside_the_page)).unwrap_err();
    assert_eq!(refused.code, code::STALE);

    send(&host, EDDY, Op::DeleteFolder { folder: notes }).unwrap();
    let beside_the_deleted = Spot::Before(Child::Folder(notes));
    let refused = send(&host, TECH, filing(PAGE, Parent::Top, beside_the_deleted)).unwrap_err();
    assert_eq!(refused.code, code::STALE);
    assert_eq!(level(&host, Parent::Top), ["folder Plans", PAGE]);
}

#[test]
fn a_private_page_taken_out_from_under_another_stays_private() {
    let host = kept::host();
    kept::pages_keeps(&host);
    let folder = kept::kept_folder(&host, kept::ORTHORY);
    let kept_there = || Parent::Folder(folder);
    let out = |address: &str| Op::UnfileKept {
        addresses: vec![address.into()],
    };
    kept::file(&host, kept::ORTHORY, kept::MINE, kept_there()).unwrap();
    let under_it = Parent::Entry(kept::MINE.into());
    kept::file(&host, kept::ORTHORY, kept::BESIDE_IT, under_it).unwrap();

    assert!(kept::send(&host, kept::TECH, out(kept::BESIDE_IT)).is_err());
    for _on_each_device in 0..2 {
        kept::send(&host, kept::ORTHORY, out(kept::BESIDE_IT)).unwrap();
        let now = kept::filed(&host, kept::ORTHORY, kept::BESIDE_IT);
        assert_eq!(now, Some(kept_there()));
        assert_eq!(kept::kept_for(&host, kept::BESIDE_IT), Some(kept::ORTHORY));
    }

    kept::file(&host, kept::TECH, kept::SHARED, Parent::Top).unwrap();
    kept::send(&host, kept::ORTHORY, out(kept::SHARED)).unwrap();
    assert_eq!(kept::filed(&host, kept::TECH, kept::SHARED), None);
}

#[test]
fn a_private_page_moved_under_one_just_shared_stays_private() {
    let host = kept::host();
    kept::pages_keeps(&host);
    let folder = kept::kept_folder(&host, kept::ORTHORY);
    let kept_there = || Parent::Folder(folder);
    kept::file(&host, kept::ORTHORY, kept::MINE, kept_there()).unwrap();
    kept::file(&host, kept::ORTHORY, kept::BESIDE_IT, kept_there()).unwrap();
    let on_the_phone = Op::FileKept {
        filings: vec![Filing {
            address: kept::BESIDE_IT.into(),
            parent: Parent::Entry(kept::MINE.into()),
            spot: Spot::Last,
        }],
    };

    kept::file(&host, kept::ORTHORY, kept::MINE, Parent::Top).unwrap();
    let refused = kept::send(&host, kept::ORTHORY, on_the_phone.clone()).unwrap_err();
    assert_eq!(refused.code, code::STALE);
    assert_eq!(kept::kept_for(&host, kept::BESIDE_IT), Some(kept::ORTHORY));
    assert_eq!(kept::filed(&host, kept::TECH, kept::BESIDE_IT), None);

    kept::file(&host, kept::ORTHORY, kept::MINE, kept_there()).unwrap();
    kept::send(&host, kept::ORTHORY, on_the_phone.clone()).unwrap();
    assert_eq!(kept::kept_for(&host, kept::BESIDE_IT), Some(kept::ORTHORY));
    assert!(kept::send(&host, kept::TECH, on_the_phone).is_err());
}
