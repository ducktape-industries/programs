//! Files write-key filter pinned to programs ab5af26eb15cf01520c1aaffbb93040db2886ee6.
//! Internal-layout dependency: files/state.rs CHANGED/TOUCHED, commit.rs record,
//! store/key.rs String encoding. Unknown/malformed keys fail open to a Stat pass.
//! Identity deliberately stays conservative: no public Written account mapping.
use view::methods::Change;

#[cfg(test)]
fn string_key(prefix: &[u8], path: &str) -> Vec<u8> {
    let mut key = prefix.to_vec();
    for b in path.bytes() {
        key.push(b);
        if b == 0 {
            key.push(255);
        }
    }
    key.extend([0, 0]);
    key
}
fn path(key: &[u8], prefix: &[u8]) -> Option<String> {
    let mut bytes = key.strip_prefix(prefix)?.iter().copied();
    let mut out = Vec::new();
    while let Some(b) = bytes.next() {
        if b != 0 {
            out.push(b);
            continue;
        }
        match bytes.next()? {
            255 => out.push(0),
            0 => {
                return if bytes.next().is_none() {
                    String::from_utf8(out).ok()
                } else {
                    None
                };
            }
            _ => return None,
        }
    }
    None
}
fn ancestor(parent: &str, leaf: &str) -> bool {
    parent == "/"
        || parent == leaf
        || leaf
            .strip_prefix(parent)
            .is_some_and(|rest| rest.starts_with('/'))
}
/// Guard mutation changes trust even when immutable manifest bytes did not.
/// A feed reset may have missed such a mutation, so it rechecks ownership too.
pub fn files_revalidate(change: Option<&Change>, manifest: &str) -> bool {
    let Some(change) = change else {
        return true;
    };
    change.keys.iter().any(|key| {
        key.starts_with(b"guarded/")
            && path(key, b"guarded/").is_none_or(|p| ancestor(&p, manifest))
    })
}
pub fn files_affects(change: Option<&Change>, manifest: &str) -> bool {
    let Some(change) = change else {
        return true;
    };
    let mut has_paths = false;
    let mut head = false;
    for key in &change.keys {
        if key == b"head" {
            head = true;
            continue;
        }
        if key.starts_with(b"touched/") || key.starts_with(b"guarded/") {
            let prefix = if key.starts_with(b"touched/") {
                b"touched/".as_slice()
            } else {
                b"guarded/".as_slice()
            };
            let Some(p) = path(key, prefix) else {
                return true;
            };
            has_paths = true;
            if ancestor(&p, manifest) {
                return true;
            }
        } else if key.starts_with(b"changed/") {
            let Some(p) = path(key, b"changed/") else {
                return true;
            };
            has_paths = true;
            // CHANGED includes every parent; matching a parent here would turn
            // every /home edit into a roster scan. TOUCHED covers replaced dirs.
            if p == manifest {
                return true;
            }
        } else if !(key == b"count"
            || key == b"recorded_from"
            || [
                b"history/".as_slice(),
                b"snapshot/",
                b"diff/",
                b"pin/",
                b"watchers/",
            ]
            .iter()
            .any(|p| key.starts_with(p)))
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
    fn change(paths: &[(&[u8], &str)]) -> Change {
        Change {
            height: 1,
            keys: std::iter::once(b"head".to_vec())
                .chain(paths.iter().map(|(prefix, p)| string_key(prefix, p)))
                .collect(),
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
            assert!(files_affects(Some(&change(&[(b"touched/", p)])), manifest));
        }
        for p in [
            "/home/a/log",
            "/home/b/town/resident.json",
            "/shared/log",
            "/home/ab",
        ] {
            assert!(!files_affects(
                Some(&change(&[(b"touched/", p), (b"changed/", "/home")])),
                manifest
            ));
        }
        assert!(files_affects(
            Some(&change(&[(b"changed/", manifest)])),
            manifest
        ));
        assert!(files_affects(
            Some(&change(&[(b"guarded/", "/home/a/town")])),
            manifest
        ));
        assert!(!files_affects(
            Some(&change(&[
                (b"touched/", "/home/a/town/appearance.json"),
                (b"changed/", "/home/a/town")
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
        assert!(files_revalidate(
            Some(&change(&[(b"guarded/", "/home/a")])),
            m
        ));
        assert!(!files_revalidate(Some(&change(&[(b"touched/", m)])), m));
        assert!(!files_revalidate(
            Some(&change(&[(b"guarded/", "/home/b")])),
            m
        ));
    }
    #[test]
    fn public_guard_key_matches_pinned_string_encoder() {
        for p in ["/home/a/town", "/home/雪/town", "/home/a\0b"] {
            assert_eq!(string_key(b"guarded/", p), files::guard_key(p));
        }
    }
    #[test]
    fn pinned_source_tables_and_record_semantics_still_match() {
        let state = include_str!("../../files/src/state.rs");
        assert!(state.contains("CHANGED: Map<String, u64> = Map::new(\"changed/\")"));
        assert!(state.contains("TOUCHED: Map<String, u64> = Map::new(\"touched/\")"));
        let commit = include_str!("../../files/src/commit.rs");
        assert!(commit.contains("TOUCHED.put(ctx, &join(segments), &seq)"));
        assert!(
            commit
                .contains("changed.extend((1..=segments.len()).map(|len| join(&segments[..len])))")
        );
        assert!(commit.contains("CHANGED.put(ctx, &path, &seq)"));
    }
}
