//! The rules both designs read, without a screen: who writes where, what a
//! form commits, when bytes are text or a picture, and how a desktop lays
//! its pages out.
use std::collections::BTreeMap;

use files::{BlobId, Change, Content, EntryRow, NodeRow, Ownership, Party};
use view::TextField;
use view::prelude::Loadable;

use crate::Files;
use crate::state::{Folder, Guard, Opened, Reader, child_of, file_glyph, name_of, parent_of};
use crate::tests::{PNG, file, founded_roots};
use crate::upload::{puts, sent, uploads};
use crate::words;
use crate::write::{Form, ListChoice, Write, built, files_of, names_in, write_list};
use view::file_preview::{Preview, Shows};
use view::methods::{BlobBody, NewBlob, Picked};

const DEV: u64 = 7;
const ADA: u64 = 8;

fn dev() -> Reader {
    Reader {
        account: Some(DEV),
        folder: Loadable::Ready(Some("/home/dev".into())).into(),
    }
}

fn folder(path: &str, guard: Option<Guard>) -> Folder {
    Folder {
        path: path.into(),
        base: None,
        entries: Default::default(),
        pages: 1,
        goes_on: false,
        guard,
        sealed: None,
        marks: Default::default(),
    }
}

fn form(write: Write, name: &str, text: &str, message: &str) -> Form {
    let mut form = Form::new(write, None, Default::default(), None);
    form.name = TextField::new(name);
    form.text = TextField::new(text);
    form.message = TextField::new(message);
    form
}

fn one(built: Result<(String, Vec<Change>), String>) -> (String, [Change; 1]) {
    let (message, changes) = built.unwrap();
    let changes: [Change; 1] = changes.try_into().expect("one change");
    (message, changes)
}

fn opened(bytes: &[u8], whole: bool) -> Opened {
    Opened {
        path: "/shared/a".into(),
        changed: None,
        entry: Some(EntryRow {
            path: "/shared/a".into(),
            node: NodeRow::File {
                file: abi::BlobId::Sha256([0; 32]),
                size: 1 << 20,
                exec: false,
            },
            meta: BTreeMap::new(),
        }),
        bytes: bytes.to_vec(),
        whole,
        sealed: None,
        zip: None,
        drawn: None,
        guard: None,
        doc: None,
        chunks: None,
    }
}

#[test]
fn what_is_made_where_no_guard_covers_is_anyones_to_write() {
    for path in [
        "/",
        "/shared",
        "/shared/team/notes",
        "/home/ada",
        "/elsewhere",
    ] {
        let children = folder(path, Some(Guard::default())).children();
        assert_eq!(children, Guard::default(), "{path}");
        assert!(dev().writes(&children), "{path}");
    }
    assert_eq!(folder("/", None).children(), Guard::default());
}

#[test]
fn only_a_root_with_folders_beneath_it_holds_namespace_roots() {
    let mut files = Files::default();
    assert!(
        files.holds_roots(&folder("/elsewhere", None)),
        "roots not read yet offer nothing"
    );
    files.roots = Loadable::Ready(founded_roots()).into();
    assert!(files.holds_roots(&folder("/home", None)));
    for path in ["/", "/shared", "/home/ada", "/home/ada/docs", "/elsewhere"] {
        assert!(!files.holds_roots(&folder(path, None)), "{path}");
    }
}

#[test]
fn a_guard_over_a_folder_decides_by_its_policy_for_what_is_made_in_it() {
    let admitted = Guard {
        at: Some("/home/ada/team".into()),
        admits: Some(true),
        owner: Some(Party::Account(ADA)),
    };
    let children = folder("/home/ada/team/plans", Some(admitted.clone())).children();
    assert_eq!(children, admitted);
    assert!(
        dev().writes(&children),
        "the policy admits dev, though the home is ada's"
    );
    let refused = Guard {
        admits: Some(false),
        ..admitted
    };
    assert!(!dev().writes(&folder("/shared/ada", Some(refused)).children()));
    let unrecorded = Guard {
        at: Some("/shared/old".into()),
        admits: None,
        owner: None,
    };
    assert!(
        dev().writes(&unrecorded),
        "a guard with no record keeps no one out"
    );
}

#[test]
fn only_a_paths_owner_by_files_rule_may_guard_it() {
    let mine = Guard {
        owner: Some(Party::Account(DEV)),
        ..Guard::default()
    };
    assert!(dev().owns(&mine));
    let chats = Guard {
        owner: Some(Party::Program("chat".into())),
        ..Guard::default()
    };
    assert!(!dev().owns(&chats));
    assert!(!Reader::default().owns(&mine));
}

#[test]
fn a_reader_signed_out_writes_nothing() {
    let nobody = Reader::default();
    assert!(!nobody.writes(&Guard::default()));
}

#[test]
fn a_reader_identity_names_no_way_writes_where_anyone_may() {
    let unnamed = Reader {
        account: Some(DEV),
        folder: Loadable::Ready(None).into(),
    };
    assert!(unnamed.writes(&Guard::default()));
}

#[test]
fn a_new_file_or_folder_sets_the_write_list_picked_once_it_is_made() {
    let new_file = Write::NewFile {
        folder: "/shared".into(),
    };
    let new_folder = Write::NewFolder {
        folder: "/shared".into(),
    };
    let picked = |write: Write, list: ListChoice, writers: Vec<Party>| {
        let mut form = form(write, "x", "", "");
        form.list = list;
        form.writers = writers;
        let (_, changes) = built(&form)?;
        assert_eq!(changes.len(), 1, "the commit makes the path alone");
        write_list(&form)
    };
    let set = |list: Ownership| ("/shared/x".to_owned(), list);
    assert_eq!(
        picked(new_file.clone(), ListChoice::AsItsFolder, Vec::new()),
        Ok(None),
        "no list of its own"
    );
    assert_eq!(
        picked(new_file, ListChoice::OnlyMe, Vec::new()),
        Ok(Some(set(Ownership::Owner)))
    );
    assert_eq!(
        picked(new_folder.clone(), ListChoice::Anyone, Vec::new()),
        Ok(Some(set(Ownership::Anyone)))
    );
    let writers = vec![Party::Account(9), Party::Program(files::PROGRAM.into())];
    assert_eq!(
        picked(new_folder, ListChoice::Listed, writers.clone()),
        Ok(Some(set(Ownership::Listed(writers))))
    );
    assert_eq!(names_in(" ada lovelace, 9 ,, "), ["ada lovelace", "9"]);
    assert!(names_in(" , ").is_empty());
    let mut rename = form(
        Write::Rename {
            path: "/shared/a".into(),
        },
        "/shared/b",
        "",
        "",
    );
    rename.list = ListChoice::OnlyMe;
    assert_eq!(
        write_list(&rename),
        Ok(None),
        "only a new path takes a list"
    );
}

#[test]
fn a_new_folder_is_made_by_its_name_in_the_folder_on_screen() {
    let write = Write::NewFolder {
        folder: "/home/dev".into(),
    };
    let (message, [change]) = one(built(&form(write, " docs ", "", "")));
    assert_eq!(
        change,
        Change::Mkdir {
            path: "/home/dev/docs".into()
        }
    );
    assert_eq!(
        message, "Create docs",
        "an empty message says what the change does"
    );
}

fn one_chunk(size: u64) -> Content {
    Content::Chunks {
        size,
        chunks: vec![BlobId::Sha256([7; 32])],
    }
}

#[test]
fn a_new_file_in_the_root_puts_its_text_then_names_it_with_the_typed_message() {
    let write = Write::NewFile { folder: "/".into() };
    let mut form = form(write, "a.txt", "line", "First file");
    assert_eq!(
        files_of(&form),
        [vec![NewBlob {
            kind: files::CHUNK.into(),
            body: BlobBody::Bytes(b"line".to_vec()),
        }]],
        "the text goes up as a chunk, apart from the commit"
    );
    form.contents.push(one_chunk(4));
    let (message, [change]) = one(built(&form));
    assert_eq!(message, "First file");
    assert_eq!(
        change,
        Change::Put {
            path: "/a.txt".into(),
            exec: false,
            meta: BTreeMap::new(),
            content: one_chunk(4),
        }
    );
}

#[test]
fn a_name_that_is_empty_or_holds_a_slash_builds_nothing() {
    let new = |name: &str| {
        let write = Write::NewFolder {
            folder: "/shared".into(),
        };
        built(&form(write, name, "", "")).unwrap_err()
    };
    assert_eq!(new("  "), say!(name_it));
    assert_eq!(new("a/b"), say!(name_has_no_rename_it));
    assert!(
        new("..").contains(".."),
        "files' own words for a path it refuses"
    );
}

#[test]
fn an_edit_keeps_the_files_mode_and_metadata() {
    let meta = BTreeMap::from([("type".to_owned(), "text/markdown".to_owned())]);
    let write = Write::Edit {
        path: "/shared/run.sh".into(),
        exec: true,
        meta: meta.clone(),
    };
    let mut form = form(write, "", "echo hi", "");
    form.contents.push(one_chunk(7));
    let (_, [change]) = one(built(&form));
    assert_eq!(
        change,
        Change::Put {
            path: "/shared/run.sh".into(),
            exec: true,
            meta,
            content: one_chunk(7),
        }
    );
}

#[test]
fn a_rename_to_where_it_is_or_to_no_path_builds_nothing() {
    let rename = |to: &str| {
        let write = Write::Rename {
            path: "/shared/a".into(),
        };
        built(&form(write, to, "", ""))
    };
    assert_eq!(rename("/shared/a").unwrap_err(), say!(it_is_at_that_path));
    assert!(rename("b").unwrap_err().contains("absolute"));
    let (message, [change]) = one(rename("/home/dev/a"));
    assert_eq!(
        change,
        Change::Move {
            from: "/shared/a".into(),
            to: "/home/dev/a".into()
        }
    );
    assert_eq!(message, "Move /shared/a to /home/dev/a");
}

#[test]
fn a_folder_made_at_a_files_path_is_no_file_to_show_or_write() {
    let mut now_a_folder = opened(b"", true);
    now_a_folder.entry = Some(EntryRow {
        path: "/shared/a".into(),
        node: NodeRow::Dir { entries: 0 },
        meta: BTreeMap::new(),
    });
    assert!(now_a_folder.file().is_none());
    assert!(!now_a_folder.editable());
}

#[test]
fn a_read_cut_inside_a_character_is_text_up_to_it() {
    let cut = opened(&[b'a', 0xc3], false);
    assert_eq!(cut.text(), Some("a"));
    assert!(!cut.editable(), "a file read in part is not edited here");
}

#[test]
fn bytes_that_are_not_utf8_are_not_text() {
    assert_eq!(opened(&[0xff, 0xfe], true).text(), None);
    let whole_but_broken = opened(&[b'a', 0xc3], true);
    assert_eq!(whole_but_broken.text(), None);
    assert!(opened(b"plain", true).editable());
}

#[test]
fn a_path_is_named_by_its_last_segment_and_made_in_its_folder() {
    assert_eq!(name_of("/home/dev/notes.txt"), "notes.txt");
    assert_eq!(name_of("/"), "/");
    assert_eq!(child_of("/", "shared"), "/shared");
    assert_eq!(child_of("/shared", "a"), "/shared/a");
    assert_eq!(parent_of("/home/dev/notes.txt"), "/home/dev");
    assert_eq!(parent_of("/shared"), "/");
}

#[test]
fn a_picture_is_known_by_its_first_bytes_and_is_never_text() {
    let shows = Shows::default();
    let picture = opened(&PNG, true);
    assert_eq!(picture.holds(shows), Preview::Picture);
    assert_eq!(picture.text(), None);
    assert!(
        !picture.editable(),
        "a picture's bytes are not edited as text"
    );
    assert_eq!(opened(b"plain", true).holds(shows), Preview::Text);
    assert_eq!(opened(&[0xff, 0xfe], true).holds(shows), Preview::File);
}

#[test]
fn an_svg_draws_where_the_host_draws_one_and_its_source_stays_text() {
    let svg = opened(br#"<svg viewBox="0 0 4 3"/>"#, true);
    assert_eq!(svg.holds(Shows { svg: true }), Preview::Picture);
    assert_eq!(svg.holds(Shows::default()), Preview::Text);
    assert!(svg.text().is_some(), "its code stays one press away");
}

#[test]
fn a_listed_file_is_known_by_its_name() {
    assert_eq!(file_glyph("cat.JPG"), "image");
    assert_eq!(file_glyph("plan.svg"), "image");
    assert_eq!(file_glyph("notes.md"), "file-text");
    assert_eq!(file_glyph("archive.zip"), "file");
    assert_eq!(file_glyph(".png"), "file", "a dotfile has no extension");
    assert_eq!(file_glyph("README"), "file");
}

fn picked(name: &str, size: u64) -> Picked {
    Picked {
        name: name.into(),
        size,
        file: 0,
    }
}

fn listed(path: &str, node: NodeRow) -> EntryRow {
    EntryRow {
        path: path.into(),
        node,
        meta: Default::default(),
    }
}

#[test]
fn an_upload_puts_each_file_it_sends_as_chunks_read_from_the_device() {
    let chunk = files::CHUNK_SIZE;
    let listed = [
        listed("/shared/old.txt", file()),
        listed("/shared/photos", NodeRow::Dir { entries: 1 }),
    ];
    let uploads = uploads(
        "/shared",
        vec![
            picked("a.png", 700 << 10),
            picked("b.png", 700 << 10),
            picked("big.mov", 2 * chunk + 1),
            picked("huge.mov", (32 << 20) + 1),
            picked("old.txt", 3),
            picked("photos", 3),
            picked("a.png", 1),
        ],
        &listed,
    );
    let paths: Vec<_> = uploads.iter().map(|upload| upload.path.clone()).collect();
    assert_eq!(paths[0], Ok("/shared/a.png".into()));
    assert_eq!(paths[3], Ok("/shared/huge.mov".into()));
    assert_eq!(paths[5], Err(words::held_by(&listed[1].node)));
    assert_eq!(paths[6], Err(say!(picked_twice_only_first_goes).into()));
    assert!(uploads[4].replaces && !uploads[0].replaces && !uploads[5].replaces);
    let names = ["a.png", "b.png", "big.mov", "huge.mov", "old.txt"];
    assert_eq!(sent(&uploads), names);
    let big = |offset: u64, len: u64| NewBlob {
        kind: files::CHUNK.into(),
        body: BlobBody::Picked {
            file: 0,
            offset,
            len,
        },
    };
    assert_eq!(
        uploads[2].blobs(),
        [big(0, chunk), big(chunk, chunk), big(2 * chunk, 1)],
        "a chunk per CHUNK_SIZE of it, read by the host"
    );
    let puts = puts(&uploads, |index| one_chunk(index as u64)).unwrap();
    let put: Vec<_> = puts
        .iter()
        .map(|change| match change {
            Change::Put { path, content, .. } => (path.as_str(), content.clone()),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        put,
        [
            ("/shared/a.png", one_chunk(0)),
            ("/shared/b.png", one_chunk(1)),
            ("/shared/big.mov", one_chunk(2)),
            ("/shared/huge.mov", one_chunk(3)),
            ("/shared/old.txt", one_chunk(4)),
        ],
        "each file it sends, named by its own content"
    );
}

#[test]
fn an_upload_with_nothing_to_send_builds_no_commit() {
    let uploads = uploads("/shared", vec![picked("a/b", 1)], &[]);
    assert!(uploads[0].path.is_err(), "a name with a slash is no name");
    assert_eq!(
        puts(&uploads, |_| unreachable!("no file is sent")),
        Err(say!(none_of_these_files_can).into())
    );
    assert_eq!(words::uploads(&["a.png"]), "Upload a.png");
    assert_eq!(words::uploads(&["a.png", "b.png"]), "Upload 2 files");
}

#[test]
fn a_link_and_a_copy_are_made_at_the_path_typed_and_say_so_in_history() {
    let link = Write::Link {
        path: "/shared/a.txt".into(),
    };
    let copy = Write::Copy {
        path: "/shared/a.txt".into(),
        exec: true,
    };
    let to = "/home/dev/a.txt";
    let (message, [change]) = one(built(&form(link.clone(), to, "", "")));
    assert_eq!(message, "Link /home/dev/a.txt to /shared/a.txt");
    assert_eq!(
        change,
        Change::Symlink {
            path: to.into(),
            target: "/shared/a.txt".into()
        }
    );
    let (message, [change]) = one(built(&form(copy.clone(), to, "", "")));
    assert_eq!(message, "Copy /shared/a.txt to /home/dev/a.txt");
    assert!(
        matches!(&change, Change::Put { path, exec: true, .. } if path == to),
        "{change:?}"
    );
    for write in [link, copy] {
        let refused = |to: &str| built(&form(write.clone(), to, "", "")).unwrap_err();
        assert_eq!(refused("/shared/a.txt"), say!(it_is_at_that_path));
        assert!(refused("b").contains("absolute"));
    }
}
