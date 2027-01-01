//! A canvas written as its file and read again.
use grida::cg::CGColor;
use grida::cg::prelude::{
    FeShadow, FilterShadowEffect, LayoutPositioning, StrokeAlign, StrokeDashArray, StrokeWidth,
};
use grida::node::factory::NodeFactory;
use grida::node::schema::LayoutChildStyle;
use grida_editor::document::Guide;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::*;
use crate::document::{Links, keep_picture};
use crate::testing::{
    Stands, canvas, container, of_a_newer_grida, pictured, rectangle, solid, text,
};

fn again(document: &Document) -> Document {
    Document::read(&document.write().unwrap(), &Document::default()).unwrap()
}

#[test]
fn every_kind_of_node_a_file_has_a_place_for_comes_back_as_it_was() {
    let make = NodeFactory::new();
    // A line's alignment means nothing, and Grida's reader always says center.
    let mut line = make.create_line_node();
    line._data_stroke_align = StrokeAlign::Center;
    let kinds = [
        ("container", Record::Container(make.create_container_node())),
        ("tray", Record::Tray(make.create_tray_node())),
        ("group", Record::Group(make.create_group_node())),
        ("rectangle", Record::Rectangle(make.create_rectangle_node())),
        ("ellipse", Record::Ellipse(make.create_ellipse_node())),
        ("line", Record::Line(line)),
        ("text", Record::TextSpan(make.create_text_span_node())),
        ("path", Record::Path(make.create_path_node())),
        (
            "polygon",
            Record::RegularPolygon(make.create_regular_polygon_node()),
        ),
        (
            "star",
            Record::RegularStarPolygon(make.create_regular_star_polygon_node()),
        ),
        (
            "words",
            Record::MarkdownEmbed(make.create_markdown_embed_node()),
        ),
    ];
    for (id, record) in kinds {
        assert!(keeps(&record), "{id}");
        let written = canvas([("s", vec![Stands::of(id, record)])]);
        let read = again(&written);
        // The reader makes a level node's matrix from a cosine and a sine, which gives a zero of
        // it the other sign. It is the same number.
        let said = |document: &Document| {
            format!("{:#?}", document.nodes[id].record()).replace("-0.0,", "0.0,")
        };
        assert_eq!(said(&read), said(&written));
        assert_eq!(read, written);
    }
}

#[test]
fn what_is_set_of_a_node_stands_in_the_file() {
    let card = container("card", [1000.5, -20., 400., 300.], |card| {
        card.fills = solid(0x336699ff);
        card.strokes = solid(0x00000019);
        card.stroke_width = StrokeWidth::Uniform(1.5);
        card.clip = true;
        card.effects.shadows = vec![FilterShadowEffect::DropShadow(FeShadow {
            dx: 0.,
            dy: 10.,
            blur: 40.,
            spread: -2.,
            color: CGColor::from_rgba(0, 0, 0, 128),
            active: true,
        })];
    });
    let label = text("label", [12., 34.5], "Total 5,000원 👍", |label| {
        label.fills = solid(0x101010ff);
        label.width = Some(120.);
        label.max_lines = Some(2);
        label.text_style.font_family = "Instrument Sans".to_owned();
        label.text_style.font_size = 13.;
    });
    let grows = rectangle("grows", [0., 0., 40., 40.], |shape| {
        shape.opacity = 0.25;
        shape.stroke_style.stroke_dash_array = Some(StrokeDashArray(vec![6., 4.]));
        shape.layout_child = Some(LayoutChildStyle {
            layout_grow: 1.,
            layout_positioning: LayoutPositioning::Absolute,
        });
    });
    let under = [label.called("Total").locked(), grows];
    let written = canvas([
        ("s", vec![card.called("카드").with(under)]),
        ("empty", Vec::new()),
    ]);
    assert_eq!(again(&written), written);
}

#[test]
fn a_scene_keeps_its_name_its_ground_and_its_guides() {
    let mut written = canvas([("one", Vec::new()), ("two", Vec::new())]);
    let guide = |axis, offset| Guide { axis, offset };
    written.scenes.insert(
        "two".to_owned(),
        Scene {
            name: "가격 화면".to_owned(),
            ground: Some(CGColor::from_rgba(20, 20, 20, 255)),
            guides: vec![guide(Axis::X, 12.5), guide(Axis::Y, -40.)],
        },
    );
    let read = again(&written);
    assert_eq!(read.scenes, written.scenes);
    assert_eq!(read.scene_ids(), ["one", "two"]);
}

#[test]
fn what_stands_in_one_node_keeps_its_order_however_much_it_is() {
    let many = (0..5000).map(|at| rectangle(&format!("n{at}"), [at as f32, 0., 1., 1.], |_| {}));
    let written = canvas([("s", many.collect())]);
    assert_eq!(again(&written).children("s"), written.children("s"));
}

#[test]
fn a_picture_is_kept_once_and_only_while_something_shows_it() {
    let mut pictures = Pictures::new();
    let shown = keep_picture(&mut pictures, "png", b"shown");
    let again_shown = keep_picture(&mut pictures, "png", b"shown");
    assert_eq!(shown, again_shown);
    let left = keep_picture(&mut pictures, "png", b"let go of");
    let boxes = ["a", "b"].map(|id| pictured(id, [0., 0., 9., 9.], shown.clone()));
    let mut written = canvas([("s", boxes.to_vec())]);
    written.pictures = pictures;
    let read = again(&written);
    assert_eq!(read, written);
    let picture = read.picture(&shown).unwrap();
    assert_eq!(
        (picture.ext.as_str(), &*picture.bytes),
        ("png", &b"shown"[..])
    );
    assert_eq!(read.picture(&left), None);

    let image = written.pictures.get_mut(picture_named(&shown)).unwrap();
    image.bytes = Arc::from(&b"other"[..]);
    let changed = Document::read(&written.write().unwrap(), &read).unwrap();
    assert_eq!(&*changed.picture(&shown).unwrap().bytes, b"other");
    assert_ne!(read, changed);
    let (mut editor, mut changes) = crate::changes::Changes::open(&read, "s").unwrap();
    changes.take_in(&changed, &mut editor);
    assert_eq!(changes.draft(), &changed);
    let mut imported = changed.clone();
    let added = keep_picture(&mut imported.pictures, "png", b"shown");
    assert_eq!(&*imported.picture(&added).unwrap().bytes, b"shown");
    assert_eq!(&*imported.picture(&shown).unwrap().bytes, b"other");
    changes.stem("copy".to_owned());
    assert!(changes.pasted(&read, "a").is_none());
}

#[test]
fn one_document_is_always_the_same_bytes() {
    let shapes = ["a", "b"].map(|id| rectangle(id, [0., 0., 9., 9.], |_| {}));
    let document = canvas([("s", shapes.to_vec())]);
    let bytes = document.write().unwrap();
    assert_eq!(again(&document).write().unwrap(), bytes);
}

#[test]
fn a_document_of_grida_s_without_an_archive_is_read_as_well() {
    let document = canvas([("s", vec![rectangle("a", [0., 0., 9., 9.], |_| {}).locked()])]);
    let raw = document.canvas().unwrap();
    assert_eq!(Document::read(&raw, &Document::default()), Ok(document));
}

#[test]
fn what_is_no_whole_canvas_is_not_read() {
    let document = canvas([("s", vec![rectangle("a", [0., 0., 9., 9.], |_| {})])]);
    let raw = document.canvas().unwrap();
    let archive = document.write().unwrap();
    let cut = |bytes: &[u8], at: usize| Document::read(&bytes[..at], &Document::default());
    for at in 0..raw.len() / 2 {
        assert!(cut(&raw, at).is_err(), "{at} bytes of the document");
    }
    for at in 0..archive.len() {
        assert!(cut(&archive, at).is_err(), "{at} bytes of the archive");
    }
    let old = br#"{"version":"0.0.1","document":{"nodes":{}}}"#;
    assert!(Document::read(old, &Document::default()).is_err());
}

#[test]
fn a_file_with_a_node_of_a_newer_grida_is_shown_without_it_and_never_written_over() {
    let shapes = ["a", "b"].map(|id| rectangle(id, [0., 0., 9., 9.], |_| {}));
    let raw = of_a_newer_grida(&canvas([("s", shapes.to_vec())]), "b");
    let read = Document::read(&raw, &Document::default()).unwrap();
    assert_eq!(read.children("s"), ["a"]);
    assert_eq!(read.unknown, 1);
    assert!(read.write().is_err());
}

#[test]
fn grida_itself_reads_the_rounded_vector_and_the_layer_keeps_its_mask_kind() {
    use grida::cg::prelude::{Paints, StrokeJoin, StrokeMarkerPreset};
    use grida::cg::{ImageMaskType, LayerMaskType};
    use grida::io::io_grida_fbs::decode_with_id_map;
    use grida::node::schema::VectorNodeRec;
    use grida::vectornetwork::{VectorNetwork, VectorNetworkSegment};

    let mask = LayerMaskType::Image(ImageMaskType::Luminance);
    let line = NodeFactory::new().create_line_node();
    let curve = VectorNodeRec {
        active: true,
        opacity: 1.,
        blend_mode: line.blend_mode,
        mask: Some(mask),
        effects: line.effects,
        transform: line.transform,
        network: VectorNetwork {
            vertices: vec![(0., 0.), (60., 40.)],
            segments: vec![VectorNetworkSegment {
                a: 0,
                b: 1,
                ta: (30., 0.),
                tb: (0., -20.),
            }],
            regions: Vec::new(),
        },
        corner_radius: 16.,
        fills: Paints::default(),
        strokes: solid(0x1a804dff),
        stroke_width: 4.,
        stroke_width_profile: None,
        stroke_align: StrokeAlign::Center,
        stroke_cap: line.stroke_cap,
        stroke_join: StrokeJoin::default(),
        stroke_miter_limit: line.stroke_miter_limit,
        stroke_dash_array: None,
        marker_start_shape: StrokeMarkerPreset::None,
        marker_end_shape: StrokeMarkerPreset::VerticalBar,
        layout_child: None,
    };
    let shape = Stands::of("zig", Record::Vector(curve))
        .called("Corners")
        .locked();
    let frame = container("card", [0., 0., 100., 100.], |_| {}).with([shape]);
    let other = rectangle("box", [1., 2., 3., 4.], |_| {});
    let written = canvas([("one", vec![frame]), ("two", vec![other])]);
    let decoded = decode_with_id_map(&written.canvas().unwrap()).unwrap();
    let (id, _) = decoded
        .id_map
        .iter()
        .find(|(_, name)| name.as_str() == "zig")
        .unwrap();
    let Record::Vector(shape) = decoded.scenes[0].graph.get_node(id).unwrap() else {
        panic!()
    };
    assert_eq!(shape.corner_radius, 16.);
    assert_eq!(shape.network.vertices, [(0., 0.), (60., 40.)]);
    assert_eq!(shape.stroke_width, 4.);
    let read = again(&written);
    assert_eq!(read.links(), written.links());
    assert!(read.nodes["zig"].is_locked);
    assert_eq!(read.name("zig").as_deref(), Some("Corners"));
    let Record::Vector(shape) = read.nodes["zig"].record() else {
        panic!()
    };
    assert_eq!(shape.mask, Some(mask));
    assert_eq!(shape.corner_radius, 16.);
}

/// Three screens in two scenes, each a list in a box, and a line beside them that is none.
fn screens() -> Document {
    let screen = |id: &str| {
        let rows = (0..40).map(|at| {
            let id = format!("{id} row {at}");
            text(&id, [0., at as f32 * 20.], &id, |_| {})
        });
        let list = container(&format!("{id} list"), [0., 0., 90., 800.], |_| {}).with(rows);
        container(id, [0., 0., 100., 900.], |_| {}).with([list])
    };
    let line = rectangle("line", [0., 0., 9., 1.], |_| {});
    let first = vec![screen("home"), line, screen("till")];
    canvas([("one", first), ("two", vec![screen("days")])])
}

/// The packed bytes of each frame's inside, by the frame.
fn insides(file: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let read = Document::read(file, &Document::default()).unwrap();
    let insides = read.filed.insides.iter();
    insides
        .map(|inside| (inside.frame.clone(), inside.part.packed().to_vec()))
        .collect()
}

fn unzipped(file: &[u8]) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(file)).unwrap();
    let mut document = Vec::new();
    let mut entry = archive.by_name(DOCUMENT).unwrap();
    entry.read_to_end(&mut document).unwrap();
    document
}

/// What Grida's own reader finds in a file: each node's children, by the names the file has.
fn by_grida(file: &[u8]) -> Links {
    let decoded = grida::io::io_grida_fbs::decode_with_id_map(&unzipped(file)).unwrap();
    let named = |ids: &[NodeId]| ids.iter().map(|id| decoded.id_map[id].clone()).collect();
    let mut links = Links::from([(SCENES.to_owned(), decoded.scene_ids.clone())]);
    for (id, scene) in decoded.scene_ids.iter().zip(&decoded.scenes) {
        let mut left = vec![(id.clone(), scene.graph.roots().to_vec())];
        while let Some((id, children)) = left.pop() {
            for child in &children {
                let under = scene.graph.get_children(child).cloned().unwrap_or_default();
                left.push((decoded.id_map[child].clone(), under));
            }
            if !children.is_empty() {
                links.insert(id, named(&children));
            }
        }
    }
    links
}

#[test]
fn a_screen_nobody_touched_goes_into_the_next_file_as_it_is() {
    let file = screens().write().unwrap();
    let mut document = Document::read(&file, &Document::default()).unwrap();
    let was = insides(&file);
    assert_eq!(was.keys().collect::<Vec<_>>(), ["days", "home", "till"]);
    let words = text("till row 3", [0., 60.], "Two flat whites", |_| {}).node;
    document.nodes.insert("till row 3".to_owned(), words);
    let is = insides(&document.write().unwrap());
    let changed: Vec<_> = is.iter().filter(|(id, part)| was[*id] != **part).collect();
    assert_eq!(
        changed.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        ["till"]
    );
    // Of the others no node was asked for, but those that are screens themselves.
    let asked = |id: &str| format!("{:?}", document.nodes[id]).contains("TextSpan");
    assert!(asked("till row 4") && !asked("home row 4") && !asked("days row 4"));
    assert_eq!(again(&document), document);
}

/// The frames whose insides `now` has for itself and not from `was`.
fn packed_anew(was: &Document, now: &Document) -> Vec<String> {
    let is_kept = |now: &Arc<Inside>| was.filed.insides.iter().any(|was| Arc::ptr_eq(was, now));
    let anew = now.filed.insides.iter().filter(|now| !is_kept(now));
    anew.map(|inside| inside.frame.clone()).collect()
}

#[test]
fn whoever_goes_on_from_what_was_written_packs_only_what_was_edited_since() {
    let (_, written) = screens().written().unwrap();
    assert_eq!(packed_anew(&screens(), &written), ["home", "till", "days"]);
    let mut document = written.clone();
    let words = text("till row 3", [0., 60.], "Two flat whites", |_| {}).node;
    document.nodes.insert("till row 3".to_owned(), words);
    let (file, next) = document.written().unwrap();
    assert_eq!(packed_anew(&written, &next), ["till"]);
    assert_eq!(
        Document::read(&file, &Document::default()).unwrap(),
        document
    );
}

#[test]
fn whoever_reads_what_another_saved_decodes_only_the_screens_that_are_others() {
    let file = screens().write().unwrap();
    let known = Document::read(&file, &Document::default()).unwrap();
    let mut document = Document::read(&file, &Document::default()).unwrap();
    let words = text("till row 3", [0., 60.], "Two flat whites", |_| {}).node;
    document.nodes.insert("till row 3".to_owned(), words);
    let read = Document::read(&document.write().unwrap(), &known).unwrap();
    assert_eq!(packed_anew(&known, &read), ["till"]);
    let asked = |id: &str| format!("{:?}", known.nodes[id]).contains("TextSpan");
    assert!(asked("till row 4") && !asked("home row 4") && !asked("days row 4"));
    assert_eq!(read, document);
}

#[test]
fn grida_itself_reads_the_parts_as_one_document() {
    let mut document = screens();
    for _ in 0..2 {
        let file = document.write().unwrap();
        assert_eq!(by_grida(&file), *document.links());
        // Read again as one whole, it has every node as it was.
        assert_eq!(
            Document::read(&unzipped(&file), &Document::default()),
            Ok(document)
        );
        document = Document::read(&file, &Document::default()).unwrap();
        let line = rectangle("line", [0., 0., 9., 2.], |_| {}).node;
        document.nodes.insert("line".to_owned(), line);
    }
}

#[test]
fn whatever_moves_between_screens_the_file_has_it_where_it_stands() {
    let file = screens().write().unwrap();
    let read = Document::read(&file, &Document::default()).unwrap();
    let lists = |document: &Document, id: &str| document.children(id).to_vec();
    let relinked = |links: &[(&str, &[&str])]| {
        let mut document = read.clone();
        document.relink(links.iter().map(|(parent, children)| {
            let children = children.iter().map(|id| (*id).to_owned()).collect();
            ((*parent).to_owned(), Some(children))
        }));
        document
    };
    let mut moved = read.clone();
    let mut rows = [lists(&read, "home list"), lists(&read, "till list")];
    let row = rows[0].remove(7);
    rows[1].insert(2, row);
    let [home, till] = rows;
    moved.relink([
        ("home list".to_owned(), Some(home)),
        ("till list".to_owned(), Some(till)),
    ]);
    let mut without = relinked(&[("one", &["home", "line"])]);
    without.nodes.retain(|id, _| !id.starts_with("till"));
    without.relink([("till".to_owned(), None), ("till list".to_owned(), None)]);
    let mut copied = read.clone();
    let row = copied.nodes["till row 3"].clone();
    copied.nodes.insert("copy".to_owned(), row);
    let mut rows = lists(&read, "home list");
    rows.push("copy".to_owned());
    copied.relink([("home list".to_owned(), Some(rows))]);
    let edited = [
        ("a row in another screen", moved),
        ("a copy of a row in another screen", copied),
        ("a screen that is gone", without),
        ("a screen in a screen", {
            relinked(&[("one", &["home", "line"]), ("days", &["days list", "till"])])
        }),
        ("a list by itself", {
            relinked(&[
                ("one", &["home", "line", "till", "home list"]),
                ("home", &[]),
            ])
        }),
        ("a screen in another scene", {
            relinked(&[("one", &["line", "home"]), ("two", &["till", "days"])])
        }),
    ];
    for (what, document) in edited {
        let file = document.write().unwrap();
        assert_eq!(again(&document), document, "{what}");
        assert_eq!(by_grida(&file), *document.links(), "{what}");
    }
}

#[test]
fn a_broken_node_is_shown_as_one_and_never_written_over() {
    let mut document = screens();
    let words = "Two flat whites";
    let row = |words: &str| text("till row 3", [0., 60.], words, |_| {}).node;
    document.nodes.insert("till row 3".to_owned(), row(words));
    let mut raw = document.canvas().unwrap();
    let found = raw
        .windows(words.len())
        .position(|at| at == words.as_bytes());
    raw[found.unwrap()] = 0xff;
    let mut read = Document::read(&raw, &Document::default()).unwrap();
    let is_broken = |id: &str| matches!(read.nodes[id].record(), Record::Error(_));
    assert!(is_broken("till row 3") && !is_broken("till row 4"));
    assert!(read.write().is_err());
    read.nodes.insert("till row 3".to_owned(), row(words));
    assert_eq!(again(&read), document);
}

#[test]
fn a_picture_stays_while_a_screen_nobody_touched_shows_it() {
    let mut document = screens();
    let shown = keep_picture(&mut document.pictures, "png", b"shown");
    crate::testing::put(
        &mut document,
        "home list",
        [pictured("photo", [0., 0., 9., 9.], shown.clone())],
    );
    let mut read = again(&document);
    let line = rectangle("line", [0., 0., 9., 2.], |_| {}).node;
    read.nodes.insert("line".to_owned(), line);
    assert_eq!(&*again(&read).picture(&shown).unwrap().bytes, b"shown");
}

fn cover(document: &Document) -> Option<Document> {
    let in_parts = Document::cover_in(&document.write().unwrap()).unwrap();
    let whole = Document::cover_in(&document.canvas().unwrap()).unwrap();
    let links = |cover: &Option<Document>| cover.as_ref().map(|cover| cover.links().clone());
    assert_eq!(links(&in_parts), links(&whole));
    in_parts
}

#[test]
fn a_cover_is_the_first_screen_with_all_that_stands_in_it_and_no_other() {
    let document = screens();
    let cover = cover(&document).unwrap();
    let [scene] = cover.scene_ids() else { panic!() };
    assert_eq!(cover.children(scene), ["home"]);
    assert_eq!(cover.children("home list"), document.children("home list"));
    assert_eq!(cover.nodes.len(), 42);
    assert_eq!(cover.words_on("home"), document.words_on("home"));
    assert_eq!(again(&cover), cover);
}

#[test]
fn words_and_flat_headings_over_the_screens_are_no_cover() {
    let caption = || text("caption", [0., 0.], "How the till counts", |_| {});
    let boxed = |id: &str, size: [f32; 2]| container(id, [0., 40., size[0], size[1]], |_| {});
    let known = |stands: Vec<Stands>| {
        let cover = cover(&canvas([("one", Vec::new()), ("two", stands)]))?;
        Some(cover.children(cover.scene_ids().first()?)[0].clone())
    };
    let heading = || boxed("heading", [900., 60.]);
    let desk = || boxed("desk", [900., 640.]);
    assert_eq!(known(vec![caption(), heading(), desk()]).unwrap(), "desk");
    assert_eq!(known(vec![caption(), heading()]).unwrap(), "heading");
    assert_eq!(known(vec![caption()]).unwrap(), "caption");
    assert_eq!(known(Vec::new()), None);
}

#[test]
fn a_cover_has_the_pictures_it_shows_and_no_other() {
    let mut document = screens();
    let shown = keep_picture(&mut document.pictures, "png", b"shown");
    let other = keep_picture(&mut document.pictures, "png", b"on another screen");
    let photo = |id: &str, name: &ResourceRef| pictured(id, [0., 0., 9., 9.], name.clone());
    crate::testing::put(&mut document, "home list", [photo("photo", &shown)]);
    crate::testing::put(&mut document, "till list", [photo("another", &other)]);
    let cover = cover(&document).unwrap();
    assert_eq!(cover.pictures.len(), 1);
    assert_eq!(&*cover.picture(&shown).unwrap().bytes, b"shown");
}

#[test]
fn a_list_of_parts_that_is_not_so_is_let_go() {
    let document = screens();
    let file = document.write().unwrap();
    let mut archive = ZipArchive::new(Cursor::new(&file[..])).unwrap();
    let mut listed = Vec::new();
    let mut list = archive.by_name(parts::LISTED).unwrap();
    list.read_to_end(&mut listed).unwrap();
    let mut other = again(&document);
    let words = text("home row 3", [0., 60.], "Two flat whites", |_| {}).node;
    other.nodes.insert("home row 3".to_owned(), words);
    // As somebody has it who took the archive apart, drew elsewhere and put it together again.
    let mut put_together = ZipWriter::new(Cursor::new(Vec::new()));
    let packed = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (path, bytes) in [
        (DOCUMENT, unzipped(&other.write().unwrap())),
        (parts::LISTED, listed),
    ] {
        put_together.start_file(path, packed).unwrap();
        io::Write::write_all(&mut put_together, &bytes).unwrap();
    }
    let theirs = put_together.finish().unwrap().into_inner();
    let read = Document::read(&theirs, &Document::default()).unwrap();
    assert!(read.filed.insides.is_empty());
    assert_eq!(read, other);
    assert_eq!(again(&read), other);
    assert_eq!(Document::cover_in(&theirs).unwrap(), cover(&other));
}

#[test]
fn parts_that_are_no_screens_insides_are_read_and_written_anew() {
    let document = screens();
    let inside = |id: &'static str| (id, read::inside(&document, id));
    let frames = |id: &'static str| (id, read::frames(&document, id).unwrap());
    let part = |scenes: &[(&str, Read)], is_inside| {
        Part::of(document.labelled(scenes).unwrap(), is_inside).unwrap()
    };
    let parts = [
        part(&[frames("one"), frames("two")], false),
        part(&[inside("home"), inside("days")], true),
        part(&[inside("till")], true),
    ];
    let parts: Vec<&Part> = parts.iter().collect();
    let (packed, listed) = parts::packed(&["one", "two"], &parts).unwrap();
    let mut file = Archive::default();
    file.keeps(parts::LISTED, &listed).unwrap();
    file.takes(DOCUMENT, &packed).unwrap();
    let file = file.finish().unwrap();
    let read = Document::read(&file, &Document::default()).unwrap();
    assert!(read.filed.insides.is_empty());
    assert_eq!(read, document);
    assert_eq!(again(&read), document);
    assert_eq!(Document::cover_in(&file).unwrap(), cover(&document));
}
