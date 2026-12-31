//! What is drawn as lines: Lucide's icons, kept by name as `tools/icon-table.py` writes them, and a
//! path of somebody's own, each as the points and segments Grida draws it by.
use std::cmp::{Ordering, Reverse};

use grida::cg::types::{
    LayerBlendMode, Paints, StrokeAlign, StrokeCap, StrokeJoin, StrokeMarkerPreset,
    StrokeMiterLimit,
};
use grida::math2::transform::AffineTransform;
use grida::node::schema::{LayerEffects, VectorNodeRec};
use grida::vectornetwork::VectorNetwork;
use program::{Error, invalid};

const LUCIDE: &str = include_str!("../icons/lucide.tsv");
/// The side of the square Lucide draws an icon in, and how thick its lines are there.
const SQUARE: f32 = 24.;
const THICK: f32 = 2.;
/// How many icons a name that is none is told of.
const NEAR: usize = 8;

fn named(line: &'static str) -> (&'static str, &'static str) {
    line.trim_end().split_once('\t').unwrap_or_default()
}

/// The lines of an icon, found among names in their order.
fn lucide(name: &str) -> Option<&'static str> {
    let mut left = LUCIDE;
    while !left.is_empty() {
        let middle = left.len() / 2;
        let start = left[..middle].rfind('\n').map_or(0, |end| end + 1);
        let end = left[middle..].find('\n');
        let end = end.map_or(left.len(), |end| middle + end + 1);
        let (icon, path) = named(&left[start..end]);
        left = match name.cmp(icon) {
            Ordering::Less => &left[..start],
            Ordering::Equal => return Some(path),
            Ordering::Greater => &left[end..],
        };
    }
    None
}

pub fn is_an_icon(name: &str) -> bool {
    lucide(name).is_some()
}

/// The icons whose names have most of the words of `name`.
fn near(name: &str) -> Vec<&'static str> {
    let words: Vec<&str> = name.split(['-', '_', ' ']).collect();
    let mut near: Vec<_> = (LUCIDE.lines())
        .filter_map(|line| {
            let (icon, _) = named(line);
            let shared = icon.split('-').filter(|word| words.contains(word)).count();
            let begins_alike = icon.split('-').next() == words.first().copied();
            let order = (Reverse(shared), !begins_alike, icon.len(), icon);
            (shared > 0).then_some(order)
        })
        .collect();
    near.sort_unstable();
    near.into_iter().take(NEAR).map(|(.., icon)| icon).collect()
}

/// What a path draws, `scale` times as large and from the corner of what it covers, and how far that
/// corner was from where the path counts from.
fn drawn(path: &str, scale: f32) -> Option<(VectorNetwork, [f32; 2])> {
    let path = skia_safe::Path::from_svg(path)?;
    let mut network = VectorNetwork::from(&path);
    if network.segments.is_empty() {
        return None;
    }
    // Which segments close round something is read from the segments themselves.
    network.regions.clear();
    let bounds = network.bounds();
    for (x, y) in &mut network.vertices {
        *x = (*x - bounds.x) * scale;
        *y = (*y - bounds.y) * scale;
    }
    for segment in &mut network.segments {
        for (x, y) in [&mut segment.ta, &mut segment.tb] {
            *x *= scale;
            *y *= scale;
        }
    }
    Some((network, [bounds.x * scale, bounds.y * scale]))
}

fn node(network: VectorNetwork, thick: f32) -> VectorNodeRec {
    VectorNodeRec {
        active: true,
        opacity: 1.,
        blend_mode: LayerBlendMode::default(),
        mask: None,
        effects: LayerEffects::default(),
        transform: AffineTransform::identity(),
        network,
        corner_radius: 0.,
        fills: Paints::default(),
        strokes: Paints::default(),
        stroke_width: thick,
        stroke_width_profile: None,
        stroke_align: StrokeAlign::Center,
        stroke_cap: StrokeCap::Round,
        stroke_join: StrokeJoin::Round,
        stroke_miter_limit: StrokeMiterLimit::default(),
        stroke_dash_array: None,
        marker_start_shape: StrokeMarkerPreset::default(),
        marker_end_shape: StrokeMarkerPreset::default(),
        layout_child: None,
    }
}

/// An icon's lines where they stand in a square of `size`, in no colour yet.
pub fn icon(name: &str, size: f32) -> Result<VectorNodeRec, Error> {
    let scale = size / SQUARE;
    let lines = lucide(name).and_then(|path| drawn(path, scale));
    let Some((network, [x, y])) = lines else {
        let near = near(name);
        let hint = match near.is_empty() {
            true => "lucide.dev/icons has them all".to_owned(),
            false => format!("nearest are {}", near.join(", ")),
        };
        return Err(invalid(format!("Lucide has no icon called {name}: {hint}")));
    };
    let mut icon = node(network, THICK * scale);
    icon.transform.set_translation(x, y);
    Ok(icon)
}

/// The lines of a path, in no colour yet.
pub fn shape(path: &str) -> Result<VectorNodeRec, Error> {
    let lines = drawn(path, 1.);
    let (network, _) = lines.ok_or_else(|| {
        invalid("path draws nothing: write it as SVG does, such as M0 12 L8 4 L16 10")
    })?;
    Ok(node(network, 0.))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_icon_is_found_by_its_name_and_drawn_within_its_square() {
        let names: Vec<&str> = LUCIDE.lines().map(|line| named(line).0).collect();
        assert!(names.len() > 1_800);
        assert!(names.is_sorted());
        for name in names {
            let icon = icon(name, 48.).unwrap();
            let bounds = icon.network.bounds();
            let [x, y] = [icon.transform.x(), icon.transform.y()];
            let is_within =
                x >= 0. && y >= 0. && x + bounds.width <= 48. && y + bounds.height <= 48.;
            assert!(is_within, "{name} {bounds:?} at {x},{y}");
            assert_eq!(icon.stroke_width, 4.);
        }
    }

    #[test]
    fn a_name_that_is_none_is_told_what_is_near() {
        let refused = icon("trash-2", 16.).unwrap_err().message;
        assert!(refused.contains("nearest are trash"), "{refused}");
        let refused = icon("wastebin", 16.).unwrap_err().message;
        assert!(refused.contains("lucide.dev"), "{refused}");
    }

    #[test]
    fn a_path_is_put_down_by_the_corner_of_what_it_covers() {
        let bounds = shape("M20 30 L60 10").unwrap().network.bounds();
        let sides = [bounds.x, bounds.y, bounds.width, bounds.height];
        assert_eq!(sides, [0., 0., 40., 20.]);
        for nothing in ["", "M3 3", "a line"] {
            assert!(shape(nothing).is_err(), "{nothing:?}");
        }
    }
}
