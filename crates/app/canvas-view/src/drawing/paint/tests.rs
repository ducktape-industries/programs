//! A frame from a file, at the screen scale, as the host receives it.
use std::rc::Rc;

use canvas_document::testing::{Stands, canvas, container, rectangle, solid, text};
use grida::cg::prelude::{
    AttributedString, CGColor, FeShadow, FilterShadowEffect, FontWeight, GradientStop,
    LinearGradientPaint, Paint, Paints, RectangularCornerRadius, RectangularStrokeWidth,
    SingularStrokeWidth, StrokeAlign, StrokeCap, StrokeDashArray, StrokeJoin, StrokeMarkerPreset,
    StrokeWidth, StyledTextRun, TextAlign, TextLineHeight, TextStyleRec,
};
use grida::node::factory::NodeFactory;
use grida::node::schema::{
    AttributedTextNodeRec, LineNodeRec, Node, TextSpanNodeRec, VectorNodeRec,
};
use grida::vectornetwork::{VectorNetwork, VectorNetworkSegment};
use view::wire::{self, CanvasCommand};
use view::{IntoElement as _, px};

use crate::drawing::{Drawing, Pictures, Typed};

const INK: u32 = 0x1a804dff;

fn drawing(node: Stands) -> Drawing {
    drawing_of(container("f", [0., 0., 1200., 800.], |_| {}).with([node]))
}

fn drawing_of(frame: Stands) -> Drawing {
    let document = canvas([("s", vec![frame])]);
    let pictures = Rc::new(Pictures::of(&document.pictures));
    Drawing::of(&document, "f", pictures).unwrap()
}

fn line(is: impl FnOnce(&mut LineNodeRec)) -> Stands {
    let mut line = NodeFactory::new().create_line_node();
    line.strokes = solid(INK);
    is(&mut line);
    Stands::of("n", Node::Line(line))
}

/// A text in ink.
fn words(words: &str, is: impl FnOnce(&mut TextSpanNodeRec)) -> Stands {
    text("n", [0., 0.], words, |text| {
        text.fills = solid(INK);
        is(text);
    })
}

/// A text of runs, each as long in bytes as it says and in a face of its own.
fn runs(words: &str, size: f32, width: f32, faces: &[(u32, &str)]) -> Stands {
    let plain = NodeFactory::new().create_text_span_node();
    let mut start = 0;
    let runs = faces.iter().map(|(long, face)| {
        let run = StyledTextRun {
            start,
            end: start + long,
            style: TextStyleRec::from_font(face, size),
            fills: None,
            strokes: None,
            stroke_width: None,
            stroke_align: None,
        };
        start += long;
        run
    });
    Stands::of(
        "n",
        Node::AttributedText(AttributedTextNodeRec {
            active: true,
            transform: plain.transform,
            width: Some(width),
            layout_child: None,
            height: None,
            attributed_string: AttributedString {
                text: words.to_owned(),
                runs: runs.collect(),
            },
            default_style: TextStyleRec::from_font("Instrument Sans", size),
            text_align: plain.text_align,
            text_align_vertical: plain.text_align_vertical,
            max_lines: None,
            ellipsis: None,
            fills: solid(INK),
            strokes: Paints::default(),
            stroke_width: 0.,
            stroke_align: plain.stroke_align,
            opacity: 1.,
            blend_mode: plain.blend_mode,
            mask: None,
            effects: plain.effects,
        }),
    )
}

fn paint(node: Stands, scale: f32) -> (wire::Node, wire::Styles) {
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

#[test]
fn a_divider_fades_instead_of_vanishing_without_widening_its_container() {
    for (width, height, across, down, alpha) in [
        (1168., 1., 438., 1., 96.),
        (1., 756., 1., 283.5, 96.),
        (1., 1., 1., 1., 36.),
        (6., 6., 2.25, 2.25, 255.),
    ] {
        let (tree, styles) = paint(
            container("n", [0., 0., width, height], |divider| {
                divider.corner_radius = RectangularCornerRadius::circular(3.);
                divider.clip = true;
                divider.fills = solid(INK);
            }),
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
                .any(|s| s.size.width == Some(px(width * 0.375).into())
                    && s.size.height == Some(px(height * 0.375).into())
                    && s.opacity == Some(1.))
        );
    }
}

#[test]
fn edges_of_different_widths_fade_independently() {
    let (tree, styles) = paint(
        rectangle("n", [0., 0., 20., 30.], |edged| {
            edged.strokes = solid(INK);
            edged.stroke_width = StrokeWidth::Rectangular(RectangularStrokeWidth {
                stroke_top_width: 1.,
                stroke_right_width: 2.,
                stroke_bottom_width: 0.,
                stroke_left_width: 6.,
            });
        }),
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
        line(|line| {
            line.size.width = 32.;
            line.stroke_dash_array = Some(StrokeDashArray(vec![6., 4.]));
        }),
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
            words("aaaa bbbb\n\n가나다라", |words| {
                words.text_style.font_size = 10.;
                words.width = Some(30.);
                words.max_lines = Some(4);
            }),
            scale,
        );
        let rows: Vec<_> = nodes(&tree)
            .into_iter()
            .filter_map(wire::Node::text)
            .collect();
        assert_eq!(rows, ["aaaa", "bbbb", "", "가나다"]);
    }
}

#[test]
fn ten_lines_keep_their_fractional_height_at_page_scale() {
    let ten =
        "Ask for votes\nPages\nSet\nProgram\nIn 60 blocks\nCode\nParameters\nExpected\nNote\nUndo";
    let (tree, styles) = paint(
        words(ten, |words| {
            words.text_style = TextStyleRec::from_font("Instrument Sans", 13.);
            words.text_style.line_height = TextLineHeight::Factor(18. / 13.);
            words.width = Some(284.);
        }),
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
    let expected: Vec<_> = ten
        .lines()
        .map(|line| (line, Some(view::Length::from(view::relative(0.1)))))
        .collect();
    assert_eq!(rows, expected);
}

#[test]
fn a_middle_dot_and_a_bullet_are_not_the_width_of_an_apostrophe() {
    let sentence = "·  See the screen, only where its owner also allows it";
    for (text, width, weight, expected) in [
        (sentence, 300., 400, sentence),
        ("••", 8., 400, "••"),
        ("••", 8., 500, "•\n•"),
    ] {
        let (tree, _) = paint(
            words(text, |words| {
                words.text_style = TextStyleRec::from_font("Instrument Sans", 13.);
                words.text_style.font_weight = FontWeight(weight);
                words.width = Some(width);
            }),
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
    let drawing = drawing(words("", |words| {
        words.text_style = TextStyleRec::from_font("Inter", 10.);
    }));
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
        runs(
            "한국어가나다",
            10.,
            30.,
            &[(12, "Geist"), (6, "Geist Mono")],
        ),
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
        container("n", [0., 0., 100., 40.], |dashed| {
            dashed.corner_radius = RectangularCornerRadius::circular(4.);
            dashed.strokes = solid(INK);
            dashed.stroke_width = StrokeWidth::Uniform(2.);
            dashed.stroke_style.stroke_dash_array = Some(StrokeDashArray(vec![3., 5.]));
        }),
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
        line(|line| {
            line.size.width = 64.;
            line.stroke_width = 4.;
            line.stroke_cap = StrokeCap::Round;
            line.stroke_dash_array = Some(StrokeDashArray(vec![6., 4.]));
            line.marker_start_shape = StrokeMarkerPreset::VerticalBar;
            line.marker_end_shape = StrokeMarkerPreset::RightTriangleOpen;
        }),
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
    for preset in [
        StrokeMarkerPreset::Circle,
        StrokeMarkerPreset::EquilateralTriangle,
        StrokeMarkerPreset::Diamond,
        StrokeMarkerPreset::Square,
    ] {
        let (tree, _) = paint(
            line(|line| {
                line.size.width = 1.;
                line.stroke_width = 10.;
                line.marker_start_shape = preset;
                line.marker_end_shape = preset;
            }),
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
            words(glyph, |words| {
                words.text_style = TextStyleRec::from_font(face, 16.);
                words.text_align = TextAlign::Center;
                words.width = Some(44.);
            }),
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
    let line = NodeFactory::new().create_line_node();
    let curve = VectorNodeRec {
        active: true,
        opacity: 1.,
        blend_mode: line.blend_mode,
        mask: None,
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
        corner_radius: 0.,
        fills: Paints::default(),
        strokes: solid(INK),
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
    let (tree, _) = paint(Stands::of("n", Node::Vector(curve)), 1.);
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
    let symbol = words("⑂", |text| {
        text.text_style = TextStyleRec::from_font("Noto Sans Symbols 2", 15.);
        text.width = Some(18.);
    });
    let (tree, _) = paint(symbol, 1.);
    assert!(nodes(&tree).into_iter().any(|n|matches!(n,wire::Node::Svg { source:wire::SvgSource::Asset(path), .. } if path=="icons/git-fork.svg")));
}

#[test]
fn a_line_with_a_gradient_goes_through_its_colours_round_a_box_and_along_a_curve() {
    let through = [(0., 0xff0000ff_u32), (1., 0x0000ffff)].map(|(offset, color)| {
        let [r, g, b, a] = color.to_be_bytes();
        let color = CGColor::from_rgba(r, g, b, a).into();
        GradientStop { offset, color }
    });
    let gradient = LinearGradientPaint::from_stops(through.to_vec());
    let gradient = Paints::new([Paint::LinearGradient(gradient)]);
    let edged = rectangle("n", [0., 0., 200., 100.], |edged| {
        edged.strokes = gradient.clone();
        edged.stroke_width = StrokeWidth::Uniform(4.);
    });
    let mut round = NodeFactory::new().create_ellipse_node();
    round.fills = Paints::default();
    round.size.width = 200.;
    round.strokes = gradient.clone();
    round.stroke_width = SingularStrokeWidth(Some(4.));
    for node in [edged, Stands::of("n", Node::Ellipse(round))] {
        let (tree, _) = paint(node.clone(), 1.);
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
        assert!(hues.len() > 20, "{:?}: {hues:?}", node.node);
    }
}

#[test]
fn from_afar_a_screen_is_a_few_canvases_and_what_nobody_could_read_is_bars() {
    let shape = |id: &str, area| rectangle(id, area, |shape| shape.fills = solid(INK));
    let lit = rectangle("lit", [300., 200., 100., 100.], |lit| {
        lit.fills = solid(INK);
        lit.effects.shadows = vec![FilterShadowEffect::DropShadow(FeShadow {
            dx: 0.,
            dy: 10.,
            blur: 40.,
            spread: 0.,
            color: CGColor::from_rgba(0, 0, 0, 128),
            active: true,
        })];
    });
    let welcome = text("words", [20., 200.], "Welcome\nback", |words| {
        words.fills = solid(INK);
        words.text_style.font_size = 14.;
        words.width = Some(200.);
        words.height = Some(40.);
    });
    let card = container("card", [10., 10., 600., 400.], |card| {
        card.fills = solid(INK);
        card.clip = true;
    });
    let card = card.with([
        shape("hangs", [-50., -50., 200., 100.]),
        welcome,
        lit,
        shape("on_it", [320., 220., 40., 40.]),
        shape("beside", [20., 300., 50., 50.]),
    ]);
    let drawing = drawing_of(container("f", [0., 0., 1200., 800.], |_| {}).with([card]));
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
