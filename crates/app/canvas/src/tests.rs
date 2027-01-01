//! canvas over the real files on a chain of its own, and what a draw makes of a screen.
use store::Item;

use ::program::{
    AccountNumber, Awaiting, BlobId, Ctx, Error, ExecCtx, MockChain, MockHost, Origin, Program,
    QueryCtx, Scheme, code,
};
use canvas_document::document::{Did, Document};
use canvas_document::testing::{canvas, container, rectangle, solid};
use files::paths::Root;
use grida::cg::stroke_width::StrokeWidth;
use grida::cg::types::{
    Axis, CrossAxisAlignment, LayoutGap, LayoutMode, LayoutPositioning, MainAxisAlignment, Paint,
};
use grida::node::schema::{LayoutChildStyle, Node};

use crate::edges::Edges;
use crate::seen::Seen;
use crate::work::{Worked, take_back};
use crate::*;

const TILL: &str = "/shared/design/till.grida";
const KIT: &str = "/shared/design/kit.grida";
const PHOTO: &str = "/shared/design/till.png";
const ADA: &[u8] = b"ada";
/// Two that draw, each by an account of its own.
const AGENT: &str = "agent";
const GUEST: &str = "guest";
const ANSWERED: Item<Result<Vec<u8>, Error>> = Item::new("answered");

fn beside(node: &str, gap: u32) -> Beside {
    Beside {
        node: node.into(),
        gap,
        align: None,
    }
}

fn add(name: &str, what: What, at: Place) -> Step {
    Step::Add {
        name: name.into(),
        what,
        at,
    }
}

fn text(words: &str, width: Option<u32>) -> What {
    What::Text {
        words: words.into(),
        width,
        look: None,
    }
}

fn button(words: &str) -> What {
    What::Button {
        words: words.into(),
        kind: None,
        width: None,
        icon: None,
    }
}

fn icon(lucide: &str) -> What {
    What::Icon {
        lucide: lucide.into(),
        size: None,
        look: None,
    }
}

fn copy(of: &str) -> What {
    What::Copy {
        of: of.into(),
        from: None,
        words: None,
        dark: None,
    }
}

fn filled(fill: &str) -> Look {
    Look {
        fill: Some(fill.into()),
        ..Look::default()
    }
}

fn within(node: &str, x: i32, y: i32) -> Place {
    Place::Within {
        node: node.into(),
        x,
        y,
    }
}

fn change(node: &str, set: Set) -> Step {
    Step::Change {
        node: node.into(),
        set,
    }
}

fn says(words: &str) -> Set {
    Set {
        words: Some(words.into()),
        ..Set::default()
    }
}

fn drawing(steps: Vec<Step>) -> Drawing {
    Drawing {
        canvas: TILL.into(),
        frames: None,
        steps,
        said: None,
    }
}

fn frame(name: &str) -> Step {
    Step::Frame {
        name: name.into(),
        width: 375,
        height: 700,
        dark: Some(true),
    }
}

/// A phone's screen: a card with a title and a line of words in it, a button under the card and a line
/// under that.
fn a_screen(name: &str) -> Vec<Step> {
    let card = What::Box {
        width: 343,
        height: 120,
        look: Some(Look {
            fill: Some("surface".into()),
            border: Some("border".into()),
            corner: Some(12),
            ..Look::default()
        }),
    };
    vec![
        frame(name),
        add("card", card, within(name, 16, 80)),
        add(
            "title",
            text("Count the till", None),
            within("card", 16, 16),
        ),
        add(
            "note",
            text("Three notes are new", None),
            Place::Under(beside("title", 4)),
        ),
        add("pay", button("Pay"), Place::Under(beside("card", 24))),
        add(
            "fine print",
            text("Nothing is kept", None),
            Place::Under(beside("pay", 16)),
        ),
    ]
}

fn the_undo() -> Step {
    add("undo", button("Undo"), Place::Under(beside("card", 16)))
}

/// The files a draw may ask for beside its canvas: another canvas and a picture.
fn beside_it(path: &str) -> Result<Vec<u8>, Error> {
    match path {
        KIT => {
            let picture = What::Picture {
                file: PHOTO.into(),
                width: Some(150),
                height: None,
                look: None,
            };
            let mut kit = a_screen("kit");
            kit.push(add("photo", picture, Place::Under(beside("card", 8))));
            Ok(drawn(None, kit, "k").file.unwrap())
        }
        PHOTO => Ok(photo(300, 200)),
        _ => Err(::program::not_found(format!("there is no file at {path}"))),
    }
}

/// As much of a png as says how large it is.
fn photo(wide: u32, high: u32) -> Vec<u8> {
    let head = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    [head.as_slice(), &wide.to_be_bytes(), &high.to_be_bytes()].concat()
}

fn draw(file: Option<&[u8]>, drawing: &Drawing, stem: &str) -> Result<Worked, Error> {
    work::draw(file, drawing, stem, &beside_it)
}

fn told(file: &[u8], node: &str) -> String {
    let lines = work::look(&seen(file), Some(node), None).unwrap();
    lines.join("\n")
}

fn drawn(file: Option<&[u8]>, steps: Vec<Step>, stem: &str) -> Worked {
    draw(file, &drawing(steps), stem).unwrap()
}

fn till() -> Vec<u8> {
    drawn(None, a_screen("till"), "a").file.unwrap()
}

fn refusal(steps: Vec<Step>) -> String {
    match draw(Some(&till()), &drawing(steps), "z") {
        Ok(worked) => panic!("drawn: {}", worked.stands),
        Err(refused) => refused.message,
    }
}

fn seen(file: &[u8]) -> Seen {
    Seen::of(Document::read(file, &Document::default()).unwrap())
}

fn edges(file: &[u8], node: &str) -> Edges {
    let seen = seen(file);
    seen.edges(&seen.find(node, &[]).unwrap()).unwrap()
}

/// A screen whose things stand under each other by its own rule, 16 apart, and one card in it.
fn a_column() -> Vec<u8> {
    let card = container("card", [0., 0., 343., 120.], |node| {
        node.layout_child = Some(LayoutChildStyle {
            layout_grow: 0.,
            layout_positioning: LayoutPositioning::Auto,
        });
    });
    let screen = container("screen", [0., 0., 375., 700.], |node| {
        let flow = &mut node.layout_container;
        flow.layout_mode = LayoutMode::Flex;
        flow.layout_direction = Axis::Vertical;
        flow.layout_main_axis_alignment = Some(MainAxisAlignment::Start);
        flow.layout_cross_axis_alignment = Some(CrossAxisAlignment::Start);
        flow.layout_gap = Some(LayoutGap {
            main_axis_gap: 16.,
            cross_axis_gap: 0.,
        });
    });
    let screen = screen.called("Till").with([card.called("Receipt")]);
    canvas([("main", vec![screen])]).write().unwrap()
}

#[test]
fn an_existing_button_moves_into_a_column_and_out_again() {
    let free = add("undo", button("Undo"), within("screen", 20, 400));
    let file = drawn(Some(&a_column()), vec![free], "a").file.unwrap();
    assert_eq!(edges(&file, "undo").top, 400.);
    let put = |to| Step::Move {
        node: "undo".into(),
        to,
    };
    let moved = drawn(
        Some(&file),
        vec![put(Place::Under(beside("card", 16)))],
        "b",
    );
    let flows = moved.file.unwrap();
    assert_eq!(
        edges(&flows, "undo").top - edges(&flows, "card").bottom,
        16.
    );
    let after = drawn(Some(&flows), vec![put(within("screen", 20, 400))], "c")
        .file
        .unwrap();
    assert_eq!(edges(&after, "undo"), edges(&file, "undo"));
    assert_eq!(words(&after, "undo"), "Undo");
    let back = take_back(TILL, &flows, &moved.back).unwrap().file.unwrap();
    assert_eq!(edges(&back, "undo"), edges(&file, "undo"));
}

#[test]
fn a_column_keeps_its_own_gap_or_refuses_the_step() {
    let file = &a_column();
    let made = drawn(Some(file), vec![the_undo()], "z").file.unwrap();
    assert_eq!(edges(&made, "undo").top - edges(&made, "card").bottom, 16.);
    let too_near = add("undo", button("Undo"), Place::Under(beside("card", 4)));
    let Err(why) = draw(Some(file), &drawing(vec![too_near]), "z") else {
        panic!("a draw that asks for 4 must not silently get 16");
    };
    assert!(why.message.contains("fixes the gap"), "{}", why.message);
}

#[test]
fn nothing_is_placed_beside_a_hidden_anchor() {
    let hidden = Set {
        hidden: Some(true),
        ..Set::default()
    };
    let under_title = add("another", button("Again"), Place::Under(beside("title", 4)));
    let why = refusal(vec![change("card", hidden.clone()), under_title]);
    assert!(why.contains("not visible"), "{why}");
    let why = refusal(vec![change("card", hidden), the_undo()]);
    assert!(why.contains("not visible"), "{why}");
}

#[test]
fn the_parent_walk_reaches_the_top_and_ends_even_in_a_loop() {
    let mut document = canvas([("scene", Vec::new())]);
    document.relink((0..130).map(|n| (n.to_string(), Some(vec![(n + 1).to_string()]))));
    let seen = Seen::of(document.clone());
    assert_eq!(seen.root("130"), "0");
    assert!(seen.is_in("130", "1"));
    document.relink([("130".into(), Some(vec!["0".into()]))]);
    assert!(!Seen::of(document).is_in("130", "absent"));
}

#[test]
fn moving_a_child_alone_forgets_the_layout_of_both_parents() {
    let first = a_screen("one");
    let screen = |name: &str| Step::Frame {
        name: name.into(),
        width: 500,
        height: 800,
        dark: None,
    };
    let screens = vec![screen("other"), screen("apart")];
    let file = drawn(None, [first, screens].concat(), "a").file.unwrap();
    let before = seen(&file);
    let id = |name| before.find(name, &[]).unwrap();
    let (one, other, card) = (id("one"), id("other"), id("card"));
    let old = before.layout(&one).unwrap();
    let next = before.layout(&other).unwrap();
    let apart = before.layout(&id("apart")).unwrap();
    let stood = before.children(&one).to_vec();
    let mut left = stood.clone();
    left.retain(|child| child != &card);
    let mut did = Did::default();
    did.links.insert(one.clone(), [Some(stood), Some(left)]);
    did.links
        .insert(other.clone(), [None, Some(vec![card.clone()])]);
    let mut after = before.clone();
    after.does(&did);
    assert_eq!(after.parent(&card), Some(&other));
    assert!(!std::rc::Rc::ptr_eq(&old, &after.layout(&one).unwrap()));
    assert!(!std::rc::Rc::ptr_eq(&next, &after.layout(&other).unwrap()));
    let still = after.layout(&id("apart")).unwrap();
    assert!(
        std::rc::Rc::ptr_eq(&apart, &still),
        "one nothing was done to is laid out once"
    );
}

fn words(file: &[u8], node: &str) -> String {
    let seen = seen(file);
    let id = seen.find(node, &[]).unwrap();
    let inside = seen.whole(&id);
    let words = inside.iter().find_map(|id| seen.words(id));
    words.unwrap().said
}

#[test]
fn a_canvas_begins_with_its_first_screen() {
    let refused = draw(None, &drawing(vec![the_undo()]), "a").err().unwrap();
    assert_eq!(refused.code, code::NOT_FOUND);
    let file = till();
    let screen = edges(&file, "till");
    assert_eq!([screen.wide(), screen.high()], [375., 700.]);
    let card = edges(&file, "card");
    assert_eq!([card.left, card.top], [16., 80.]);
    let more = drawn(
        Some(&file),
        a_screen("safe").into_iter().take(1).collect(),
        "b",
    );
    let file = more.file.unwrap();
    assert_eq!(edges(&file, "safe").top, screen.bottom + 60.);
    let missing = draw(Some(&file), &drawing(vec![the_undo()]), "c");
    assert!(missing.is_ok(), "one card alone is so named");
}

#[test]
fn a_button_under_a_card_stands_as_far_away_as_was_asked_and_what_was_there_makes_room() {
    let file = till();
    let worked = drawn(Some(&file), vec![the_undo()], "b");
    let after = worked.file.unwrap();
    let (card, undo, pay) = (
        edges(&after, "card"),
        edges(&after, "undo"),
        edges(&after, "pay"),
    );
    assert_eq!(undo.top - card.bottom, 16.);
    assert_eq!(undo.left, card.left);
    assert_eq!(undo.high(), 44., "a finger's height on a phone");
    assert_eq!(pay.top - undo.bottom, 16.);
    let by = pay.top - edges(&file, "pay").top;
    let fine = edges(&after, "fine print").top - edges(&file, "fine print").top;
    assert_eq!(fine, by, "what is under what moved keeps its distance");
    assert_eq!(edges(&after, "card"), edges(&file, "card"));
    assert_eq!(edges(&after, "till"), edges(&file, "till"));
    assert_eq!(worked.faults, Vec::<String>::new());
    assert_eq!(worked.frame.as_deref(), Some("a-1"));
    assert!(worked.stands.contains("16 under"), "{}", worked.stands);
    assert!(worked.stands.contains("moved down"), "{}", worked.stands);
    let same = draw(Some(&after), &drawing(vec![the_undo()]), "c").err();
    assert!(same.unwrap().message.contains("is there already"));
}

#[test]
fn a_later_text_in_an_added_box_keeps_its_place_on_the_canvas() {
    let file = till();
    let card = What::Box {
        width: 240,
        height: 80,
        look: None,
    };
    let box_at = add("later", card, within("till", 42, 400));
    let first = drawn(Some(&file), vec![box_at], "b");
    let text = add("written", text("Keep me", None), within("later", 16, 16));
    let theirs = drawn(first.file.as_deref(), vec![text], "c").file.unwrap();
    let was = edges(&theirs, "written");
    assert_eq!([was.left, was.top], [58., 416.]);
    let after = take_back(TILL, &theirs, &first.back).unwrap().file.unwrap();
    assert!(seen(&after).find("later", &[]).is_err());
    assert_eq!(edges(&after, "written"), was);
    assert_eq!(words(&after, "written"), "Keep me");
}

#[test]
fn an_edit_is_taken_back_alone_while_what_others_did_since_stays() {
    let file = till();
    let first = drawn(Some(&file), vec![the_undo()], "b");
    let named = vec![change("title", says("Count the safe"))];
    let theirs = drawn(first.file.as_deref(), named, "c").file.unwrap();
    let back = take_back(TILL, &theirs, &first.back).unwrap();
    let after = back.file.unwrap();
    assert!(seen(&after).find("undo", &[]).is_err());
    assert_eq!(words(&after, "title"), "Count the safe");
    for node in ["pay", "fine print", "card", "till"] {
        assert_eq!(edges(&after, node), edges(&file, node), "{node}");
    }
    assert!(back.stands.contains("gone: "), "{}", back.stands);
    let again = take_back(TILL, &after, &first.back).unwrap();
    assert_eq!(again.file, None, "there is nothing left of it to take back");
}

#[test]
fn an_edit_on_what_someone_else_changed_leaves_theirs() {
    let file = till();
    let theirs = drawn(
        Some(&file),
        vec![change("title", says("Count the safe"))],
        "b",
    );
    let theirs = theirs.file.unwrap();
    let mine = drawn(Some(&theirs), vec![the_undo()], "c").file.unwrap();
    assert_eq!(words(&mine, "title"), "Count the safe");
    assert_eq!(words(&mine, "undo"), "Undo");
}

#[test]
fn words_that_need_more_lines_push_down_what_is_under_them_and_the_card_keeps_its_room() {
    let long = "Three notes are new since this morning, and one of them has no name on it";
    let set = Set {
        width: Some(311),
        ..says(long)
    };
    let file = till();
    let worked = drawn(Some(&file), vec![change("note", set)], "b");
    let after = worked.file.unwrap();
    let (was, is) = (edges(&file, "note"), edges(&after, "note"));
    assert!(is.high() > was.high());
    let card = edges(&after, "card");
    let spare = edges(&file, "card").bottom - was.bottom;
    assert!(card.bottom >= is.bottom + 16., "{spare} was free under it");
    let pay = edges(&after, "pay");
    assert_eq!(pay.top - card.bottom, 24.);
    let short = drawn(
        Some(&after),
        vec![change("note", says("Three notes are new"))],
        "c",
    );
    let short = short.file.unwrap();
    assert_eq!(edges(&short, "pay").top - edges(&short, "card").bottom, 24.);
}

#[test]
fn a_button_whose_words_grow_grows_with_them_and_says_what_is_cut_where_it_can_not() {
    let file = till();
    let words = "Pay all that is owed";
    let worked = drawn(Some(&file), vec![change("pay", says(words))], "b");
    let (was, is) = (edges(&file, "pay"), edges(&worked.file.unwrap(), "pay"));
    assert!(is.wide() > was.wide());
    assert_eq!(is.high(), was.high());
    assert_eq!(worked.faults, Vec::<String>::new());
    let narrow = Set {
        width: Some(40),
        ..says(words)
    };
    let worked = drawn(Some(&file), vec![change("pay", narrow)], "b");
    assert!(!worked.faults.is_empty(), "{}", worked.stands);
}

#[test]
fn a_kind_is_the_colours_of_a_button_and_its_words() {
    let file = till();
    let primary = Set {
        kind: Some(ButtonKind::Primary),
        ..Set::default()
    };
    let worked = drawn(Some(&file), vec![change("pay", primary)], "b");
    assert!(worked.stands.contains("primary"), "{}", worked.stands);
    let after = worked.file.unwrap();
    let pay = told(&after, "pay");
    assert!(!pay.contains('#'), "{pay}");
    assert_eq!(edges(&after, "pay"), edges(&file, "pay"));
    let back = take_back(TILL, &after, &worked.back).unwrap();
    assert!(seen(&back.file.unwrap()).document == seen(&file).document);
}

#[test]
fn an_icon_goes_by_its_name_and_changes_as_one_thing() {
    let bin = add("bin", icon("trash"), within("card", 300, 16));
    let file = drawn(Some(&till()), vec![bin], "b").file.unwrap();
    let square = edges(&file, "bin");
    assert_eq!([square.wide(), square.high()], [18., 18.], "on a phone");
    let bin = told(&file, "bin");
    assert!(bin.contains("icon trash 18x18"), "{bin}");
    assert!(bin.contains(", foreground"), "{bin}");
    assert_eq!(
        bin.lines().count(),
        1,
        "its lines are not told apart: {bin}"
    );
    let another = Set {
        icon: Some("archive".into()),
        width: Some(24),
        look: Some(filled("danger")),
        ..Set::default()
    };
    let after = drawn(Some(&file), vec![change("bin", another)], "c").file;
    let bin = told(&after.unwrap(), "bin");
    assert!(bin.contains("icon archive 24x24"), "{bin}");
    assert!(bin.contains(", danger"), "{bin}");
    let why = refusal(vec![add("bin", icon("trash-2"), within("card", 0, 0))]);
    assert!(why.contains("nearest are trash"), "{why}");
}

#[test]
fn a_button_has_an_icon_before_its_words_or_alone() {
    let with = |words: &str| What::Button {
        words: words.into(),
        kind: Some(ButtonKind::Primary),
        width: None,
        icon: Some("trash".into()),
    };
    let steps = vec![
        add("remove", with("Remove"), Place::Under(beside("card", 16))),
        add("bin", with(""), Place::RightOf(beside("remove", 8))),
    ];
    let worked = drawn(Some(&till()), steps, "b");
    assert_eq!(worked.faults, Vec::<String>::new());
    let file = worked.file.unwrap();
    let bin = edges(&file, "bin");
    assert_eq!([bin.wide(), bin.high()], [44., 44.]);
    let (remove, words) = (edges(&file, "remove"), edges(&file, "Remove"));
    let seen = seen(&file);
    let id = seen.find("remove", &[]).unwrap();
    let icon = seen.edges(&seen.children(&id)[0]).unwrap();
    assert_eq!(words.left - icon.right, 8.);
    let sides = [icon.left - remove.left, remove.right - words.right];
    assert!((sides[0] - sides[1]).abs() < 1., "{sides:?}");
    let outline = Set {
        kind: Some(ButtonKind::Outline),
        icon: Some("archive".into()),
        ..says("Put away for now")
    };
    let after = drawn(Some(&file), vec![change("remove", outline)], "c");
    assert_eq!(after.faults, Vec::<String>::new());
    let after = after.file.unwrap();
    let (is, words) = (edges(&after, "remove"), edges(&after, "Remove"));
    assert!((is.right - words.right - sides[1]).abs() <= 1.);
    let remove = told(&after, "remove");
    assert!(remove.contains("icon archive"), "{remove}");
    assert!(!remove.contains("primary"), "{remove}");
}

/// Where the first icon in a box and its words stand from the box's corner, and how large the box is.
fn stands(file: &[u8], name: &str) -> [Edges; 3] {
    let seen = seen(file);
    let id = seen.find(name, &[]).unwrap();
    let of = seen.edges(&id).unwrap();
    let inside = seen.whole(&id);
    let icon = inside.iter().find(|id| seen.icon(id).is_some()).unwrap();
    let words = inside.iter().find(|id| seen.words(id).is_some()).unwrap();
    [icon, words, &id].map(|id| seen.edges(id).unwrap().from([of.left, of.top]))
}

#[test]
fn an_icon_and_its_words_stay_together_in_the_middle_of_a_wide_button() {
    let save = What::Button {
        words: "Save".into(),
        kind: Some(ButtonKind::Primary),
        width: Some(343),
        icon: Some("archive".into()),
    };
    let steps = vec![add("save", save, Place::Under(beside("card", 16)))];
    let file = drawn(Some(&till()), steps, "b").file.unwrap();
    for (set, size) in [
        (says("Save and count the till again"), [343., 44.]),
        (
            Set {
                width: Some(200),
                height: Some(60),
                ..Set::default()
            },
            [200., 60.],
        ),
        (
            Set {
                width: Some(300),
                look: Some(Look {
                    size: Some(20),
                    ..Look::default()
                }),
                ..says("Save it")
            },
            [300., 44.],
        ),
    ] {
        let after = drawn(Some(&file), vec![change("save", set)], "c");
        assert_eq!(after.faults, Vec::<String>::new());
        let [icon, words, save] = stands(&after.file.unwrap(), "save");
        assert_eq!([save.wide(), save.high()], size);
        assert_eq!(words.left - icon.right, 8.);
        for (start, end, long) in [
            (icon.left, words.right, save.right),
            (icon.top, icon.bottom, save.bottom),
            (words.top, words.bottom, save.bottom),
        ] {
            assert!((start + end - long).abs() < 1., "{start} {end} {long}");
        }
    }
}

#[test]
fn a_row_keeps_its_width_and_where_its_words_begin() {
    let row = What::Box {
        width: 343,
        height: 56,
        look: None,
    };
    let a_row = |[from, to]: [i32; 2]| {
        vec![
            add("row", row.clone(), Place::Under(beside("card", 16))),
            add("put away", icon("archive"), within("row", from, 19)),
            add("said", text("Notes", None), within("row", to, 18)),
        ]
    };
    let words = "All that was put away since the morning";
    for at in [[12, 40], [313, 16]] {
        let file = drawn(Some(&till()), a_row(at), "b").file.unwrap();
        let [icon, said, row] = stands(&file, "row");
        let after = drawn(Some(&file), vec![change("row", says(words))], "c");
        let [icon_now, now, row_now] = stands(&after.file.unwrap(), "row");
        assert_eq!((icon_now, row_now), (icon, row));
        assert_eq!([now.left, now.top], [said.left, said.top]);
        assert!(now.wide() > said.wide());
    }
}

#[test]
fn an_icon_alone_stays_in_the_middle_of_its_button() {
    let bin = What::Button {
        words: String::new(),
        kind: None,
        width: None,
        icon: Some("trash".into()),
    };
    let file = drawn(
        Some(&till()),
        vec![add("bin", bin, Place::Under(beside("card", 16)))],
        "b",
    );
    let wide = Set {
        width: Some(100),
        ..Set::default()
    };
    let after = drawn(file.file.as_deref(), vec![change("bin", wide)], "c");
    let seen = seen(&after.file.unwrap());
    let id = seen.find("bin", &[]).unwrap();
    let (bin, icon) = (seen.edges(&id), seen.edges(&seen.children(&id)[0]));
    let (bin, icon) = (bin.unwrap(), icon.unwrap());
    assert_eq!(bin.wide(), 100.);
    assert_eq!(icon.left - bin.left, bin.right - icon.right);
}

#[test]
fn a_shape_is_drawn_as_its_path_says_and_put_down_by_its_corner() {
    let line = What::Shape {
        path: "M10 50 L60 20 L110 40".into(),
        look: Some(Look {
            border: Some("success".into()),
            thick: Some(2),
            ..Look::default()
        }),
    };
    let worked = drawn(
        Some(&till()),
        vec![add("week", line, within("card", 16, 60))],
        "b",
    );
    let file = worked.file.unwrap();
    let (week, card) = (edges(&file, "week"), edges(&file, "card"));
    let at = week.from([card.left, card.top]);
    assert_eq!(
        [at.left, at.top, at.right, at.bottom],
        [16., 60., 116., 90.]
    );
    let week = told(&file, "week");
    assert!(week.contains("shape 100x30"), "{week}");
    assert!(week.contains("border success"), "{week}");
}

#[test]
fn a_picture_fills_its_box_in_its_own_proportions() {
    let picture = |file: &str, width| What::Picture {
        file: file.into(),
        width,
        height: None,
        look: None,
    };
    let place = || Place::Under(beside("title", 8));
    let steps = vec![add("photo", picture(PHOTO, Some(150)), place())];
    let file = drawn(Some(&till()), steps, "b").file.unwrap();
    let photo = told(&file, "photo");
    assert!(photo.contains("picture 150x100"), "{photo}");
    let own = vec![add("photo", picture(PHOTO, None), place())];
    let file = drawn(Some(&till()), own, "b").file.unwrap();
    assert_eq!(edges(&file, "photo").wide(), 300.);
    let why = refusal(vec![add("photo", picture(KIT, None), place())]);
    assert!(why.contains("is no picture"), "{why}");
}

#[test]
fn a_copy_wears_the_colours_of_the_ground_it_is_put_on() {
    let light = What::Copy {
        of: "till".into(),
        from: None,
        words: None,
        dark: Some(false),
    };
    let beside_till = Place::RightOf(beside("till", 60));
    let steps = [
        add("till-light", light, beside_till),
        add(
            "another",
            copy("a-2"),
            Place::Under(beside("till-light", 60)),
        ),
    ];
    let mut file = drawn(Some(&till()), steps[..1].to_vec(), "b").file.unwrap();
    let (dark, light) = (edges(&file, "till"), edges(&file, "till-light"));
    assert_eq!([light.left - dark.right, light.top], [60., dark.top]);
    let of = |file: &[u8], node: &str| {
        let all = told(file, node);
        let looks = all.lines().filter_map(|line| line.split_once(", "));
        looks.map(|(_, look)| look.to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(
        of(&file, "till-light"),
        of(&file, "till"),
        "by the same names"
    );
    assert!(!told(&file, "till-light").contains('#'));
    file = drawn(Some(&file), steps[1..].to_vec(), "c")
        .file
        .unwrap_or(file);
    assert_eq!(
        of(&file, "another"),
        of(&file, "till").split_off(1)[..3].to_vec()
    );
}

#[test]
fn a_copy_comes_from_another_canvas_with_other_words() {
    let from_the_kit = |of: &str| What::Copy {
        of: of.into(),
        from: Some(KIT.into()),
        words: Some(vec!["Tips".into(), "Shared by hand".into()]),
        dark: None,
    };
    let steps = vec![add(
        "tips",
        from_the_kit("card"),
        Place::Under(beside("card", 16)),
    )];
    let file = drawn(Some(&till()), steps, "b").file.unwrap();
    let tips = told(&file, "tips");
    assert!(tips.contains("Shared by hand"), "{tips}");
    assert_eq!(edges(&file, "tips").wide(), edges(&file, "card").wide());
    let why = refusal(vec![add(
        "tips",
        from_the_kit("shelf"),
        within("till", 0, 0),
    )]);
    assert!(why.contains(KIT) && why.contains("shelf"), "{why}");
}

#[test]
fn a_copied_picture_comes_along_with_its_canvas_left_behind() {
    let copied = What::Copy {
        of: "photo".into(),
        from: Some(KIT.into()),
        words: None,
        dark: None,
    };
    let steps = vec![add("photo", copied, Place::Under(beside("card", 16)))];
    let file = drawn(Some(&till()), steps, "b").file.unwrap();
    let seen = seen(&file);
    let id = seen.find("photo", &[]).unwrap();
    let fills = seen.node(&id).and_then(Node::fills).unwrap();
    let Some(Paint::Image(paint)) = fills.last() else {
        panic!("{}", told(&file, "photo"));
    };
    let picture = seen.document.picture(&paint.image).unwrap();
    assert_eq!(*picture.bytes, *photo(300, 200));
}

#[test]
fn a_change_holds_a_look_to_what_the_thing_has() {
    let ring = rectangle("ring", [0., 0., 80., 40.], |node| {
        node.strokes = solid(0x112233ff);
        node.stroke_width = StrokeWidth::Uniform(2.);
    });
    let file = canvas([("main", vec![ring])]).write().unwrap();
    let red = Look {
        border: Some("danger".into()),
        ..Look::default()
    };
    let looks = |look| Set {
        look: Some(look),
        ..Set::default()
    };
    let after = drawn(Some(&file), vec![change("ring", looks(red))], "b");
    let after = after.file.unwrap();
    assert!(told(&after, "ring").contains("border danger"));
    let Some(Node::Rectangle(ring)) = seen(&after).node("ring").cloned() else {
        panic!("the ring is another thing");
    };
    assert_eq!(ring.stroke_width, StrokeWidth::Uniform(2.));
    let photo = What::Picture {
        file: PHOTO.into(),
        width: Some(150),
        height: None,
        look: None,
    };
    let why = refusal(vec![
        add("photo", photo, Place::Under(beside("card", 16))),
        change("photo", looks(filled("danger"))),
    ]);
    assert!(why.contains("a picture has no fill"), "{why}");
    let large = Look {
        size: Some(20),
        ..Look::default()
    };
    let why = refusal(vec![
        add(
            "empty",
            What::Box {
                width: 40,
                height: 40,
                look: None,
            },
            within("card", 200, 16),
        ),
        change("empty", looks(large)),
    ]);
    assert!(why.contains("has no size"), "{why}");
}

#[test]
fn a_look_says_only_what_a_thing_has() {
    let bordered = What::Text {
        words: "Paid".into(),
        width: None,
        look: Some(Look {
            border: Some("border".into()),
            ..Look::default()
        }),
    };
    let why = refusal(vec![add("paid", bordered, within("card", 0, 0))]);
    assert!(why.contains("a text has no border"), "{why}");
    let code = Look {
        mono: Some(true),
        underline: Some(true),
        line: Some(20),
        opacity: Some(50),
        ..Look::default()
    };
    let set = Set {
        look: Some(code),
        ..Set::default()
    };
    let file = drawn(Some(&till()), vec![change("title", set)], "b")
        .file
        .unwrap();
    assert_eq!(edges(&file, "title").high(), 20.);
}

#[test]
fn a_node_that_goes_leaves_its_place_or_closes_it_as_was_asked() {
    let file = till();
    let gone = |close| {
        let step = Step::Remove {
            node: "pay".into(),
            close,
        };
        drawn(Some(&file), vec![step], "b").file.unwrap()
    };
    let was = edges(&file, "fine print").top;
    assert_eq!(edges(&gone(None), "fine print").top, was);
    let closed = edges(&gone(Some(true)), "fine print").top;
    assert_eq!(closed, edges(&file, "pay").top);
}

#[test]
fn the_same_steps_are_done_in_each_frame_that_is_named() {
    let mut steps = a_screen("till");
    steps.push(Step::Frame {
        name: "till-light".into(),
        width: 375,
        height: 700,
        dark: Some(false),
    });
    steps.push(add(
        "card-light",
        What::Copy {
            of: "card".into(),
            from: None,
            words: Some(vec!["Count it".into(), "By hand".into()]),
            dark: None,
        },
        within("till-light", 16, 80),
    ));
    let file = drawn(None, steps, "a").file.unwrap();
    let asked = Drawing {
        frames: Some(vec!["till".into(), "till-light".into()]),
        ..drawing(vec![add(
            "logo",
            text("Till", None),
            within("card", 200, 16),
        )])
    };
    let refused = draw(Some(&file), &asked, "b").err().unwrap().message;
    assert!(refused.contains("step 1 in "), "{refused}");
    assert!(refused.contains("nothing was drawn"), "{refused}");
    let rename = change(
        "card-light",
        Set {
            name: Some("card".into()),
            ..Set::default()
        },
    );
    let file = drawn(Some(&file), vec![rename], "b").file.unwrap();
    let worked = draw(Some(&file), &asked, "c").unwrap();
    assert_eq!(worked.nodes.len(), 2);
    let ambiguous = draw(Some(&worked.file.unwrap()), &drawing(vec![the_undo()]), "d");
    let ambiguous = ambiguous.err().unwrap().message;
    assert!(
        ambiguous.contains("2 nodes are named \"card\""),
        "{ambiguous}"
    );
}

#[test]
fn a_step_that_can_not_be_done_says_which_and_why() {
    let refused = refusal(vec![the_undo(), change("nobody", says("x"))]);
    assert!(
        refused.starts_with("step 2, nothing was drawn: "),
        "{refused}"
    );
    assert!(refused.contains("nobody"), "{refused}");
    assert!(refusal(vec![]).contains("steps is empty"));
    assert!(refusal(vec![change("pay", Set::default())]).contains("set is empty"));
    let into_itself = Step::Move {
        node: "card".into(),
        to: Place::Under(beside("title", 4)),
    };
    assert!(refusal(vec![into_itself]).contains("itself"));
}

#[test]
fn a_node_moved_elsewhere_is_taken_from_where_it_was() {
    let file = till();
    let moved = Step::Move {
        node: "fine print".into(),
        to: Place::Under(beside("note", 4)),
    };
    let worked = drawn(Some(&file), vec![moved], "b");
    let after = worked.file.unwrap();
    assert_eq!(
        edges(&after, "fine print").top - edges(&after, "note").bottom,
        4.
    );
    let seen = seen(&after);
    let [fine, card] = ["fine print", "card"].map(|name| seen.find(name, &[]).unwrap());
    assert_eq!(seen.parent(&fine), Some(&card));
}

#[test]
fn a_look_says_the_frames_and_all_in_one_of_them() {
    let seen = seen(&till());
    let frames = work::look(&seen, None, None).unwrap();
    assert_eq!(
        frames.join("\n"),
        "a-1 \"till\": box 375x700 at 0,0, background"
    );
    let inside = work::look(&seen, Some("till"), None).unwrap().join("\n");
    assert!(inside.contains("text \"Count the till\""), "{inside}");
    assert!(
        inside.contains("\n    a-"),
        "what is in the card is under it: {inside}"
    );
    let near = work::look(&seen, Some("till"), Some(1)).unwrap().join("\n");
    assert!(!near.contains("Count the till"), "{near}");
}

struct Caller;

impl Program for Caller {
    const NAME: &'static str = AGENT;
    type Op = Op;
    type Query = ();
    type Reply = Option<Result<Vec<u8>, Error>>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Self::Reply, Error> {
        ANSWERED.get(ctx)
    }
}

impl Awaiting for Caller {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        let answer = ctx.call_raw(PROGRAM, abi::encode(&op)).await;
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
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<files::Files>(files::PROGRAM);
    chain.seat_awaiting::<Canvas>(PROGRAM);
    chain.seat_awaiting::<Caller>(AGENT);
    chain.seat_awaiting::<Caller>(GUEST);
    for program in ["access", files::PROGRAM, PROGRAM, AGENT, GUEST] {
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

fn answered(chain: &MockChain, op: &Op) -> Result<Drawn, Error> {
    answered_to(chain, AGENT, op)
}

fn answered_to(chain: &MockChain, who: &str, op: &Op) -> Result<Drawn, Error> {
    chain.submit(signed(ADA), who, op).unwrap();
    chain.answer_reads().unwrap();
    answer(chain, who)
}

fn answer(chain: &MockChain, who: &str) -> Result<Drawn, Error> {
    let answered: Option<Result<Vec<u8>, Error>> = chain.query(who, &()).unwrap();
    let answer = answered.expect("canvas answered its caller")?;
    Ok(abi::decode(&answer).unwrap())
}

fn kept(chain: &MockChain) -> Vec<u8> {
    let read = files::Query::Read {
        path: TILL.into(),
        at: None,
        offset: 0,
        len: u64::MAX,
    };
    match chain.query(files::PROGRAM, &read).unwrap() {
        files::Reply::Contents(contents) => contents.bytes,
        other => panic!("{other:?}"),
    }
}

fn edits_of(chain: &MockChain, canvas: &str) -> PageResponse<Edit> {
    edits_from(chain, canvas, PageRequest::first(1))
}

fn edits(chain: &MockChain, page: PageRequest) -> PageResponse<Edit> {
    edits_from(chain, TILL, page)
}

fn edits_from(chain: &MockChain, canvas: &str, page: PageRequest) -> PageResponse<Edit> {
    let asked = Query::Edits {
        canvas: canvas.into(),
        page,
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Edits(edits) => edits,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_draw_lands_in_files_and_is_taken_back_from_there() {
    let chain = chain();
    let begun = answered(&chain, &Op::Draw(drawing(a_screen("till")))).unwrap();
    let file = kept(&chain);
    let undo = Drawing {
        said: Some("a button under the card".into()),
        ..drawing(vec![the_undo()])
    };
    let drawn = answered(&chain, &Op::Draw(undo)).unwrap();
    let address = format!("@{PROGRAM}{TILL}");
    assert!(drawn.link.starts_with(&address), "{}", drawn.link);
    let after = kept(&chain);
    assert_eq!(
        edges(&after, "undo").top - edges(&after, "card").bottom,
        16.
    );
    let newest = edits(&chain, PageRequest::first(1));
    assert_eq!(newest.items[0].edit, drawn.edit.unwrap());
    assert_eq!(
        newest.items[0].said.as_deref(),
        Some("a button under the card")
    );
    let page = PageRequest {
        after: newest.next,
        ..PageRequest::first(1)
    };
    let older = edits(&chain, page);
    assert_eq!(older.items[0].edit, begun.edit.unwrap());
    let back = Op::TakeBack {
        edit: drawn.edit.unwrap(),
    };
    answered(&chain, &back).unwrap();
    let is = kept(&chain);
    assert!(seen(&file).document == seen(&is).document);
    let newest = edits(&chain, PageRequest::first(1));
    assert!(newest.items[0].taken_back.is_some());
    let again = answered(&chain, &back).unwrap_err();
    assert_eq!(again.code, code::WRONG_STATE);
    let same = change("title", says("Count the till"));
    let same = answered(&chain, &Op::Draw(drawing(vec![same]))).unwrap();
    assert_eq!(same.edit, None);
    assert_eq!(kept(&chain), is, "what says the same writes nothing");
}

#[test]
fn a_draw_that_costs_more_than_one_read_may_says_what_to_do_instead() {
    let chain = chain();
    let draw = Op::Draw(drawing(a_screen("till")));
    chain.submit(signed(ADA), AGENT, &draw).unwrap();
    let (asked, _) = chain.reads().pop().unwrap();
    let stopped = Error::new(code::TRAP, "the run spent its fuel");
    chain.refuse_read(asked, stopped).unwrap();
    let refused = answer(&chain, AGENT).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(refused.message.contains("ask for fewer"), "{refused:?}");
}

#[test]
fn a_cover_is_a_canvas_of_its_own_with_the_first_screen() {
    let chain = chain();
    let cover = |canvas: &str, on| {
        let canvas = canvas.into();
        match chain.query(PROGRAM, &Query::Cover { canvas, on })? {
            Reply::Cover(cover) => Ok::<_, Error>(cover),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(cover(TILL, None).unwrap_err().code, code::NOT_FOUND);
    let steps = [a_screen("till"), vec![frame("later")]].concat();
    answered(&chain, &Op::Draw(drawing(steps))).unwrap();
    let listed = BlobId::Sha256([1; 32]);
    let changed = cover(TILL, Some(listed)).unwrap_err();
    assert_eq!(changed.code, code::WRONG_STATE);
    let file = cover(TILL, None).unwrap().expect("a screen");
    assert!(told(&file, "till").contains("Count the till"));
    assert_eq!(seen(&file).document.frames().len(), 1);
    let empty = Document::begun("nothing", grida::cg::CGColor::WHITE);
    put(&chain, KIT, empty.write().unwrap());
    assert_eq!(cover(KIT, None).unwrap(), None);
}

#[test]
fn a_look_goes_on_until_its_own_file_changes() {
    let chain = chain();
    answered(&chain, &Op::Draw(drawing(a_screen("till")))).unwrap();
    let look = |after| {
        let asked = Query::Look {
            canvas: TILL.into(),
            node: Some("till".into()),
            deep: None,
            page: Some(PageRequest::resume(after, 1)),
        };
        match chain.query(PROGRAM, &asked)? {
            Reply::Look(stands) => Ok::<_, Error>(stands),
            other => panic!("{other:?}"),
        }
    };
    let first = look(None).unwrap();
    assert!(first.lines.contains("till"));
    assert!(first.next.is_some());
    put(&chain, "/shared/notes", b"new".to_vec());
    let second = look(first.next.clone()).unwrap();
    assert!(second.lines.contains("card"), "{}", second.lines);
    answered(&chain, &Op::Draw(drawing(vec![the_undo()]))).unwrap();
    assert_eq!(look(first.next).unwrap_err().code, code::STALE);
}

#[test]
fn two_draws_on_one_file_land_in_either_order_and_the_last_to_land_is_newest() {
    for button_first in [true, false] {
        let chain = chain();
        answered(&chain, &Op::Draw(drawing(a_screen("till")))).unwrap();
        let undo = Op::Draw(drawing(vec![the_undo()]));
        let renamed = Op::Draw(drawing(vec![change("title", says("Count the safe"))]));
        chain.submit(signed(ADA), AGENT, &undo).unwrap();
        let button = chain.reads()[0].0;
        chain.submit(signed(ADA), GUEST, &renamed).unwrap();
        let title = chain
            .reads()
            .into_iter()
            .find(|(id, _)| *id != button)
            .unwrap()
            .0;
        chain.answer_read(button).unwrap();
        chain.answer_read(title).unwrap();
        let order = if button_first {
            [button, title]
        } else {
            [title, button]
        };
        for ticket in order {
            chain.ready_read(ticket).unwrap();
        }
        assert_eq!(
            chain.reads().len(),
            1,
            "one draw has to use the changed file"
        );
        chain.answer_reads().unwrap();
        let after = kept(&chain);
        assert_eq!(words(&after, "title"), "Count the safe");
        assert_eq!(words(&after, "undo"), "Undo");
        let undo = answer(&chain, AGENT).unwrap().edit.unwrap();
        let title = answer(&chain, GUEST).unwrap().edit.unwrap();
        let newest = edits(&chain, PageRequest::first(1));
        assert_eq!(hears(&chain, TILL), Some(Some(newest.items[0].by)));
        let older = edits(&chain, PageRequest::resume(newest.next, 1));
        let order = if button_first {
            [title, undo]
        } else {
            [undo, title]
        };
        assert_eq!([newest.items[0].edit, older.items[0].edit], order);
        assert!(order[0] > order[1]);
        answered(&chain, &Op::TakeBack { edit: undo }).unwrap();
        let after = kept(&chain);
        assert_eq!(words(&after, "title"), "Count the safe");
        assert!(seen(&after).find("undo", &[]).is_err());
    }
}

#[test]
fn the_same_draw_can_only_be_taken_back_once_even_with_two_answers_out() {
    let chain = chain();
    answered(&chain, &Op::Draw(drawing(a_screen("till")))).unwrap();
    let after = answered(&chain, &Op::Draw(drawing(vec![the_undo()]))).unwrap();
    let take = Op::TakeBack {
        edit: after.edit.unwrap(),
    };
    chain.submit(signed(ADA), AGENT, &take).unwrap();
    let first = chain.reads()[0].0;
    chain.submit(signed(ADA), GUEST, &take).unwrap();
    let second = chain
        .reads()
        .into_iter()
        .find(|(ticket, _)| *ticket != first)
        .unwrap()
        .0;
    chain.answer_read(first).unwrap();
    chain.answer_read(second).unwrap();
    chain.ready_read(second).unwrap();
    answer(&chain, GUEST).unwrap();
    let once = kept(&chain);
    chain.ready_read(first).unwrap();
    chain.answer_reads().unwrap();
    assert_eq!(answer(&chain, AGENT).unwrap_err().code, code::WRONG_STATE);
    assert_eq!(kept(&chain), once);
    assert!(seen(&once).find("undo", &[]).is_err());
}

fn put(chain: &MockChain, path: &str, bytes: Vec<u8>) {
    let commit = putting(chain, path, bytes);
    chain.submit(signed(ADA), files::PROGRAM, &commit).unwrap();
}

fn putting(chain: &MockChain, path: &str, bytes: Vec<u8>) -> files::Op {
    let content = files::Content::Chunks {
        size: bytes.len() as u64,
        chunks: vec![chain.put_blob(files::CHUNK, bytes).unwrap()],
    };
    files::Op::Commit {
        base: None,
        message: String::new(),
        changes: vec![files::Change::Put {
            path: path.into(),
            exec: false,
            meta: Default::default(),
            content,
        }],
    }
}

#[test]
fn who_may_not_write_a_folder_draws_nothing_there_whatever_this_program_may() {
    let chain = chain();
    put(&chain, TILL, till());
    let guard = files::Op::Guard {
        path: "/shared/design".into(),
    };
    chain.submit(signed(ADA), files::PROGRAM, &guard).unwrap();
    let elsewhere = "/shared/walk/till.grida";
    let drawing_there = Drawing {
        canvas: elsewhere.into(),
        ..drawing(a_screen("till"))
    };
    answered(&chain, &Op::Draw(drawing_there)).unwrap();
    let agent = edits_of(&chain, elsewhere).items[0].by;
    let undo = Op::Draw(drawing(vec![the_undo()]));
    let refused = answered_to(&chain, GUEST, &undo).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(
        refused.message.contains("/shared/design"),
        "{}",
        refused.message
    );
    let let_in = ownership::Op::LetWrite {
        program: files::PROGRAM.into(),
        key: files_trait::item("/shared/design"),
        name: "design".into(),
        to: ownership_role::Letting::Amended {
            add: vec![
                ownership_role::Party::Program(PROGRAM.into()),
                ownership_role::Party::Account(agent),
            ],
            remove: Vec::new(),
        },
        like: None,
    };
    chain
        .submit(signed(ADA), ownership::PROGRAM, &let_in)
        .unwrap();
    let refused = answered_to(&chain, GUEST, &undo).unwrap_err();
    assert!(
        refused.message.contains("may not write"),
        "{}",
        refused.message
    );
    assert_eq!(kept(&chain), till());
    answered(&chain, &undo).unwrap();
    assert_eq!(words(&kept(&chain), "undo"), "Undo");
}

#[test]
fn a_list_of_the_access_role_alone_keeps_whoever_draws_out_too() {
    let chain = chain();
    put(&chain, TILL, till());
    let elsewhere = "/shared/walk/till.grida";
    let drawing_there = Drawing {
        canvas: elsewhere.into(),
        ..drawing(a_screen("till"))
    };
    answered(&chain, &Op::Draw(drawing_there)).unwrap();
    let agent = edits_of(&chain, elsewhere).items[0].by;
    let list = access_role::Op::SetList {
        program: files::PROGRAM.into(),
        key: "/shared/design".into(),
        to: access_role::Letting::Whole(Some(access_role::Ownership::Listed(vec![
            access_role::Party::Program(PROGRAM.into()),
            access_role::Party::Account(agent),
        ]))),
    };
    chain.submit(signed(ADA), "access", &list).unwrap();
    let undo = Op::Draw(drawing(vec![the_undo()]));
    let refused = answered_to(&chain, GUEST, &undo).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(
        refused.message.contains("may not write in /shared/design"),
        "{}",
        refused.message
    );
    assert_eq!(kept(&chain), till());
    answered(&chain, &undo).unwrap();
    assert_eq!(words(&kept(&chain), "undo"), "Undo");
}

#[test]
fn only_a_canvas_is_drawn_on() {
    let chain = chain();
    let elsewhere = Drawing {
        canvas: "/shared/design/till.txt".into(),
        ..drawing(a_screen("till"))
    };
    let refused = answered(&chain, &Op::Draw(elsewhere)).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
}

/// Whether anyone may speak at the canvas, and who hears what is said.
fn hears(chain: &MockChain, canvas: &str) -> Option<Option<AccountNumber>> {
    let asked = resource_trait::Query::Access {
        kind: CANVAS.into(),
        id: talk_id(canvas),
    };
    let asked = ::program::within::Sealed::of::<resource_trait::Op>(&asked);
    match chain.query(PROGRAM, &asked).unwrap() {
        resource_trait::Reply::Access(access) => access.map(|access| {
            assert_eq!(access.posting, resource_trait::Posting::Anyone);
            access.hearing.unwrap().owner
        }),
        other => panic!("{other:?}"),
    }
}

fn described(chain: &MockChain, what: resource_trait::What) -> Option<resource_trait::Described> {
    let asked = resource_trait::Query::Describe { what };
    let asked = ::program::within::Sealed::of::<resource_trait::Op>(&asked);
    match chain.query(PROGRAM, &asked).unwrap() {
        resource_trait::Reply::Described(described) => described,
        other => panic!("{other:?}"),
    }
}

#[test]
fn whoever_drew_last_hears_what_is_said_of_a_canvas_and_before_them_its_folders_owner() {
    let chain = chain();
    assert_eq!(hears(&chain, TILL), None, "nothing is drawn there yet");
    put(&chain, TILL, till());
    assert_eq!(hears(&chain, TILL), Some(None));
    let guard = files::Op::Guard {
        path: "/shared/design".into(),
    };
    chain.submit(signed(ADA), files::PROGRAM, &guard).unwrap();
    let ada = hears(&chain, TILL).unwrap().unwrap();
    let elsewhere = "/shared/walk/till.grida";
    let drawing = Drawing {
        canvas: elsewhere.into(),
        ..drawing(a_screen("till"))
    };
    answered_to(&chain, GUEST, &Op::Draw(drawing)).unwrap();
    let guest = hears(&chain, elsewhere).unwrap().unwrap();
    assert_ne!(ada, guest);
    assert_eq!(edits_of(&chain, elsewhere).items[0].by, guest);
}

#[test]
fn before_anybody_drew_there_the_agent_that_made_a_canvas_hears_what_is_said_of_it() {
    let chain = chain();
    let by_ada = |op: &identity::Op| (chain.submit(signed(ADA), identity::PROGRAM, op)).unwrap();
    let made = by_ada(&identity::Op::CreateAgent {
        name: "Duet".into(),
    });
    let duet: AccountNumber = abi::decode(&made).unwrap();
    by_ada(&identity::Op::SetScript {
        account: duet,
        script: Some(identity::Script {
            calls: AGENT.into(),
            config: String::new(),
        }),
    });
    put(&chain, KIT, till());
    let elsewhere = "/shared/walk/till.grida";
    for path in [TILL, elsewhere] {
        let made = putting(&chain, path, till());
        (chain.submit_acting(AGENT, duet, files::PROGRAM, &made)).unwrap();
        assert_eq!(hears(&chain, path), Some(Some(duet)));
    }
    let guard = files::Op::Guard {
        path: "/shared/design".into(),
    };
    chain.submit(signed(ADA), files::PROGRAM, &guard).unwrap();
    assert_eq!(hears(&chain, TILL), Some(Some(duet)));
    let ada = hears(&chain, KIT).unwrap();
    assert!(ada.is_some_and(|ada| ada != duet), "a person made that one");
    let drawing = Drawing {
        canvas: elsewhere.into(),
        ..drawing(vec![the_undo()])
    };
    answered_to(&chain, GUEST, &Op::Draw(drawing)).unwrap();
    let drew = edits_of(&chain, elsewhere).items[0].by;
    assert_eq!(hears(&chain, elsewhere), Some(Some(drew)));
    by_ada(&identity::Op::RevokeMany {
        accounts: vec![duet],
    });
    assert_eq!(hears(&chain, TILL), Some(ada), "nobody answers as Duet");
}

#[test]
fn a_link_names_the_canvas_or_the_spot_of_it_that_is_talked_about() {
    let chain = chain();
    put(&chain, TILL, till());
    let canvas = "shared/design/till.grida";
    let address = crate::program::screen_address(PROGRAM, TILL, Some("frame/2"));
    let screen = ducklink::on_chain("example-0a1b2c3d", &address).unwrap();
    let opened = ducklink::Link::parse(&screen).unwrap();
    assert_eq!(
        canvas_at(&opened.tail.join("/")),
        Some((TILL.into(), Some(At::Frame("frame/2".into()))))
    );
    let area = "till:40,520,200,80";
    for (path, kind, id) in [
        (canvas.to_owned(), None, None),
        (format!("node/{canvas}/a/22"), Some(NODE), Some("a/22")),
        (format!("node/{canvas}/{area}"), Some(NODE), Some(area)),
        (format!("area/{canvas}/{area}"), Some(AREA), Some(area)),
    ] {
        let tail: Vec<_> = path.split('/').map(str::to_owned).collect();
        let linked = resource_trait::What::Link { tail: tail.clone() };
        let at = described(&chain, linked).unwrap().at;
        at.check().unwrap();
        assert_eq!(at.resource.id, talk_id(TILL));
        assert_eq!(at.anchor.first().map(|part| part.kind.as_str()), kind);
        assert_eq!(
            at.anchor.first().map(|part| part.id.clone()),
            id.map(talk_id)
        );
        let what = resource_trait::What::Object {
            kind: at.resource.kind,
            id: at.resource.id,
            part: at.anchor,
        };
        let label = described(&chain, what).unwrap().label.unwrap();
        assert_eq!(label.title, "till");
        assert_eq!(label.path, tail, "and the spot leads back to its link");
        let parts: Vec<_> = label.path.iter().map(String::as_str).collect();
        let minted = ducklink::mint("example-0a1b2c3d", PROGRAM, &parts).unwrap();
        assert_eq!(ducklink::Link::parse(&minted).unwrap().tail, tail, "{path}");
    }
    let tail = vec!["shared".to_owned(), "notes.md".to_owned()];
    assert_eq!(described(&chain, resource_trait::What::Link { tail }), None);
}
