//! Whether a files commit touches a town manifest, read from the keys its block writes through
//! files' own tables. Unknown or malformed keys fail open to a Stat pass.
//! Identity deliberately stays conservative: no public Written account mapping.
use files::tables::{
    CHANGED, COUNT, DIFFS, GUARDED, HEAD, HISTORY, PINS, RECORDED_FROM, SNAPSHOTS, TOUCHED,
    WATCHERS,
};
use view::methods::Change;

fn ancestor(parent: &str, leaf: &str) -> bool {
    parent == "/"
        || parent == leaf
        || leaf
            .strip_prefix(parent)
            .is_some_and(|rest| rest.starts_with('/'))
}
// Guard mutation changes trust even when immutable manifest bytes did not.
// A feed reset may have missed such a mutation, so it rechecks ownership too.
pub fn files_revalidate(change: Option<&Change>, manifest: &str) -> bool {
    let Some(change) = change else {
        return true;
    };
    change.keys.iter().any(|key| {
        GUARDED.owns(key)
            && GUARDED
                .key_of(key)
                .ok()
                .is_none_or(|p| ancestor(&p, manifest))
    })
}
pub fn files_affects(change: Option<&Change>, manifest: &str) -> bool {
    let Some(change) = change else {
        return true;
    };
    let mut has_paths = false;
    let mut head = false;
    for key in &change.keys {
        if HEAD.owns(key) {
            head = true;
        } else if TOUCHED.owns(key) || GUARDED.owns(key) {
            let path = if TOUCHED.owns(key) {
                TOUCHED.key_of(key)
            } else {
                GUARDED.key_of(key)
            };
            let Ok(p) = path else {
                return true;
            };
            has_paths = true;
            if ancestor(&p, manifest) {
                return true;
            }
        } else if CHANGED.owns(key) {
            let Ok(p) = CHANGED.key_of(key) else {
                return true;
            };
            has_paths = true;
            // CHANGED includes every parent; matching a parent here would turn
            // every /home edit into a roster scan. TOUCHED covers replaced dirs.
            if p == manifest {
                return true;
            }
        } else if !(COUNT.owns(key)
            || RECORDED_FROM.owns(key)
            || HISTORY.owns(key)
            || SNAPSHOTS.owns(key)
            || DIFFS.owns(key)
            || PINS.owns(key)
            || WATCHERS.owns(key))
        {
            return true;
        }
    }
    // Backward compatibility/reset-like commit without path indexes.
    head && !has_paths
}
#[cfg(test)]
mod tests {
    use super::*;
    fn touched(p: &str) -> Vec<u8> {
        TOUCHED.key(&p.to_owned())
    }
    fn changed(p: &str) -> Vec<u8> {
        CHANGED.key(&p.to_owned())
    }
    fn guarded(p: &str) -> Vec<u8> {
        GUARDED.key(&p.to_owned())
    }
    fn change(keys: Vec<Vec<u8>>) -> Change {
        Change {
            height: 1,
            keys: std::iter::once(HEAD.key()).chain(keys).collect(),
        }
    }
    #[test]
    fn exact_leaf_and_touched_ancestors_not_unrelated_files_or_common_parents() {
        let manifest = "/home/a/town/resident.json";
        for p in [
            "/home/a/town/resident.json",
            "/home/a/town",
            "/home/a",
            "/home",
            "/",
        ] {
            assert!(files_affects(Some(&change(vec![touched(p)])), manifest));
        }
        for p in [
            "/home/a/log",
            "/home/b/town/resident.json",
            "/shared/log",
            "/home/ab",
        ] {
            assert!(!files_affects(
                Some(&change(vec![touched(p), changed("/home")])),
                manifest
            ));
        }
        assert!(files_affects(
            Some(&change(vec![changed(manifest)])),
            manifest
        ));
        assert!(files_affects(
            Some(&change(vec![guarded("/home/a/town")])),
            manifest
        ));
        assert!(!files_affects(
            Some(&change(vec![
                touched("/home/a/town/appearance.json"),
                changed("/home/a/town")
            ])),
            manifest
        ));
    }
    #[test]
    fn malformed_unknown_and_reset_fail_open_but_pin_only_is_ignored() {
        for keys in [
            vec![b"head".to_vec()],
            vec![b"touched/bad".to_vec()],
            vec![b"new-layout".to_vec()],
        ] {
            assert!(files_affects(
                Some(&Change { height: 1, keys }),
                "/home/a/town/resident.json"
            ));
        }
        assert!(files_affects(None, "/home/a/town/resident.json"));
        assert!(!files_affects(
            Some(&Change {
                height: 1,
                keys: vec![b"pin/some".to_vec()]
            }),
            "/home/a/town/resident.json"
        ));
    }
    #[test]
    fn guard_mutation_or_feed_reset_rechecks_trust_but_content_change_only_stats() {
        let m = "/home/a/town/resident.json";
        assert!(files_revalidate(None, m));
        assert!(files_revalidate(Some(&change(vec![guarded("/home/a")])), m));
        assert!(!files_revalidate(Some(&change(vec![touched(m)])), m));
        assert!(!files_revalidate(
            Some(&change(vec![guarded("/home/b")])),
            m
        ));
    }
}
