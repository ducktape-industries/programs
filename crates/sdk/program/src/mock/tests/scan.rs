use super::*;

#[test]
fn a_scan_takes_an_entry_before_its_limit_is_checked_as_the_kernel_does() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("m"));
    ctx.set(b"row/a".to_vec(), b"1".to_vec());
    ctx.set(b"row/b".to_vec(), b"2".to_vec());
    let keys = |limit: u64| -> Vec<Vec<u8>> {
        let entries = ctx.scan(Range::prefix(b"row/").limit(limit));
        entries.into_iter().map(|entry| entry.key).collect()
    };
    assert_eq!(keys(0), [b"row/a".to_vec()]);
    assert_eq!(keys(1), [b"row/a".to_vec()]);
    assert_eq!(keys(2), [b"row/a".to_vec(), b"row/b".to_vec()]);
}
