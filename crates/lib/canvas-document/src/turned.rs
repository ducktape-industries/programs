//! The numbers of a turned node, as they were when its file was written. The file has a container's
//! angle as a cosine and a sine and a shape's corner as it would lie unturned, and Grida's reader
//! works both out again a hair off: with every save such a node would move, and whoever saved would
//! seem to have changed it.
use grida::math2::transform::AffineTransform;
use grida::node::schema::{Node as Record, Size};

/// Puts the numbers that were written in the place of those that were read.
pub fn written(record: &mut Record, rotation: Option<(f32, f32)>) {
    match record {
        Record::Container(node) => node.rotation = angle(node.rotation, rotation),
        Record::Tray(node) => node.rotation = angle(node.rotation, rotation),
        Record::Rectangle(node) => corner(&mut node.transform, &node.size),
        Record::Ellipse(node) => corner(&mut node.transform, &node.size),
        Record::RegularPolygon(node) => corner(&mut node.transform, &node.size),
        Record::RegularStarPolygon(node) => corner(&mut node.transform, &node.size),
        _ => {}
    }
}

/// Match the matrix, not the angle extracted from it. At a half turn even the sign of the
/// angle can change: the sine of the nearest floating point value of pi is negative.
fn angle(read: f32, rotation: Option<(f32, f32)>) -> f32 {
    let Some((sin, cos)) = rotation else {
        return read;
    };
    let same = |angle: f32| angle.to_radians().sin_cos() == (sin, cos);
    if same(read) {
        return read;
    }
    // atan2 gives only the principal angle. Undo the writer's multiplication by the *f32*
    // radians per degree before rounding to f32, on either side of the cut. Both the input
    // in degrees and the intermediate in radians were rounded. Accept a neighbour only when
    // it encodes to the very same pair; not every matrix came from a Grida angle.
    let principal = f64::from(sin).atan2(f64::from(cos));
    let turn = std::f64::consts::TAU;
    for radians in [principal, principal + turn, principal - turn] {
        let rad = radians as f32;
        for value in [rad, rad.next_down(), rad.next_up()] {
            let degrees = (f64::from(value) / f64::from(1_f32.to_radians())) as f32;
            for candidate in [degrees, degrees.next_down(), degrees.next_up()] {
                if candidate.abs() <= 360. && same(candidate) {
                    return candidate;
                }
            }
        }
    }
    read
}

fn corner(transform: &mut AffineTransform, size: &Size) {
    let [[cos, _, x], [sin, _, y]] = transform.matrix;
    if sin == 0. && cos == 1. {
        return;
    }
    let (half_width, half_height) = (size.width / 2., size.height / 2.);
    let again = |at: f32, along: f32, across: f32| {
        let unturned = at - along * (1. - cos) - across;
        unturned + along * (1. - cos) + across
    };
    transform.matrix[0][2] = before(x, |at| again(at, half_width, sin * half_height));
    transform.matrix[1][2] = before(y, |at| again(at, half_height, -(sin * half_width)));
}

/// The nearest translation that reads back as exactly `read`. Subtracting and adding the
/// centre offset is monotone, but can discard many places when the result is near zero.
/// Bisect in float order, so even then the search ends in at most one step per bit.
fn before(read: f32, again: impl Fn(f32) -> f32) -> f32 {
    let written = again(read);
    if !read.is_finite() || written == read {
        return read;
    }
    let up = written < read;
    let index = read.abs().to_bits() as i32;
    let mut near = if read.is_sign_negative() {
        -index
    } else {
        index
    };
    let limit = f32::MAX.to_bits() as i32;
    let mut far = if up { limit } else { -limit };
    let value = |index: i32| {
        let magnitude = f32::from_bits(index.unsigned_abs());
        if index < 0 { -magnitude } else { magnitude }
    };
    while near.abs_diff(far) > 1 {
        let middle = near.midpoint(far);
        let result = again(value(middle));
        if (up && result < read) || (!up && result > read) {
            near = middle;
        } else {
            far = middle;
        }
    }
    if again(value(far)) == read {
        value(far)
    } else {
        read
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;
    use crate::testing::{canvas, container, rectangle};

    fn again(document: &Document) -> Document {
        Document::read(&document.write().unwrap(), &Document::default()).unwrap()
    }

    #[test]
    fn a_turned_node_stays_as_it_was_however_often_its_canvas_is_saved() {
        let turns = (-360..360).map(|angle| angle as f32 + 0.1);
        let cards = turns
            .chain([
                180.,
                -180.,
                240.,
                -240.,
                360.,
                -360.,
                -121.030975,
                -58.96903,
                56.588913,
            ])
            .map(|angle| {
                container(&format!("card{angle}"), [0., 0., 40., 30.], |card| {
                    card.rotation = angle;
                })
            });
        let shapes = (1..360).map(|angle| {
            let [x, y, width, height] = [angle as f32 * 7.3, -31.7, angle as f32 + 0.5, 83.];
            rectangle(&format!("shape{angle}"), [0., 0., width, height], |shape| {
                let angle = angle as f32;
                shape.transform = AffineTransform::from_box_center(x, y, width, height, angle);
            })
        });
        let first = canvas([("s", cards.chain(shapes).collect())]);
        let once = again(&first);
        for (id, node) in first.nodes.iter().filter(|(id, _)| id.starts_with("card")) {
            // Several degree values give the same matrix. It, not a degree value that was
            // never in the file, is what both the file and the viewer must get back.
            let matrix = |record: &Record| match record {
                Record::Container(card) => card.rotation.to_radians().sin_cos(),
                _ => unreachable!(),
            };
            assert_eq!(
                matrix(once.nodes[id].record()),
                matrix(node.record()),
                "{id}"
            );
        }
        assert_eq!(again(&once), once);
        assert_eq!(again(&again(&once)), once);
    }
}
