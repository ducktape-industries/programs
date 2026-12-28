//! mash over the real files on a chain of its own: what is kept, what is answered, what a picture
//! turns into and what is refused.
use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, GrayImage, ImageFormat, Luma};
use store::Item;

use ::program::{
    Awaiting, BlobId, Ctx, Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx, Scheme,
    code,
};
use files_contract::paths::Root;

use crate::kinds::{BARE, DEEP, EMPTY, FAINT, Kinds, kinds};
use crate::picture::Light;
use crate::print::{set, text};
use crate::*;

const ADA: &[u8] = b"ada";
const PHOTOGRAPH: &str = "/shared/photograph.png";
const CALLER: &str = "caller";
const ANSWERED: Item<Result<Vec<u8>, Error>> = Item::new("answered");

struct Caller;

impl Program for Caller {
    const NAME: &'static str = CALLER;
    type Op = Printing;
    type Query = ();
    type Reply = Option<Result<Vec<u8>, Error>>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Self::Reply, Error> {
        ANSWERED.get(ctx)
    }
}

impl Awaiting for Caller {
    async fn execute(ctx: Ctx, op: Printing) -> Result<(), Error> {
        let answer = ctx.call_raw(PROGRAM, abi::encode(&Op::Print(op))).await;
        ANSWERED.put(&ctx, &answer);
        Ok(())
    }
}

struct Roster;

impl Program for Roster {
    const NAME: &'static str = programs::PROGRAM;
    type Op = programs::Op;
    type Query = programs::Query;
    type Reply = programs::Reply;

    fn execute(_: &ExecCtx, _: programs::Op) -> Result<(), Error> {
        Err(::program::invalid("the roster stand-in takes no op"))
    }

    fn query(ctx: &QueryCtx, query: programs::Query) -> Result<programs::Reply, Error> {
        let programs::Query::Program(program) = query else {
            return Err(::program::invalid("the roster stand-in answers Program"));
        };
        let shared = Root {
            name: "shared".into(),
            depth: 0,
            owner: None,
        };
        let entry = programs::Entry {
            program,
            code: BlobId::Sha256([0; 32]),
            params: abi::encode(&vec![shared]),
        };
        Ok(programs::Reply::Program {
            height: ctx.env().height,
            entry: Some(entry),
        })
    }
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn chain() -> MockChain {
    let mut chain = MockChain::founded(MockHost::roles());
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<Roster>(programs::PROGRAM);
    chain.seat::<files::Files>(files::PROGRAM);
    chain.seat_awaiting::<Mash>(PROGRAM);
    chain.seat_awaiting::<Caller>(CALLER);
    for program in ["access", files::PROGRAM, PROGRAM, CALLER] {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        let register = abi::kernel::Ask::Identity(register);
        chain.kernel(identity::PROGRAM, register).unwrap();
    }
    chain.init(files::PROGRAM, &()).unwrap();
    let create = identity::Op::Create {
        name: "Ada".into(),
        scheme: Scheme::Ed25519,
    };
    chain
        .submit(signed(ADA), identity::PROGRAM, &create)
        .unwrap();
    chain
}

fn put(chain: &MockChain, path: &str, bytes: Vec<u8>) {
    let content = files::Content::Chunks {
        size: bytes.len() as u64,
        chunks: vec![chain.put_blob(files::CHUNK, bytes).unwrap()],
    };
    let commit = files::Op::Commit {
        base: None,
        message: String::new(),
        changes: vec![files::Change::Put {
            path: path.into(),
            exec: false,
            meta: Default::default(),
            content,
        }],
    };
    chain.submit(signed(ADA), files::PROGRAM, &commit).unwrap();
}

fn printed(chain: &MockChain, printing: &Printing) -> Result<Printed, Error> {
    chain.submit(signed(ADA), CALLER, printing).unwrap();
    chain.answer_reads().unwrap();
    let answered: Option<Result<Vec<u8>, Error>> = chain.query(CALLER, &()).unwrap();
    let answer = answered.expect("Print answered its caller")?;
    Ok(abi::decode(&answer).unwrap())
}

fn sheet(chain: &MockChain, printing: Printing) -> Result<Sheet, Error> {
    let Reply::Sheet(sheet) = chain.query(PROGRAM, &Query::Sheet(printing))?;
    Ok(sheet)
}

fn kept(chain: &MockChain, path: &str) -> Vec<u8> {
    let read = files::Query::Read {
        path: path.into(),
        at: None,
        offset: 0,
        len: u64::MAX,
    };
    match chain.query(files::PROGRAM, &read).unwrap() {
        files::Reply::Contents(contents) => contents.bytes,
        other => panic!("{other:?}"),
    }
}

fn names_in(chain: &MockChain, folder: &str) -> usize {
    let list = files::Query::Find {
        prefix: format!("{folder}/"),
        at: None,
        page: Default::default(),
    };
    match chain.query(files::PROGRAM, &list).unwrap() {
        files::Reply::Listing { entries, .. } => entries.items.len(),
        other => panic!("{other:?}"),
    }
}

fn a_disc_in_the_dark([wide, high]: [u32; 2], light: u8) -> GrayImage {
    let radius = f64::from(high.min(wide)) / 4.;
    GrayImage::from_fn(wide, high, |column, row| {
        let across = f64::from(column) - f64::from(wide) / 2.;
        let down = f64::from(row) - f64::from(high) / 2.;
        let is_disc = across.hypot(down) < radius;
        Luma([if is_disc { light } else { 0 }])
    })
}

fn as_png(picture: GrayImage) -> Vec<u8> {
    let mut file = Cursor::new(Vec::new());
    DynamicImage::from(picture)
        .write_to(&mut file, ImageFormat::Png)
        .unwrap();
    file.into_inner()
}

fn printing(words: &[&str]) -> Printing {
    Printing {
        picture: PHOTOGRAPH.into(),
        words: words.iter().map(|word| (*word).to_owned()).collect(),
        exposure: None,
    }
}

fn shown(bytes: &[u8]) -> image::RgbImage {
    image::load_from_memory(bytes).unwrap().to_rgb8()
}

#[test]
fn a_photograph_is_printed_and_kept_where_the_answer_says() {
    let chain = chain();
    put(
        &chain,
        PHOTOGRAPH,
        as_png(a_disc_in_the_dark([800, 400], 230)),
    );
    let answer = printed(&chain, &printing(&["안녕하세요", "from next door"])).unwrap();
    let bytes = kept(&chain, &answer.path);
    let same = sheet(&chain, printing(&["안녕하세요", "from next door"])).unwrap();
    assert_eq!(bytes, same.bytes);
    assert_eq!(answer.size, bytes.len() as u64);
    assert_eq!([answer.width, answer.height], [1600, 800]);
    assert_eq!(answer.content_type, "image/png");
    assert!(answer.path.starts_with("/shared/mash/") && answer.path.ends_with(".png"));
    let picture = shown(&bytes);
    assert_eq!(picture.dimensions(), (1600, 800));
    assert_eq!(picture.get_pixel(10, 10).0, [0x11, 0x11, 0x11]);
    let disc: Vec<_> = (0..200)
        .map(|step| picture.get_pixel(700 + step, 400).0)
        .collect();
    assert!(disc.contains(&[0xF9, 0xF8, 0xF5]), "ink");
    assert!(disc.contains(&[0x11, 0x11, 0x11]), "letters cut out of it");
}

#[test]
fn the_same_print_asked_twice_is_one_file() {
    let chain = chain();
    put(
        &chain,
        PHOTOGRAPH,
        as_png(a_disc_in_the_dark([400, 200], 230)),
    );
    let once = printed(&chain, &printing(&["hello"])).unwrap();
    let twice = printed(&chain, &printing(&["hello"])).unwrap();
    assert_eq!(once.path, twice.path);
    assert_eq!(names_in(&chain, "/shared/mash"), 1);
}

#[test]
fn a_network_that_keeps_its_files_in_a_storage_prints_too() {
    let chain = chain();
    put(
        &chain,
        PHOTOGRAPH,
        as_png(a_disc_in_the_dark([400, 200], 230)),
    );
    chain.list_a_storage();
    let answer = printed(&chain, &printing(&["hello"])).unwrap();
    assert!(kept(&chain, &answer.path).len() as u64 == answer.size);
}

#[test]
fn a_print_files_keeps_is_let_go_of_here() {
    let chain = chain();
    put(
        &chain,
        PHOTOGRAPH,
        as_png(a_disc_in_the_dark([400, 200], 230)),
    );
    printed(&chain, &printing(&["hello"])).unwrap();
    let held = chain.host(PROGRAM).borrow().lines.clone();
    assert!(held.is_empty(), "{held:?}");
}

#[test]
fn with_no_words_the_photograph_itself_comes_back_on_the_same_ground() {
    let chain = chain();
    put(
        &chain,
        PHOTOGRAPH,
        as_png(a_disc_in_the_dark([300, 600], 255)),
    );
    let answer = printed(&chain, &printing(&[])).unwrap();
    assert_eq!(answer.content_type, "image/jpeg");
    assert_eq!([answer.width, answer.height], [800, 1600]);
    let picture = shown(&kept(&chain, &answer.path));
    let is_near = |point: [u8; 3], to: [u8; 3]| {
        (point.iter().zip(to)).all(|(is, should)| is.abs_diff(should) < 4)
    };
    assert!(is_near(picture.get_pixel(20, 20).0, [0x11, 0x11, 0x11]));
    assert!(is_near(picture.get_pixel(400, 800).0, [0xF9, 0xF8, 0xF5]));
}

#[test]
fn exposure_brings_out_what_the_photograph_left_dark() {
    let chain = chain();
    put(
        &chain,
        PHOTOGRAPH,
        as_png(a_disc_in_the_dark([800, 400], 40)),
    );
    let ink = |exposure| {
        let asked = Printing {
            exposure,
            ..printing(&["hello"])
        };
        let picture = shown(&sheet(&chain, asked).unwrap().bytes);
        (picture.pixels()).any(|point| point.0 == [0xF9, 0xF8, 0xF5])
    };
    assert!(!ink(None));
    assert!(ink(Some(400)));
}

#[test]
fn a_photograph_a_phone_turned_is_printed_upright() {
    let chain = chain();
    let mut file = Vec::new();
    JpegEncoder::new(&mut file)
        .encode_image(&a_disc_in_the_dark([800, 400], 230))
        .unwrap();
    let a_quarter_turn = [
        &[0xFF, 0xE1, 0, 34][..],
        b"Exif\0\0MM\0\x2A\0\0\0\x08",
        &[0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 0],
    ];
    file.splice(2..2, a_quarter_turn.concat());
    put(&chain, PHOTOGRAPH, file);
    let sheet = sheet(&chain, printing(&["hello"])).unwrap();
    assert_eq!([sheet.width, sheet.height], [800, 1600]);
}

#[test]
fn what_cannot_be_printed_is_refused_saying_why_and_nothing_is_kept() {
    let chain = chain();
    put(&chain, "/shared/words.txt", b"no picture".to_vec());
    put(
        &chain,
        PHOTOGRAPH,
        as_png(a_disc_in_the_dark([80, 40], 230)),
    );
    let from = |picture: &str| Printing {
        picture: picture.into(),
        ..printing(&["hello"])
    };
    let refused = [
        (
            from("/shared/words.txt"),
            code::INVALID_INPUT,
            "/shared/words.txt",
        ),
        (
            from("/shared/nothing.png"),
            code::NOT_FOUND,
            "/shared/nothing.png",
        ),
        (printing(&["hello", "𓆏"]), code::INVALID_INPUT, "𓆏"),
        (printing(&["hello", " "]), code::INVALID_INPUT, "\" \""),
    ];
    for (asked, code, named) in refused {
        let refusal = printed(&chain, &asked).unwrap_err();
        assert_eq!(refusal.code, code, "{}", refusal.message);
        assert!(refusal.message.contains(named), "{}", refusal.message);
    }
    assert_eq!(names_in(&chain, "/shared/mash"), 0);
}

#[test]
fn a_key_with_no_account_prints_nothing() {
    let chain = chain();
    put(
        &chain,
        PHOTOGRAPH,
        as_png(a_disc_in_the_dark([80, 40], 230)),
    );
    let print = Op::Print(printing(&["hello"]));
    let refusal = chain.submit(signed(b"nobody"), PROGRAM, &print);
    assert_eq!(refusal.unwrap_err().code, code::UNAUTHORIZED);
    assert!(chain.reads().is_empty());
}

#[test]
fn a_deep_thing_keeps_a_bare_rim_and_a_narrow_one_is_bare_all_through() {
    let wide = 60;
    let is_lit = |column: usize| (10..30).contains(&column) || (45..48).contains(&column);
    let points = (0..wide * 60).map(|at| if is_lit(at % wide) { 1. } else { 0. });
    let light = Light {
        wide,
        high: 60,
        points: points.collect(),
    };
    let row = &kinds(&light, 1.).cells[30 * wide..31 * wide];
    assert_eq!(
        [row[5], row[10], row[20], row[29]],
        [EMPTY, BARE, DEEP, BARE]
    );
    assert_eq!(row[45..48], [BARE; 3]);
}

#[test]
fn a_thin_dim_thing_is_bare_all_through_and_a_speck_is_left_out() {
    let wide = 60;
    let is_lit = |column: usize, row: usize| {
        let is_leg = (10..14).contains(&column);
        let is_speck = (40..43).contains(&column) && (29..32).contains(&row);
        is_leg || is_speck
    };
    let points = (0..wide * 60).map(|at| {
        if is_lit(at % wide, at / wide) {
            0.25
        } else {
            0.
        }
    });
    let light = Light {
        wide,
        high: 60,
        points: points.collect(),
    };
    let row = &kinds(&light, 1.).cells[30 * wide..31 * wide];
    assert_eq!(row[10..14], [BARE; 4]);
    assert_eq!(row[40..43], [EMPTY; 3]);
}

fn one_line(kind_at: impl Fn(usize) -> u8) -> Kinds {
    let row: Vec<u8> = (0..100).map(kind_at).collect();
    Kinds {
        wide: 100,
        cells: row.repeat(10),
    }
}

fn read(kinds: &Kinds, words: &str) -> String {
    let text = text(&[words.to_owned()]).unwrap();
    let stood = set(kinds, &text);
    stood.iter().map(|stood| stood.letter.letter).collect()
}

#[test]
fn a_text_runs_on_in_order_from_one_lit_thing_to_the_next_and_stands_on_no_dark() {
    let is_dark = |column: usize| (30..60).contains(&column);
    let two_things = one_line(|column| if is_dark(column) { EMPTY } else { DEEP });
    assert_eq!(read(&two_things, "abcd\n    efgh"), "abcd efgh abc");
    assert_eq!(read(&two_things, "안녕"), "안녕 안녕 안");
    let text = text(&["abcdefgh".to_owned()]).unwrap();
    let begins: Vec<f32> = (set(&two_things, &text).iter())
        .map(|stood| stood.at[0])
        .collect();
    assert!(begins.iter().all(|at| *at < 60. || *at >= 120.));
}

#[test]
fn a_few_faint_letters_by_themselves_are_left_out() {
    let faint_up_to = |end: usize| one_line(move |at| if at < end { FAINT } else { EMPTY });
    assert_eq!(read(&faint_up_to(15), "abcdefgh"), "");
    assert_eq!(read(&faint_up_to(30), "abcdefgh"), "abcdef");
}
