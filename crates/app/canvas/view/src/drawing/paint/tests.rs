//! A frame from a file, at the screen scale, as the host receives it.
use std::rc::Rc;
use std::sync::Arc;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use canvas_document::document::keep_picture;
use canvas_document::testing::{Stands, canvas, container, photo, rectangle, solid, text};
use gpui::{AbsoluteLength, DefiniteLength};
use grida::cg::fe::{FeBlur, FeGaussianBlur, FeLayerBlur};
use grida::cg::prelude::{
    AttributedString, CGColor, FeShadow, FilterShadowEffect, FontWeight, GradientStop,
    LinearGradientPaint, Paint, Paints, RectangularCornerRadius, RectangularStrokeWidth,
    SingularStrokeWidth, StrokeAlign, StrokeCap, StrokeDashArray, StrokeJoin, StrokeMarkerPreset,
    StrokeWidth, StyledTextRun, TextAlign, TextLineHeight, TextStyleRec,
};
use grida::math2::rect::Rectangle;
use grida::math2::transform::AffineTransform;
use grida::node::factory::NodeFactory;
use grida::node::schema::{
    AttributedTextNodeRec, ContainerNodeRec, LineNodeRec, Node, RectangleNodeRec, TextSpanNodeRec,
    VectorNodeRec,
};
use grida::vectornetwork::{VectorNetwork, VectorNetworkSegment};
use view::wire::{self, CanvasCommand};
use view::{IntoElement as _, px};

use super::{Cut, Rounding, rounding};
use crate::drawing::{Beneath, Drawing, Pictures, Typed};

mod effects;

const INK: u32 = 0x1a804dff;

fn drawing(node: Stands) -> Drawing {
    drawing_of(container("f", [0., 0., 1200., 800.], |_| {}).with([node]))
}

fn drawing_of(frame: Stands) -> Drawing {
    drawing_in(true, frame)
}

/// The same in an app that sets the letters of a picture, or in one before it.
fn drawing_in(sets_letters: bool, frame: Stands) -> Drawing {
    let document = canvas([("s", vec![frame])]);
    let pictures = Rc::new(Pictures::of(&document.pictures, sets_letters));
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
    let (tree, styles, _) =
        view::testing::lower::<(), _>(|_| drawing.paint(scale, None, None, &Beneath::default()));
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
        // One that ends where its container does is no longer than up to there.
        let (size, most) = (&style.size, &style.max_size);
        assert_eq!(size.width.or(most.width), Some(px(across).into()));
        assert_eq!(size.height.or(most.height), Some(px(down).into()));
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
                words.ellipsis = Some(String::new());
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
fn the_last_line_leaves_room_for_the_mark_that_follows_it() {
    for (mark, last) in [
        (None, "these many word..."),
        (Some(""), "these many words"),
        (Some("!"), "these many words!"),
    ] {
        let (tree, _) = paint(
            words(
                "Only two lines of these many words are to be shown",
                |words| {
                    words.text_style = TextStyleRec::from_font("Instrument Sans", 18.);
                    words.width = Some(160.);
                    words.max_lines = Some(2);
                    words.ellipsis = mark.map(str::to_string);
                },
            ),
            1.,
        );
        let shown: Vec<_> = nodes(&tree)
            .into_iter()
            .filter_map(wire::Node::text)
            .collect();
        assert_eq!(shown, ["Only two lines of", last]);
    }
}

#[test]
fn the_host_gets_the_features_and_a_rule_the_width_of_the_tabular_digits() {
    use grida::cg::types::{
        FontFeature, TextDecorationLine, TextDecorationRec, TextDecorationStyle,
    };
    let (tree, styles) = paint(
        words("1111", |words| {
            let mut style = TextStyleRec::from_font("Instrument Sans", 20.);
            style.font_kerning = false;
            style.font_features = Some(vec![FontFeature {
                tag: "tnum".into(),
                value: true,
            }]);
            style.text_decoration = Some(TextDecorationRec {
                text_decoration_line: TextDecorationLine::Overline,
                text_decoration_style: Some(TextDecorationStyle::Dashed),
                text_decoration_thickness: Some(2.),
                ..TextDecorationRec::none()
            });
            words.text_style = style;
        }),
        1.,
    );
    let features = nodes(&tree)
        .into_iter()
        .find_map(|n| styles[n.style()?].text.font_features.as_ref())
        .unwrap();
    assert_eq!(
        features.0.as_slice(),
        [("tnum".to_owned(), 1), ("kern".to_owned(), 0)]
    );
    let [
        CanvasCommand::Draw {
            shape: wire::CanvasShape::Path(path),
            stroke: Some(stroke),
            ..
        },
    ] = commands(&tree)
    else {
        panic!()
    };
    assert_eq!(stroke.dash, vec![80. / 14., 40. / 14.]);
    assert!((stroke.width - 1.52).abs() < 0.01);
    let Some(wire::CanvasSegment::Line([x, y])) = path.last() else {
        panic!()
    };
    assert!((*x - 48.).abs() < 0.01);
    assert!(*y < 1.);
}

#[test]
fn the_default_overline_uses_the_letters_ink_at_its_own_thickness() {
    use grida::cg::types::{TextDecorationLine, TextDecorationRec};
    let (tree, _) = paint(
        words("Overline", |text| {
            text.text_style = TextStyleRec::from_font("Instrument Sans", 20.);
            text.text_style.text_decoration = Some(TextDecorationRec {
                text_decoration_line: TextDecorationLine::Overline,
                text_decoration_color: Some(CGColor::from_rgba(0, 0, 0, 0)),
                ..TextDecorationRec::none()
            });
        }),
        1.,
    );
    let [
        CanvasCommand::Draw {
            stroke: Some(stroke),
            ..
        },
    ] = commands(&tree)
    else {
        panic!()
    };
    assert_eq!(stroke.width, 1.);
    assert!((stroke.color.a - 0.76).abs() < 0.01);
}

#[test]
fn the_paper_says_which_parts_of_a_text_it_cannot_draw() {
    use crate::drawing::LeftOut;
    use grida::cg::types::{TextDecorationLine, TextDecorationRec};
    let without = |face: &str| {
        let paper = drawing(words("underlined", |text| {
            text.text_style = TextStyleRec::from_font(face, 14.);
            text.text_style.font_width = Some(80.);
            text.strokes = solid(INK);
            text.stroke_width = 1.;
            text.text_style.text_decoration = Some(TextDecorationRec {
                text_decoration_line: TextDecorationLine::Underline,
                text_decoration_skip_ink: Some(true),
                ..TextDecorationRec::none()
            });
        }));
        Vec::from_iter(paper.left_out(&Beneath::default()).iter().copied())
    };
    // Grida reads that an underline is to skip the letters that cross it, and draws it through them.
    assert_eq!(without("Instrument Sans"), []);
    let of_the_app_alone = [LeftOut::Axes, LeftOut::Edges];
    assert_eq!(without("Geist Mono"), of_the_app_alone);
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
fn the_field_keeps_the_line_while_typing() {
    use grida::cg::types::{TextDecorationLine::*, TextDecorationRec};
    for line in [Underline, LineThrough] {
        let drawing = drawing(words("edit", |text| {
            text.text_style.text_decoration = Some(TextDecorationRec {
                text_decoration_line: line,
                ..TextDecorationRec::none()
            });
        }));
        let field = view::div().into_any_element();
        let shown = drawing
            .lettered(
                "n",
                1.,
                Typed {
                    words: "editing",
                    field,
                },
            )
            .unwrap();
        let (tree, styles, _) = view::testing::lower::<(), _>(|_| shown);
        let text = &styles[tree.style().unwrap()].text;
        assert_eq!(text.underline.is_some(), matches!(line, Underline));
        assert_eq!(text.strikethrough.is_some(), matches!(line, LineThrough));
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
fn a_small_run_shares_the_baseline_and_keeps_its_letter_spacing() {
    let node = runs(
        "Bigfit",
        20.,
        180.,
        &[(3, "Instrument Sans"), (3, "Instrument Sans")],
    );
    let Node::AttributedText(mut text) = node.node.record().clone() else {
        unreachable!()
    };
    let small = &mut text.attributed_string.runs[1].style;
    small.font_size = 10.;
    small.letter_spacing = grida::cg::types::TextLetterSpacing::Fixed(-1.);
    let offset = super::letters::baseline(&text.attributed_string.runs[0].style)
        - super::letters::baseline(&text.attributed_string.runs[1].style);
    assert!((offset - 9.7).abs() < 0.001);
    let (tree, styles) = paint(Stands::of("n", Node::AttributedText(text)), 1.);
    let all = nodes(&tree);
    let shown: Vec<_> = all.iter().filter_map(|n| n.text()).collect();
    assert_eq!(shown, ["Big", "fi", "t"]);
    let part = all
        .iter()
        .find(|node| {
            node.children().len() == 2
                && node.children()[0].text().is_none()
                && nodes(&node.children()[0])
                    .iter()
                    .any(|n| n.text() == Some("fi"))
        })
        .unwrap();
    let style = &styles[part.style().unwrap()];
    assert_eq!(style.margin.top, Some(px(offset).into()));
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
            shape: wire::CanvasShape::Path(dashes),
            fill: Some(_),
            stroke: None,
            ..
        },
    ] = commands(&tree)
    else {
        panic!()
    };
    let mut left = vec![];
    let points = dashes.iter().filter_map(|p| match p {
        wire::CanvasSegment::Move(p) | wire::CanvasSegment::Line(p) => Some(*p),
        _ => None,
    });
    let min_x = points.clone().map(|p| p[0]).fold(f32::INFINITY, f32::min);
    let min_y = points.clone().map(|p| p[1]).fold(f32::INFINITY, f32::min);
    for [x, y] in points {
        if (x - min_x).abs() < 0.001 {
            left.push(y - min_y);
        }
    }
    for expected in [18., 16.5, 14., 12.5, 10., 8.5, 6., 4.5] {
        assert!(left.iter().any(|y| (y - expected).abs() < 0.02), "{left:?}");
    }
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
    round.size.height = 100.;
    round.strokes = gradient;
    round.stroke_width = SingularStrokeWidth(Some(4.));
    let ellipse = |align| {
        let mut edge = round.clone();
        edge.stroke_style.stroke_align = align;
        Stands::of("n", Node::Ellipse(edge))
    };
    // The half of a wider line that lies on the other side is cut off.
    for (node, side) in [
        (edged, ""),
        (ellipse(StrokeAlign::Inside), "<g clip-path="),
        (ellipse(StrokeAlign::Outside), "<g mask="),
    ] {
        let file = picture(node).unwrap();
        assert!(file.contains("<linearGradient"), "{file}");
        assert!(file.contains("stroke=\"url(#"), "{file}");
        assert!(file.contains(side), "{file}");
    }
}

/// The SVG a node is drawn as, or nothing where the app paints it by itself.
fn picture(node: Stands) -> Option<String> {
    picture_at(node, 1.)
}

fn picture_at(node: Stands, scale: f32) -> Option<String> {
    let (tree, _) = paint(node, scale);
    let mut files = nodes(&tree).into_iter().filter_map(|node| match node {
        wire::Node::Image {
            data: Some(wire::ImageData::Encoded(bytes)),
            ..
        } => String::from_utf8(bytes.clone()).ok(),
        _ => None,
    });
    let file = files.next();
    assert!(files.next().is_none());
    file
}

fn oval(is: impl FnOnce(&mut grida::node::schema::EllipseNodeRec)) -> Stands {
    let mut oval = NodeFactory::new().create_ellipse_node();
    oval.size.width = 200.;
    oval.size.height = 100.;
    is(&mut oval);
    Stands::of("oval", Node::Ellipse(oval))
}

/// Colours from left to right, one each step of the way.
fn across(colors: &[CGColor]) -> Paints {
    let last = colors.len().saturating_sub(1).max(1) as f32;
    let stops = { colors.iter().enumerate() }.map(|(at, color)| GradientStop {
        offset: at as f32 / last,
        color: (*color).into(),
    });
    let paint = LinearGradientPaint::from_stops(stops.collect::<Vec<_>>());
    Paints::new([Paint::LinearGradient(paint)])
}

#[test]
fn only_what_the_app_has_no_paint_for_is_a_picture() {
    let two = across(&[CGColor::RED, CGColor::BLUE]);
    let three = across(&[CGColor::RED, CGColor::GREEN, CGColor::BLUE]);
    let filled = |fills: &Paints, radius: f32| {
        rectangle("n", [0., 0., 200., 100.], |it| {
            it.fills = fills.clone();
            it.corner_radius = RectangularCornerRadius::circular(radius);
        })
    };
    let title = |face: &str, words_: &str| {
        words(words_, |text| {
            text.text_style = TextStyleRec::from_font(face, 20.);
            text.fills = two.clone();
        })
    };
    let by_the_app = [
        ("a plain box", filled(&solid(INK), 8.)),
        ("two colours across a round box", filled(&two, 8.)),
        ("three colours across a box", filled(&three, 0.)),
        ("a plain oval", oval(|oval| oval.fills = solid(INK))),
        (
            "two colours across a circle",
            oval(|oval| {
                oval.size.height = 200.;
                oval.fills = two.clone();
            }),
        ),
        ("plain letters", words("Title", |_| {})),
        (
            "letters no face of the app has",
            title("Instrument Sans", "כותרת"),
        ),
    ];
    for (what, node) in by_the_app {
        assert_eq!(picture(node), None, "{what}");
    }
    let pictures = [
        ("three colours across a round box", filled(&three, 8.)),
        (
            "two colours across an oval",
            oval(|oval| oval.fills = two.clone()),
        ),
        ("letters in two colours", title("Instrument Sans", "Title")),
    ];
    for (what, node) in pictures {
        let file = picture(node).expect(what);
        assert!(file.starts_with("<svg "), "{what}: {file}");
        assert!(file.contains("<linearGradient"), "{what}: {file}");
    }
}

/// Asked for with far more than half its height, a pill once had its picture drawn outside of its box.
#[test]
fn a_pill_is_as_round_as_its_height_lets_it_be() {
    let pill = |radius: f32| {
        picture(rectangle("pill", [0., 0., 100., 20.], |it| {
            it.fills = across(&[CGColor::RED, CGColor::GREEN, CGColor::BLUE]);
            it.corner_radius = RectangularCornerRadius::circular(radius);
        }))
    };
    let round = pill(10.);
    assert!(round.is_some());
    assert_eq!(pill(999.), round);
}

#[test]
fn a_mask_and_what_it_is_laid_over_are_one_picture_and_what_follows_is_not_in_it() {
    use grida::cg::types::LayerMaskType;
    let plain = |id: &str, at: f32| rectangle(id, [at, 0., 50., 50.], |it| it.fills = solid(INK));
    let mask = oval(|oval| oval.mask = Some(LayerMaskType::Geometry));
    let frame = |over: Stands| {
        let under = [plain("a", 0.), over, mask.clone(), plain("after", 300.)];
        drawing_of(container("f", [0., 0., 1200., 800.], |_| {}).with(under))
    };
    let pictures = |drawing: &Drawing| {
        let (tree, _, _) =
            view::testing::lower::<(), _>(|_| drawing.paint(1., None, None, &Beneath::default()));
        let is_picture = |node: &&wire::Node| matches!(node, wire::Node::Image { .. });
        nodes(&tree).into_iter().filter(is_picture).count()
    };
    let masked = frame(plain("b", 60.));
    assert_eq!(pictures(&masked), 1);
    assert!(masked.left_out(&Beneath::default()).is_empty());

    let hebrew = frame(words("כותרת", |_| {}));
    assert_eq!(pictures(&hebrew), 0);
    let without = Vec::from_iter(hebrew.left_out(&Beneath::default()).iter().copied());
    assert_eq!(without, [crate::drawing::LeftOut::Masks]);
}

/// How many pictures and how many outlines a frame is drawn with.
fn shown(drawing: &Drawing, scale: f32) -> [usize; 2] {
    let (tree, _, _) =
        view::testing::lower::<(), _>(|_| drawing.paint(scale, None, None, &Beneath::default()));
    let count = |is: fn(&wire::Node) -> bool| nodes(&tree).into_iter().filter(|it| is(it)).count();
    [
        count(|node| matches!(node, wire::Node::Image { .. })),
        count(|node| matches!(node, wire::Node::Canvas { .. })),
    ]
}

#[test]
fn what_a_mask_or_a_turned_box_hides_altogether_is_not_shown() {
    use grida::cg::types::{ImageMaskType, LayerMaskType};
    let masks = |kind: LayerMaskType, at: f32, fills: Paints| {
        oval(|oval| {
            oval.mask = Some(kind);
            oval.fills = fills;
            oval.transform = AffineTransform::new(at, 0., 0.);
        })
    };
    let under = || {
        let node = oval(|oval| oval.fills = solid(INK));
        Stands {
            id: "under".into(),
            ..node
        }
    };
    let turned = |inside: f32| {
        let card = container("card", [100., 100., 200., 100.], |card| {
            card.rotation = 20.;
            card.clip = true;
        });
        card.with([rectangle("in", [inside, 0., 50., 50.], |it| {
            it.fills = across(&[CGColor::RED, CGColor::BLUE]);
            it.corner_radius = RectangularCornerRadius::circular(8.);
        })])
    };
    let of =
        |nodes: Vec<Stands>| drawing_of(container("f", [0., 0., 1200., 800.], |_| {}).with(nodes));
    let by_shape = LayerMaskType::Geometry;
    let by_ink = LayerMaskType::Image(ImageMaskType::Alpha);
    let frames = [
        (
            "a shape over it",
            vec![under(), masks(by_shape, 10., solid(INK))],
            1,
        ),
        (
            "a shape beside it",
            vec![under(), masks(by_shape, 500., solid(INK))],
            0,
        ),
        (
            "ink beside it",
            vec![under(), masks(by_ink, 500., solid(INK))],
            0,
        ),
        (
            "no ink at all",
            vec![under(), masks(by_ink, 10., Paints::default())],
            0,
        ),
        (
            "nothing under it",
            vec![masks(by_shape, 10., solid(INK))],
            0,
        ),
        ("half out of a turned box", vec![turned(180.)], 1),
        ("all out of a turned box", vec![turned(300.)], 0),
    ];
    for (what, nodes, pictures) in frames {
        let drawing = of(nodes);
        for scale in [1., 0.1] {
            assert_eq!(shown(&drawing, scale), [pictures, 0], "{what} at {scale}");
        }
        assert!(drawing.left_out(&Beneath::default()).is_empty(), "{what}");
    }
}

#[test]
fn words_no_picture_can_be_made_of_stay_in_a_turned_box_at_a_round_corner() {
    let frame = |words_: &str| {
        let frame = container("f", [0., 0., 400., 300.], |frame| {
            frame.clip = true;
            frame.corner_radius = RectangularCornerRadius::circular(60.);
        });
        let card = container("card", [0., 0., 200., 100.], |card| {
            card.rotation = 5.;
            card.fills = solid(INK);
        });
        drawing_of(frame.with([card.with([words(words_, |_| {})])]))
    };
    let (hebrew, latin) = (frame("כותרת"), frame("Title"));
    assert_eq!([shown(&hebrew, 1.)[0], shown(&latin, 1.)[0]], [0, 1]);
    let (tree, _, _) =
        view::testing::lower::<(), _>(|_| hebrew.paint(1., None, None, &Beneath::default()));
    assert!(format!("{tree:?}").contains("כותרת"));
    assert!(
        hebrew
            .left_out(&Beneath::default())
            .contains(&crate::drawing::LeftOut::Clips)
    );
}

#[test]
fn a_text_is_cut_round_where_its_lines_are() {
    let pictures = |radius, at, width, words_: &str, align| {
        let frame = container("f", [0., 0., 140., 110.], |frame| {
            frame.clip = true;
            frame.corner_radius = RectangularCornerRadius::circular(radius);
        });
        let words = text("words", at, words_, |words| {
            words.fills = solid(INK);
            words.text_style = TextStyleRec::from_font("Instrument Sans", 40.);
            words.text_style.line_height = TextLineHeight::Factor(1.);
            words.text_align = align;
            words.width = Some(width);
        });
        shown(&drawing_of(frame.with([words])), 1.)[0]
    };
    let run_out = "Clipped words run out";
    assert_eq!(
        pictures(36., [-8., -14.], 200., run_out, TextAlign::Left),
        1
    );
    // A box that is round all the way is asked to be rounder than it can be.
    assert_eq!(pictures(999., [50., 35.], 60., "A", TextAlign::Left), 0);
    // The box reaches every corner, and the letter none.
    assert_eq!(pictures(36., [0., 0.], 140., "A", TextAlign::Left), 1);
    assert_eq!(pictures(36., [0., 0.], 140., "A", TextAlign::Center), 0);
}

/// The app's own boxes have corners that begin where their sides meet, and no others.
#[test]
fn a_box_a_round_corner_cuts_through_is_cut_by_that_very_corner() {
    let rect = |[x, y, wide, high]: [f32; 4]| Rectangle::from_xywh(x, y, wide, high);
    let card = Cut::of(rect([0., 0., 300., 200.]), [24.; 4]);
    let rounding = |at, own| rounding(rect(at), [own; 4], &[card]);
    let near = [
        ("all of the card", [0., 0., 300., 200.], 0.),
        ("its head", [0., 0., 300., 48.], 0.),
        ("what is as round, further in", [4., 4., 292., 192.], 20.),
        ("a square one within its edge", [1., 1., 298., 198.], 0.),
        ("a line across its middle", [0., 90., 300., 1.], 0.),
        ("a disc within it", [30., 30., 50., 50.], 25.),
    ];
    for (what, at, own) in near {
        assert!(matches!(rounding(at, own), Rounding::Near), "{what}");
    }
    let of_one = [
        (
            "a line across its corners",
            [0., 4., 300., 1.],
            0.,
            card.area,
        ),
        ("a low head", [0., 0., 300., 12.], 0., card.area),
        (
            "a disc that hangs over its side",
            [-40., 50., 100., 100.],
            50.,
            rect([-40., 50., 100., 100.]),
        ),
    ];
    for (what, at, own, round) in of_one {
        let found = rounding(at, own);
        assert!(
            matches!(found, Rounding::Of(cut) if cut.area == round),
            "{what}"
        );
    }
    let of_both = rounding([-20., 0., 100., 100.], 50.);
    assert!(matches!(of_both, Rounding::Mixed));
}

#[test]
fn a_box_is_a_picture_only_where_a_corner_cuts_its_edge_line() {
    let pictures = |is_lined: bool| {
        let frame = container("f", [0., 0., 300., 200.], |frame| {
            frame.clip = true;
            frame.corner_radius = RectangularCornerRadius::circular(24.);
        });
        let head = rectangle("head", [0., 0., 300., 12.], |head| {
            head.fills = solid(INK);
            if is_lined {
                head.strokes = solid(INK);
                head.stroke_width = StrokeWidth::Uniform(1.);
            }
        });
        shown(&drawing_of(frame.with([head])), 1.)[0]
    };
    assert_eq!([pictures(false), pictures(true)], [0, 1]);
}

#[test]
fn an_arrow_keeps_its_heads_in_a_picture() {
    let arrow = |strokes: Paints, heads: [StrokeMarkerPreset; 2]| {
        picture(line(|line| {
            line.size.width = 64.;
            line.stroke_width = 4.;
            line.strokes = strokes;
            [line.marker_start_shape, line.marker_end_shape] = heads;
        }))
    };
    let (none, open) = (
        StrokeMarkerPreset::None,
        StrokeMarkerPreset::RightTriangleOpen,
    );
    let two = across(&[CGColor::RED, CGColor::BLUE]);
    assert_eq!(arrow(solid(INK), [none, open]), None);
    let outlines = |heads| arrow(two.clone(), heads).unwrap();
    // Cut short under the head, and the head at the tip.
    let pointed = outlines([none, open]);
    assert!(pointed.contains("M0 0 L62 0 "), "{pointed}");
    assert!(pointed.contains("M52 -12 L64 0 L52 12 "), "{pointed}");
    assert!(outlines([none, none]).contains("M0 0 L64 0 "));
    let round = outlines([StrokeMarkerPreset::Circle, none]);
    assert!(round.contains("M14.4 0 C"), "{round}");
}

#[test]
fn a_photo_the_app_opens_in_no_picture_is_left_to_the_app() {
    use crate::drawing::LeftOut;
    const DRAWN: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"/>"#;
    let mut kept = Default::default();
    let shown = photo(keep_picture(&mut kept, "svg", DRAWN.as_bytes()));
    let pictures = Rc::new(Pictures::of(&kept, true));
    let of = |node: Stands| {
        let frame = container("f", [0., 0., 1200., 800.], |_| {}).with([node]);
        Drawing::of(&canvas([("s", vec![frame])]), "f", pictures.clone()).unwrap()
    };
    let lined = |radius: f32| {
        rectangle("n", [0., 0., 200., 100.], |it| {
            it.fills = shown.clone();
            it.corner_radius = RectangularCornerRadius::circular(radius);
            it.strokes = across(&[CGColor::RED, CGColor::BLUE]);
            it.stroke_width = StrokeWidth::Uniform(2.);
        })
    };
    // The photo itself is the one picture of the box.
    let card = of(lined(8.));
    assert_eq!(self::shown(&card, 1.)[0], 1);
    assert!(
        card.left_out(&Beneath::default())
            .contains(&LeftOut::Shading)
    );
    let oval = of(oval(|oval| oval.fills = shown.clone()));
    assert!(oval.left_out(&Beneath::default()).contains(&LeftOut::Paint));
}

#[test]
fn a_node_that_moves_is_the_same_picture_and_so_it_is_from_afar() {
    let at = |x: f32, scale: f32| {
        let node = oval(|oval| {
            oval.fills = across(&[CGColor::RED, CGColor::BLUE]);
            oval.transform = AffineTransform::new(x, 7., 0.);
        });
        picture_at(node, scale)
    };
    assert!(at(10., 1.).is_some());
    assert_eq!(at(10., 1.), at(210.5, 1.));
    assert_eq!(at(10., 1.), at(10., 0.2));
}

#[test]
fn of_a_shape_zoomed_into_only_what_is_near_is_a_picture() {
    use grida::math2::rect::Rectangle;
    let pictures = Rc::new(Pictures::default());
    // What is made of an oval of 1000 by 400 that stands so far into its frame, where this is seen.
    let made = |left: f32, seen: [f32; 4]| {
        let node = oval(|oval| {
            (oval.size.width, oval.size.height) = (1000., 400.);
            oval.fills = across(&[CGColor::RED, CGColor::BLUE]);
            oval.transform = AffineTransform::new(left, 100., 0.);
        });
        let frame = container("f", [50., 50., 2400., 800.], |_| {}).with([node]);
        let document = canvas([("s", vec![frame])]);
        let drawing = Drawing::of(&document, "f", pictures.clone()).unwrap();
        let [x, y, width, height] = seen;
        let seen = drawing.seen(Rectangle::from_xywh(x + 50., y + 50., width, height));
        let (tree, _, _) = view::testing::lower::<(), _>(|_| {
            drawing.paint(1., None, seen.as_ref(), &Beneath::default())
        });
        let mut all = nodes(&tree).into_iter();
        let is_shown = all.any(|it| matches!(it, wire::Node::Image { .. }));
        let prints = pictures.prints.borrow();
        let image = prints.values().next().map(|print| print.image.clone());
        image.filter(|_| is_shown).map(|image| {
            let file = String::from_utf8(image.bytes().to_vec()).unwrap();
            let (_, view_box) = file.split_once("viewBox=\"").unwrap();
            let (view_box, _) = view_box.split_once('"').unwrap();
            let view_box = Vec::from_iter(view_box.split(' ').map(|at| at.parse().unwrap()));
            (image, <[f32; 4]>::try_from(view_box).unwrap())
        })
    };
    let (whole, [_, _, wide, high]) = made(100., [0., 0., 2400., 800.]).unwrap();
    assert!(wide >= 1000. && high >= 400.);

    // Zoomed into, no more of it than is near, and all of that which is seen.
    let (zoomed, [left, top, wide, high]) = made(100., [500., 200., 160., 120.]).unwrap();
    assert!(!Arc::ptr_eq(&whole, &zoomed));
    assert!(wide < 200. && high < 200., "{wide} by {high}");
    assert!(left <= 400. && left + wide >= 560.);
    assert!(top <= 100. && top + high >= 220.);

    // A pan that leaves it makes another, with room to go on. That one stays while it shows all that
    // is seen, whatever moved.
    let (panned, _) = made(100., [540., 200., 160., 120.]).unwrap();
    assert!(!Arc::ptr_eq(&zoomed, &panned));
    let is_it = |made: Option<(Arc<view::Image>, [f32; 4])>| Arc::ptr_eq(&made.unwrap().0, &panned);
    assert!(is_it(made(100., [560., 190., 160., 120.])));
    assert!(is_it(made(120., [560., 200., 160., 120.])));
    assert!(is_it(made(100., [550., 210., 152., 114.])));
    assert!(!is_it(made(100., [700., 200., 160., 120.])));

    // Out of sight it is not there, and small beside what is seen it always is.
    assert!(made(100., [1600., 200., 160., 120.]).is_none());
    let (_, [_, _, wide, _]) = made(100., [1600., 0., 2400., 1800.]).unwrap();
    assert!(wide >= 1000.);
}

#[test]
fn a_picture_before_the_newest_is_made_no_finer() {
    use grida::math2::rect::Rectangle;
    use std::collections::HashMap;
    let star = container("f", [0., 0., 1200., 1200.], |_| {}).with([oval(|oval| {
        (oval.size.width, oval.size.height) = (1000., 900.);
        oval.fills = across(&[CGColor::RED, CGColor::BLUE]);
    })]);
    let drawing = drawing_of(star);
    let pixels = |area: Rectangle, scale: f32| area.width.max(area.height) * scale;
    let mut made: HashMap<*const view::Image, f32> = HashMap::new();
    let mut befores = 0;
    for step in 0..40 {
        let scale = 1.08_f32.powi(step);
        let (wide, high) = (1170. / scale, 820. / scale);
        let seen = Rectangle::from_xywh(300. - wide / 2., 400. - high / 2., wide, high);
        let seen = drawing.seen(seen);
        view::testing::lower::<(), _>(|_| {
            drawing.paint(scale, None, seen.as_ref(), &Beneath::default())
        });
        let prints = drawing.laid.pictures.prints.borrow();
        let mut print = prints.values().next().unwrap();
        let newest = pixels(print.area(), scale).log2().ceil().exp2();
        made.insert(Arc::as_ptr(&print.image), newest);
        assert!(newest <= 2048., "{newest} at {scale}");
        while let Some(before) = print.before.as_deref() {
            let now = pixels(before.under(print, scale), scale);
            assert!(now <= made[&Arc::as_ptr(&before.image)] * 1.001, "{now}");
            (print, befores) = (before, befores + 1);
        }
    }
    assert!(befores > 20, "{befores}");
}

#[test]
fn a_turned_box_cuts_off_what_sticks_out_of_it() {
    let card = |inside: f32| {
        let card = container("card", [100., 100., 200., 100.], |card| {
            card.rotation = 20.;
            card.clip = true;
        });
        card.with([rectangle("in", [0., 0., inside, 50.], |it| {
            it.fills = solid(INK)
        })])
    };
    assert_eq!(picture(card(150.)), None);
    let file = picture(card(250.)).unwrap();
    assert!(file.contains("<clipPath"), "{file}");
}

#[test]
fn a_box_cuts_only_where_its_edge_takes_something_away() {
    let card = || container("card", [20., 20., 100., 100.], |card| card.clip = true);
    let shape = |area: [f32; 4], is: fn(&mut RectangleNodeRec)| {
        rectangle("in", area, |shape| {
            shape.fills = solid(INK);
            is(shape);
        })
    };
    fn lined(shape: &mut RectangleNodeRec, align: StrokeAlign) {
        shape.strokes = solid(INK);
        shape.stroke_width = StrokeWidth::Uniform(2.);
        shape.stroke_style.stroke_align = align;
    }
    let lit = |lit: &mut RectangleNodeRec| {
        lit.effects.shadows = vec![FilterShadowEffect::DropShadow(FeShadow {
            dx: 0.,
            dy: 10.,
            blur: 40.,
            spread: 0.,
            color: CGColor::from_rgba(0, 0, 0, 128),
            active: true,
        })];
    };
    // Its box is less than a line high.
    let lines = |at: f32| {
        text("words", [20., at], "Welcome\nback", |words| {
            words.fills = solid(INK);
            words.text_style.font_size = 12.;
            words.width = Some(70.);
            words.height = Some(10.);
        })
    };
    let along = |[x, y, long]: [f32; 3], head: StrokeMarkerPreset| {
        line(|line| {
            line.transform = AffineTransform::new(x, y, 0.);
            line.size.width = long;
            line.stroke_cap = StrokeCap::Butt;
            line.marker_end_shape = head;
        })
    };
    let plain = StrokeMarkerPreset::None;
    let arrow = StrokeMarkerPreset::RightTriangleOpen;
    let hangs = || shape([60., 10., 60., 20.], |_| {});
    let group = |cuts: bool| container("group", [0., 50., 100., 50.], |group| group.clip = cuts);
    // A box no SVG can show, as its letters are in no face of the app, with words in it that go on
    // past the card.
    let holds_words = |is: fn(&mut ContainerNodeRec)| {
        let tile = container("tile", [30., 30., 40., 40.], |tile| {
            tile.clip = true;
            is(tile);
        });
        tile.with([text("words", [5., 5.], &"כותרת ".repeat(4), |words| {
            words.fills = solid(INK);
            words.width = Some(400.);
        })])
    };
    let melts = |tile: &mut ContainerNodeRec| {
        let blur = FeBlur::Gaussian(FeGaussianBlur { radius: 1. });
        tile.effects.blur = Some(FeLayerBlur { blur, active: true });
    };
    let boxes = [
        ("all of it", shape([0., 0., 100., 100.], |_| {}), 0),
        ("a part over the edge", hangs(), 1),
        (
            "one that is hidden",
            shape([60., 10., 60., 20.], |shape| shape.active = false),
            0,
        ),
        (
            "a line inside",
            shape([0., 0., 100., 100.], |it| lined(it, StrokeAlign::Inside)),
            0,
        ),
        (
            "a line outside",
            shape([0., 0., 100., 100.], |it| lined(it, StrokeAlign::Outside)),
            1,
        ),
        ("a shadow", shape([30., 30., 40., 40.], lit), 1),
        // The app rounds what stands by itself, and a thin one is drawn a pixel wide.
        (
            "a line outside close to the edge",
            shape([10., 10., 86., 80.], |it| lined(it, StrokeAlign::Outside)),
            1,
        ),
        ("a hairline inside", shape([0., 50., 100., 1.], |_| {}), 0),
        ("one along the edge", shape([0., 99., 100., 1.], |_| {}), 1),
        ("lines in the middle", lines(30.), 0),
        ("a line under its text's box", lines(85.), 1),
        ("one in a group", group(false).with([hangs()]), 1),
        ("one the group cuts", group(true).with([hangs()]), 1),
        ("words their box cuts", holds_words(|_| {}), 1),
        // What is turned or melts cuts nothing by itself, so the card has to.
        (
            "words in a turned box",
            holds_words(|tile| tile.rotation = 20.),
            2,
        ),
        ("words in a box that melts", holds_words(melts), 1),
        ("a divider", along([0., 50., 100.], plain), 0),
        ("one by the edge", along([10., 4., 80.], plain), 0),
        ("an arrow there", along([10., 4., 80.], arrow), 1),
    ];
    for (name, stands, cut) in boxes {
        let (tree, styles) = paint(card().with([stands]), 1.);
        let hidden = Some(wire::gpui::Overflow::Hidden);
        let cuts = nodes(&tree).into_iter().filter(|node| {
            { node.style() }.is_some_and(|style| styles[style].overflow.x == hidden)
        });
        assert_eq!(cuts.count(), cut, "{name}");
    }
}

/// Lays out what stands in a box of `room` as gpui does, which puts each length on whole pixels by
/// itself, and has each box be in the one it stands in.
fn is_in_its_box(tree: &wire::Node, styles: &wire::Styles, room: [f32; 2], scale: f32) {
    let whole = |length: Option<view::Length>| match length? {
        view::Length::Definite(DefiniteLength::Absolute(AbsoluteLength::Pixels(length))) => {
            let length = f32::from(length);
            Some((length.abs() - 0.5).ceil().max(0.).copysign(length))
        }
        other => panic!("{other:?}"),
    };
    let along = |[from, long, most, to]: [Option<view::Length>; 4], room: f32| {
        let [from, long, most, to] = [from, long, most, to].map(whole);
        let from = from.unwrap();
        let up_to = || (room - from - to.unwrap()).min(most.unwrap_or(f32::INFINITY));
        let long = long.unwrap_or_else(up_to);
        assert!(
            from >= 0. && from + long <= room,
            "{from} {long} in {room} at {scale}"
        );
        long
    };
    for child in tree.children() {
        let style = &styles[child.style().unwrap()];
        let (at, size, most) = (&style.inset, &style.size, &style.max_size);
        let wide = along([at.left, size.width, most.width, at.right], room[0]);
        let high = along([at.top, size.height, most.height, at.bottom], room[1]);
        is_in_its_box(child, styles, [wide, high], scale);
    }
}

#[test]
fn what_is_in_a_box_is_in_it_on_the_screen_at_every_scale() {
    let filled = |id: &str, area| container(id, area, |it| it.fills = solid(INK));
    // A window with a line round it, which is the ground that shows: a bar with a rule under it, two
    // columns with one between them, a narrow one along its end, and a button near its corner.
    let window = filled("window", [1., 1., 958., 638.]).with([
        filled("bar", [0., 0., 958., 36.]),
        filled("rule", [0., 36., 958., 1.]),
        filled("left", [0., 37., 300., 601.]),
        filled("between", [300., 37., 1., 601.]),
        filled("right", [301., 37., 657., 601.]).with([
            filled("end", [652., 0., 5., 601.]),
            filled("button", [633., 577., 23., 23.]).with([filled("in_it", [0.5, 0.5, 22., 22.])]),
        ]),
    ]);
    let drawing = drawing_of(filled("f", [0., 0., 960., 640.]).with([window]));
    for step in 0..200 {
        let scale = 1. + step as f32 * 0.0127;
        let (tree, styles, _) = view::testing::lower::<(), _>(|_| {
            drawing.paint(scale, None, None, &Beneath::default())
        });
        let whole = [960. * scale, 640. * scale].map(f32::round);
        is_in_its_box(&tree, &styles, whole, scale);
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
    let shown = |scale| {
        view::testing::lower::<(), _>(|_| drawing.paint(scale, None, None, &Beneath::default())).0
    };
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

fn span_of(path: &[wire::CanvasSegment]) -> [f32; 2] {
    let mut low = [f32::INFINITY; 2];
    let mut high = [f32::NEG_INFINITY; 2];
    for step in path {
        let at = match step {
            wire::CanvasSegment::Move(p) | wire::CanvasSegment::Line(p) => p,
            _ => continue,
        };
        for i in 0..2 {
            low[i] = low[i].min(at[i]);
            high[i] = high[i].max(at[i]);
        }
    }
    [high[0] - low[0], high[1] - low[1]]
}

fn combination(op: grida::cg::types::BooleanPathOperation) -> Stands {
    use grida::node::schema::BooleanPathOperationNodeRec;
    let shape = NodeFactory::new().create_rectangle_node();
    let combined = Node::BooleanOperation(BooleanPathOperationNodeRec {
        op,
        active: true,
        opacity: 1.,
        blend_mode: shape.blend_mode,
        mask: None,
        effects: shape.effects,
        corner_radius: None,
        transform: Some(shape.transform),
        fills: solid(INK),
        strokes: Paints::default(),
        stroke_style: shape.stroke_style,
        stroke_width: SingularStrokeWidth(None),
    });
    Stands::of("combined", combined)
}

#[test]
fn a_non_shape_invalidates_the_whole_combination() {
    use grida::cg::types::BooleanPathOperation::*;
    for op in [Union, Difference] {
        let children = [
            rectangle("a", [20., 20., 100., 40.], |_| {}),
            words("none", |_| {}),
        ];
        let (tree, _) = paint(combination(op).with(children), 1.);
        assert!(
            !nodes(&tree)
                .iter()
                .any(|n| matches!(n, wire::Node::Canvas { .. }))
        );
    }
}

#[test]
fn combined_shapes_use_each_childs_position_and_the_parents_ink() {
    use grida::cg::types::BooleanPathOperation::*;
    for (op, width, rings) in [
        (Union, 130., 1),
        (Difference, 30., 1),
        (Intersection, 70., 1),
        (Xor, 130., 2),
    ] {
        let children = [
            rectangle("a", [20., 20., 100., 40.], |_| {}),
            rectangle("b", [50., 20., 100., 40.], |_| {}),
        ];
        let (tree, _) = paint(combination(op).with(children), 1.);
        let [
            CanvasCommand::Draw {
                shape: wire::CanvasShape::Path(path),
                fill: Some(_),
                stroke: None,
                ..
            },
        ] = commands(&tree)
        else {
            panic!()
        };
        let [w, h] = span_of(path);
        assert!(
            (w - width).abs() < 0.01 && (h - 40.).abs() < 0.01,
            "{op:?}: {path:?}"
        );
        assert_eq!(
            path.iter()
                .filter(|step| matches!(step, wire::CanvasSegment::Close))
                .count(),
            rings
        );
    }
}

#[test]
fn a_stars_fill_never_moves_with_its_border() {
    let draw = |align| {
        let mut star = NodeFactory::new().create_regular_star_polygon_node();
        star.fills = solid(INK);
        star.strokes = solid(0xff0000ff);
        star.stroke_width = SingularStrokeWidth(Some(5.));
        star.stroke_style.stroke_align = align;
        let (tree, _) = paint(Stands::of("n", Node::RegularStarPolygon(star)), 1.);
        let [
            CanvasCommand::Draw {
                shape: wire::CanvasShape::Path(fill),
                ..
            },
            CanvasCommand::Draw {
                shape: wire::CanvasShape::Path(edge),
                stroke: None,
                ..
            },
        ] = commands(&tree)
        else {
            panic!()
        };
        (span_of(fill), span_of(edge))
    };
    let (before, inside) = draw(StrokeAlign::Inside);
    let (after, outside) = draw(StrokeAlign::Outside);
    assert_eq!(before, after);
    for i in 0..2 {
        assert!((inside[i] - before[i]).abs() < 0.01);
        assert!(outside[i] > after[i]);
    }
}

#[test]
fn only_text_no_picture_can_be_made_of_is_not_cut_round() {
    use crate::drawing::LeftOut;
    let paper = |at, width| {
        let frame = container("f", [0., 0., 400., 300.], |frame| {
            frame.clip = true;
            frame.corner_radius = RectangularCornerRadius::circular(40.);
        });
        let box_at_corner = container("box", [0., 0., 400., 100.], |child| {
            child.fills = solid(INK)
        });
        let label = text("label", at, "כותרת", |words| {
            words.fills = solid(INK);
            words.text_align = TextAlign::Center;
            words.width = width;
        });
        drawing_of(frame.with([box_at_corner.with([label])]))
    };
    let is_named = |at, width| {
        paper(at, width)
            .left_out(&Beneath::default())
            .contains(&LeftOut::Clips)
    };
    assert!(!is_named([24., 24.], None));
    assert!(is_named([0., 0.], None));
    // The box of this one reaches both corners and its letters neither.
    assert!(!is_named([0., 0.], Some(400.)));
}

#[test]
fn a_faded_box_lays_its_colors_over_one_another_before_it_fades() {
    let box_ = rectangle("n", [20., 20., 100., 50.], |fill| {
        fill.opacity = 0.5;
        fill.fills =
            Paints::new([0xff0000ff, 0x0000ff80].map(|rgba| solid(rgba).as_slice()[0].clone()));
    });
    let (tree, styles) = paint(box_.clone(), 1.);
    let colors: Vec<_> = nodes(&tree)
        .into_iter()
        .filter_map(|node| {
            styles[node.style()?]
                .background
                .as_ref()?
                .color()?
                .as_solid()
        })
        .collect();
    assert_eq!(colors.len(), 1);
    let mixed = colors[0].to_rgb();
    assert!((mixed.r - 127. / 255.).abs() < 0.01);
    assert!((mixed.b - 128. / 255.).abs() < 0.01);
    let (tree, _) = paint(box_, 0.25);
    let [
        CanvasCommand::Draw {
            fill: Some(color), ..
        },
    ] = commands(&tree)
    else {
        panic!()
    };
    assert!((color.a - 0.5).abs() < 0.01);
}

#[test]
fn an_edit_makes_no_picture_but_those_it_changes() {
    const DOT: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC";
    let dot = BASE64_STANDARD.decode(DOT).unwrap();
    let mut kept = Default::default();
    let shown = photo(keep_picture(&mut kept, "png", &dot));
    let pictures = Rc::new(Pictures::of(&kept, true));
    // What the two ovals of a frame are drawn with, the second of them this wide.
    let drawn = |wide: f32| {
        let inked = |id: &str, width: f32| {
            let node = oval(|oval| {
                oval.size.width = width;
                oval.fills = shown.clone();
                oval.strokes = shown.clone();
                oval.stroke_width = SingularStrokeWidth(Some(4.));
            });
            Stands {
                id: id.into(),
                ..node
            }
        };
        let under = [inked("still", 200.), inked("wider", wide)];
        let frame = container("f", [0., 0., 1200., 800.], |_| {}).with(under);
        let document = canvas([("s", vec![frame])]);
        let drawing = Drawing::of(&document, "f", pictures.clone()).unwrap();
        view::testing::lower::<(), _>(|_| drawing.paint(1., None, None, &Beneath::default()));
        let prints = pictures.prints.borrow();
        let prints = prints.values().map(|print| {
            let earlier = std::iter::successors(Some(print), |print| print.before.as_deref());
            (print.image.clone(), earlier.count() - 1)
        });
        Vec::from_iter(prints)
    };
    let (before, after) = (drawn(120.), drawn(121.));
    assert_eq!([before.len(), after.len()], [2, 2]);
    assert!(Arc::ptr_eq(&before[0].0, &after[0].0));
    assert!(!Arc::ptr_eq(&before[1].0, &after[1].0));
    // However often a shape shows a photo, its picture carries it once.
    let file = String::from_utf8(before[0].0.bytes().to_vec()).unwrap();
    assert_eq!(file.matches("data:image").count(), 1, "{file}");
    assert!(file.matches("<use ").count() >= 2, "{file}");
    // The pictures before the newest are let go of again as the app goes on.
    let earlier = |wide: f32| drawn(wide)[1].1;
    assert_eq!([before[1].1, after[1].1], [0, 1]);
    let edits = Vec::from_iter((122..132).map(|wide| earlier(wide as f32)));
    assert_eq!(edits, [2, 3, 4, 5, 6, 7, 8, 8, 8, 8]);
    let quiet = Vec::from_iter((0..8).map(|_| earlier(131.)));
    assert_eq!(quiet, [7, 6, 5, 4, 3, 2, 1, 0]);
}
