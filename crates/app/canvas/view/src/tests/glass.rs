//! What the app receives as the hand brings a pane of glass into sight for the first time.
use super::*;
use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use canvas_document::testing::solid;
use grida::cg::fe::FeLiquidGlass;
use grida::cg::prelude::RectangularCornerRadius;

fn glass(node: &wire::Node) -> Option<&str> {
    if let wire::Node::Image {
        data: Some(wire::ImageData::Encoded(bytes)),
        ..
    } = node
    {
        let svg = std::str::from_utf8(bytes).ok()?;
        return svg.contains("<feDisplacementMap").then_some(svg);
    }
    node.children().iter().find_map(glass)
}

fn has_image(node: &wire::Node) -> bool {
    matches!(node, wire::Node::Image { .. }) || node.children().iter().any(has_image)
}

fn map(data: &str) -> (png::OutputInfo, Vec<u8>) {
    let bytes = BASE64_STANDARD
        .decode(data.split('"').next().unwrap())
        .unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut points = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut points).unwrap();
    (info, points)
}

#[test]
fn panning_to_glass_keeps_the_bend_and_sends_only_the_light_it_throws_back() {
    // The pane is large beside the first window and small beside the second.
    for (wide, height, light_intensity) in [(480., 48., 1.), (630., 160., 0.5)] {
        let across = wide + 10.;
        let first = container("f1", [0., 0., 402., 874.], |_| {});
        let next = container("f2", [across, 0., 402., 874.], |frame| {
            frame.fills = solid(0x1a804dff);
        });
        let pane = rectangle("pane", [84., 846. - height, 290., height], |shape| {
            shape.corner_radius = RectangularCornerRadius::circular(24.);
            shape.effects.glass = Some(FeLiquidGlass {
                light_intensity,
                light_angle: 45.,
                refraction: 0.8,
                depth: 12.,
                dispersion: 0.,
                blur_radius: 13.,
                active: true,
            });
        });
        let both = canvas([("s", vec![first, next.with([pane])])]);
        let mut cx = TestAppContext::new();
        holds(&mut cx, MAIN, Some(file(&both)));
        let routes = cx.host().stream::<HostRoute>();
        cx.open::<Canvas>();
        cx.run_until_parked();
        routes.send(format!("{MAIN}/f1"));
        cx.run_until_parked();
        cx.simulate_bounds("canvas/paper-bounds", (0., 0.), (wide, 922.));
        cx.run_until_parked();
        let side = stage::ROOM * 2.;
        // The first frame is centred. Bring just three pixels of the next one into the window.
        let edge = wide - (wide - 402.) / 2. - across - 3.;
        for x in [stage::ROOM, 0., edge, -across] {
            let at = (x - stage::ROOM, -stage::ROOM);
            cx.simulate_bounds("canvas/ground-bounds", at, (side, side));
            cx.run_until_parked();
            if x == 0. {
                assert_eq!(frames_drawn(&cx), ["f1"]);
            } else if x == edge {
                assert_eq!(frames_drawn(&cx), ["f1", "f2"]);
                assert!(!has_image(cx.node("canvas/frame:f2")));
            }
        }
        assert_eq!(frames_drawn(&cx), ["f2"]);
        let svg = glass(cx.node("canvas/frame:f2")).unwrap();
        assert!(svg.contains("<feGaussianBlur"));
        let mut pictures = svg.split("data:image/png;base64,").skip(1).map(map);
        let (info, points) = pictures.next().unwrap();
        let high = (height * 2.) as usize;
        assert_eq!((info.width, info.height as usize), (512, high));
        assert_eq!(info.color_type, png::ColorType::Rgb);
        let bend = |x: usize, y: usize| {
            let at = y * info.line_size + x * 3;
            &points[at..at + 3]
        };
        assert_eq!(bend(256, high / 2), [128, 128, 0]);
        assert_eq!(bend(0, 0), [219, 219, 0]);
        assert_eq!(bend(511, high - 1), [36, 36, 0]);
        for x in 43..469 {
            assert_eq!(bend(x, 0), [128, 238, 0]);
            assert_eq!(bend(x, high - 1), [128, 17, 0]);
        }
        if light_intensity < 1. {
            let (light, points) = pictures.next().unwrap();
            assert_eq!(light.color_type, png::ColorType::GrayscaleAlpha);
            assert_eq!(points[1], 128);
            let middle = high / 2 * light.line_size + 256 * 2;
            assert_eq!(points[middle + 1], 0);
            for y in 48..high - 48 {
                assert_eq!(bend(0, y), [237, 128, 0]);
                assert_eq!(bend(511, y), [18, 128, 0]);
            }
        }
        assert!(pictures.next().is_none(), "no invisible reflection");
    }
}
