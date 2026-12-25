use super::*;

#[test]
fn attachment_maps_refusals_and_shares_line_replacement_with_put() {
    let host = MockHost::default();
    let uploader = host.exec(MockHost::env("upload"));
    let files = host.exec(MockHost::env("files"));
    let id = uploader
        .blob_put(HashKind::Sha256, "chunk", b"x".to_vec())
        .unwrap();
    files.blob_hold_on(id, b"path".to_vec()).unwrap();
    files.blob_hold_on(id, b"path".to_vec()).unwrap();
    uploader.blob_release(id);
    assert!(host.borrow().blobs.contains_key(&id));
    let absent = BlobId::Sha256([0; 32]);
    let refused = files.blob_hold_on(absent, b"path".to_vec()).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
    assert_eq!(
        refused.message,
        format!(
            "blob {} is not held on this network: put it with blobs and wait until a quorum of validators holds it, then send this again",
            "00".repeat(32)
        )
    );
    assert_eq!(host.borrow().lines.len(), 1);
    assert_eq!(host.borrow().lines.values().next(), Some(&id));
    assert!(
        matches!(host.serve(&MockHost::env("files"), false, HostOp::BlobHold { id, line: b"query".to_vec() }), HostReply::Refused(refusal) if refusal.reason == code::UNSUPPORTED)
    );
    let other = files
        .blob_put_on(HashKind::Sha256, "chunk", b"y".to_vec(), b"path".to_vec())
        .unwrap();
    assert!(!host.borrow().blobs.contains_key(&id));
    files.blob_release_lines(b"path".to_vec());
    assert!(!host.borrow().blobs.contains_key(&other));
}
