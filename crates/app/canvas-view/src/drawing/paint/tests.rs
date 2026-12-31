//! A frame from a file, at the screen scale, as the host receives it.
use std::rc::Rc;

use serde_json::{Value, json};
use view::wire::{self, CanvasCommand};
use view::{IntoElement as _, px};

use crate::document::Document;
use crate::drawing::{Drawing, Pictures, Typed};

fn drawing(node: Value) -> Drawing {
    drawing_of(json!({
        "__doc_meta__":{"links":{"s":["f"],"f":["n"]}},
        "f":{"type":"container","layout_target_width":1200,"layout_target_height":800},
        "n":node
    }))
}

fn drawing_of(nodes: Value) -> Drawing {
    let file = json!({"clock":1,"scenes":["s"],"nodes":nodes}).to_string();
    let doc = Document::read(file.as_bytes(), &Document::default()).unwrap();
    let pics = Rc::new(Pictures::of(&doc));
    let mut lost = Vec::new();
    let drawing = Drawing::of(&doc, &doc.links(), "f", pics, &mut lost).unwrap();
    assert!(lost.is_empty());
    drawing
}

fn paint(node: Value, scale: f32) -> (wire::Node, wire::Styles) {
    let drawing = drawing(node);
    let (tree, styles, _) = view::testing::lower::<(), _>(|_| drawing.paint(scale, None));
    (tree, styles)
}

fn nodes(tree: &wire::Node) -> Vec<&wire::Node> {
    let mut nodes = vec![tree];
    for child in tree.children() {
        nodes.extend(self::nodes(child));
    }
    nodes
}

fn solid() -> Value {
    json!([{"type":"solid","active":true,"color":{"r":0.1,"g":0.5,"b":0.3,"a":1.}}])
}

#[test]
fn a_divider_fades_instead_of_vanishing_without_widening_its_container() {
    for (width, height, across, down, alpha) in [
        (1168, 1, 438., 1., 96.),
        (1, 756, 1., 283.5, 96.),
        (1, 1, 1., 1., 36.),
        (6, 6, 2.25, 2.25, 255.),
    ] {
        let (tree, styles) = paint(
            json!({"type":"container","layout_target_width":width,"layout_target_height":height,
        "corner_radius":3,"clips_content":true,"fill_paints":solid()}),
            0.375,
        );
        let all = nodes(&tree);
        let styles: Vec<_> = all
            .iter()
            .filter_map(|node| node.style().map(|id| &styles[id]))
            .collect();
        let painted = styles
            .iter()
            .find_map(|s| Some((s, s.background.as_ref()?.color()?.as_solid()?)))
            .unwrap();
        let (style, color) = painted;
        assert_eq!(style.size.width, Some(px(across).into()));
        assert_eq!(style.size.height, Some(px(down).into()));
        assert_eq!(style.corner_radii.top_left, Some(px(1.125).into()));
        assert_eq!(color.a, alpha / 255.);
        assert!(
            styles
                .iter()
                .any(|s| s.size.width == Some(px(width as f32 * 0.375).into())
                    && s.size.height == Some(px(height as f32 * 0.375).into())
                    && s.opacity == Some(1.))
        );
    }
}

#[test]
fn edges_of_different_widths_fade_independently() {
    let (tree, styles) = paint(
        json!({"type":"rectangle","layout_target_width":20,"layout_target_height":30,
        "rectangular_stroke_width_top":1,"rectangular_stroke_width_right":2,"rectangular_stroke_width_bottom":0,
        "rectangular_stroke_width_left":6,"stroke_paints":solid()}),
        0.375,
    );
    let edges: Vec<_> = nodes(&tree)
        .into_iter()
        .filter_map(|n| styles[n.style()?].border_color.map(|c| c.a))
        .collect();
    assert_eq!(edges, [96. / 255., 191. / 255., 1.]);
}

#[test]
fn a_hairline_keeps_its_dash_and_ink_at_page_scale() {
    let (tree, _) = paint(
        json!({"type":"line","layout_target_width":32,"stroke_width":1,"stroke_dash_array":[6,4],"stroke_paints":solid()}),
        0.25,
    );
    let stroke = nodes(&tree)
        .into_iter()
        .find_map(|n| match n {
            wire::Node::Canvas { commands, .. } => match commands.first()? {
                CanvasCommand::Draw { stroke, .. } => stroke.as_ref(),
                _ => None,
            },
            _ => None,
        })
        .unwrap();
    assert_eq!(stroke.width, 1.);
    assert_eq!(stroke.color.a, 0.25);
    assert_eq!(stroke.dash, [1.5, 1.]);
}

#[test]
fn words_take_their_measured_breaks_to_the_screen() {
    for scale in [0.375, 1., 2.] {
        let (tree, _) = paint(
            json!({"type":"tspan", "text":"aaaa bbbb\n\n가나다라",
            "font_size":10, "layout_target_width":30, "max_lines":4, "fill_paints":solid()}),
            scale,
        );
        let words: Vec<_> = nodes(&tree)
            .into_iter()
            .filter_map(wire::Node::text)
            .collect();
        assert_eq!(words, ["aaaa", "bbbb", "", "가나다"]);
    }
}

#[test]
fn ten_lines_keep_their_fractional_height_at_page_scale() {
    let words =
        "Ask for votes\nPages\nSet\nProgram\nIn 60 blocks\nCode\nParameters\nExpected\nNote\nUndo";
    let (tree, styles) = paint(
        json!({"type":"tspan","text":words,"font_family":"Instrument Sans",
            "font_size":13,"line_height":18./13.,"layout_target_width":284,"fill_paints":solid()}),
        0.7,
    );
    let paragraph = nodes(&tree)
        .into_iter()
        .find(|node| node.children().len() == 10)
        .unwrap();
    assert_eq!(
        styles[paragraph.style().unwrap()].size.height,
        Some(px(126.).into())
    );
    let rows: Vec<_> = paragraph
        .children()
        .iter()
        .filter_map(|node| {
            let [child] = node.children() else {
                return None;
            };
            Some((child.text()?, styles[node.style()?].size.height))
        })
        .collect();
    let expected: Vec<_> = words
        .lines()
        .map(|line| (line, Some(view::Length::from(view::relative(0.1)))))
        .collect();
    assert_eq!(rows, expected);
}

#[test]
fn a_middle_dot_and_a_bullet_are_not_the_width_of_an_apostrophe() {
    let sentence = "·  See the screen, only where its owner also allows it";
    for (text, width, weight, expected) in [
        (sentence, 300, 400, sentence),
        ("••", 8, 400, "••"),
        ("••", 8, 500, "•\n•"),
    ] {
        let (tree, _) = paint(
            json!({"type":"tspan","text":text,"font_family":"Instrument Sans",
            "font_size":13,"font_weight":weight,"layout_target_width":width,"fill_paints":solid()}),
            1.,
        );
        let rows: Vec<_> = nodes(&tree)
            .into_iter()
            .filter_map(wire::Node::text)
            .collect();
        assert_eq!(rows.join("\n"), expected);
    }
}

#[test]
fn words_as_wide_as_they_are_stay_on_one_line_while_they_are_typed() {
    let node = json!({"type":"tspan","text":"","font_size":10,"font_family":"Inter",
        "fill_paints":solid()});
    let drawing = drawing(node);
    let width = |words: &str| {
        let field = view::div().into_any_element();
        let shown = drawing.lettered("n", 1., Typed { words, field }).unwrap();
        let (tree, styles, _) = view::testing::lower::<(), _>(|_| shown);
        styles[tree.style().unwrap()].size.width
    };
    assert_eq!(width(""), Some(px(10.).into()));
    assert_ne!(width("Hello"), width("Hell"));
}

#[test]
fn each_line_keeps_the_style_of_its_piece_of_a_run() {
    let (tree, _) = paint(
        json!({"type":"tspan","text":"한국어가나다", "layout_target_width":30,
        "font_size":10,"fill_paints":solid(),"styled_runs":[
            {"start":0,"end":4,"style":{"font_family":"Geist"}},
            {"start":4,"end":6,"style":{"font_family":"Geist Mono"}}
        ]}),
        1.,
    );
    let lines: Vec<_> = nodes(&tree)
        .into_iter()
        .filter_map(|node| match node {
            wire::Node::RichText {
                text,
                font_family_overrides,
                ..
            } => Some((
                text.as_str(),
                font_family_overrides
                    .iter()
                    .map(|(range, _)| (range.start, range.end))
                    .collect::<Vec<_>>(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        lines,
        [("한국어", vec![(0, 9)]), ("가나다", vec![(0, 3), (3, 9)])]
    );
}

fn commands(tree: &wire::Node) -> &[CanvasCommand] {
    nodes(tree)
        .into_iter()
        .find_map(|node| match node {
            wire::Node::Canvas { commands, .. } => Some(commands.as_slice()),
            _ => None,
        })
        .unwrap()
}

#[test]
fn a_box_uses_its_own_dash_lengths_and_radii_at_screen_scale() {
    let (tree, _) = paint(
        json!({"type":"container","layout_target_width":100,"layout_target_height":40,
        "corner_radius":4,"stroke_width":2,"stroke_align":"inside","stroke_dash_array":[3,5],"stroke_paints":solid()}),
        0.5,
    );
    let [
        CanvasCommand::Draw {
            shape:
                wire::CanvasShape::Rectangle {
                    position,
                    size,
                    radius,
                },
            stroke: Some(stroke),
            ..
        },
    ] = commands(&tree)
    else {
        panic!()
    };
    assert_eq!(*position, [0.5; 2]);
    assert_eq!(*size, [49., 19.]);
    assert_eq!(*radius, [1.5; 4]);
    assert_eq!(stroke.dash, [1.5, 2.5]);
}

#[test]
fn a_marked_shaft_is_shorter_but_its_heads_stay_at_the_tips_and_undashed() {
    use wire::{CanvasLineCap, CanvasSegment::*, CanvasShape::Path};
    let (tree, _) = paint(
        json!({"type":"line","layout_target_width":64,"stroke_width":4,"stroke_cap":"round",
        "stroke_dash_array":[6,4],"stroke_paints":solid(),"marker_start_shape":"vertical_bar","marker_end_shape":"right_triangle_open"}),
        0.5,
    );
    let [
        CanvasCommand::Draw {
            shape: Path(shaft),
            stroke: Some(line),
            ..
        },
        CanvasCommand::Draw {
            shape: Path(bar),
            fill: Some(_),
            stroke: None,
            ..
        },
        CanvasCommand::Draw {
            shape: Path(arrow),
            fill: None,
            stroke: Some(open),
            ..
        },
    ] = commands(&tree)
    else {
        panic!()
    };
    assert_eq!(line.cap, CanvasLineCap::Butt);
    assert_eq!(line.dash, [3., 2.]);
    assert!(open.dash.is_empty());
    let Line([x, y]) = arrow[1] else { panic!() };
    assert_eq!(
        arrow,
        &[Move([x - 6., y - 6.]), Line([x, y]), Line([x - 6., y + 6.])]
    );
    assert_eq!(shaft, &[Move([x - 30., y]), Line([x - 1., y])]);
    assert_eq!(
        bar,
        &[
            Move([x - 32., y + 5.]),
            Line([x - 30., y + 5.]),
            Line([x - 30., y - 5.]),
            Line([x - 32., y - 5.]),
            Close
        ]
    );
}

#[test]
fn filled_heads_occupy_the_shaft_even_when_their_cuts_would_meet() {
    use wire::{CanvasSegment::*, CanvasShape::Path};
    for preset in ["circle", "equilateral_triangle", "diamond", "square"] {
        let (tree, _) = paint(
            json!({"type":"line","layout_target_width":1,"stroke_width":10,"stroke_paints":solid(),
            "marker_start_shape":preset,"marker_end_shape":preset}),
            1.,
        );
        let [
            CanvasCommand::Draw {
                shape: Path(shaft), ..
            },
            CanvasCommand::Draw {
                shape: Path(start),
                fill: Some(_),
                stroke: None,
                ..
            },
            CanvasCommand::Draw {
                shape: Path(end),
                fill: Some(_),
                stroke: None,
                ..
            },
        ] = commands(&tree)
        else {
            panic!()
        };
        let [Move([a, _]), Line([b, _])] = shaft.as_slice() else {
            panic!()
        };
        assert_eq!(b - a, 1.);
        for head in [start, end] {
            assert!(matches!(
                head.as_slice(),
                [Circle { .. }] | [Move(_), .., Close]
            ));
        }
    }
}

#[test]
fn a_private_symbol_is_an_outline_only_in_its_own_face() {
    let glyph = "\u{e5d3}";
    let shown = |face| {
        paint(
            json!({"type":"tspan","text":glyph,"font_size":16,"font_family":face,
        "text_align":"center","layout_target_width":44,"fill_paints":solid()}),
            0.5,
        )
    };
    let (tree, styles) = shown("Material Symbols Outlined");
    let (asset, style) = nodes(&tree)
        .into_iter()
        .find_map(|n| match n {
            wire::Node::Svg {
                source: wire::SvgSource::Asset(path),
                style,
                ..
            } => Some((path, &styles[*style])),
            _ => None,
        })
        .unwrap();
    assert_eq!(asset, "icons/ellipsis.svg");
    assert_eq!(style.size.width, Some(px(8.).into()));
    let (tree, _) = shown("Custom");
    assert!(nodes(&tree).into_iter().any(|n| n.text() == Some(glyph)));
}

#[test]
fn the_tip_of_a_curve_follows_its_tangent_not_its_chord() {
    use wire::{CanvasSegment::*, CanvasShape::Path};
    let (tree, _) = paint(
        json!({"type":"vector", "layout_target_width":60,"layout_target_height":40,
        "vector_network":{"vertices":[[0,0],[60,40]],"segments":[{"a":0,"b":1,"ta":[30,0],"tb":[0,-20]}]},
        "stroke_width":4,"stroke_paints":solid(),"marker_end_shape":"vertical_bar"}),
        1.,
    );
    let [
        CanvasCommand::Draw {
            shape: Path(shaft), ..
        },
        CanvasCommand::Draw {
            shape: Path(bar), ..
        },
    ] = commands(&tree)
    else {
        panic!()
    };
    let [Move([x, y]), Bezier { end, .. }] = shaft.as_slice() else {
        panic!()
    };
    let tip = [x + 60., y + 40.];
    let Line([a, b]) = bar[1] else { panic!() };
    assert_eq!([a, b], [tip[0] + 10., tip[1] - 4.]);
    assert!(end[0] < tip[0]);
    assert!((tip[1] - end[1] - 4.).abs() < 0.1);
}

#[test]
fn a_fork_missing_from_the_bundled_faces_is_drawn_as_an_outline() {
    let (tree, _) = paint(
        json!({"type":"text","text":"⑂","default_style":{"font_size":15,"font_family":"Instrument Sans"},
        "styled_runs":[{"start":0,"end":1,"style":{"font_family":"Noto Sans Symbols 2"}}],
        "layout_target_width":18,"fill_paints":solid()}),
        1.,
    );
    assert!(nodes(&tree).into_iter().any(|n|matches!(n,wire::Node::Svg { source:wire::SvgSource::Asset(path), .. } if path=="icons/git-fork.svg")));
}

#[test]
fn a_line_with_a_gradient_goes_through_its_colours_round_a_box_and_along_a_curve() {
    let stop = |offset: u8, r: u8, b: u8| json!({"offset": offset, "color": {"r": r, "g": 0, "b": b, "a": 1}});
    for kind in ["rectangle", "ellipse"] {
        let (tree, _) = paint(
            json!({
                "type": kind, "layout_target_width": 200, "layout_target_height": 100,
                "stroke_width": 4,
                "stroke": {
                    "type": "linear_gradient", "active": true, "transform": [[1, 0, 0], [0, 1, 0]],
                    "stops": [stop(0, 1, 0), stop(1, 0, 1)]
                }
            }),
            1.,
        );
        let hues: std::collections::BTreeSet<String> = nodes(&tree)
            .into_iter()
            .filter_map(|node| match node {
                wire::Node::Canvas { commands, .. } => Some(commands),
                _ => None,
            })
            .flatten()
            .filter_map(|command| match command {
                CanvasCommand::Draw { stroke, .. } => {
                    stroke.as_ref().map(|stroke| format!("{:?}", stroke.color))
                }
                _ => None,
            })
            .collect();
        assert!(hues.len() > 20, "{kind}: {hues:?}");
    }
}

#[test]
fn from_afar_a_screen_is_a_few_canvases_and_what_nobody_could_read_is_bars() {
    let at = |kind: &str, [left, top, width, height]: [i32; 4], more: Value| {
        let mut node = json!({"type":kind,"layout_positioning":"absolute","layout_inset_left":left,
            "layout_inset_top":top,"layout_target_width":width,"layout_target_height":height,
            "fill_paints":solid()});
        let node_of = node.as_object_mut().unwrap();
        node_of.extend(more.as_object().unwrap().clone());
        node
    };
    let shadow = json!({"fe_shadows":[{"type":"shadow","dx":0,"dy":10,"blur":40,"spread":0,
        "color":{"r":0,"g":0,"b":0,"a":0.5},"active":true}]});
    let words = json!({"text":"Welcome\nback","font_size":14});
    let drawing = drawing_of(json!({
        "__doc_meta__":{"links":{"s":["f"],"f":["card"],
            "card":["hangs","words","lit","on_it","beside"]}},
        "f":{"type":"container","layout_target_width":1200,"layout_target_height":800},
        "card":at("container", [10, 10, 600, 400], json!({"clips_content":true})),
        "hangs":at("rectangle", [-50, -50, 200, 100], json!({})),
        "words":at("tspan", [20, 200, 200, 40], words),
        "lit":at("rectangle", [300, 200, 100, 100], shadow),
        "on_it":at("rectangle", [320, 220, 40, 40], json!({})),
        "beside":at("rectangle", [20, 300, 50, 50], json!({}))
    }));
    let shown = |scale| view::testing::lower::<(), _>(|_| drawing.paint(scale, None)).0;
    let tree = shown(0.125);
    let canvases: Vec<Vec<[f32; 2]>> = nodes(&tree)
        .into_iter()
        .filter_map(|node| match node {
            wire::Node::Canvas { commands, .. } => Some(commands),
            _ => None,
        })
        .map(|commands| {
            let sizes = commands.iter().filter_map(|command| match command {
                CanvasCommand::Draw {
                    shape: wire::CanvasShape::Rectangle { size, .. },
                    ..
                } => Some(*size),
                _ => None,
            });
            sizes.collect()
        })
        .collect();
    assert_eq!(canvases.len(), 2, "what lies over a shadow is on another");
    let [under, over] = &canvases[..] else {
        unreachable!()
    };
    assert_eq!(under[0], [75., 50.], "the card");
    assert_eq!(under[1], [18.75, 6.25], "no more of it than the card shows");
    assert_eq!(under.len(), 4, "and the two lines: {under:?}");
    assert_eq!(
        over[..],
        [[5., 5.], [6.25, 6.25]],
        "and all that is drawn after it"
    );
    assert!(nodes(&tree).into_iter().all(|node| node.text().is_none()));
    let near = shown(1.);
    let words: Vec<_> = nodes(&near)
        .into_iter()
        .filter_map(wire::Node::text)
        .collect();
    assert_eq!(words, ["Welcome", "back"]);
}
