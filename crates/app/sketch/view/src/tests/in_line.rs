//! Where a box is in line with those around it, and what shows it.
use super::*;
use scene::align::{Guide, guides, off};

const NEAR: i32 = 8;
const PAST: i32 = 10;

fn step(x: i32, y: i32) -> Area {
    Area {
        origin: Point { x, y },
        width: 200,
        height: 120,
    }
}

#[test]
fn a_box_goes_to_the_nearest_line_within_reach_and_stays_where_none_is() {
    let others = [step(0, 0)];
    let by = |x, y| Point { x, y };
    assert_eq!(off(step(320, 5), &others, NEAR), by(0, -5), "its top");
    assert_eq!(off(step(-3, 400), &others, NEAR), by(3, 0), "its left");
    assert_eq!(off(step(320, 9), &others, NEAR), by(0, 0));
    let taller = Area {
        height: 300,
        ..step(320, -84)
    };
    assert_eq!(off(taller, &others, NEAR), by(0, -6), "its middle");
}

#[test]
fn a_box_goes_as_far_from_the_last_of_a_row_as_that_is_from_the_one_before() {
    let others = [step(0, 0), step(296, 0)];
    let held = step(600, 0);
    let by = off(held, &others, NEAR);
    assert_eq!(by, Point { x: -8, y: 0 });
    let origin = held.origin.shift(by);
    let shown = guides(Area { origin, ..held }, &others, PAST);
    let under = |x| Point { x, y: 130 };
    let along = |y| Guide::Line(Point { x: -10, y }, Point { x: 802, y });
    let expected = [
        Guide::Gap(under(200), under(296)),
        Guide::Gap(under(496), under(592)),
        along(0),
        along(120),
    ];
    assert_eq!(shown, expected);
}

#[test]
fn a_box_between_two_goes_to_their_middle() {
    let others = [step(0, 0), step(600, 0)];
    assert_eq!(off(step(304, 0), &others, NEAR), Point { x: -4, y: 0 });
}
