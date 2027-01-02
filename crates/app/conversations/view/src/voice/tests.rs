//! A voice's shape: what is kept of its loudness, and what a file's meta gives back.
use super::*;

fn heard(told: &[(u64, u8)]) -> Vec<Bar> {
    let bar = |&(until_ms, level): &(u64, u8)| Bar { until_ms, level };
    told.iter().map(bar).collect()
}

#[test]
fn a_voice_reads_back_from_its_files_meta_as_it_was_kept() {
    let voice = Voice::said(&heard(&[(100, 0), (200, 90), (300, 255)]), 300);
    assert_eq!(voice.levels, [0, 90, 255]);
    let meta = BTreeMap::from(voice.meta());
    assert_eq!(Voice::in_meta(&meta), Some(voice));
}

#[test]
fn a_file_that_does_not_say_its_whole_shape_is_no_voice() {
    let whole = BTreeMap::from(Voice::said(&heard(&[(100, 7)]), 100).meta());
    assert_eq!(Voice::in_meta(&BTreeMap::new()), None);
    for (key, unread) in [
        (SOUND_MS, "0"),
        (SOUND_MS, "long"),
        (SOUND_LEVELS, ""),
        (SOUND_LEVELS, "loud"),
    ] {
        let mut meta = whole.clone();
        meta.insert(key.to_owned(), unread.to_owned());
        assert_eq!(Voice::in_meta(&meta), None, "{key}: {unread:?}");
        meta.remove(key);
        assert_eq!(Voice::in_meta(&meta), None, "without {key}");
    }
}

#[test]
fn a_level_told_late_stands_for_all_it_was_told_of() {
    let voice = Voice::said(&heard(&[(100, 10), (400, 200), (500, 20)]), 500);
    assert_eq!(voice.levels, [10, 200, 20]);
    let voice = Voice::said(&heard(&[(100, 10), (200, 20), (800, 200), (900, 30)]), 900);
    assert_eq!(voice.levels, [20, 200, 200, 200]);
}

#[test]
fn a_voice_a_little_longer_than_its_levels_keeps_each_in_its_place() {
    let voice = Voice::said(&heard(&[(100, 1), (200, 200), (300, 3)]), 350);
    assert_eq!(voice.levels, [1, 200, 3]);
}

#[test]
fn a_long_voice_keeps_the_loudest_of_what_each_bar_stands_for() {
    let many = 10 * LEVELS_KEPT as u64;
    let level = |at| if at == 15 { 200 } else { 1 };
    let told: Vec<_> = (0..many).map(|at| (100 * (at + 1), level(at))).collect();
    let voice = Voice::said(&heard(&told), 100 * many);
    assert_eq!(voice.levels.len(), LEVELS_KEPT);
    assert_eq!(voice.levels[..3], [1, 200, 1]);
}

#[test]
fn a_short_voice_fills_every_bar_of_its_card() {
    let voice = Voice::said(&heard(&[(100, 10), (200, 20)]), 200);
    assert_eq!(voice.bars(4), [10, 10, 20, 20]);
    assert_eq!(Voice::said(&[], 1).bars(3), [0, 0, 0]);
}
