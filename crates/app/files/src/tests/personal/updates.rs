use super::*;
use crate::state::{COUNT, HEAD};

const OTHER: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

fn publish(devices: &Devices, sequence: u64, mode: WriteMode, names: &[&str]) -> Op {
    let changes = names
        .iter()
        .map(|name| Change::Put {
            path: format!("{PATH}/{name}"),
            exec: false,
            meta: BTreeMap::from([
                (crate::sealed::EPOCH.to_owned(), "0".to_owned()),
                (crate::sealed::WRAP.to_owned(), "00".to_owned()),
            ]),
            content: chunks(&devices.host, &[sequence as u8]),
        })
        .collect();
    Op::PublishPersonal {
        path: PATH.into(),
        epoch: 0,
        sequence,
        mode,
        changes,
    }
}

fn page(devices: &Devices, since: u64, after: Option<Vec<u8>>) -> PageResponse<PersonalUpdate> {
    let ctx = devices.host.query(ada().signed(LAPTOP.to_vec(), Some(1)));
    let query = Query::PersonalUpdates {
        path: PATH.into(),
        since,
        page: PageRequest::resume(after, 1),
    };
    let Reply::PersonalUpdates(page) = Files::query(&ctx, query).unwrap() else {
        panic!()
    };
    page
}

fn put_bytes(devices: &Devices, sequence: u64, name: &str, bytes: &[u8]) {
    let mut write = publish(devices, sequence, WriteMode::Edit, &[name]);
    if let Op::PublishPersonal { changes, .. } = &mut write
        && let Some(Change::Put { content, .. }) = changes.first_mut()
    {
        *content = chunks(&devices.host, bytes);
    }
    devices.run(LAPTOP, write).unwrap();
}

fn contents(
    devices: &Devices,
    after: Option<Vec<u8>>,
    limit: u64,
) -> (Vec<PersonalContent>, Option<Vec<u8>>) {
    let ctx = devices.host.query(ada().signed(LAPTOP.to_vec(), Some(1)));
    let query = Query::PersonalContents {
        path: PATH.into(),
        since: 0,
        page: PageRequest::resume(after, limit),
    };
    let Reply::PersonalContents(page) = Files::query(&ctx, query).unwrap() else {
        panic!()
    };
    let rows = page.items.iter().map(|row| row.read().unwrap());
    (rows.collect(), page.next)
}

#[test]
fn contents_carry_what_each_file_holds_and_a_page_ends_before_it_passes_one_chunk() {
    let devices = Devices::new();
    let long = vec![7; CHUNK_SIZE as usize + 1];
    put_bytes(&devices, 1, OTHER, b"short");
    put_bytes(&devices, 2, ID, &long);
    let (first, next) = contents(&devices, None, 10);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].path, format!("{PATH}/{OTHER}"));
    assert_eq!(first[0].bytes, b"short");
    assert_eq!(first[0].entry, page(&devices, 0, None).items[0].entry);
    let (rest, end) = contents(&devices, next, 10);
    assert_eq!(rest.len(), 1);
    assert_eq!(rest[0].path, format!("{PATH}/{ID}"));
    assert!(rest[0].bytes == long[..CHUNK_SIZE as usize]);
    assert_eq!(end, None);

    put_bytes(&devices, 3, ID, b"now short");
    let (both, end) = contents(&devices, None, 2);
    let bytes: Vec<_> = both.iter().map(|row| row.bytes.as_slice()).collect();
    assert_eq!(bytes, [&b"short"[..], b"now short"]);
    assert_eq!(end, None);
    let (one, next) = contents(&devices, None, 1);
    assert_eq!((one.len(), next.is_some()), (1, true));
}

#[test]
fn a_deleted_file_holds_nothing_and_a_folder_answers_its_own_account_alone() {
    let devices = Devices::new();
    put_bytes(&devices, 1, ID, b"short");
    let path = format!("{PATH}/{ID}");
    let remove = Op::SealedCommit {
        folder: PATH.into(),
        epoch: 0,
        base: head(&devices.host),
        message: String::new(),
        changes: vec![Change::Remove { path: path.clone() }],
    };
    devices.run(LAPTOP, remove).unwrap();
    let (rows, _) = contents(&devices, None, 10);
    let row = rows.first().unwrap();
    assert_eq!(row.path, path);
    assert_eq!((&row.entry, row.bytes.as_slice()), (&None, &b""[..]));
    let (path, since, page) = (PATH.to_owned(), 0, PageRequest::default());
    let query = Query::PersonalContents { path, since, page };
    let refused = ask(&devices.host, query).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}

#[test]
fn the_updates_of_a_folder_are_read_from_no_row_that_every_commit_moves() {
    let devices = Devices::new();
    put_bytes(&devices, 1, ID, b"mine");
    let before = page(&devices, 0, None);
    let rows = [HEAD.table().name, COUNT.table().name];
    for row in rows {
        let row = row.as_bytes().to_vec();
        let unread = (devices.host.borrow_mut().state).insert(row, vec![u8::MAX]);
        assert!(unread.is_some());
    }
    assert_eq!(page(&devices, 0, None), before);
}

#[test]
fn a_page_boundary_does_not_skip_the_rest_of_a_snapshot() {
    let devices = Devices::new();
    devices
        .run(
            LAPTOP,
            publish(&devices, 1, WriteMode::Initial, &[ID, OTHER]),
        )
        .unwrap();
    let first = page(&devices, 0, None);
    let stamp = first.items[0].seq;
    let rest = page(&devices, 0, Some(first.next.unwrap()));
    assert!(rest.next.is_none());
    assert_ne!(first.items[0].path, rest.items[0].path);
    assert_eq!(rest.items[0].seq, stamp);
    assert!(page(&devices, stamp, None).items.is_empty());
    assert!(
        devices
            .run(LAPTOP, publish(&devices, 3, WriteMode::Edit, &[ID]))
            .is_err()
    );
    let write = publish(&devices, 2, WriteMode::Edit, &[ID]);
    devices.run(LAPTOP, write.clone()).unwrap();
    let now = page(&devices, stamp, None);
    assert!(now.next.is_none());
    assert_eq!(now.items[0].path, format!("{PATH}/{ID}"));
    assert!(now.items[0].entry.is_some());
    devices.run(LAPTOP, write).unwrap();
    assert!(page(&devices, now.items[0].seq, None).items.is_empty());
    let first = page(&devices, 0, None);
    assert_eq!(first.items[0].path, format!("{PATH}/{OTHER}"));
}

#[test]
fn deletion_beats_first_import_from_a_late_device_but_not_a_new_edit() {
    let devices = Devices::new();
    devices
        .run(LAPTOP, publish(&devices, 1, WriteMode::Edit, &[ID]))
        .unwrap();
    let first = page(&devices, 0, None);
    let path = format!("{PATH}/{ID}");
    let remove = Op::SealedCommit {
        folder: PATH.into(),
        epoch: 0,
        base: head(&devices.host),
        message: String::new(),
        changes: vec![Change::Remove { path: path.clone() }],
    };
    devices.run(LAPTOP, remove).unwrap();
    let grant = devices.request(Kem::MlKem768);
    devices.run(LAPTOP, grant).unwrap();
    devices
        .run(
            PHONE,
            publish(&devices, 1, WriteMode::Initial, &[ID, OTHER]),
        )
        .unwrap();
    let deleted = page(&devices, first.items[0].seq, None);
    assert!(deleted.items[0].entry.is_none());
    assert_eq!(deleted.items[0].path, path);
    let added = page(&devices, first.items[0].seq, deleted.next);
    assert_eq!(added.items[0].path, format!("{PATH}/{OTHER}"));
    devices
        .run(PHONE, publish(&devices, 2, WriteMode::Edit, &[ID]))
        .unwrap();
    let replacement = page(&devices, added.items[0].seq, None);
    assert_eq!(replacement.items[0].path, path);
    assert!(replacement.items[0].entry.is_some());
    let applied = Query::PersonalApplied {
        path: PATH.into(),
        device: delivery::Admission {
            signer: PHONE.into(),
            generation: 1,
        },
    };
    assert_eq!(
        ask(&devices.host, applied).unwrap(),
        Reply::PersonalApplied(2)
    );
}
