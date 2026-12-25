//! Two validators press Update moments apart, neither yet seeing the other's vote.
use super::*;

fn pressed_at(height: u64) -> Next {
    let mut pack = pack(3, true);
    pack.height = height;
    pack.next(&checked())
}

#[test]
fn two_who_vote_blocks_apart_build_one_motion() {
    let one_motion = all_three(HEIGHT + 4 * NOTICE);
    for height in [HEIGHT - 5, HEIGHT - 1, HEIGHT] {
        assert_eq!(pressed_at(height), one_motion, "pressed at {height}");
    }
}
