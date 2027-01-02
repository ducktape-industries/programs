//! Letters in a picture, and what is mixed, faded, blurred and grained as Grida does it.
use canvas_document::letters;
use grida::cg::fe::{
    FeBackdropBlur, FeBlur, FeGaussianBlur, FeLayerBlur, FeLiquidGlass, FeNoiseEffect,
    FeProgressiveBlur, LayerEffects, NoiseEffectColors,
};
use grida::cg::types::{BlendMode, CornerSmoothing, SolidPaint};

use super::*;
use crate::drawing::{LeftOut, Reach};

fn without(drawing: &Drawing) -> Vec<LeftOut> {
    Vec::from_iter(drawing.left_out(&Beneath::default()))
}

fn framed(node: Stands) -> Stands {
    container("f", [0., 0., 1200., 800.], |_| {}).with([node])
}

/// The pictures a frame is drawn with and the texts over them.
fn seen(drawing: &Drawing) -> (Vec<String>, Vec<String>) {
    let (tree, _, _) =
        view::testing::lower::<(), _>(|_| drawing.paint(1., None, None, &Beneath::default()));
    let all = nodes(&tree);
    let pictures = all.iter().filter_map(|node| match node {
        wire::Node::Image {
            data: Some(wire::ImageData::Encoded(bytes)),
            ..
        } => String::from_utf8(bytes.clone()).ok(),
        _ => None,
    });
    let texts = all.iter().filter_map(|node| node.text());
    (pictures.collect(), texts.map(str::to_owned).collect())
}

fn title(words_: &str) -> Stands {
    words(words_, |text| {
        text.text_style = TextStyleRec::from_font("Instrument Sans", 100.);
        text.fills = across(&[CGColor::RED, CGColor::BLUE]);
    })
}

/// Of a title in two colours only the letters of its own face are outlines.
#[test]
fn letters_of_another_face_of_the_app_are_set_by_it_in_the_picture() {
    let (pictures, texts) = seen(&drawing(title("A 제목 é 漢")));
    let [file] = &pictures[..] else {
        panic!("{pictures:?}")
    };
    assert!(texts.is_empty(), "{texts:?}");
    assert!(file.contains(r#"<path d="M"#), "{file}");
    let face = r#"<text font-family="Instrument Sans" font-size="100" font-weight="400" style="font-kerning:none">"#;
    assert!(file.contains(face), "{file}");
    // Letters that stand beside each other are set at once, at the place they were measured to.
    assert_eq!(file.matches("<tspan ").count(), 2, "{file}");
    let at = |words: &str| {
        let (before, _) = file.split_once(&format!(">{words}</tspan>")).expect(words);
        let (_, at) = before.rsplit_once(r#"x=""#).unwrap();
        at.split_once('"').unwrap().0.parse::<f32>().unwrap()
    };
    let style = TextStyleRec::from_font("Instrument Sans", 100.);
    let after = |words: &str| letters::advance(words, &style);
    assert!((at("제목") - after("A ")).abs() < 0.01);
    assert!((at("漢") - after("A 제목 é ")).abs() < 0.01);

    // Grida sets letters on a whole unit, by the middle of their own face: of 50 a line is 65 high, and
    // the baseline of the words' face at 50.5 and that of the other at 50.28.
    for (letters, stands) in [("제목", 50), ("제 목", 51)] {
        let line = picture(words(letters, |text| {
            text.text_style = TextStyleRec::from_font("Instrument Sans", 50.);
            text.text_style.line_height = TextLineHeight::Factor(1.3);
            text.fills = across(&[CGColor::RED, CGColor::BLUE]);
        }));
        let line = line.unwrap();
        let first = format!(r#"<tspan x="0" y="{stands}">제"#);
        assert!(line.contains(&first), "{line}");
    }

    // A sign only one face of the app has is as wide as in that one.
    let signs = picture(words("A ▤", |text| {
        text.fills = across(&[CGColor::RED, CGColor::BLUE]);
    }));
    let signs = signs.unwrap();
    let sign = r#" font-family="D2Coding">▤</tspan>"#;
    assert!(signs.contains(sign), "{signs}");

    // `]]>` in the words of an SVG makes the whole of it unread.
    let code = words("a[b[0]]>1", |text| {
        text.text_style = TextStyleRec::from_font("Geist Mono", 20.);
        text.fills = across(&[CGColor::RED, CGColor::BLUE]);
    });
    let file = picture(code).unwrap();
    assert!(
        file.contains(r#"<text font-family="IBM Plex Mono""#),
        "{file}"
    );
    assert!(
        file.contains(">a[b[0]]&gt;1</tspan>") && !file.contains("<path"),
        "{file}"
    );
}

/// An app before that one has no face for them in a picture, and would show none of them.
#[test]
fn an_app_that_sets_no_letters_in_a_picture_keeps_the_whole_text() {
    let drawing = |words| drawing_in(false, framed(title(words)));
    let korean = drawing("A 제목");
    assert_eq!(seen(&korean), (vec![], vec!["A 제목".to_owned()]));
    assert_eq!(without(&korean), [LeftOut::Shading]);
    assert_eq!(seen(&drawing("Café")).0.len(), 1);
}

#[test]
fn a_letter_no_face_of_the_app_has_stands_over_the_picture_of_the_others() {
    let party = drawing(title("Hi 🎉"));
    let (pictures, texts) = seen(&party);
    assert_eq!((pictures.len(), &texts[..]), (1, &["🎉".to_owned()][..]));
    assert_eq!(without(&party), [LeftOut::Shading], "it is as it was");
    // One whose letters are as wide as the face of each computer has them is set as a whole.
    for words in ["Hi שלום", "🎉"] {
        let (pictures, texts) = seen(&drawing(title(words)));
        assert_eq!((pictures.len(), &texts[..]), (0, &[words.to_owned()][..]));
    }
}

/// What cuts is no group: an SVG that has one there cuts everything away.
#[test]
fn letters_the_app_sets_cut_what_is_painted_over_them() {
    let both = words("A제", |text| {
        let paints = [across(&[CGColor::RED, CGColor::BLUE]), solid(0x00ff0080)];
        text.fills = Paints::new(paints.map(|all| all.as_slice()[0].clone()));
    });
    let file = picture(both).unwrap();
    let (_, clip) = file.split_once("<clipPath ").unwrap();
    let (clip, _) = clip.split_once("</clipPath>").unwrap();
    assert!(clip.contains("<path ") && clip.contains("<text "), "{clip}");
    assert!(!clip.contains("<g"), "{clip}");
}

fn multiplied(rgba: u32) -> Paint {
    Paint::Solid(SolidPaint {
        blend_mode: BlendMode::Multiply,
        active: true,
        color: CGColor::from_rgba(
            (rgba >> 24) as u8,
            (rgba >> 16) as u8,
            (rgba >> 8) as u8,
            rgba as u8,
        ),
    })
}

/// Grida mixes all the paint of a node into what is under it as the lowest paint says.
#[test]
fn the_lowest_paint_of_a_node_is_mixed_into_what_is_under_it() {
    const GROUND: &str = "#1a804d";
    let file = |fills: Vec<Paint>, opacity: f32, effects: LayerEffects| {
        let shape = rectangle("n", [20., 20., 100., 50.], |shape| {
            shape.fills = Paints::new(fills);
            shape.opacity = opacity;
            shape.effects = effects;
        });
        let frame = container("f", [0., 0., 1200., 800.], |frame| frame.fills = solid(INK));
        let (mut pictures, _) = seen(&drawing_of(frame.with([shape])));
        assert!(pictures.len() < 2);
        pictures.pop()
    };
    let plain = || solid(0xff0000ff).as_slice()[0].clone();
    let none = LayerEffects::new;
    let lowest = file(vec![multiplied(0x0000ffff), plain()], 1., none()).unwrap();
    assert!(lowest.contains(GROUND), "{lowest}");
    let over = file(vec![plain(), multiplied(0x0000ffff)], 1., none()).unwrap();
    assert!(!over.contains(GROUND), "{over}");
    assert!(over.contains("mix-blend-mode:multiply"), "{over}");
    // It is as faint by itself and reaches the ground still, but where an effect has it in one.
    let faint = file(vec![multiplied(0x0000ffff)], 0.5, none()).unwrap();
    assert!(faint.contains(GROUND), "{faint}");
}

#[test]
fn a_blur_that_grows_over_a_text_grows_over_its_lines() {
    let blurred = |height: Option<f32>| {
        picture(words("One\nTwo", |text| {
            text.text_style.line_height = TextLineHeight::Fixed(20.);
            text.width = Some(200.);
            text.height = height;
            text.effects.blur = Some(FeLayerBlur {
                blur: FeBlur::Progressive(FeProgressiveBlur {
                    start: grida::cg::alignment::Alignment(0., -1.),
                    end: grida::cg::alignment::Alignment(0., 1.),
                    radius: 0.,
                    radius2: 8.,
                }),
                active: true,
            });
        }))
    };
    let of_its_lines = blurred(None).unwrap();
    assert!(of_its_lines == blurred(Some(40.)).unwrap());
    assert!(of_its_lines != blurred(Some(80.)).unwrap());
}

#[test]
fn a_shadow_within_a_round_card_falls_from_the_edges_of_its_box() {
    let card = |radius: f32, has_child: bool| {
        let shadow = FeShadow {
            dx: 0.,
            dy: 4.,
            blur: 8.,
            spread: 0.,
            color: CGColor::from_rgba(0, 0, 0, 128),
            active: true,
        };
        let card = container("card", [0., 0., 200., 100.], |card| {
            card.corner_radius = RectangularCornerRadius::circular(radius);
            card.effects.shadows = vec![
                FilterShadowEffect::DropShadow(shadow),
                FilterShadowEffect::InnerShadow(shadow),
            ];
        });
        let child = rectangle("in", [10., 10., 20., 20.], |it| it.fills = solid(INK));
        picture(card.with(has_child.then_some(child))).unwrap_or_default()
    };
    let square = |file: &str| file.contains(r#"d="M0 0 "#);
    assert!(square(&card(40., true)), "{}", card(40., true));
}

/// The app's own way to make a shape wider looks at a square as wide round every pixel: 9,000 pixels
/// of it for 6 units at eight times the size, and a page stood still for a minute over it.
#[test]
fn a_shadow_spread_wide_costs_few_steps() {
    let shadow = |spread: f32| FeShadow {
        dx: 0.,
        dy: 4.,
        blur: 8.,
        spread,
        color: CGColor::from_rgba(0, 0, 0, 128),
        active: true,
    };
    let steps = |file: &str| {
        assert!(!file.contains("feMorphology"), "{file}");
        file.matches("<feBlend ").count()
    };
    let card = |spread: f32, smoothing: f32| {
        let card = rectangle("card", [0., 0., 200., 100.], |card| {
            card.corner_radius = RectangularCornerRadius::circular(14.);
            card.corner_smoothing = CornerSmoothing::new(smoothing);
            card.fills = solid(INK);
            card.opacity = 0.5;
            card.effects.shadows = vec![FilterShadowEffect::DropShadow(shadow(spread))];
        });
        picture(card).unwrap()
    };
    // A box is a larger or a smaller one, with corners as round.
    let wide = card(6., 0.);
    assert_eq!(steps(&wide), 0);
    assert!(wide.contains("M-6 92 L-6 8 "), "{wide}");
    assert_eq!(steps(&card(-6., 0.)), 0);
    // Of every other shape, and of a box too small for its corners then, twice as far is a step more
    // each way.
    for (spread, all) in [(6., 10), (-6., 10), (12., 12), (24., 14)] {
        assert_eq!(steps(&card(spread, 1.)), all, "{spread}");
    }
    assert_eq!(steps(&card(-40., 0.)), 14);

    // gpui has one that falls in from further than the edge, but with corners less round.
    for (spread, is_picture) in [(0., false), (6., true)] {
        let card = rectangle("card", [0., 0., 200., 100.], |card| {
            card.corner_radius = RectangularCornerRadius::circular(14.);
            card.fills = solid(INK);
            card.effects.shadows = vec![FilterShadowEffect::InnerShadow(shadow(spread))];
        });
        assert_eq!(picture(card).is_some(), is_picture, "{spread}");
    }
}

/// A tile costs by its pixels, so what is zoomed into has a smaller one.
#[test]
fn a_tile_of_grain_is_no_more_pixels_however_far_one_zooms_in() {
    let grainy = || {
        rectangle("n", [0., 0., 1000., 700.], |shape| {
            shape.fills = solid(INK);
            shape.effects.noises = vec![FeNoiseEffect {
                noise_size: 8.,
                density: 0.5,
                num_octaves: 3,
                seed: 1.,
                coloring: NoiseEffectColors::Mono {
                    color: CGColor::BLACK,
                },
                active: true,
                blend_mode: BlendMode::Normal,
            }];
        })
    };
    let drawing = drawing(grainy());
    for scale in [0.5_f32, 1., 2., 8.] {
        view::testing::lower::<(), _>(|_| drawing.paint(scale, None, None, &Beneath::default()));
        let prints = drawing.laid.prints.borrow();
        let written = { prints.values() }
            .flat_map(|kept| &kept.written)
            .flatten()
            .next()
            .unwrap();
        let file = String::from_utf8(written.file(written.reach, scale)).unwrap();
        let (_, tile) = file.split_once("<pattern ").unwrap();
        let (_, wide) = tile.split_once(r#"width=""#).unwrap();
        let wide: f32 = wide.split_once('"').unwrap().0.parse().unwrap();
        assert!(wide * scale <= 512. + scale, "{wide} at {scale}");
        assert!(wide >= 64., "{wide} at {scale}");
    }
}

/// A frame under the hand lies otherwise at each step, which only what shows that is written for
/// anew, in the place of what it was.
#[test]
fn a_frame_dragged_over_another_keeps_as_many_pictures() {
    let under = drawing_of(container("f", [0., 0., 400., 300.], |frame| {
        frame.fills = solid(INK);
    }));
    let mixed = rectangle("mixed", [0., 100., 50., 50.], |shape| {
        shape.fills = Paints::new([multiplied(0x0000ffff)]);
    });
    let over = drawing_of(container("f", [0., 0., 200., 200.], |_| {}).with([title("A"), mixed]));
    let mut all = Vec::new();
    for step in 0..20_u8 {
        let over = over.moved([f32::from(step), 0.]);
        let beneath = over.lies_on(None, [&under]);
        view::testing::lower::<(), _>(|_| over.paint(1., None, None, &beneath));
        let prints = over.laid.prints.borrow();
        assert_eq!(prints.len(), 2, "{step}");
        let written = { prints.values() }.flat_map(|kept| &kept.written).flatten();
        for one in written {
            if !all.iter().any(|other| Rc::ptr_eq(one, other)) {
                all.push(Rc::clone(one));
            }
        }
    }
    // The title is the one it was, and the other is one at each step.
    assert_eq!(all.len(), 21);
}

/// Past the edge of a frame that lies on nothing there is nothing to blur. So near it a blur would be
/// half clear, and the words it is laid over seen through it.
#[test]
fn a_pane_by_the_edge_of_a_frame_by_itself_hides_what_it_blurs() {
    let blur = |shape: &mut RectangleNodeRec| {
        let radius = 20.;
        shape.effects.backdrop_blur = Some(FeBackdropBlur {
            blur: FeBlur::Gaussian(FeGaussianBlur { radius }),
            active: true,
        });
    };
    let glass = |shape: &mut RectangleNodeRec| {
        shape.effects.glass = Some(FeLiquidGlass {
            light_intensity: 0.5,
            light_angle: 45.,
            refraction: 1.,
            depth: 14.,
            dispersion: 0.,
            blur_radius: 20.,
            active: true,
        });
    };
    let fills = |left: f32, look: &dyn Fn(&mut RectangleNodeRec), ground: Option<CGColor>| {
        let pane = rectangle("pane", [left, 350., 100., 100.], |shape| look(shape));
        let frame = container("f", [0., 0., 1200., 800.], |frame| {
            frame.fills = solid(INK);
        });
        let drawing = drawing_of(frame.with([pane]));
        let beneath = drawing.lies_on(ground, []);
        view::testing::lower::<(), _>(|_| drawing.paint(1., None, None, &beneath));
        let prints = drawing.laid.prints.borrow();
        let mut written = prints.values().flat_map(|kept| &kept.written).flatten();
        let written = written.next().expect("the pane is a picture");
        let file = String::from_utf8(written.file(written.reach, 1.)).unwrap();
        assert!(file.contains("<feGaussianBlur "), "{file}");
        file.contains(r#"result="filled""#)
    };
    for look in [&blur as &dyn Fn(&mut RectangleNodeRec), &glass] {
        assert!(fills(8., look, None), "by the edge");
        assert!(!fills(550., look, None), "far from it");
        assert!(!fills(8., look, Some(CGColor::RED)), "on a ground");
    }
}

/// The app would cut off what is in sight of layers that stand in each other and begin far off, as
/// those of a pane far down a card in a frame do.
#[test]
fn a_pane_far_down_a_card_shows_each_layer_near_it() {
    let sky = rectangle("sky", [0., 0., 400., 900.], |shape| {
        shape.fills = across(&[CGColor::RED, CGColor::BLUE]);
    });
    let card = container("card", [0., 0., 400., 900.], |card| {
        card.clip = true;
        card.corner_radius = RectangularCornerRadius::circular(80.);
    });
    let pane = rectangle("pane", [300., 790., 60., 60.], |shape| {
        shape.effects.glass = Some(FeLiquidGlass {
            light_intensity: 0.5,
            light_angle: 45.,
            refraction: 1.,
            depth: 14.,
            dispersion: 0.5,
            blur_radius: 2.,
            active: true,
        });
    });
    let frame = container("f", [0., 0., 400., 900.], |frame| {
        frame.clip = true;
        frame.fills = solid(INK);
    });
    let (pictures, _) = seen(&drawing_of(frame.with([card.with([sky]), pane])));
    assert!(pictures.iter().all(|file| !file.contains("<near")));
    let file = { pictures.iter() }.find(|file| file.contains("<feDisplacementMap"));
    let file = file.unwrap();
    // Only what is as large as the filter may be bent, which a layer that is cut is not.
    assert_eq!(file.matches("SourceGraphic").count(), 1, "{file}");
    assert!(file.contains(r#"<feMergeNode in="SourceGraphic"/>"#));
    let element = |rest: &str| rest.split_once('>').unwrap().0.to_owned();
    let cuts = file.split("<g clip-path=").skip(1).map(element);
    let (near, own): (Vec<String>, Vec<String>) =
        cuts.partition(|cut| cut.contains(r##"filter="url(#near"##));
    assert_eq!([near.len(), own.len()], [2, 1], "{file}");
    for filter in file.split(r#"<filter id="near"#).skip(1).map(element) {
        for side in ["width", "height"] {
            let (_, size) = filter.split_once(&format!(r#"{side}=""#)).unwrap();
            let size: f32 = size.split_once('"').unwrap().0.parse().unwrap();
            assert!(size < 150., "{filter}");
        }
    }
}

/// What stands in a blur is cut where the picture is small beside how far that looks. So a low bar
/// has room round it, unless that would be more than the screen has, and then it looks less far.
#[test]
fn a_low_bar_has_room_for_what_its_blur_looks_at() {
    let bar = |radius| {
        let sky = rectangle("sky", [0., 0., 400., 900.], |shape| {
            shape.fills = across(&[CGColor::RED, CGColor::BLUE]);
        });
        let bar = rectangle("bar", [50., 800., 300., 44.], |shape| {
            let blur = FeBlur::Gaussian(FeGaussianBlur { radius });
            shape.effects.backdrop_blur = Some(FeBackdropBlur { blur, active: true });
        });
        // It stands only where the blur of the bar looks.
        let beside = rectangle("beside", [360., 800., 20., 44.], |shape| {
            shape.fills = solid(0x102030ff);
        });
        let frame = container("f", [0., 0., 400., 900.], |frame| {
            frame.clip = true;
            frame.fills = solid(INK);
        });
        drawing_of(frame.with([sky, beside, bar]))
    };
    let side = |element: &str, side: &str| -> f32 {
        let (_, size) = element.split_once(&format!(r#" {side}=""#)).unwrap();
        size.split_once('"').unwrap().0.parse().unwrap()
    };
    let blurred = |radius| {
        let (pictures, _) = seen(&bar(radius));
        let blurred = { pictures.into_iter() }.find(|file| file.contains("<feGaussianBlur"));
        let blurred = blurred.unwrap();
        (side(&blurred, "height"), blurred.contains("#102030"))
    };
    assert_eq!(blurred(3.), (48., false));
    let (high, sees_beside) = blurred(40.);
    assert!((120. ..130.).contains(&high), "{high}");
    assert!(sees_beside);

    let drawing = bar(40.);
    view::testing::lower::<(), _>(|_| drawing.paint(1., None, None, &Beneath::default()));
    let prints = drawing.laid.prints.borrow();
    let written = { prints.values() }.flat_map(|kept| &kept.written).flatten();
    let small = Reach::from(Rectangle {
        x: 100.,
        y: 10.,
        width: 20.,
        height: 20.,
    });
    for written in written {
        assert_eq!(written.roomy(small, 20.), small);
        let file = String::from_utf8(written.file(small, 1.)).unwrap();
        for filter in file.split("<filter ").skip(1) {
            assert!(
                side(filter, "width") <= 60. && side(filter, "height") <= 60.,
                "{filter}"
            );
        }
    }
}

/// A file may have any number, and what is told in steps of one that is none would never end.
#[test]
fn an_effect_without_an_end_is_none() {
    for none in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
        let grows = |radius, radius2| {
            FeBlur::Progressive(FeProgressiveBlur {
                start: grida::cg::alignment::Alignment(0., -1.),
                end: grida::cg::alignment::Alignment(0., 1.),
                radius,
                radius2,
            })
        };
        let even = FeBlur::Gaussian(FeGaussianBlur { radius: none });
        for blur in [grows(0., none), grows(none, 8.), grows(none, none), even] {
            let melts = |is: &dyn Fn(&mut LayerEffects, FeBlur)| {
                rectangle("n", [0., 0., 200., 100.], |shape| {
                    shape.fills = solid(0x1a804d80);
                    is(&mut shape.effects, blur.clone());
                })
            };
            let own = melts(&|effects, blur| {
                effects.blur = Some(FeLayerBlur { blur, active: true });
            });
            let behind = melts(&|effects, blur| {
                effects.backdrop_blur = Some(FeBackdropBlur { blur, active: true });
            });
            for node in [own, behind] {
                let (pictures, _) = seen(&drawing(node));
                let has_filter = pictures.iter().any(|file| file.contains("<feGaussianBlur"));
                assert!(!has_filter, "{pictures:?}");
            }
        }
        let wide = rectangle("n", [0., 0., 200., 100.], |shape| {
            shape.corner_smoothing = CornerSmoothing::new(1.);
            shape.corner_radius = RectangularCornerRadius::circular(14.);
            shape.fills = solid(INK);
            shape.opacity = 0.5;
            shape.effects.shadows = vec![FilterShadowEffect::DropShadow(FeShadow {
                dx: 0.,
                dy: 4.,
                blur: 8.,
                spread: none,
                color: CGColor::BLACK,
                active: true,
            })];
        });
        seen(&drawing(wide));
        for at in 0..5 {
            let mut all = [0.5, 0.5, 20., 0.5, 4.];
            all[at] = none;
            let [light_intensity, refraction, depth, dispersion, blur_radius] = all;
            let pane = rectangle("n", [0., 0., 200., 100.], |shape| {
                shape.corner_radius = RectangularCornerRadius::circular(14.);
                shape.effects.glass = Some(FeLiquidGlass {
                    light_intensity,
                    light_angle: 45.,
                    refraction,
                    depth,
                    dispersion,
                    blur_radius,
                    active: true,
                });
            });
            let frame = container("f", [0., 0., 1200., 800.], |frame| frame.fills = solid(INK));
            seen(&drawing_of(frame.with([pane])));
        }
    }
}
