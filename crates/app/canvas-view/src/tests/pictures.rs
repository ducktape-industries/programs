//! Pictures a person puts on a canvas: let go over it, pasted, and chosen out of Files or on the
//! computer.
use ::store::found::{Found, FoundBy, FoundLink, LinksFound};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use grida::cg::prelude::Paint;
use grida::node::schema::Node as Record;
use view::methods::{
    BlobSection, Call, ClipboardFiles, ClipboardWrite, FilePick, FileRead, FileRelease, NamedQuery,
    Pasted, Picked, Sectioned,
};
use view::wire::gpui::{Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent};

use super::edits::{MIDDLE, boxed, goes_to_the_desk, puts};
use super::saves::Files;
use super::*;

const PICTURE: &str = "canvas/tool:picture";

fn png(wide: u32, high: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, wide, high);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    let pixels = vec![0; (wide * high) as usize];
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    bytes
}

/// Files the host holds for the view, by their places.
fn held(cx: &TestAppContext, files: &[(&str, Vec<u8>)]) -> Vec<Picked> {
    let bytes: Vec<Vec<u8>> = files.iter().map(|(_, bytes)| bytes.clone()).collect();
    cx.host().handle::<FileRead>(move |asked| {
        let from = asked.offset as usize;
        Ok(bytes[asked.file as usize][from..from + asked.len as usize].to_vec())
    });
    let picked = files.iter().zip(0..).map(|((name, bytes), file)| Picked {
        name: (*name).to_owned(),
        size: bytes.len() as u64,
        file,
    });
    picked.collect()
}

fn released(cx: &TestAppContext) -> Vec<u64> {
    let mut released = cx.host().requests::<FileRelease>().concat();
    released.sort_unstable();
    released
}

fn button_at((x, y): (f32, f32)) -> MouseUpEvent {
    MouseUpEvent {
        button: MouseButton::Left,
        position: point(x, y),
        modifiers: Modifiers::default(),
        click_count: 1,
    }
}

/// As the app tells of files let go over a paper: the button first, and then the files.
fn lets_go(cx: &mut TestAppContext, paper: &str, at: (f32, f32), files: Vec<Picked>) {
    cx.simulate_mouse_up(paper, button_at(at));
    cx.simulate_file_drop(paper, files);
    cx.run_until_parked();
}

/// What stands on the canvas beside its one frame: its name, its box, and the bytes it is filled with.
fn pictures(saved: &Document) -> Vec<(String, [f32; 4], Vec<u8>)> {
    let beside = saved.children("s").iter().filter(|id| *id != "one");
    let pictures = beside.map(|id| {
        let node = &saved.nodes[id];
        let Record::Rectangle(shown) = node.record() else {
            panic!("{node:?}")
        };
        let Some(Paint::Image(paint)) = shown.fills.as_slice().first() else {
            panic!("{node:?}")
        };
        let source = format!("{:?}", paint.image);
        let kept = saved.pictures.iter();
        let mut kept = kept.filter(|(name, _)| source.contains(name.as_str()));
        let (_, picture) = kept.next().expect("the canvas keeps it");
        let [x, y] = canvas_document::fields::corner(node.record());
        let size = shown.size;
        let name = node.name.clone().unwrap_or_default();
        (
            name,
            [x, y, size.width, size.height],
            picture.bytes.to_vec(),
        )
    });
    pictures.collect()
}

#[test]
fn a_file_let_go_over_the_canvas_is_a_picture_there_that_one_undo_takes_back() {
    let before = boxed();
    let mut cx = opened(Some(file(&before)));
    let put = puts(&cx);
    let files = Files::holding(&cx, file(&before));
    goes_to_the_desk(&mut cx);
    let given = held(&cx, &[("till shot.png", png(30, 20))]);
    lets_go(&mut cx, DESK, MIDDLE, given);
    files.lands(&mut cx);
    let saved = put.borrow().last().cloned().unwrap();
    // The middle of the paper is the middle of the frame.
    let there = ("till shot".to_owned(), [185., 90., 30., 20.], png(30, 20));
    assert_eq!(pictures(&saved), [there]);
    assert_eq!(released(&cx), [0], "the host need not hold it any longer");
    cx.simulate_key_down(DESK, "ctrl-z");
    cx.run_until_parked();
    files.lands(&mut cx);
    assert_eq!(put.borrow().last(), Some(&before));
}

#[test]
fn files_let_go_together_stand_in_a_row_and_what_is_no_picture_is_named() {
    let mut cx = opened(Some(file(&boxed())));
    cx.host().never::<Submit<files_trait::Asked>>();
    let put = puts(&cx);
    goes_to_the_desk(&mut cx);
    let files = [
        ("one.png", png(30, 20)),
        ("notes.pdf", b"%PDF-1.7 and so on".to_vec()),
        ("two.png", png(40, 20)),
    ];
    let files = held(&cx, &files);
    lets_go(&mut cx, DESK, MIDDLE, files);
    let saved = put.borrow().last().cloned().unwrap();
    let boxes = pictures(&saved).into_iter().map(|(_, place, _)| place);
    let boxes: Vec<[f32; 4]> = boxes.collect();
    assert_eq!(boxes, [[185., 90., 30., 20.], [235., 90., 40., 20.]]);
    assert_eq!(released(&cx), [0, 1, 2]);
    let said = "A canvas takes PNG, JPEG, GIF and WebP pictures, not notes.pdf.";
    assert!(cx.has_text(said), "{:?}", cx.texts());
    cx.simulate_click("canvas/untaken-close");
    cx.run_until_parked();
    assert!(!cx.has_text(said));
}

#[test]
fn a_file_let_go_over_a_canvas_that_is_only_looked_at_opens_it_for_editing() {
    let mut cx = opened(Some(file(&boxed())));
    cx.host().never::<Submit<files_trait::Asked>>();
    cx.host()
        .handle::<HostRandom>(|len| Ok(vec![7; len as usize]));
    let put = puts(&cx);
    let files = held(&cx, &[("one.png", png(30, 20))]);
    lets_go(&mut cx, PAPER, MIDDLE, files);
    assert!(cx.find(DESK).is_some());
    let saved = put.borrow().last().cloned().unwrap();
    assert_eq!(pictures(&saved)[0].1, [185., 90., 30., 20.]);
}

#[test]
fn a_picture_that_comes_while_a_shape_is_dragged_waits_till_it_is_let_go() {
    let mut cx = opened(Some(file(&boxed())));
    cx.host().never::<Submit<files_trait::Asked>>();
    let put = puts(&cx);
    goes_to_the_desk(&mut cx);
    let files = held(&cx, &[("one.png", png(30, 20))]);
    cx.host().never::<FileRead>();
    lets_go(&mut cx, DESK, MIDDLE, files);
    let down = MouseDownEvent {
        button: MouseButton::Left,
        position: point(MIDDLE.0, MIDDLE.1),
        modifiers: Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    };
    cx.simulate_mouse_down(DESK, down);
    for along in [20., 40.] {
        let moved = MouseMoveEvent {
            position: point(MIDDLE.0 + along, MIDDLE.1),
            pressed_button: Some(MouseButton::Left),
            modifiers: Modifiers::default(),
        };
        cx.simulate_mouse_move(DESK, moved);
    }
    held(&cx, &[("one.png", png(30, 20))]);
    for _ in ["what it is", "all of it"] {
        cx.host().answer_held::<FileRead>();
        cx.run_until_parked();
    }
    assert_eq!(*put.borrow(), Vec::<Document>::new());
    cx.simulate_mouse_up(DESK, button_at((MIDDLE.0 + 40., MIDDLE.1)));
    cx.run_until_parked();
    let saved = put.borrow().last().cloned().unwrap();
    let moved = canvas_document::fields::corner(saved.nodes["r"].record());
    assert!(moved[0] > 100., "the drag is whole: {moved:?}");
    assert_eq!(pictures(&saved).len(), 1);
}

#[test]
fn a_copied_picture_is_pasted_in_the_middle_of_what_is_seen_and_a_copied_shape_before_it() {
    let mut cx = opened(Some(file(&boxed())));
    cx.host().never::<Submit<files_trait::Asked>>();
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    let put = puts(&cx);
    goes_to_the_desk(&mut cx);
    let picture = held(&cx, &[("image.png", png(30, 20))]);
    let pasted = Pasted {
        files: picture.clone(),
        text: "https://example.org/till".to_owned(),
    };
    cx.host()
        .handle::<ClipboardFiles>(move |()| Ok(pasted.clone()));
    cx.simulate_key_down(DESK, "ctrl-v");
    cx.run_until_parked();
    let saved = put.borrow().last().cloned().unwrap();
    assert_eq!(pictures(&saved)[0].1, [185., 90., 30., 20.]);

    let mut cx = opened(Some(file(&boxed())));
    cx.host().never::<Submit<files_trait::Asked>>();
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    let put = puts(&cx);
    goes_to_the_desk(&mut cx);
    cx.simulate_click("canvas/layer:one");
    cx.run_until_parked();
    cx.simulate_focus(DESK);
    cx.simulate_key_down(DESK, "ctrl-c");
    cx.run_until_parked();
    let text = cx.host().requests::<ClipboardWrite>()[0].clone();
    let files = held(&cx, &[("image.png", png(30, 20))]);
    cx.host().handle::<ClipboardFiles>(move |()| {
        Ok(Pasted {
            files: files.clone(),
            text: text.clone(),
        })
    });
    cx.simulate_key_down(DESK, "ctrl-v");
    cx.run_until_parked();
    let saved = put.borrow().last().cloned().unwrap();
    assert!(saved.pictures.is_empty(), "{saved:?}");
    assert_eq!(saved.nodes.len(), 4, "the frame and its box once more");
    assert_eq!(released(&cx), [0]);
}

const AWAKE: &str = "/shared/design/awake.png";
const SEALED: &str = "/home/river/sealed.png";
const OLD: &str = "/shared/old.jpg";
const SHOT: &str = "/shared/shots/IMG_0042.JPG";

/// The pictures in files, each made and changed after the one before it.
const IN_FILES: [&str; 4] = [OLD, AWAKE, SHOT, SEALED];

/// Has files hold `IN_FILES` beside the canvas on the screen, each picture as wide as its place among them
/// says.
fn pictures_in_files(cx: &TestAppContext, canvas: &'static [u8]) {
    let id = |at: usize| BlobId::Sha256([50 + at as u8; 32]);
    let size = |at: usize| png(30 + at as u32, 20);
    let entry = move |at: usize| EntryInfo {
        path: IN_FILES[at].to_owned(),
        node: Node::File {
            file: id(at),
            size: size(at).len() as u64,
            exec: false,
        },
        meta: Default::default(),
    };
    cx.host()
        .handle::<Query<files_trait::Asked>>(move |query| match query {
            files_trait::Query::List {
                which: Which::WithExtension(ending),
                ..
            } => {
                let there = (0..IN_FILES.len()).rev();
                let there = there.filter(|at| IN_FILES[*at].ends_with(&format!(".{ending}")));
                Ok(Reply::Listed(PageResponse {
                    height: 1,
                    items: there.map(entry).collect(),
                    next: None,
                }))
            }
            files_trait::Query::Stands { path } if path != MAIN => {
                let at = IN_FILES.iter().position(|held| *held == path);
                Ok(Reply::Stood(files_trait::Stood {
                    snapshot: None,
                    entry: at.map(entry),
                }))
            }
            files_trait::Query::Records { paths } => {
                let records = paths.iter().map(|path| {
                    let at = IN_FILES.iter().position(|held| held == path);
                    Open::of(&files_trait::Record {
                        maker: None,
                        changed_at: at.map(|at| at as u64),
                    })
                });
                Ok(Reply::Records(records.collect()))
            }
            files_trait::Query::Held { file } if file != OBJECT => {
                let at = (0..IN_FILES.len()).find(|at| id(*at) == file).unwrap();
                let len = size(at).len() as u64;
                Ok(Reply::Held(Some(Held {
                    size: len,
                    meta: Default::default(),
                    sealed: IN_FILES[at] == SEALED,
                    pieces: vec![Piece { blob: file, len }],
                })))
            }
            other => Ok(answered(other, MAIN, Some(canvas))),
        });
    cx.host().handle::<BlobGet>(move |asked| {
        let named = |blob: BlobId| view::pictures::blob_get_id(&blob);
        let picture = (0..IN_FILES.len()).find(|at| named(id(*at)) == asked);
        Ok(picture.map(size))
    });
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Does {
    Nothing,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Asks {
    Other(u8),
    LinksFound(LinksFound),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Answers {
    Other(u8),
    LinksFound(Found),
}

/// What keeps the files here, which finds them by their names.
struct Finds;

impl program::Program for Finds {
    const NAME: &'static str = "finds";
    type Op = Does;
    type Query = Asks;
    type Reply = Answers;
    const TABLES: &'static [program::schema::Table] = &[];

    fn query(_: &program::QueryCtx, _: Asks) -> Result<Answers, program::Error> {
        Ok(Answers::Other(0))
    }
}

/// The code of the program in the role of files, none where it packs no interface.
fn keeps_the_files(cx: &TestAppContext, interface: Option<Vec<u8>>) {
    cx.host()
        .handle::<Query<programs_role::Contract>>(|query| match query {
            programs_role::Query::Program(program) => Ok(programs_role::Reply::Program {
                height: 1,
                entry: Some(programs_role::Entry {
                    program,
                    code: BlobId::Sha256([0xf1; 32]),
                    params: Vec::new(),
                }),
            }),
            other => panic!("unexpected query: {other:?}"),
        });
    cx.host().handle::<BlobSection>(move |_| {
        Ok(Some(Sectioned {
            section: interface.clone(),
        }))
    });
}

/// Has that program find `IN_FILES` and a note that is called as one of them.
fn finds_by_name(cx: &TestAppContext) {
    let interface = program::schema::interface::<Finds>();
    keeps_the_files(cx, Some(abi::encode(&interface)));
    cx.host().handle::<NamedQuery>(|call: Call| {
        let Ok(Asks::LinksFound(asked)) = abi::decode(&call.body) else {
            panic!("it is asked what it finds alone");
        };
        let held = ["/shared/old.jpg.md"].into_iter().chain(IN_FILES);
        let held = held.filter(|path| {
            let mut words = asked.text.split(' ');
            words.all(|word| path.to_lowercase().contains(word))
        });
        let links = held.map(|path| {
            let steps: Vec<&str> = path.split('/').skip(1).collect();
            Open::from(FoundLink {
                address: ducklink::path(&call.target, &steps).unwrap(),
                name: steps[steps.len() - 1].to_owned(),
                beside: String::new(),
                by: FoundBy::Name,
            })
        });
        Ok(abi::encode(&Answers::LinksFound(PageResponse {
            height: 1,
            items: links.collect(),
            next: None,
        })))
    });
}

/// The pictures to choose from, in the order they stand.
fn offered(cx: &TestAppContext) -> Vec<&'static str> {
    let of = |said: &String| {
        let mut held = IN_FILES.into_iter();
        held.find(|path| path.rsplit('/').next() == Some(said.as_str()))
    };
    cx.texts().iter().filter_map(of).collect()
}

#[test]
fn a_picture_is_chosen_out_of_files_the_newest_first_or_by_its_name() {
    let canvas = file(&boxed());
    let mut cx = opened(Some(canvas));
    cx.host().never::<Submit<files_trait::Asked>>();
    let put = puts(&cx);
    goes_to_the_desk(&mut cx);
    pictures_in_files(&cx, canvas);
    finds_by_name(&cx);
    cx.simulate_click(PICTURE);
    cx.run_until_parked();
    assert_eq!(offered(&cx), [SHOT, AWAKE, OLD], "none that is sealed");
    cx.simulate_input("canvas/picture-find", "img");
    cx.run_until_parked();
    assert_eq!(offered(&cx), [SHOT], "whatever the size of its letters");
    cx.simulate_input("canvas/picture-find", "old");
    cx.run_until_parked();
    assert_eq!(offered(&cx), [OLD]);
    assert!(!cx.has_text("old.jpg.md"), "{:?}", cx.texts());
    cx.simulate_click(&format!("canvas/picture:{OLD}"));
    cx.run_until_parked();
    assert!(cx.find("canvas/pictures").is_none(), "the choice is made");
    assert_eq!(focused(&cx), Some(DESK));
    let saved = put.borrow().last().cloned().unwrap();
    let there = ("old".to_owned(), [185., 90., 30., 20.], png(30, 20));
    assert_eq!(pictures(&saved), [there]);
}

#[test]
fn a_network_whose_files_nobody_finds_by_name_offers_them_without_a_field_for_one() {
    let canvas = file(&boxed());
    let mut cx = opened(Some(canvas));
    goes_to_the_desk(&mut cx);
    pictures_in_files(&cx, canvas);
    keeps_the_files(&cx, None);
    cx.simulate_click(PICTURE);
    cx.run_until_parked();
    assert_eq!(offered(&cx), [SHOT, AWAKE, OLD]);
    assert!(cx.find("canvas/picture-find").is_none());
}

#[test]
fn a_picture_from_the_computer_takes_the_place_of_one_that_stays_as_large_as_it_was() {
    let canvas = file(&boxed());
    let mut cx = opened(Some(canvas));
    let put = puts(&cx);
    let files = Files::holding(&cx, canvas);
    keeps_the_files(&cx, None);
    goes_to_the_desk(&mut cx);
    let first = held(&cx, &[("one.png", png(30, 20))]);
    lets_go(&mut cx, DESK, MIDDLE, first);
    files.lands(&mut cx);
    let picked = held(&cx, &[("two.png", png(60, 10))]);
    cx.host().handle::<FilePick>(move |_| Ok(picked.clone()));
    cx.simulate_click("canvas/fact:Bound(FillColor, Some(0))");
    cx.run_until_parked();
    cx.simulate_click("canvas/picture-from-computer");
    cx.run_until_parked();
    files.lands(&mut cx);
    let asked = cx.host().requests::<FilePick>();
    assert!(!asked[0].multiple, "one picture takes the place of one");
    let saved = put.borrow().last().cloned().unwrap();
    let there = ("one".to_owned(), [185., 90., 30., 20.], png(60, 10));
    assert_eq!(pictures(&saved), [there]);
    assert_eq!(saved.pictures.len(), 1, "the one before is not in the file");
}
