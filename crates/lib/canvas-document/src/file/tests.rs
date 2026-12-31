//! A canvas written as its file and read again.
use grida::cg::CGColor;
use grida::cg::prelude::{
    FeShadow, FilterShadowEffect, LayoutPositioning, StrokeAlign, StrokeDashArray, StrokeWidth,
};
use grida::node::factory::NodeFactory;
use grida::node::schema::LayoutChildStyle;
use grida_editor::document::Guide;

use super::*;
use crate::document::keep_picture;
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
            format!("{:#?}", document.nodes[id].record).replace("-0.0,", "0.0,")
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
    let Record::Vector(shape) = &read.nodes["zig"].record else {
        panic!()
    };
    assert_eq!(shape.mask, Some(mask));
    assert_eq!(shape.corner_radius, 16.);
}
