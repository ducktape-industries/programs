//! What every scene keeps to: it moves as it appears and rests soon after, and it says nothing to
//! someone who hears the screen, since the words under it say it.
use view::testing::lower;
use view::wire::{Motion, Node};

use super::*;

const LONGEST_MS: u32 = 6000;

fn scenes() -> Vec<Node> {
    [by_a_fire, in_a_hammock, in_a_box]
        .map(|scene| lower(|_: &mut Context<()>| scene()).0)
        .into()
}

fn nodes(node: &Node) -> Vec<&Node> {
    std::iter::once(node)
        .chain(node.children().iter().flat_map(nodes))
        .collect()
}

fn motions(scene: &Node) -> Vec<&Motion> {
    (nodes(scene).into_iter())
        .filter_map(|node| node.interactivity()?.motion.as_deref())
        .collect()
}

#[test]
fn a_scene_moves_once_as_it_appears_and_rests() {
    for scene in scenes() {
        let motions = motions(&scene);
        assert!(!motions.is_empty());
        for motion in motions {
            let enter = motion.enter.as_ref().expect("it moves as it appears");
            assert!(enter.timing.delay_ms + enter.timing.duration_ms <= LONGEST_MS);
            let alone = Motion {
                enter: Some(enter.clone()),
                ..Default::default()
            };
            assert_eq!(*motion, alone, "nothing but its entrance moves it");
        }
    }
}

#[test]
fn a_scene_is_drawn_and_never_said() {
    for scene in scenes() {
        let nodes = nodes(&scene);
        assert!(nodes.iter().any(|node| matches!(node, Node::Image { .. })));
        assert!(!nodes.iter().any(|node| matches!(node, Node::Text { .. })));
        assert!(
            (nodes.iter()).all(|node| node.interactivity().is_none_or(|own| own.role.is_none()))
        );
    }
}
