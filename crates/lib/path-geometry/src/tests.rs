//! Read the signed area back from the paths that go to the host.
use super::*;
use kurbo::Shape;

fn square(x: f32, y: f32, w: f32) -> Vec<Segment> {
    vec![
        Segment::Move([x, y]),
        Segment::Line([x + w, y]),
        Segment::Line([x + w, y + w]),
        Segment::Line([x, y + w]),
        Segment::Close,
    ]
}

fn area(path: &[Segment]) -> f64 {
    curves(path).unwrap().area().abs()
}

#[test]
fn subtracting_a_hole_then_cutting_across_it_preserves_the_hole() {
    let whole = square(0., 0., 10.);
    let hole = square(2., 2., 6.);
    let ring = Area::of(&whole, false)
        .unwrap()
        .combine(&Area::of(&hole, false).unwrap(), Operation::Difference);
    let both = Area::of(&[whole, hole].concat(), true).unwrap();
    let right = Area::of(&square(5., 0., 10.), false).unwrap();
    for source in [ring, both] {
        for (rule, expected) in [
            (Operation::Intersect, 32.),
            (Operation::Union, 132.),
            (Operation::Xor, 100.),
            (Operation::Difference, 32.),
        ] {
            let got = area(&source.combine(&right, rule).path());
            assert!((got - expected).abs() < 0.001, "{rule:?}: {got}");
        }
        let empty = source.combine(&source, Operation::Difference);
        assert!(empty.path().is_empty());
        assert!(
            empty
                .combine(&right, Operation::Intersect)
                .path()
                .is_empty()
        );
        assert_eq!(empty.combine(&right, Operation::Union).path(), right.path());
    }
}

#[test]
fn the_miter_limit_cuts_only_the_corner_at_the_turn() {
    let elbow = [
        Segment::Move([0., 10.]),
        Segment::Line([10., 10.]),
        Segment::Line([10., 0.]),
    ];
    let stroke = CanvasStroke {
        color: Default::default(),
        width: 4.,
        cap: CanvasLineCap::Butt,
        join: CanvasLineJoin::Miter,
        dash: Vec::new(),
        dash_offset: 0,
    };
    let paper = Area::of(&square(-5., -5., 25.), false).unwrap();
    let size = |limit| {
        let ink = expanded(&elbow, &stroke, limit).unwrap();
        let painted = Area::of(&ink, false)
            .unwrap()
            .combine(&paper, Operation::Intersect);
        area(&painted.path())
    };
    assert!((size(4.) - 80.).abs() < 0.001);
    assert!((size(1.) - 78.).abs() < 0.001);
    assert!(Area::of(&[Segment::Move([f32::NAN, 0.])], false).is_none());
}

#[test]
fn separate_ink_never_paints_a_translucent_pixel_twice() {
    let line = CanvasStroke {
        color: Default::default(),
        width: 2.,
        cap: CanvasLineCap::Butt,
        join: CanvasLineJoin::Miter,
        dash: Vec::new(),
        dash_offset: 0,
    };
    for (side, expected) in [
        (Side::Inside, [36., 64., 0.]),
        (Side::Center, [64., 36., 44.]),
        (Side::Outside, [100., 0., 96.]),
    ] {
        let drawn =
            Bordered::stroke(square(0., 0., 10.), false, line.clone(), 4., side, true).unwrap();
        for (got, want) in [drawn.body, drawn.both, drawn.edge]
            .into_iter()
            .zip(expected)
        {
            assert!((area(&got) - want).abs() < 0.001);
        }
    }
}
