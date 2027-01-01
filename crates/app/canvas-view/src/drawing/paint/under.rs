//! What lies under a node that shows it. A blend mixes a node into that, and glass and a blur behind
//! a node show it another way. gpui does none of these, so the picture of such a node is made with
//! what lies under it.
use std::ops::Range;

use super::pictured::{can_be_written, is_bent, is_opaque, is_rounded_off, masked, mixes_paint};
use super::svg::{Reach, bends, is_surface, mix, opacity, spreads};
use super::*;
use crate::drawing::{Pictures, glyphs};
use canvas_document::layout::Layout;

/// What of a frame lies under a node, as far as it is seen there.
pub struct Under {
    /// What the node stands in, the outermost first.
    pub within: Vec<Within>,
    /// How much of the canvas it has to be told for.
    pub area: Reach,
    /// Whether what the frame itself lies on is seen too.
    pub is_open: bool,
}

/// Something a node stands in.
pub struct Within {
    pub id: NodeId,
    /// Whether it is seen itself.
    pub is_seen: bool,
    /// Which of what stands in it is.
    pub children: Range<usize>,
}

/// What a frame lies on: the ground of its scene and the frames drawn before it.
#[derive(Clone, Default)]
pub struct Beneath {
    pub ground: Option<CGColor>,
    /// Each with how far it is moved from where this frame has the canvas.
    pub(in crate::drawing) frames: Vec<(Rc<Laid>, [f32; 2])>,
}

impl Beneath {
    /// Whether what of it is in `area` of the canvas can be told in an SVG.
    pub(in crate::drawing) fn can_be_told(&self, area: Reach) -> bool {
        let seen = &self.frames[hidden(&self.frames, area).unwrap_or(0)..];
        seen.iter().all(|(laid, by)| {
            let area = area.moved(by.map(|by| -by));
            tells(&laid.layout, &laid.pictures, laid.frame, area, true)
        })
    }

    /// What tells it from another.
    pub fn key(&self) -> Vec<u32> {
        let ground = self.ground.map(|CGColor { r, g, b, a }| [r, g, b, a]);
        let frames = self.frames.iter().flat_map(|(laid, by)| {
            let [x, y] = by.map(f32::to_bits);
            [laid.number as u32, x, y]
        });
        { ground.map(u32::from_be_bytes).into_iter() }
            .chain(frames)
            .collect()
    }
}

/// How far past itself a node has what lies under it told, where it shows that at all.
pub fn sees(node: &Node, has_children: bool) -> Option<f32> {
    if mix(node).is_some() {
        return Some(0.);
    }
    let none = LayerEffects::new();
    let effects = node.effects().unwrap_or(&none);
    if blur(effects).is_some() || (has_children && is_apart(node)) {
        return None;
    }
    let is_text = Lettering::of(node).is_some();
    let glass = effects.glass.as_ref().filter(|glass| glass.active);
    if let Some(glass) = glass.filter(|_| !is_text) {
        return Some(bends(glass));
    }
    if let Some(behind) = effects.backdrop_blur.as_ref().filter(|blur| blur.active) {
        return Some(spreads(&behind.blur));
    }
    if mixes_paint(node) {
        return Some(0.);
    }
    let mut grains = effects.noises.iter();
    let is_mixed = grains.any(|grain| grain.active && grain.blend_mode != BlendMode::Normal);
    let fills = node.fills().filter(|_| is_mixed && !is_text)?;
    (fills.is_visible() && !is_opaque(fills)).then_some(0.)
}

/// Whether what stands in a node is put together before any of it lies on what is under the node.
fn is_apart(node: &Node) -> bool {
    let casts = |effects: &LayerEffects| {
        let mut shadows = effects.shadows.iter();
        blur(effects).is_some()
            || shadows.any(
                |shadow| matches!(shadow, FilterShadowEffect::DropShadow(_) if shadow.active()),
            )
    };
    is_surface(node) && (mix(node).is_some() || node.effects().is_some_and(casts))
}

/// Where a node is drawn on the canvas, without what stands in it. A text is where its lines are.
pub fn drawn_in(layout: &Layout, id: NodeId) -> Option<Reach> {
    let entry = layout.geometry.get_entry(&id)?;
    let drawn = Reach::from(entry.absolute_render_bounds);
    let Some(lines) = layout.lines(id) else {
        return Some(drawn);
    };
    let node = layout.scene.graph.get_node(&id).ok()?;
    let lines = glyphs::stand(&lines, node);
    let lines = lines.map(|line| Reach::from(line).placed(&entry.absolute_transform));
    Some(
        lines
            .reduce(Reach::or)?
            .out(drawn.past(entry.absolute_bounding_box.into())),
    )
}

/// What of the canvas lies under `id` is needed for it.
pub fn needed(layout: &Layout, id: NodeId, looks: f32) -> Option<Reach> {
    Some(drawn_in(layout, id)?.out(looks))
}

impl Under {
    /// What lies under `first`, as far as `area` of the canvas.
    pub fn of(layout: &Layout, first: NodeId, area: Reach) -> Self {
        let graph = &layout.scene.graph;
        let mut within = Vec::new();
        let mut is_open = true;
        let mut child = first;
        while child != layout.frame {
            let Some(parent) = { layout.geometry.get_entry(&child) }.and_then(|entry| entry.parent)
            else {
                break;
            };
            let at = children(layout, parent)
                .iter()
                .position(|other| *other == child);
            within.push(Within {
                id: parent,
                is_seen: true,
                children: 0..at.unwrap_or(0),
            });
            if graph.get_node(&parent).is_ok_and(is_apart) {
                is_open = false;
                break;
            }
            child = parent;
        }
        within.reverse();
        let mut under = Under {
            within,
            area,
            is_open,
        };
        under.looks_further(layout);
        under.begins_at_a_cover(layout);
        under
    }

    /// Takes in what those look at that are under the node and show what is under them.
    fn looks_further(&mut self, layout: &Layout) {
        /// Glass over glass over glass is bent no further by more of it for anyone to see.
        const DEEP: usize = 4;
        for _ in 0..DEEP {
            let mut area = self.area;
            self.each(layout, &mut |id, node| {
                let looks = sees(node, !children(layout, id).is_empty()).filter(|far| *far > 0.);
                let seen = looks.and_then(|_| drawn_in(layout, id)?.and(self.area));
                if let Some((looks, seen)) = looks.zip(seen) {
                    area = area.or(seen.out(looks));
                }
            });
            if area == self.area {
                return;
            }
            self.area = area;
        }
    }

    /// Leaves out all that is hidden by something over it.
    fn begins_at_a_cover(&mut self, layout: &Layout) {
        let area = self.area;
        for depth in (0..self.within.len()).rev() {
            let (outer, rest) = self.within.split_at_mut(depth);
            let Some(step) = rest.first_mut() else {
                continue;
            };
            let lets_all = |step: &Within| lets_all_through(layout, step.id, area);
            if !outer.iter().all(lets_all) {
                continue;
            }
            let under = &children(layout, step.id)[..step.children.end];
            let masks = masked(&layout.scene.graph, under);
            let is_masked = |at| {
                masks
                    .iter()
                    .any(|(from, mask)| (*from..=*mask).contains(&at))
            };
            let mut over = (0..under.len()).rev().filter(|_| lets_all(step));
            match over.find(|at| !is_masked(*at) && covers(layout, under[*at], area)) {
                Some(at) => {
                    step.children.start = at;
                    step.is_seen = false;
                }
                None if covers(layout, step.id, area) => {}
                None => continue,
            }
            for step in outer {
                step.is_seen = false;
                step.children.start = step.children.end;
            }
            self.is_open = false;
            return;
        }
    }

    /// Every node of it, whether it is in the area or not.
    fn each(&self, layout: &Layout, then: &mut impl FnMut(NodeId, &Node)) {
        fn all(layout: &Layout, id: NodeId, then: &mut impl FnMut(NodeId, &Node)) {
            let Ok(node) = layout.scene.graph.get_node(&id) else {
                return;
            };
            if !node.active() {
                return;
            }
            then(id, node);
            for child in children(layout, id) {
                all(layout, *child, then);
            }
        }
        for step in &self.within {
            if let Ok(node) = layout.scene.graph.get_node(&step.id) {
                then(step.id, node);
            }
            for child in &children(layout, step.id)[step.children.clone()] {
                all(layout, *child, then);
            }
        }
    }

    /// Whether all of it can be told in an SVG.
    pub fn can_be_told(&self, layout: &Layout, pictures: &Pictures) -> bool {
        self.within.iter().all(|step| {
            let mut under = children(layout, step.id)[step.children.clone()].iter();
            (!step.is_seen || tells(layout, pictures, step.id, self.area, false))
                && under.all(|child| tells(layout, pictures, *child, self.area, true))
        })
    }
}

/// Whether what of a node is in `area` can be told in an SVG, and of what stands in it if `whole`.
pub fn tells(layout: &Layout, pictures: &Pictures, id: NodeId, area: Reach, whole: bool) -> bool {
    let graph = &layout.scene.graph;
    let Some(node) = graph.get_node(&id).ok().filter(|node| node.active()) else {
        return true;
    };
    let can_be = can_be_written(graph, pictures, id, Part::Own)
        || drawn_in(layout, id).is_none_or(|drawn| drawn.and(area).is_none());
    let area = area.out(spread(node));
    can_be
        && (!whole
            || children(layout, id)
                .iter()
                .all(|child| tells(layout, pictures, *child, area, true)))
}

/// How far past where it stands something in a node may be seen.
pub fn spread(node: &Node) -> f32 {
    let Some(effects) = node.effects().filter(|_| is_surface(node)) else {
        return 0.;
    };
    let shadows = effects.shadows.iter().filter_map(|shadow| match shadow {
        FilterShadowEffect::DropShadow(shadow) if shadow.active => Some(svg::cast_far(shadow)),
        _ => None,
    });
    shadows.sum::<f32>() + blur(effects).unwrap_or(0.) * svg::SPREAD
}

/// What stands in a node and is seen by itself.
fn children(layout: &Layout, id: NodeId) -> &[NodeId] {
    let graph = &layout.scene.graph;
    match graph.get_node(&id) {
        Ok(Node::BooleanOperation(_)) | Err(_) => &[],
        Ok(_) => graph.get_children(&id).map_or(&[][..], Vec::as_slice),
    }
}

/// Whether all of `area` is seen of what in `id` fills it.
fn lets_all_through(layout: &Layout, id: NodeId, area: Reach) -> bool {
    let Ok(node) = layout.scene.graph.get_node(&id) else {
        return false;
    };
    let cuts = matches!(node, Node::Container(rec) if rec.clip);
    opacity(node) >= 1. && (!cuts || fills(layout, id, node, area))
}

/// Whether all of `area` is in the box of a node that stands upright.
fn fills(layout: &Layout, id: NodeId, node: &Node, area: Reach) -> bool {
    let Some(entry) = layout.geometry.get_entry(&id) else {
        return false;
    };
    let stands = entry.absolute_bounding_box;
    let is_shaped = with_skin(node, |skin| {
        let cut = Cut::of(stands, corners(&skin.radius));
        shaped(skin.radius, skin.smoothing) || is_rounded_off(area.area(), &[cut])
    });
    is_shaped == Some(false)
        && Reach::from(stands).holds(area, 0.5)
        && !is_bent(&entry.absolute_transform)
}

/// Whether nothing under a node is seen in `area`.
fn covers(layout: &Layout, id: NodeId, area: Reach) -> bool {
    let Some(node) = layout
        .scene
        .graph
        .get_node(&id)
        .ok()
        .filter(|node| node.active())
    else {
        return false;
    };
    let is_solid = mix(node).is_none()
        && opacity(node) >= 1.
        && node.effects().and_then(blur).is_none()
        && with_skin(node, |skin| is_opaque(skin.fills)) == Some(true);
    is_solid && fills(layout, id, node, area)
}

/// How many of `frames` are hidden from `area` by one over them, or by the one that hides them.
pub fn hidden(frames: &[(Rc<Laid>, [f32; 2])], area: Reach) -> Option<usize> {
    frames.iter().rposition(|(laid, by)| {
        let area = area.moved(by.map(|by| -by));
        covers(&laid.layout, laid.layout.frame, area)
    })
}
