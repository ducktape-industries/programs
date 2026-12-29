use super::*;

#[test]
fn a_frame_is_kept_under_the_account_it_acted_as_and_nowhere_else() {
    let (host, _) = told();
    let kept: Vec<Vec<u8>> = host.borrow().state.keys().cloned().collect();
    assert!(!kept.is_empty());
    assert!(
        kept.iter().all(|key| [
            &b"acted/"[..],
            b"u/",
            b"sent-to/",
            b"n/",
            b"d/",
            b"counted-from"
        ]
        .iter()
        .any(|at| key.starts_with(at))),
        "nothing by key, and network-wide only the counts' rename index and the block days are \
         counted from: {kept:?}"
    );
}

#[test]
fn a_frame_no_account_signed_is_kept_nowhere() {
    let host = MockHost::default();
    tell(&host, &record(3, 2, STRANGER, None, "identity"));
    assert!(host.borrow().state.is_empty());
}

#[test]
fn the_retired_signed_and_frames_tags_are_no_query() {
    let (host, _) = told();
    let key = borsh::to_vec(&ADA.to_vec()).unwrap();
    let page = borsh::to_vec(&PageRequest::default()).unwrap();
    let signed = [&[1u8][..], &key, &page].concat();
    let frames = [&[3u8][..], &page].concat();
    for retired in [signed, frames] {
        let refused = ::program::query::<Activity>(&host.query(MockHost::env(PROGRAM)), &retired)
            .unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{refused:?}");
        let undecoded = refused
            .message
            .starts_with(&format!("{PROGRAM}: Query did not decode: "));
        assert!(undecoded, "{refused:?}");
    }
    let tag = |query: &Query| borsh::to_vec(query).unwrap()[0];
    let acted = Query::Acted {
        account: 5,
        page: PageRequest::default(),
    };
    let used = Query::Used {
        page: PageRequest::default(),
    };
    assert_eq!([tag(&acted), tag(&used)], [0, 2]);
}
