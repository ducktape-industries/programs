use super::*;
use rusty_mermaid_core::MarkerType;

fn black() -> Hsla {
    Hsla::from(Rgba {
        r: 0.,
        g: 0.,
        b: 0.,
        a: 1.,
    })
}

fn stroke(width: f64) -> Option<Stroke> {
    Some(Stroke {
        color: black(),
        width,
        dash: Vec::new(),
    })
}

fn holds(boxed: &Boxed, point: Point) -> bool {
    let x = point.x as f32 - boxed.origin[0];
    let y = point.y as f32 - boxed.origin[1];
    let across = (0. ..=boxed.size[0]).contains(&x);
    let down = (0. ..=boxed.size[1]).contains(&y);
    across && down
}

#[test]
fn a_straight_edge_is_boxed_as_wide_as_its_stroke() {
    let mut shape = Shape::default();
    let down = [
        PathSegment::MoveTo(Point::new(10., 10.)),
        PathSegment::LineTo(Point::new(10., 90.)),
    ];
    shape.path(&down, Affine::IDENTITY, None, stroke(2.));
    let boxed = shape.boxed().expect("a stroked line paints");
    assert_eq!(boxed.origin, [9., 9.]);
    assert_eq!(boxed.size, [2., 82.]);
}

#[test]
fn an_arrowhead_lies_inside_its_edges_box() {
    let mut shape = Shape::default();
    let across = [
        PathSegment::MoveTo(Point::new(0., 50.)),
        PathSegment::LineTo(Point::new(100., 50.)),
    ];
    shape.path(&across, Affine::IDENTITY, None, stroke(1.));
    let (tip, angle) = rusty_mermaid_core::path_end_tangent(&across).unwrap();
    let head = rusty_mermaid_core::marker_path(MarkerType::ArrowPoint, tip, angle, 1.);
    let MarkerPath::FillPolygon { points } = &head else {
        panic!("an arrow point is a filled polygon")
    };
    let points = points.clone();
    shape.marker(head, Affine::IDENTITY, black(), black());
    let boxed = shape.boxed().unwrap();
    assert!(
        points.iter().all(|point| holds(&boxed, *point)),
        "{boxed:?}"
    );
    assert_eq!(
        boxed.commands(1.).len(),
        2,
        "the edge and its head share one canvas"
    );
}

#[test]
fn a_rect_is_painted_around_the_center_its_box_names() {
    let mut shape = Shape::default();
    let bbox = rusty_mermaid_core::BBox {
        x: 50.,
        y: 20.,
        width: 40.,
        height: 10.,
    };
    shape.rect(&bbox, 0., Affine::IDENTITY, Some(black()), None);
    let boxed = shape.boxed().unwrap();
    assert_eq!(boxed.origin, [30., 15.]);
    assert_eq!(boxed.size, [40., 10.]);
}

#[test]
fn a_rotated_rect_paints_as_its_turned_corners() {
    let mut shape = Shape::default();
    let turned = Affine::IDENTITY.then(rusty_mermaid_core::Transform::Rotate {
        degrees: 90.,
        cx: 0.,
        cy: 0.,
    });
    let bbox = rusty_mermaid_core::BBox {
        x: 0.,
        y: 0.,
        width: 40.,
        height: 10.,
    };
    shape.rect(&bbox, 0., turned, Some(black()), None);
    let boxed = shape.boxed().unwrap();
    let commands = boxed.commands(1.);
    let CanvasCommand::Draw { shape, .. } = &commands[0] else {
        panic!("a draw")
    };
    assert!(matches!(shape, CanvasShape::Path(_)), "{shape:?}");
    assert!((boxed.size[0] - 10.).abs() < 1e-4, "{boxed:?}");
    assert!((boxed.size[1] - 40.).abs() < 1e-4, "{boxed:?}");
}

#[test]
fn an_arc_ends_where_it_was_drawn_to() {
    let arc = Arc {
        from: Point::new(10., 0.),
        radius: [10., 10.],
        rotation: 0.,
        large_arc: false,
        sweep: true,
        to: Point::new(0., 10.),
    };
    let cubics = arc.cubics();
    let [.., end] = cubics.last().copied().unwrap();
    assert!((end.x - 0.).abs() < 1e-9, "{end:?}");
    assert!((end.y - 10.).abs() < 1e-9, "{end:?}");
    assert_eq!(cubics.len(), 1, "a quarter turn is one cubic");
}

#[test]
fn a_box_paints_its_marks_at_the_scale_its_block_is_shown_at() {
    let mut shape = Shape::default();
    let bbox = rusty_mermaid_core::BBox {
        x: 50.,
        y: 20.,
        width: 40.,
        height: 10.,
    };
    shape.rect(&bbox, 2., Affine::IDENTITY, Some(black()), stroke(2.));
    let boxed = shape.boxed().unwrap();
    assert_eq!((boxed.origin, boxed.size), ([29., 14.], [42., 12.]));
    let commands = boxed.commands(0.5);
    let [CanvasCommand::Draw { shape, stroke, .. }] = &commands[..] else {
        panic!("one draw: {commands:?}")
    };
    let CanvasShape::Rectangle {
        position,
        size,
        radius,
    } = shape
    else {
        panic!("a rectangle: {shape:?}")
    };
    assert_eq!(
        (*position, *size, *radius),
        ([0.5, 0.5], [20., 5.], [1.; 4])
    );
    assert_eq!(stroke.as_ref().map(|stroke| stroke.width), Some(1.));
}

#[test]
fn nothing_painted_is_no_box() {
    assert_eq!(Shape::default().boxed(), None);
}
