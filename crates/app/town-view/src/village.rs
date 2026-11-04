//! Proximity selection, deliberately independent of session authority.
//!
//! Feet are world pixels. This module never moves a player, dispatches a
//! message, starts generation, or alters the session's collision rules.
use std::collections::BTreeSet;

pub const ENTER_RADIUS: i32 = 112;
pub const LEAVE_RADIUS: i32 = 144;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
    fn distance_squared(self, other: Self) -> i128 {
        // Widen before subtracting: malformed external coordinates cannot
        // wrap to look nearby even at the complete i32 domain's corners.
        let x = i128::from(self.x) - i128::from(other.x);
        let y = i128::from(self.y) - i128::from(other.y);
        x * x + y * y
    }
    fn within(self, other: Self, radius: i32) -> bool {
        self.distance_squared(other) <= i128::from(radius).pow(2)
    }
}

/// Stable interaction identity, not a display-name match.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Key {
    Agent(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub key: Key,
    pub feet: Point,
}

/// Local, non-serialized focus. An approach only chooses a target. The view
/// must separately receive an explicit gesture before opening a conversation.
#[derive(Default, Debug)]
pub struct Proximity {
    selected: Option<Key>,
    dismissed: BTreeSet<Key>,
}
impl Proximity {
    pub fn selected(&self) -> Option<&Key> {
        self.selected.as_ref()
    }
    pub fn clear(&mut self) {
        self.selected = None;
        self.dismissed.clear();
    }
    pub fn dismiss(&mut self) {
        if let Some(key) = self.selected.take() {
            self.dismissed.insert(key);
        }
    }
    /// No local pose (connecting, hidden, account switch) clears interaction.
    /// Targets are complete for this update, not an incomplete page of data.
    pub fn update(&mut self, local: Option<Point>, targets: &[Target]) -> bool {
        let before = self.selected.clone();
        let Some(local) = local else {
            self.clear();
            return self.selected != before;
        };
        self.dismissed.retain(|key| {
            targets
                .iter()
                .any(|target| &target.key == key && local.within(target.feet, LEAVE_RADIUS))
        });
        let retained = self.selected.as_ref().is_some_and(|key| {
            targets
                .iter()
                .any(|target| &target.key == key && local.within(target.feet, LEAVE_RADIUS))
        });
        if !retained {
            self.selected = targets
                .iter()
                .filter(|target| {
                    !self.dismissed.contains(&target.key) && local.within(target.feet, ENTER_RADIUS)
                })
                .min_by_key(|target| (local.distance_squared(target.feet), &target.key))
                .map(|target| target.key.clone());
        }
        self.selected != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn agent(account: u64, x: i32, y: i32) -> Target {
        Target {
            key: Key::Agent(account),
            feet: Point::new(x, y),
        }
    }
    #[test]
    fn starts_empty_and_an_approach_only_selects() {
        let mut near = Proximity::default();
        assert_eq!(near.selected(), None);
        assert!(near.update(Some(Point::new(0, 0)), &[agent(17, 20, 20)]));
        assert_eq!(near.selected(), Some(&Key::Agent(17)));
        assert!(!near.update(Some(Point::new(0, 0)), &[agent(17, 20, 20)]));
    }
    #[test]
    fn enter_is_inclusive_and_euclidean_not_a_square() {
        let mut near = Proximity::default();
        let target = [agent(17, 0, 0)];
        near.update(Some(Point::new(112, 1)), &target);
        assert_eq!(near.selected(), None);
        near.update(Some(Point::new(112, 0)), &target);
        assert_eq!(near.selected(), Some(&Key::Agent(17)));
    }
    #[test]
    fn leave_radius_prevents_boundary_flicker() {
        let mut near = Proximity::default();
        let target = [agent(17, 0, 0)];
        near.update(Some(Point::new(110, 0)), &target);
        for x in [113, 111, 120, 144] {
            assert!(!near.update(Some(Point::new(x, 0)), &target));
        }
        assert!(near.update(Some(Point::new(145, 0)), &target));
        assert_eq!(near.selected(), None);
        near.update(Some(Point::new(143, 0)), &target);
        assert_eq!(near.selected(), None);
    }
    #[test]
    fn nearest_then_stable_identity_breaks_ties_not_roster_order() {
        for targets in [
            vec![agent(21, 40, 0), agent(17, -40, 0)],
            vec![agent(17, -40, 0), agent(21, 40, 0)],
        ] {
            let mut near = Proximity::default();
            near.update(Some(Point::new(0, 0)), &targets);
            assert_eq!(near.selected(), Some(&Key::Agent(17)));
        }
        let mut near = Proximity::default();
        near.update(
            Some(Point::new(30, 0)),
            &[agent(17, -40, 0), agent(21, 40, 0)],
        );
        assert_eq!(near.selected(), Some(&Key::Agent(21)));
    }
    #[test]
    fn nearer_arrival_does_not_steal_an_open_dialog() {
        let mut near = Proximity::default();
        near.update(Some(Point::new(0, 0)), &[agent(17, 100, 0)]);
        near.update(
            Some(Point::new(0, 0)),
            &[agent(17, 100, 0), agent(21, 1, 0)],
        );
        assert_eq!(near.selected(), Some(&Key::Agent(17)));
    }
    #[test]
    fn departed_target_immediately_reselects_or_clears() {
        let mut near = Proximity::default();
        near.update(Some(Point::new(0, 0)), &[agent(17, 0, 0)]);
        near.update(Some(Point::new(0, 0)), &[agent(21, 100, 0)]);
        assert_eq!(near.selected(), Some(&Key::Agent(21)));
        near.update(Some(Point::new(0, 0)), &[]);
        assert_eq!(near.selected(), None);
    }
    #[test]
    fn dismiss_stays_dismissed_until_leaving_not_next_render() {
        let mut near = Proximity::default();
        let target = [agent(17, 0, 0)];
        near.update(Some(Point::new(0, 0)), &target);
        near.dismiss();
        for x in [0, 100, 144, 111] {
            near.update(Some(Point::new(x, 0)), &target);
            assert_eq!(near.selected(), None);
        }
        near.update(Some(Point::new(145, 0)), &target);
        near.update(Some(Point::new(112, 0)), &target);
        assert_eq!(near.selected(), Some(&Key::Agent(17)));
    }
    #[test]
    fn a_family_stays_dismissed_until_leaving_every_painted_member() {
        let mut near = Proximity::default();
        let targets = [agent(17, 0, 0), agent(17, 200, 0)];
        near.update(Some(Point::new(0, 0)), &targets);
        near.dismiss();
        for x in [100, 200, 300, 344] {
            near.update(Some(Point::new(x, 0)), &targets);
            assert_eq!(near.selected(), None);
        }
        near.update(Some(Point::new(345, 0)), &targets);
        near.update(Some(Point::new(300, 0)), &targets);
        assert_eq!(near.selected(), Some(&Key::Agent(17)));
    }
    #[test]
    fn dismiss_does_not_suppress_other_targets() {
        let mut near = Proximity::default();
        near.update(Some(Point::new(0, 0)), &[agent(17, 0, 0)]);
        near.dismiss();
        near.update(Some(Point::new(0, 0)), &[agent(17, 0, 0), agent(21, 10, 0)]);
        assert_eq!(near.selected(), Some(&Key::Agent(21)));
    }
    #[test]
    fn missing_local_pose_clears_state_instead_of_using_spawn_or_peer() {
        let mut near = Proximity::default();
        let targets = [agent(17, 0, 0)];
        near.update(Some(Point::new(0, 0)), &targets);
        assert!(near.update(None, &targets));
        assert_eq!(near.selected(), None);
        assert!(!near.update(None, &targets));
    }
    #[test]
    fn full_coordinate_range_does_not_wrap_or_panic() {
        let mut near = Proximity::default();
        near.update(
            Some(Point::new(i32::MIN, i32::MIN)),
            &[agent(17, i32::MAX, i32::MAX)],
        );
        assert_eq!(near.selected(), None);
    }
}
