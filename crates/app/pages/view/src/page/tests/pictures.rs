//! Pictures put in a page as a person puts them there: picked from the slash menu, pasted, or let go
//! over a line; and what their places hold while the files go up, once they stand in files, and
//! where they never come to.
use std::cell::RefCell;

use files_trait::{BlobId, Change, Snapshot};
use pages::{BlockEdit, BlockId, Kind, Op};
use resource_trait::before::Access;
use resource_trait::{Posting, Readers};
use view::design::Sent;
use view::methods::{
    BlobGet, ClipboardFiles, FilePick, FileRead, FileRelease, OpPut, Pasted, Pick, Picked, Putting,
    Query as Asked,
};
use view::wire::{ImageData, Node};

use super::left::{goes_to, refuses};
use super::two_writers::{ADA, BO, Desk, Net, SHARED, put};
use super::*;
use crate::hand::field_id;

type Files = Submit<files_trait::Asked>;
type Laid = (Kind, String);

const PAPER: &str = "pages-paper";
const OTHER: PageId = 4;
const CHUNK: [u8; 32] = [9; 32];
const BEFORE: &str = "one ";

/// The snapshot files answers a commit with.
fn stands_from() -> Snapshot {
    Snapshot::named(BlobId::Sha256([5; 32]))
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    png.extend(13u32.to_be_bytes());
    png.extend(b"IHDR");
    png.extend(width.to_be_bytes());
    png.extend(height.to_be_bytes());
    png
}

fn image(url: &str) -> Kind {
    Kind::Image { url: url.into() }
}

fn line(words: &str) -> Laid {
    (Kind::Paragraph, words.to_owned())
}

fn place_of(name: &str) -> Laid {
    (image(""), name.to_owned())
}

fn filed() -> Submitted {
    Submitted::Applied {
        frame: FRAME,
        until: UNTIL,
        output: borsh::to_vec(&stands_from()).expect("a snapshot's id"),
    }
}

/// Files holding a picture at every path a page names.
fn holds_every_picture(query: files_trait::Query) -> Result<files_trait::Reply, view::host::Error> {
    let size = png(4, 3).len() as u64;
    match query {
        files_trait::Query::Begins { .. } => {
            Ok(files_trait::Reply::Contents(files_trait::Contents {
                snapshot: stands_from(),
                bytes: png(4, 3),
                ends: true,
            }))
        }
        files_trait::Query::Stands { path } => {
            let entry = files_trait::EntryInfo {
                path,
                node: files_trait::Node::File {
                    file: BlobId::Sha256([6; 32]),
                    size,
                    exec: false,
                },
                meta: Default::default(),
            };
            Ok(files_trait::Reply::Stood(files_trait::Stood {
                snapshot: None,
                entry: Some(entry),
            }))
        }
        files_trait::Query::Held { .. } => Ok(files_trait::Reply::Held(Some(files_trait::Held {
            size,
            meta: Default::default(),
            sealed: false,
            pieces: vec![files_trait::Piece {
                blob: BlobId::Sha256(CHUNK),
                len: size,
            }],
        }))),
        _ => Err(view::host::malformed("not asked in this test".to_owned())),
    }
}

/// Ada in a page, with files the host holds for her and the network's to put them in.
struct Studio {
    net: Net,
    ada: Desk,
    given: Rc<RefCell<Vec<Vec<u8>>>>,
}

impl Studio {
    fn holding(blocks: Vec<BlockEdit>) -> Self {
        Studio::on(Net::holding(blocks))
    }

    fn of(words: &[&str]) -> Self {
        Studio::on(Net::of(words))
    }

    fn on(net: Net) -> Self {
        let mut ada = Desk::of(&net, ADA);
        ada.cx.simulate_resize(1800., 1000.);
        ada.cx.run_until_parked();
        let given: Rc<RefCell<Vec<Vec<u8>>>> = Rc::default();
        let host = ada.cx.host();
        host.ends::<OpPut>(|put| Ok(Putting::Held(vec![CHUNK; put.blobs.len()])));
        host.handle::<Files>(|_| Ok(filed()));
        host.handle::<Asked<files_trait::Asked>>(holds_every_picture);
        host.handle::<BlobGet>(|_| Ok(Some(png(4, 3))));
        let studio = Studio { net, ada, given };
        studio.reads_files();
        studio
    }

    fn reads_files(&self) {
        let given = self.given.clone();
        self.ada.cx.host().handle::<FileRead>(move |read| {
            let files = given.borrow();
            let from = read.offset as usize;
            Ok(files[read.file as usize][from..from + read.len as usize].to_vec())
        });
    }

    fn file(&self, name: &str, bytes: Vec<u8>) -> Picked {
        let mut given = self.given.borrow_mut();
        let picked = Picked {
            name: name.to_owned(),
            size: bytes.len() as u64,
            file: given.len() as u64,
        };
        given.push(bytes);
        picked
    }

    fn photo(&self, name: &str) -> Picked {
        self.file(name, png(4, 3))
    }

    fn will_pick(&self, files: Vec<Picked>) {
        (self.ada.cx.host()).handle::<FilePick>(move |_| Ok(files.clone()));
    }

    /// Asks for a picture from the slash menu, in a line that says `BEFORE` in front of it.
    fn asks_from_the_menu(&mut self, block: BlockId) {
        for typed in ["", "/", "/image"] {
            self.ada.types(block, &format!("{BEFORE}{typed}"));
        }
        self.ada.presses(block, "enter");
    }

    fn picks(&mut self, block: BlockId, files: Vec<Picked>) {
        self.will_pick(files);
        self.asks_from_the_menu(block);
    }

    fn pastes(&mut self, block: BlockId, files: Vec<Picked>, text: &'static str) {
        (self.ada.cx.host()).handle::<ClipboardFiles>(move |_| {
            Ok(Pasted {
                files: files.clone(),
                text: text.to_owned(),
            })
        });
        self.ada.presses_at(block, 0, "ctrl-v");
    }

    fn lets_go_over(&mut self, over: &str, files: Vec<Picked>) {
        self.ada.cx.simulate_file_drop(over, files);
        self.ada.cx.run_until_parked();
    }

    /// The network holds another page for Ada to go to.
    fn has_another_page(&self) {
        let another = Op::CreatePage {
            page: OTHER,
            place: Place::Shared,
            parent: None,
            title: "Notes".into(),
        };
        self.net.send(ADA, another).expect("the page is made");
    }

    /// Only Ada opens the page from now on.
    fn keeps_the_page_to_ada(&mut self) {
        self.has_access(Access {
            readers: Readers::Peers(vec![ADA]),
            ..Access::OPEN
        });
    }

    fn has_access(&mut self, access: Access) {
        let net = self.net.clone();
        let host = self.ada.cx.host();
        host.handle::<Asked<pages::Pages>>(move |query| match query {
            Query::Discussable { .. } => Ok(Reply::Discussable(Some(access.clone()))),
            query => net.tells(ADA, query),
        });
        self.ada.hears();
    }

    fn laid(&self) -> Vec<Laid> {
        let page = self.net.tree();
        let blocks = page.children(None).iter().map(|id| &page.nodes()[id]);
        blocks
            .map(|node| (node.kind.clone(), node.text.clone()))
            .collect()
    }

    fn blocks(&self) -> Vec<BlockId> {
        self.net.tree().children(None).to_vec()
    }

    /// The pictures of the page, each with where it stands in files.
    fn pictures(&self) -> Vec<(BlockId, String)> {
        let page = self.net.tree();
        let pictures = page.children(None).iter().filter_map(|id| {
            let Kind::Image { url } = &page.nodes()[id].kind else {
                return None;
            };
            Some((*id, url.clone()))
        });
        pictures.collect()
    }

    fn place(&self) -> BlockId {
        let pictures = self.pictures();
        let [(place, _)] = pictures.as_slice() else {
            panic!("one picture, not {pictures:?}");
        };
        *place
    }

    fn commits(&self) -> Vec<(Option<Snapshot>, Vec<Change>)> {
        let ops = self.ada.cx.host().requests::<Files>().into_iter();
        let commits = ops.map(|op| {
            let files_trait::Op::Commit(files_trait::Commit { base, changes, .. }) = op;
            (base, changes)
        });
        commits.collect()
    }

    fn note(&self) -> Option<String> {
        self.ada.pages.read(Pages::said_last)
    }

    fn went(&self, place: BlockId) -> Option<Sent> {
        let went = |view: &Pages| view.upload_to(place)?.went();
        self.ada.pages.read(went)
    }

    fn let_go(&self) -> Vec<Vec<u64>> {
        self.ada.cx.host().requests::<FileRelease>()
    }

    fn says(&self, words: &str) -> bool {
        let texts = self.ada.cx.texts();
        texts.iter().any(|text| text.contains(words))
    }
}

fn part(block: BlockId, part: &str) -> String {
    format!("pages-image-{block}-{part}")
}

#[test]
fn a_picture_picked_from_the_menu_goes_up_in_its_place_and_the_writer_goes_on_under_it() {
    let mut studio = Studio::of(&["one", "two"]);
    let put = studio.ada.cx.host().feeds::<OpPut>();
    let cat = studio.photo("cat.png");
    let size = cat.size;
    studio.picks(5, vec![cat]);
    let laid = [line(BEFORE), place_of("cat.png"), line(""), line("two")];
    assert_eq!(studio.laid(), laid);
    let asked = studio.ada.cx.host().requests::<FilePick>();
    assert_eq!(asked, [Pick { multiple: true }]);
    let below = field_id(studio.blocks()[2]);
    assert_eq!(studio.ada.types_in(), Some(below.as_str()));
    let place = studio.place();
    assert_eq!(studio.went(place), Some(Sent::Share(0.)));
    let upload = part(place, "upload");
    let named = studio.ada.cx.interactivity(&upload).aria.label.as_deref();
    assert_eq!(named, Some(words::going_up("cat.png").as_str()));
    put.send(Putting::Sent(size / 2));
    studio.ada.cx.run_until_parked();
    let is_part_way = |went: Option<Sent>| matches!(went, Some(Sent::Share(share)) if (0.1..0.9).contains(&share));
    assert!(is_part_way(studio.went(place)));
    assert!(studio.commits().is_empty());
    put.send(Putting::Held(vec![CHUNK]));
    studio.ada.cx.run_until_parked();
    let pictures = studio.pictures();
    let url = &pictures[0].1;
    assert!(
        url.starts_with("/pages/3/") & url.ends_with("/cat.png"),
        "{url}"
    );
    let commits = studio.commits();
    let [(None, changes)] = commits.as_slice() else {
        panic!("one commit over nothing, not {commits:?}");
    };
    let [
        Change::Put {
            path,
            meta,
            size: put,
            blobs,
            ..
        },
    ] = changes.as_slice()
    else {
        panic!("one file, not {changes:?}");
    };
    assert_eq!(path, url);
    assert_eq!(
        (*put, blobs.as_slice()),
        (size, &[BlobId::Sha256(CHUNK)][..])
    );
    let said = ["name", "content-type", "source.page"].map(|key| meta[key].as_str());
    assert_eq!(said, ["cat.png", "image/png", "3"]);
    assert_eq!(studio.let_go(), [[0]]);
    let shown = studio.ada.cx.node(&format!("pages-image-{place}"));
    assert!(matches!(
        shown,
        Node::Image {
            data: Some(ImageData::Blobs(_)),
            ..
        }
    ));
    studio.ada.stands_as(&studio.net);
}

#[test]
fn pictures_pasted_in_an_empty_line_take_its_place_one_under_the_other() {
    let mut studio = Studio::of(&["one", "", "two"]);
    let pictures = ["a.png", "b.png"].map(|name| studio.photo(name));
    studio.pastes(6, pictures.to_vec(), "");
    let laid = studio.laid();
    let said: Vec<&str> = laid.iter().map(|(_, words)| words.as_str()).collect();
    assert_eq!(said, ["one", "a.png", "b.png", "", "two"]);
    let pictures = studio.pictures();
    assert_eq!((pictures.len(), pictures[0].0), (2, 6));
    assert!(pictures.iter().all(|(_, url)| !url.is_empty()));
    assert_ne!(pictures[0].1, pictures[1].1);
    studio.ada.stands_as(&studio.net);
}

#[test]
fn words_win_over_a_picture_pasted_with_them_but_not_the_name_of_its_file() {
    let mut studio = Studio::of(&["one", ""]);
    let of_the_words = studio.photo("image.png");
    studio.pastes(6, vec![of_the_words], "tea at four");
    assert_eq!(studio.laid(), [line("one"), line("tea at four")]);
    assert_eq!(studio.let_go(), [[0]]);
    let mut studio = Studio::of(&["one", ""]);
    let named = studio.photo("cat.png");
    studio.pastes(6, vec![named], "cat.png");
    assert_eq!(studio.place(), 6);
}

#[test]
fn a_file_that_is_no_picture_is_named_and_leaves_no_place() {
    let mut studio = Studio::of(&["one", "two"]);
    let paper = |studio: &Studio| studio.file("notes.pdf", b"%PDF-1.7".to_vec());
    let said = words::not_pictures(&["notes.pdf".to_owned()]);
    let pasted = paper(&studio);
    studio.pastes(5, vec![pasted], "");
    assert_eq!(studio.laid(), [line("one"), line("two")]);
    assert_eq!(studio.note(), Some(said.clone()));
    assert!(studio.ada.cx.has_text(&said));
    let picked = vec![paper(&studio), studio.photo("cat.png")];
    studio.picks(5, picked);
    assert_eq!(studio.pictures().len(), 1);
    assert_eq!(studio.note(), Some(said));
    assert_eq!(studio.let_go().len(), 3);
}

#[test]
fn a_picture_let_go_over_a_line_stands_under_it_and_the_writer_stays_where_they_were() {
    let mut studio = Studio::of(&["one", "two"]);
    studio.ada.writes_in(6);
    let cat = studio.photo("cat.png");
    studio.lets_go_over("pages-line-5", vec![cat]);
    let place = studio.place();
    assert_eq!(studio.blocks(), [5, place, 6]);
    assert_eq!(studio.ada.types_in(), Some(field_id(6).as_str()));
    let dog = studio.photo("dog.png");
    studio.lets_go_over(PAPER, vec![dog]);
    let last = studio.laid().pop().map(|(_, words)| words);
    assert_eq!(last.as_deref(), Some("dog.png"));
    assert_eq!(studio.ada.types_in(), Some(field_id(6).as_str()));
}

#[test]
fn a_picture_let_go_over_the_empty_line_being_written_in_takes_its_place() {
    let mut studio = Studio::of(&["one", "", "two"]);
    studio.ada.writes_in(6);
    let cat = studio.photo("cat.png");
    studio.lets_go_over("pages-line-6", vec![cat]);
    let blocks = studio.blocks();
    assert_eq!((blocks.len(), studio.place()), (4, 6));
    assert_eq!(studio.ada.types_in(), Some(field_id(blocks[2]).as_str()));
}

#[test]
fn a_picture_let_go_over_an_empty_table_stands_under_all_of_it() {
    let table = Kind::Table {
        aligns: vec![String::new()],
    };
    let mut studio = Studio::holding(vec![
        put(5, None, None, table, ""),
        put(10, Some(5), None, Kind::Row, ""),
        put(11, Some(10), None, Kind::Cell, ""),
        put(20, Some(5), Some(10), Kind::Row, ""),
        put(21, Some(20), None, Kind::Cell, ""),
        put(6, None, Some(5), Kind::Paragraph, "after"),
    ]);
    let cat = studio.photo("cat.png");
    studio.lets_go_over("pages-line-5-10", vec![cat]);
    let place = studio.place();
    assert_eq!(studio.blocks(), [5, place, 6]);
    assert_eq!(studio.net.tree().children(Some(5)), [10, 20]);
}

#[test]
fn a_picture_that_does_not_go_up_says_why_in_its_place_and_another_is_chosen_there() {
    let mut studio = Studio::of(&["one", "two"]);
    let why = "no node took the bytes";
    (studio.ada.cx.host()).ends::<OpPut>(move |_| Err(view::host::Error::new("unavailable", why)));
    let cat = studio.photo("cat.png");
    studio.picks(5, vec![cat]);
    let place = studio.place();
    assert!(
        studio.says("cat.png did not go up"),
        "{:?}",
        studio.ada.cx.texts()
    );
    assert_eq!(studio.let_go(), [[0]]);
    assert!(studio.commits().is_empty());
    let bo = Desk::of(&studio.net, BO);
    assert!(bo.cx.has_text(&words::NO_PICTURE_YET));
    (studio.ada.cx.host()).ends::<OpPut>(|_| Ok(Putting::Held(vec![CHUNK])));
    let dog = studio.photo("dog.png");
    studio.will_pick(vec![dog]);
    studio.ada.cx.simulate_click(&part(place, "choose"));
    studio.ada.cx.run_until_parked();
    let asked = studio.ada.cx.host().requests::<FilePick>().pop();
    assert_eq!(asked, Some(Pick { multiple: false }));
    let pictures = studio.pictures();
    let [(there, url)] = pictures.as_slice() else {
        panic!("one picture, not {pictures:?}");
    };
    assert_eq!(*there, place);
    assert!(url.ends_with("/dog.png"), "{url}");
    let laid = [
        line(BEFORE),
        (image(url), "dog.png".to_owned()),
        line(""),
        line("two"),
    ];
    assert_eq!(studio.laid(), laid);
}

#[test]
fn a_put_cut_off_before_the_network_held_the_picture_says_so() {
    let mut studio = Studio::of(&["one", "two"]);
    let put = studio.ada.cx.host().feeds::<OpPut>();
    let cat = studio.photo("cat.png");
    studio.picks(5, vec![cat]);
    put.close();
    studio.ada.cx.run_until_parked();
    let said = words::did_not_go_up("cat.png", &words::PUT_CLOSED);
    assert!(studio.ada.cx.has_text(&said), "{:?}", studio.ada.cx.texts());
}

#[test]
fn a_place_taken_out_while_its_picture_goes_up_ends_it_and_files_hears_of_none() {
    for by_undo in [true, false] {
        let mut studio = Studio::of(&["one", "two"]);
        let put = studio.ada.cx.host().feeds::<OpPut>();
        let cat = studio.photo("cat.png");
        studio.picks(5, vec![cat]);
        assert!(put.subscribed());
        match by_undo {
            true => studio.ada.undoes(),
            false => {
                let below = studio.blocks()[2];
                studio.ada.presses(below, "backspace");
                studio.ada.cx.simulate_key_down(PAPER, "backspace");
                studio.ada.cx.run_until_parked();
            }
        }
        assert_eq!(studio.laid(), [line(BEFORE), line("two")], "{by_undo}");
        assert!(!put.subscribed(), "{by_undo}");
        assert_eq!(studio.let_go(), [[0]], "{by_undo}");
        assert!(studio.commits().is_empty(), "{by_undo}");
    }
}

#[test]
fn a_picture_whose_place_goes_while_files_takes_it_is_taken_out_of_files_again() {
    let mut studio = Studio::of(&["one", "two"]);
    let host = studio.ada.cx.host();
    host.never::<Files>();
    let cat = studio.photo("cat.png");
    studio.picks(5, vec![cat]);
    studio.ada.undoes();
    host.handle::<Files>(|_| Ok(filed()));
    host.answer_held::<Files>();
    studio.ada.cx.run_until_parked();
    let commits = studio.commits();
    let [(None, made), (Some(base), gone)] = commits.as_slice() else {
        panic!("one in and out again, not {commits:?}");
    };
    let [Change::Put { path, .. }] = made.as_slice() else {
        panic!("one file, not {made:?}");
    };
    assert_eq!(*base, stands_from());
    let taken = Change::Remove { path: path.clone() };
    assert_eq!(*gone, [taken]);
    assert_eq!(studio.laid(), [line(BEFORE), line("two")]);
}

#[test]
fn a_picture_lands_in_a_page_left_since_and_one_that_stops_there_says_so_where_the_reader_is() {
    for lands in [true, false] {
        let mut studio = Studio::of(&["one", "two"]);
        studio.has_another_page();
        let put = studio.ada.cx.host().feeds::<OpPut>();
        let cat = studio.photo("cat.png");
        studio.picks(5, vec![cat]);
        let place = studio.place();
        goes_to(&mut studio.ada.cx, &studio.ada.pages, OTHER);
        assert!(put.subscribed());
        match lands {
            true => put.send(Putting::Held(vec![CHUNK])),
            false => put.end_refused("unavailable", "no node took the bytes"),
        }
        studio.ada.cx.run_until_parked();
        let has_landed = |studio: &Studio| !studio.pictures()[0].1.is_empty();
        assert_eq!(has_landed(&studio), lands);
        let said = studio.note().unwrap_or_default();
        assert_eq!(said.contains("cat.png did not go up to "), !lands, "{said}");
        assert!(studio.ada.pages.read(|view| view.left.is_empty()));
        goes_to(&mut studio.ada.cx, &studio.ada.pages, SHARED);
        let shown = match lands {
            true => format!("pages-image-{place}"),
            false => part(place, "choose"),
        };
        assert!(studio.ada.cx.find(&shown).is_some(), "{lands}");
    }
}

#[test]
fn a_picture_chosen_for_a_page_left_before_the_picker_answered_is_said_to_go_nowhere() {
    let mut studio = Studio::of(&["one", "two"]);
    studio.has_another_page();
    let host = studio.ada.cx.host();
    host.never::<FilePick>();
    studio.asks_from_the_menu(5);
    goes_to(&mut studio.ada.cx, &studio.ada.pages, OTHER);
    let cat = studio.photo("cat.png");
    studio.will_pick(vec![cat]);
    host.answer_held::<FilePick>();
    studio.ada.cx.run_until_parked();
    let said = words::left_before(&["cat.png".to_owned()]);
    assert_eq!(studio.note(), Some(said));
    assert_eq!(studio.let_go(), [[0]]);
    assert_eq!(studio.laid(), [line(BEFORE), line("two")]);
}

#[test]
fn a_picture_taken_back_and_made_again_stands_where_it_stood_in_files() {
    let mut studio = Studio::of(&["one", "two"]);
    let cat = studio.photo("cat.png");
    studio.picks(5, vec![cat]);
    let stood = studio.laid();
    assert_ne!(stood[1], place_of("cat.png"));
    studio.ada.undoes();
    assert_eq!(studio.laid(), [line(BEFORE), line("two")]);
    studio.ada.makes_again();
    assert_eq!(studio.laid(), stood);
    assert_eq!(studio.commits().len(), 1);
    studio.ada.stands_as(&studio.net);
}

#[test]
fn a_page_kept_to_one_reader_takes_no_picture_and_says_why() {
    let mut studio = Studio::of(&["one", "two"]);
    studio.keeps_the_page_to_ada();
    let why = Some(words::NO_PICTURE_HERE.to_owned());
    studio.asks_from_the_menu(5);
    assert_eq!(studio.note(), why);
    assert!(studio.ada.cx.host().requests::<FilePick>().is_empty());
    let paper = studio.file("notes.pdf", b"%PDF-1.7".to_vec());
    studio.pastes(6, vec![paper], "");
    let said = studio.note().unwrap_or_default();
    assert!(said.contains("notes.pdf"), "{said}");
    let cat = studio.photo("cat.png");
    studio.pastes(6, vec![cat], "");
    assert_eq!(studio.note(), why);
    assert_eq!(studio.laid(), [line(BEFORE), line("two")]);
    assert!(studio.ada.cx.host().requests::<OpPut>().is_empty());
}

#[test]
fn a_page_kept_to_one_reader_while_its_picture_goes_up_puts_none_in_files() {
    let mut studio = Studio::of(&["one", "two"]);
    let put = studio.ada.cx.host().feeds::<OpPut>();
    let cat = studio.photo("cat.png");
    studio.picks(5, vec![cat]);
    studio.keeps_the_page_to_ada();
    put.send(Putting::Held(vec![CHUNK]));
    studio.ada.cx.run_until_parked();
    assert!(studio.commits().is_empty());
    let said = words::did_not_go_up("cat.png", &words::NO_PICTURE_HERE);
    assert!(studio.ada.cx.has_text(&said), "{:?}", studio.ada.cx.texts());
}

#[test]
fn files_is_asked_once_pages_holds_the_place_and_never_where_it_did_not_take_it() {
    let why = "the page takes no edit now";
    for lands in [true, false] {
        let mut studio = Studio::of(&["one", "two"]);
        studio.ada.holds();
        let cat = studio.photo("cat.png");
        studio.lets_go_over("pages-line-5", vec![cat]);
        assert_eq!(studio.let_go(), [[0]], "{lands}");
        assert!(studio.commits().is_empty(), "{lands}");
        if !lands {
            refuses(&studio.ada.cx, why);
        }
        studio.ada.sends();
        assert_eq!(studio.commits().len(), usize::from(lands));
        assert_eq!(studio.pictures().len(), usize::from(lands));
        let said = words::did_not_go_up("cat.png", why);
        let shown = studio.ada.cx.texts();
        assert_eq!(studio.ada.cx.has_text(&said), !lands, "{shown:?}");
    }
}

#[test]
fn a_page_of_anothers_home_takes_no_picture_and_says_why() {
    let mut studio = Studio::of(&["one"]);
    let home = Op::CreatePage {
        page: OTHER,
        place: Place::Home(BO),
        parent: None,
        title: "Notes".into(),
    };
    let edit = Op::Edit {
        page: OTHER,
        tag: 1,
        edits: vec![put(5, None, None, image(""), "cat.png")],
    };
    for op in [home, edit] {
        studio.net.send(BO, op).expect("Bo writes in his own page");
    }
    goes_to(&mut studio.ada.cx, &studio.ada.pages, OTHER);
    studio.ada.cx.simulate_click(&part(5, "choose"));
    studio.ada.cx.run_until_parked();
    let why = Some(words::NOT_YOUR_PAGE.to_owned());
    assert_eq!(studio.note(), why);
    assert!(studio.ada.cx.host().requests::<FilePick>().is_empty());
    let desk = &mut studio.ada;
    desk.cx
        .update(&desk.pages, |view, _, _| view.dismisses_what_was_said());
    let cat = studio.photo("cat.png");
    studio.lets_go_over(PAPER, vec![cat]);
    assert_eq!(studio.note(), why);
    assert_eq!(studio.let_go(), [[0]]);
    assert!(studio.ada.cx.host().requests::<OpPut>().is_empty());
    goes_to(&mut studio.ada.cx, &studio.ada.pages, SHARED);
    assert_eq!(studio.note(), None);
}

#[test]
fn what_is_said_of_a_page_is_not_said_over_the_next_one() {
    let kept = Access {
        readers: Readers::Peers(vec![ADA]),
        ..Access::OPEN
    };
    let taken_away = Access {
        posting: Posting::Closed,
        ..Access::OPEN
    };
    for (access, said) in [(kept, words::NO_PICTURE_HERE), (taken_away, words::GONE)] {
        let mut studio = Studio::of(&["one", "two"]);
        studio.has_another_page();
        studio.has_access(access);
        let cat = studio.photo("cat.png");
        studio.lets_go_over("pages-line-5", vec![cat]);
        assert_eq!(studio.note().as_deref(), Some(said.said()));
        goes_to(&mut studio.ada.cx, &studio.ada.pages, OTHER);
        assert_eq!(studio.note(), None, "{said}");
    }
}

#[test]
fn a_picture_for_a_page_that_takes_none_and_was_left_meanwhile_is_said_to_go_nowhere() {
    let mut studio = Studio::of(&["one", "two"]);
    studio.has_another_page();
    studio.keeps_the_page_to_ada();
    let host = studio.ada.cx.host();
    host.never::<FileRead>();
    let cat = studio.photo("cat.png");
    studio.lets_go_over("pages-line-5", vec![cat]);
    goes_to(&mut studio.ada.cx, &studio.ada.pages, OTHER);
    studio.reads_files();
    host.answer_held::<FileRead>();
    studio.ada.cx.run_until_parked();
    let said = words::left_before(&["cat.png".to_owned()]);
    assert_eq!(studio.note(), Some(said));
    assert_eq!(studio.let_go(), [[0]]);
    assert_eq!(studio.laid(), [line("one"), line("two")]);
}

#[test]
fn a_page_taken_away_takes_no_picture_and_says_so() {
    let mut studio = Studio::of(&["one", "two"]);
    studio.has_access(Access {
        posting: Posting::Closed,
        ..Access::OPEN
    });
    let cat = studio.photo("cat.png");
    studio.lets_go_over("pages-line-5", vec![cat]);
    assert_eq!(studio.note(), Some(words::GONE.to_owned()));
    assert_eq!(studio.laid(), [line("one"), line("two")]);
    assert!(studio.ada.cx.host().requests::<OpPut>().is_empty());
}

#[test]
fn backspace_under_a_picture_and_delete_over_one_choose_it_and_its_words_stay() {
    let over = |below: &str| {
        let mut studio = Studio::of(&["one", below]);
        let picture = put(7, None, Some(5), image("/shared/a.png"), "a canvas");
        studio.net.edits(BO, vec![picture]);
        studio.ada.hears();
        studio
    };
    let picture = || (image("/shared/a.png"), "a canvas".to_owned());
    for (block, at, key) in [(6, 0, "backspace"), (5, 3, "delete")] {
        let mut studio = over("two");
        studio.ada.presses_at(block, at, key);
        assert_eq!(studio.ada.chosen(), [7], "{key}");
        assert_eq!(studio.laid(), [line("one"), picture(), line("two")]);
    }
    let mut studio = over("");
    studio.ada.presses_at(6, 0, "backspace");
    assert_eq!(studio.ada.chosen(), [7]);
    assert_eq!(studio.laid(), [line("one"), picture()]);
}
