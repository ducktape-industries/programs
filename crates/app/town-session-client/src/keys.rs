//! Physical key intent only, extracted from Town's held-input controller.
//! No floating-point movement, local coordinates, time or transport authority.
use town_contract::{Facing, Intent, Vector};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Down,
    Left,
    Right,
    Up,
    S,
    A,
    D,
    W,
}
impl Key {
    fn parse(key: &str) -> Option<Self> {
        match key {
            "down" => Some(Self::Down),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "up" => Some(Self::Up),
            "s" | "S" => Some(Self::S),
            "a" | "A" => Some(Self::A),
            "d" | "D" => Some(Self::D),
            "w" | "W" => Some(Self::W),
            _ => None,
        }
    }
    fn facing(self) -> Facing {
        match self {
            Self::Down | Self::S => Facing::Down,
            Self::Left | Self::A => Facing::Left,
            Self::Right | Self::D => Facing::Right,
            Self::Up | Self::W => Facing::Up,
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    held: Vec<Key>,
}
impl Keys {
    pub fn intent(&self) -> Intent {
        let has = |face| i8::from(self.held.iter().any(|k| k.facing() == face));
        let vector = Vector {
            x: has(Facing::Right) - has(Facing::Left),
            y: has(Facing::Down) - has(Facing::Up),
        };
        let facing = self
            .held
            .iter()
            .rev()
            .map(|k| k.facing())
            .find(|&face| vector.contributes(face));
        Intent { vector, facing }
    }
    /// Returns Some only if the full vector/facing intent changes. Alias keys
    /// still occupy independent physical slots so releasing one cannot stick.
    pub fn press(&mut self, key: &str, repeated: bool) -> Option<Intent> {
        if repeated {
            return None;
        }
        let key = Key::parse(key)?;
        if self.held.contains(&key) {
            return None;
        }
        let before = self.intent();
        self.held.push(key);
        let after = self.intent();
        (before != after).then_some(after)
    }
    pub fn release(&mut self, key: &str) -> Option<Intent> {
        let key = Key::parse(key)?;
        let before = self.intent();
        self.held.retain(|k| *k != key);
        let after = self.intent();
        (before != after).then_some(after)
    }
    pub fn clear(&mut self) -> Option<Intent> {
        let before = self.intent();
        self.held.clear();
        (before != Intent::STOP).then_some(Intent::STOP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeat_and_duplicate_press_do_not_change_facing() {
        let mut k = Keys::default();
        k.press("right", false);
        k.press("up", false);
        assert_eq!(k.intent().facing, Some(Facing::Up));
        assert_eq!(k.press("right", true), None);
        assert_eq!(k.press("right", false), None);
        assert_eq!(k.intent().facing, Some(Facing::Up));
    }
    #[test]
    fn alias_press_and_release_are_not_extra_movement() {
        let mut k = Keys::default();
        assert!(k.press("right", false).is_some());
        assert_eq!(k.press("D", false), None);
        assert_eq!(k.release("right"), None);
        assert_eq!(k.intent().vector, Vector { x: 1, y: 0 });
        assert_eq!(k.release("d"), Some(Intent::STOP));
    }
    #[test]
    fn alias_can_change_diagonal_facing_without_vector_change() {
        let mut k = Keys::default();
        k.press("right", false);
        k.press("up", false);
        assert_eq!(
            k.press("d", false),
            Some(Intent {
                vector: Vector { x: 1, y: -1 },
                facing: Some(Facing::Right)
            })
        );
        assert_eq!(
            k.release("d"),
            Some(Intent {
                vector: Vector { x: 1, y: -1 },
                facing: Some(Facing::Up)
            })
        );
    }
    #[test]
    fn opposite_cancellation_is_per_axis_and_last_contributing_face() {
        let mut k = Keys::default();
        k.press("right", false);
        k.press("up", false);
        k.press("left", false);
        assert_eq!(
            k.intent(),
            Intent {
                vector: Vector { x: 0, y: -1 },
                facing: Some(Facing::Up)
            }
        );
        assert_eq!(k.press("down", false), Some(Intent::STOP));
        assert_eq!(
            k.release("left"),
            Some(Intent {
                vector: Vector { x: 1, y: 0 },
                facing: Some(Facing::Right)
            })
        );
    }
    #[test]
    fn blur_clears_even_opposed_keys_and_late_repeat_cannot_resurrect() {
        let mut k = Keys::default();
        k.press("left", false);
        k.press("right", false);
        assert_eq!(k.clear(), None);
        assert_eq!(k.release("left"), None);
        assert_eq!(k.press("right", true), None);
        assert_eq!(k.intent(), Intent::STOP);
        assert!(k.press("right", false).is_some());
    }
    #[test]
    fn all_key_subsets_always_produce_valid_intent_without_axis_weighting() {
        let keys = ["down", "left", "right", "up", "s", "a", "d", "w"];
        for mask in 0..256 {
            let mut k = Keys::default();
            for (i, key) in keys.iter().enumerate() {
                if mask & (1 << i) != 0 {
                    k.press(key, false);
                }
            }
            k.intent().validate().unwrap();
            assert_eq!(
                k.intent().vector.x,
                i8::from(mask & ((1 << 2) | (1 << 6)) != 0)
                    - i8::from(mask & ((1 << 1) | (1 << 5)) != 0)
            );
            assert_eq!(
                k.intent().vector.y,
                i8::from(mask & ((1 << 0) | (1 << 4)) != 0)
                    - i8::from(mask & ((1 << 3) | (1 << 7)) != 0)
            );
        }
    }
    #[test]
    fn unknown_keys_and_releases_are_noops() {
        let mut k = Keys::default();
        assert_eq!(k.press("x", false), None);
        assert_eq!(k.release("right"), None);
        assert_eq!(k, Keys::default());
    }
}
