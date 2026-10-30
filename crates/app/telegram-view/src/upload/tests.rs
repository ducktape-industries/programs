use super::*;
use crate::rpc::Call;
use std::sync::Arc;
use view::testing::TestAppContext;

fn opened() -> (TestAppContext, Entity<Telegram>) {
    let mut cx = TestAppContext::new();
    let _ = cx.host().stream::<methods::HostSession>();
    let _ = cx.host().stream::<methods::ChainHeads>();
    crate::random::seed([1; 32]);
    let view = cx.open::<Telegram>();
    cx.update(&view, |view, _, _| view.live.session.user = Some(8));
    (cx, view)
}

fn start(cx: &mut TestAppContext, view: &Entity<Telegram>, size: usize) -> i64 {
    let id = cx.update(view, |view, _, cx| {
        view.start_upload(
            Peer::Group(4),
            None,
            OwnedFile {
                picked: methods::Picked {
                    name: "notes.bin".into(),
                    size: size as u64,
                    file: 9,
                },
                host: cx.host(),
            },
            false,
            cx,
        );
        *view.uploads.files.keys().next().unwrap()
    });
    cx.run_until_parked();
    id
}

fn queued(cx: &mut TestAppContext, view: &Entity<Telegram>) -> (u64, Call) {
    cx.update(view, |view, _, _| {
        assert_eq!(view.live.calls.len(), 1);
        let (&tag, call) = view.live.calls.first_key_value().unwrap();
        (tag, call.clone())
    })
}

#[test]
fn uploaded_parts_precede_media_send_and_release_the_picked_file() {
    for size in [PART as usize + 17, BIG_FILE as usize + 1] {
        let (mut cx, view) = opened();
        let bytes = Arc::new((0..size).map(|n| (n % 251) as u8).collect::<Vec<_>>());
        let input = bytes.clone();
        cx.host().handle::<methods::FileRead>(move |read| {
            Ok(input[read.offset as usize..(read.offset + read.len) as usize].to_vec())
        });
        let id = start(&mut cx, &view, size);
        let count = (size as u64).div_ceil(PART) as i32;
        let mut assembled = Vec::new();
        for part in 0..count {
            assert_eq!(
                cx.host().requests::<methods::FileRead>().len(),
                part as usize + 1
            );
            let (tag, call) = queued(&mut cx, &view);
            let Rpc::UploadPart(file, saved_part) = call.kind else {
                panic!("a file part is saved before the next one is read");
            };
            assert_eq!((file, saved_part), (id, part));
            let chunk = if size as u64 > BIG_FILE {
                let request = request::<tl::functions::upload::SaveBigFilePart>(&call.body);
                assert_eq!(
                    (request.file_id, request.file_part, request.file_total_parts),
                    (id, part, count)
                );
                request.bytes
            } else {
                let request = request::<tl::functions::upload::SaveFilePart>(&call.body);
                assert_eq!((request.file_id, request.file_part), (id, part));
                request.bytes
            };
            assert_eq!(
                chunk.len(),
                (size - part as usize * PART as usize).min(PART as usize)
            );
            assembled.extend(chunk);
            cx.update(&view, |view, _, cx| view.rpc(tag, Ok(true.to_bytes()), cx));
            cx.run_until_parked();
        }
        assert_eq!(assembled, *bytes);
        let (tag, call) = queued(&mut cx, &view);
        assert!(matches!(call.kind, Rpc::SendMedia(Peer::Group(4), Some(file)) if file == id));
        let request = request::<tl::functions::messages::SendMedia>(&call.body);
        assert_eq!(request.message, "");
        let tl::enums::InputMedia::UploadedDocument(media) = request.media else {
            panic!("an uploaded file is sent as an uploaded document");
        };
        assert!(media.force_file);
        assert_eq!(media.mime_type, "application/octet-stream");
        assert_eq!(
            media.attributes,
            vec![
                tl::types::DocumentAttributeFilename {
                    file_name: "notes.bin".into()
                }
                .into()
            ]
        );
        let expected: tl::enums::InputFile = if size as u64 > BIG_FILE {
            tl::types::InputFileBig {
                id,
                parts: count,
                name: "notes.bin".into(),
            }
            .into()
        } else {
            let md5_checksum = format!("{:x}", Md5::digest(&*bytes));
            tl::types::InputFile {
                id,
                parts: count,
                name: "notes.bin".into(),
                md5_checksum,
            }
            .into()
        };
        assert_eq!(media.file, expected);
        assert!(cx.host().requests::<methods::FileRelease>().is_empty());
        cx.update(&view, |view, _, cx| view.rpc(tag, Ok(sent(21)), cx));
        cx.run_until_parked();
        cx.update(&view, |view, _, _| assert!(view.uploads.files.is_empty()));
        assert_eq!(cx.host().requests::<methods::FileRelease>(), vec![vec![9]]);
        assert!(cx.host().requests::<methods::SocketConnect>().is_empty());
    }
}

fn request<T: tl::Deserializable + tl::Identifiable>(body: &[u8]) -> T {
    assert_eq!(body[..4], T::CONSTRUCTOR_ID.to_le_bytes());
    crate::auth::decode(&body[4..]).unwrap()
}

fn sent(id: i32) -> Vec<u8> {
    tl::enums::Updates::from(tl::types::UpdateShortSentMessage {
        out: true,
        id,
        pts: id,
        pts_count: 1,
        date: 1,
        media: None,
        entities: None,
        ttl_period: None,
    })
    .to_bytes()
}

#[test]
fn cancelling_a_pending_read_releases_the_file_without_queueing_a_send() {
    let (mut cx, view) = opened();
    cx.host().never::<methods::FileRead>();
    let id = start(&mut cx, &view, 3);
    cx.update(&view, |view, _, cx| view.cancel_upload(id, cx));
    cx.run_until_parked();
    cx.update(&view, |view, _, _| {
        assert!(view.uploads.files.is_empty());
        assert!(view.live.calls.is_empty());
    });
    assert_eq!(cx.host().requests::<methods::FileRelease>(), vec![vec![9]]);
}

#[test]
fn a_failed_read_or_rejected_part_ends_the_upload_before_sending() {
    let (mut cx, view) = opened();
    cx.host()
        .refuse::<methods::FileRead>("unavailable", "The file is gone");
    start(&mut cx, &view, 3);
    cx.update(&view, |view, _, _| {
        assert!(
            view.uploads.files.is_empty() && view.live.calls.is_empty() && view.failed.is_some()
        );
    });
    assert_eq!(cx.host().requests::<methods::FileRelease>(), vec![vec![9]]);

    let (mut cx, view) = opened();
    cx.host()
        .handle::<methods::FileRead>(|read| Ok(vec![7; read.len as usize]));
    start(&mut cx, &view, 3);
    let (tag, _) = queued(&mut cx, &view);
    cx.update(&view, |view, _, cx| view.rpc(tag, Ok(false.to_bytes()), cx));
    cx.run_until_parked();
    cx.update(&view, |view, _, _| {
        assert!(view.uploads.files.is_empty() && view.live.calls.is_empty());
    });
    assert_eq!(cx.host().requests::<methods::FileRelease>(), vec![vec![9]]);
}

#[test]
fn signing_out_mid_upload_releases_the_file_and_sends_nothing_for_the_next_account() {
    let (mut cx, view) = opened();
    cx.host().never::<methods::FileRead>();
    start(&mut cx, &view, 3);
    cx.update(&view, |view, _, cx| view.forget(None, cx));
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<methods::FileRelease>(), vec![vec![9]]);
    cx.host()
        .handle::<methods::FileRead>(|read| Ok(vec![7; read.len as usize]));
    cx.host().answer_held::<methods::FileRead>();
    cx.run_until_parked();
    cx.update(&view, |view, _, _| {
        assert!(view.uploads.files.is_empty());
        assert!(view.live.calls.is_empty());
    });
}
