//! What an agent sees: an image a message carries reaches the model beside its text and in every
//! later request, scaled to a JPEG when larger or heavier, another file is told in the text, a request
//! refused over its images, whole or as it streams, is asked once more with them as words, and
//! `image_view`, whose PDF is what an overflow leaves out when it is the largest. Whatever is shown, a
//! request names it by the blobs that hold it and no block carries its bytes.
use ::image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use base64::Engine;

use super::*;
use crate::as_sent::told;

const SHOT: &str = "/shared/qa/shot.png";
const NOTES: &str = "/shared/qa/notes.txt";

fn encoded_png(image: ::image::DynamicImage) -> Vec<u8> {
    let mut bytes = Vec::new();
    let encoder =
        PngEncoder::new_with_quality(&mut bytes, CompressionType::Best, PngFilter::Adaptive);
    image.write_with_encoder(encoder).unwrap();
    bytes
}

pub(super) fn png(width: u32, height: u32) -> Vec<u8> {
    let plain = ::image::RgbImage::from_pixel(width, height, ::image::Rgb([40, 120, 200]));
    encoded_png(plain.into())
}

fn speckled(width: u32, height: u32) -> Vec<u8> {
    let mut state: u32 = 1;
    let speckled = ::image::RgbaImage::from_fn(width, height, |x, y| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let [red, green, blue, alpha] = state.to_be_bytes();
        let shade = u8::try_from((x + y) % 192).unwrap();
        ::image::Rgba([
            shade + red % 32,
            shade + green % 32,
            shade + blue % 32,
            192 + alpha % 32,
        ])
    });
    encoded_png(speckled.into())
}

pub(super) fn grained_jpeg(width: u32, height: u32, quality: u8) -> Vec<u8> {
    let mut state: u32 = 1;
    let grained = ::image::RgbImage::from_fn(width, height, |x, y| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let [red, green, blue, _] = state.to_be_bytes();
        let shade = u8::try_from((x + y) % 192).unwrap();
        ::image::Rgb([shade + red % 32, shade + green % 32, shade + blue % 32])
    });
    let mut bytes = Vec::new();
    let encoder = ::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality);
    grained.write_with_encoder(encoder).unwrap();
    bytes
}

pub(super) fn chunk_names(bytes: &[u8]) -> Vec<String> {
    let chunks = bytes.chunks(files::CHUNK_SIZE as usize);
    let named = |chunk: &[u8]| {
        let id = ::program::blob_id(::program::HashKind::Sha256, files::CHUNK, chunk).unwrap();
        abi::hex(id.digest())
    };
    chunks.map(named).collect()
}

pub(super) fn put(chain: &MockChain, path: &str, bytes: &[u8]) -> BlobId {
    put_with(chain, path, bytes, Default::default())
}

pub(super) fn put_with(
    chain: &MockChain,
    path: &str,
    bytes: &[u8],
    meta: std::collections::BTreeMap<String, String>,
) -> BlobId {
    let base = match chain.query(files::PROGRAM, &files::Query::Head).unwrap() {
        files::Reply::Head(head) => head.map(|row| row.id),
        other => panic!("{other:?}"),
    };
    let chunks = bytes
        .chunks(files::CHUNK_SIZE as usize)
        .map(|chunk| chain.put_blob(files::CHUNK, chunk.to_vec()).unwrap())
        .collect();
    let size = bytes.len() as u64;
    let put = files::Change::Put {
        path: path.into(),
        exec: false,
        meta,
        content: files::Content::Chunks { size, chunks },
    };
    let commit = files::Op::Commit {
        base,
        message: "attach".into(),
        changes: vec![put],
    };
    abi::decode(&chain.submit(signed(ADA), files::PROGRAM, &commit).unwrap()).unwrap()
}

pub(super) fn attached(
    path: &str,
    at: BlobId,
    content_type: &str,
    size: usize,
) -> ::conversations::Block {
    let BlobId::Sha256(snapshot) = at else {
        panic!("files names a snapshot by sha256");
    };
    ::conversations::Block::Attachment(::conversations::message::Attachment {
        path: path.into(),
        snapshot,
        name: path.rsplit('/').next().unwrap().into(),
        size: size as u64,
        content_type: content_type.into(),
    })
}

pub(super) fn let_go_of_its_root(chain: &MockChain, snapshot: BlobId) {
    let asked = files::Query::History {
        page: Default::default(),
    };
    let rows = match chain.query(files::PROGRAM, &asked).unwrap() {
        files::Reply::History(history) => history.items,
        other => panic!("{other:?}"),
    };
    let root = rows.iter().find(|row| row.id == snapshot).unwrap().root;
    chain.drop_blob(&root);
}

pub(super) fn mentioned(world: &World, files: Vec<::conversations::Block>) -> u64 {
    let mut blocks = ::conversations::parse_message(&format!("<@{}> look at this", world.agent));
    blocks.extend(files);
    let op = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room("general"), None),
        message_id: "m1".into(),
        blocks,
        in_timeline: false,
    };
    world
        .chain
        .submit(signed(ADA), ::conversations::PROGRAM, &op)
        .unwrap();
    let thread = world.threads()[0].id;
    world.chain.at(2, 0);
    learn(&world.chain, Some(WINDOW));
    thread
}

pub(super) fn last_content(chain: &MockChain) -> Vec<Value> {
    let messages = sent_messages(chain);
    let last = messages.last().expect("a message is sent");
    last["content"].as_array().unwrap().clone()
}

fn images(content: &[Value]) -> Vec<&Value> {
    content
        .iter()
        .filter(|block| block["type"] == "image")
        .collect()
}

pub(super) fn texts(content: &[Value]) -> Vec<&str> {
    content
        .iter()
        .filter_map(|block| block["text"].as_str())
        .collect()
}

fn decoded(image: &Value) -> Vec<u8> {
    let data = image["source"]["data"].as_str().unwrap();
    base64::engine::general_purpose::STANDARD
        .decode(data)
        .unwrap()
}

fn refused_over_images() -> Vec<u8> {
    let message = "messages.0.content.2.image.source.base64.data: At least one of the image dimensions exceed max allowed size for many-image requests: 2000 pixels";
    let error = json!({
        "type": "error",
        "error": { "type": "invalid_request_error", "message": message },
    });
    response(400, error)
}

#[test]
fn a_png_a_message_carries_reaches_the_model_beside_its_text_which_tells_of_another_file() {
    let world = world();
    let chain = &world.chain;
    let bytes = png(640, 480);
    let shot = put(chain, SHOT, &bytes);
    let notes = put(chain, NOTES, b"it works");
    let files = vec![
        attached(SHOT, shot, "image/png", bytes.len()),
        attached(NOTES, notes, "text/plain", 8),
    ];
    mentioned(&world, files);
    let content = last_content(chain);
    let [image] = images(&content)[..] else {
        panic!("one image block: {content:?}");
    };
    assert_eq!(image["source"]["type"], "base64");
    assert_eq!(image["source"]["media_type"], "image/png");
    assert_eq!(decoded(image), bytes);
    let words = texts(&content);
    assert_eq!(
        content.len(),
        3,
        "the text, the image's line and the image: {content:?}"
    );
    let notes = abi::hex(notes.digest());
    let told = format!("(files {NOTES} at snapshot {notes}): text/plain, 8 bytes]");
    assert!(words[0].contains(&told), "{words:?}");
    let at = abi::hex(shot.digest());
    assert_eq!(
        words[1],
        format!(
            "shot.png (files {SHOT} at snapshot {at}): image/png, {}, 640×480 px",
            heard_text::amount(bytes.len() as u64)
        )
    );
    assert_eq!(content[2], *image, "the image follows the line naming it");

    chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "Seen." }]);
    model_says(chain, said, "end_turn");
    chain.at(4, 0);
    world.mention("m2", "and now?");
    let messages = sent_messages(chain);
    let first = messages[0]["content"].as_array().unwrap();
    let [again] = images(first)[..] else {
        panic!("the image stays in the conversation: {first:?}");
    };
    assert_eq!(decoded(again), bytes);
}

#[test]
fn an_image_whose_snapshot_a_later_commit_pruned_is_read_at_the_head() {
    let world = world();
    let chain = &world.chain;
    let bytes = png(640, 480);
    let shot = put(chain, SHOT, &bytes);
    let later = png(320, 240);
    put(chain, SHOT, &later);
    let_go_of_its_root(chain, shot);
    mentioned(&world, vec![attached(SHOT, shot, "image/png", bytes.len())]);
    let content = last_content(chain);
    let first = &content;
    let [again] = images(first)[..] else {
        panic!("an image first shown once its snapshot is pruned is read at the head: {first:?}");
    };
    assert_eq!(decoded(again), later);
    let words = texts(first);
    assert!(
        words
            .iter()
            .any(|line| line.ends_with("320×240 px, read at the head as that snapshot is pruned")),
        "{words:?}"
    );
}

#[test]
fn an_image_gone_from_files_once_its_snapshot_is_pruned_is_a_line_saying_so() {
    let world = world();
    let chain = &world.chain;
    let bytes = png(640, 480);
    let shot = put(chain, SHOT, &bytes);
    let head = match chain.query(files::PROGRAM, &files::Query::Head).unwrap() {
        files::Reply::Head(head) => head.map(|row| row.id),
        other => panic!("{other:?}"),
    };
    let commit = files::Op::Commit {
        base: head,
        message: "remove".into(),
        changes: vec![files::Change::Remove { path: SHOT.into() }],
    };
    chain.submit(signed(ADA), files::PROGRAM, &commit).unwrap();
    let_go_of_its_root(chain, shot);
    mentioned(&world, vec![attached(SHOT, shot, "image/png", bytes.len())]);
    let content = last_content(chain);
    let first = &content;
    assert!(images(first).is_empty(), "{first:?}");
    let words = texts(first);
    assert!(
        words.iter().any(|line| line.starts_with("shot.png")
            && line.ends_with(": not shown, it is no longer in files")),
        "{words:?}"
    );

    let seen = json!([{ "type": "text", "text": "Seen." }]);
    chain.at(3, 0);
    model_says(chain, seen, "end_turn");
    said_again(&world, "m2", 4);
    let asked_again = chain
        .reads()
        .into_iter()
        .any(|(_, open)| looks_at_a_picture(&open));
    assert!(!asked_again, "the words are kept, not read again");
    open_request(chain);
}

#[test]
fn an_image_larger_than_the_model_looks_at_or_heavier_than_its_jpeg_is_shown_as_that_jpeg() {
    let world = world();
    let chain = &world.chain;
    let large = speckled(1600, 100);
    let heavy = speckled(400, 200);
    let wide = png(6000, 300);
    let too_wide = png(16_385, 10);
    let fake = b"not a picture".to_vec();
    let mut files = Vec::new();
    for (path, bytes) in [
        ("/shared/qa/large.png", &large),
        ("/shared/qa/heavy.png", &heavy),
        ("/shared/qa/wide.png", &wide),
        ("/shared/qa/too-wide.png", &too_wide),
        ("/shared/qa/fake.png", &fake),
    ] {
        let at = put(chain, path, bytes);
        files.push(attached(path, at, "image/png", bytes.len()));
    }
    mentioned(&world, files);
    let content = last_content(chain);
    let shown = images(&content);
    let sides: Vec<(u32, u32)> = shown
        .iter()
        .map(|image| {
            assert_eq!(image["source"]["media_type"], "image/jpeg", "{image}");
            let jpeg =
                ::image::load_from_memory_with_format(&decoded(image), ::image::ImageFormat::Jpeg)
                    .unwrap();
            (jpeg.width(), jpeg.height())
        })
        .collect();
    assert_eq!(sides, [(1568, 98), (400, 200), (1568, 78)]);
    assert!(
        decoded(shown[1]).len() < heavy.len(),
        "the JPEG is fewer bytes than the file"
    );
    let words = texts(&content);
    let said = |name: &str| {
        let line = words.iter().find(|line| line.starts_with(name));
        line.unwrap_or_else(|| panic!("no line for {name}: {words:?}"))
            .to_string()
    };
    for (name, file, sent) in [
        (
            "large.png",
            ": image/png, ",
            ", 1568×98 px, its transparency shown on white",
        ),
        (
            "heavy.png",
            ", 400×200 px, shown as image/jpeg, ",
            ", 400×200 px, its transparency shown on white",
        ),
        (
            "wide.png",
            ", 6000×300 px, shown as image/jpeg, ",
            ", 1568×78 px",
        ),
    ] {
        let line = said(name);
        assert!(line.contains(file), "{line}");
        assert!(line.ends_with(sent), "{line}");
    }
    assert!(
        said("too-wide.png").ends_with(
            ": not shown, 16385×10 px, too large to show: an image may be at most 16384 px on a side"
        ),
        "{words:?}"
    );
    assert!(
        said("large.png").contains(", 1600×100 px, shown as image/jpeg, "),
        "{words:?}"
    );
    assert!(
        said("fake.png").ends_with(": not shown, it is not a png, jpeg, gif or webp image"),
        "{words:?}"
    );
}

#[test]
fn a_request_refused_over_its_images_is_asked_once_more_with_them_as_words() {
    let world = world();
    let chain = &world.chain;
    let bytes = png(640, 480);
    let shot = put(chain, SHOT, &bytes);
    let thread = mentioned(&world, vec![attached(SHOT, shot, "image/png", bytes.len())]);
    assert_eq!(images(&last_content(chain)).len(), 1);
    let (request, _) = open_request(chain);
    chain.at(3, 0);
    answer(chain, &request, Answer::Output(refused_over_images()));

    let content = last_content(chain);
    assert!(images(&content).is_empty(), "{content:?}");
    let words = texts(&content);
    assert!(
        words[1].contains(
            ": not shown, as the model refused a request with it: the model answered 400, invalid_request_error: messages.0.content.2.image"
        ),
        "{words:?}"
    );
    let told = notices(chain, thread);
    assert!(
        told.iter().any(|notice| notice.ends_with(
            "every image and file so far reaches the model as words from now on, and it is asked again"
        )),
        "{told:?}"
    );

    let (request, _) = open_request(chain);
    chain.at(4, 0);
    answer(chain, &request, Answer::Output(refused_over_images()));
    assert!(
        called(chain).is_empty(),
        "with no image left to hide, the refusal ends the turn"
    );
    let told = notices(chain, thread);
    let last = told.last().unwrap();
    assert!(last.starts_with("the model answered 400"), "{told:?}");
}

#[test]
fn a_picture_is_read_and_scaled_off_the_block_path_before_the_request_that_first_shows_it() {
    let world = world();
    let chain = &world.chain;
    let bytes = speckled(2400, 1200);
    let shot = put(chain, SHOT, &bytes);
    mentioned(&world, vec![attached(SHOT, shot, "image/png", bytes.len())]);
    let looks = || -> Vec<::program::Ticket> {
        chain
            .reads()
            .into_iter()
            .filter(|(_, open)| looks_at_a_picture(open))
            .map(|(id, _)| id)
            .collect()
    };
    let [look] = looks()[..] else {
        panic!("one picture asked of $reads");
    };
    assert!(
        called(chain).is_empty(),
        "the model is not asked before the picture is read"
    );

    said_again(&world, "m2", 3);
    assert_eq!(looks(), [look], "a Look still out holds the turn");
    assert!(called(chain).is_empty(), "nothing asks the model");

    chain.answer_read(look).unwrap();
    for chunk in bytes.chunks(files::CHUNK_SIZE as usize) {
        let id = chain.put_blob(files::CHUNK, chunk.to_vec()).unwrap();
        chain.drop_blob(&id);
    }
    chain.ready_read(look).unwrap();
    let content = last_content(chain);
    let [image] = images(&content)[..] else {
        panic!("the read's image, as files no longer holds the file: {content:?}");
    };
    assert_eq!(image["source"]["media_type"], "image/jpeg");
}

/// A network whose programs a prompt lists already, so that a question waits on its pictures alone: reading
/// the list goes on in another run, which has each picture still unread looked at again.
fn world_listed() -> World {
    let world = world();
    {
        let chain = &world.chain;
        let ctx = chain.host(&harness()).exec(chain.env(harness()));
        let listed = crate::network_list::Listed {
            roster: crate::schema::roster(&ctx).unwrap(),
            text: "What runs here.".to_owned(),
        };
        crate::network_list::LIST.put(&ctx, &listed);
    }
    world
}

fn look_out(chain: &MockChain) -> ::program::Ticket {
    let reads = chain.reads().into_iter();
    let looks: Vec<::program::Ticket> = reads
        .filter(|(_, open)| looks_at_a_picture(open))
        .map(|(id, _)| id)
        .collect();
    let [look] = looks[..] else {
        panic!("one picture asked of $reads: {looks:?}");
    };
    look
}

pub(super) fn named_in_a_request(chain: &MockChain) -> Vec<Value> {
    let (request, _) = open_request(chain);
    let wired = body(chain, &request);
    let blocks = (wired["messages"].as_array().into_iter().flatten())
        .flat_map(|message| message["blocks"].as_array().cloned().unwrap_or_default());
    let shown = blocks.flat_map(|block| match block["content"].as_array() {
        Some(content) => content.clone(),
        None => vec![block],
    });
    shown.filter(|shown| shown["media"].is_string()).collect()
}

#[test]
fn a_picture_is_named_by_its_files_chunks_and_neither_its_read_nor_its_request_carries_its_bytes() {
    let world = world();
    let chain = &world.chain;
    let bytes = grained_jpeg(1200, 900, 80);
    let shot = put(chain, SHOT, &bytes);
    mentioned(
        &world,
        vec![attached(SHOT, shot, "image/jpeg", bytes.len())],
    );
    let look = look_out(chain);
    chain.answer_read(look).unwrap();
    let mut reads = chain.reads().into_iter();
    let answered = reads
        .find(|(id, _)| *id == look)
        .and_then(|(_, open)| open.answered)
        .expect("the read is answered");
    assert!(
        answered.entry.len < 1024,
        "{} bytes are answered of a picture of {}",
        answered.entry.len,
        bytes.len()
    );
    chain.ready_read(look).unwrap();
    let kept = json!({ "kind": "kept", "media": "image/jpeg", "blobs": chunk_names(&bytes) });
    assert_eq!(named_in_a_request(chain), [kept]);
    let content = last_content(chain);
    let [image] = images(&content)[..] else {
        panic!("one image block: {content:?}");
    };
    assert_eq!(decoded(image), bytes);
}

#[test]
fn a_jpeg_the_model_looks_at_whole_is_shown_as_it_is_however_much_smaller_another_would_be() {
    let world = world();
    let chain = &world.chain;
    let bytes = grained_jpeg(400, 200, 100);
    let again = ::image::load_from_memory(&bytes).unwrap().to_rgb8();
    let mut smaller = Vec::new();
    let encoder = ::image::codecs::jpeg::JpegEncoder::new(&mut smaller);
    again.write_with_encoder(encoder).unwrap();
    assert!(smaller.len() < bytes.len() / 2);
    let shot = put(chain, SHOT, &bytes);
    let sent = attached(SHOT, shot, "image/jpeg", bytes.len());
    mentioned(&world, vec![sent]);
    let kept = json!({ "kind": "kept", "media": "image/jpeg", "blobs": chunk_names(&bytes) });
    assert_eq!(named_in_a_request(chain), [kept]);
}

#[test]
fn a_plain_jpeg_whose_chunk_files_let_go_is_read_as_any_picture_is() {
    use crate::pictures::{Picture, PictureSource};
    use crate::state::PICTURES;
    let world = world_listed();
    let chain = &world.chain;
    let bytes = grained_jpeg(640, 480, 80);
    let snapshot = put(chain, SHOT, &bytes);
    let sent = attached(SHOT, snapshot, "image/jpeg", bytes.len());
    let thread = mentioned(&world, vec![sent]);
    let gone = ::program::blob_id(::program::HashKind::Sha256, files::CHUNK, b"let go").unwrap();
    let plain = Picture {
        name: "shot.jpg".to_owned(),
        source: PictureSource::PlainJpeg {
            path: SHOT.to_owned(),
            snapshot,
            width: 640,
            height: 480,
            size: bytes.len() as u64,
            chunks: vec![gone],
        },
    };
    {
        let ctx = chain.host(&harness()).exec(chain.env(harness()));
        let rows = PICTURES.scan(&ctx, PICTURES.prefix_of(&thread)).unwrap();
        let [(key, _)] = &rows[..] else {
            panic!("one message with a picture: {rows:?}");
        };
        PICTURES.put(&ctx, key, &vec![plain]);
    }
    let unserved = ::program::kernel::error_from(abi::role::reads::unserved());
    chain.refuse_read(look_out(chain), unserved).unwrap();
    assert_eq!(named_in_a_request(chain), Vec::<Value>::new());

    chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "I see no picture yet." }]);
    model_says(chain, said, "end_turn");
    said_again(&world, "m2", 4);
    let kept = json!({ "kind": "kept", "media": "image/jpeg", "blobs": chunk_names(&bytes) });
    assert_eq!(named_in_a_request(chain), [kept]);
}

#[test]
fn a_pdf_of_several_chunks_is_named_by_each_in_turn() {
    let world = world();
    let chain = &world.chain;
    let chunk = usize::try_from(files::CHUNK_SIZE).unwrap();
    let bytes = [b"%PDF-1.7\n".to_vec(), b"a".repeat(chunk)].concat();
    shown_a_pdf(&world, &bytes, "and who wrote it?");
    let names = chunk_names(&bytes);
    assert_eq!(names.len(), 2);
    let kept = json!({ "kind": "kept", "media": model_wire::PDF, "blobs": names });
    assert_eq!(named_in_a_request(chain), [kept]);
    assert_eq!(decoded(&documents(&last_content(chain))[0]), bytes);
}

#[test]
fn a_picture_whose_chunk_files_let_go_since_it_was_read_is_read_again_for_the_next_request() {
    let world = world_listed();
    let chain = &world.chain;
    let bytes = png(640, 480);
    let shot = put(chain, SHOT, &bytes);
    mentioned(&world, vec![attached(SHOT, shot, "image/png", bytes.len())]);
    let look = look_out(chain);
    chain.answer_read(look).unwrap();
    chain.drop_blob(&chain.put_blob(files::CHUNK, bytes.clone()).unwrap());
    chain.ready_read(look).unwrap();
    let content = last_content(chain);
    assert!(images(&content).is_empty(), "{content:?}");
    let words = texts(&content);
    assert!(
        words.iter().any(|line| line.contains("not shown yet")),
        "{words:?}"
    );

    put(chain, SHOT, &bytes);
    chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "I see no picture yet." }]);
    model_says(chain, said, "end_turn");
    said_again(&world, "m2", 4);
    let messages = sent_messages(chain);
    let first = messages[0]["content"].as_array().unwrap();
    let [image] = images(first)[..] else {
        panic!("the picture is read again: {first:?}");
    };
    assert_eq!(decoded(image), bytes);
}

pub(super) fn said_again(world: &World, message: &str, at: u64) {
    let blocks = ::conversations::parse_message(&format!("<@{}> and this", world.agent));
    let op = ::conversations::Op::Post {
        at: ::conversations::Address::in_thread(chat::room("general"), None),
        message_id: message.into(),
        blocks,
        in_timeline: false,
    };
    world
        .chain
        .submit(signed(ADA), ::conversations::PROGRAM, &op)
        .unwrap();
    world.chain.at(at, 0);
}

fn look_refused(world: &World, refusal: ::program::Error) {
    let chain = &world.chain;
    let bytes = speckled(400, 200);
    let shot = put(chain, SHOT, &bytes);
    mentioned(world, vec![attached(SHOT, shot, "image/png", bytes.len())]);
    let look = chain
        .reads()
        .into_iter()
        .find(|(_, open)| looks_at_a_picture(open))
        .map(|(id, _)| id)
        .expect("the picture asked of $reads");
    chain.refuse_read(look, refusal).unwrap();
}

#[test]
fn a_picture_no_member_read_is_words_saying_so_and_the_next_request_has_it_read_again() {
    use ::program::code;
    let failed = |code: &str| ::program::Error::new(code, "the validator that ran it failed");
    let unserved = ::program::kernel::error_from(abi::role::reads::unserved());
    for refusal in [unserved, failed(code::CORRUPT), failed(code::EXHAUSTED)] {
        let world = world_listed();
        let chain = &world.chain;
        look_refused(&world, refusal);
        let sent = json!(sent_messages(chain)).to_string();
        assert!(!sent.contains("image/jpeg"), "{sent}");
        assert!(sent.contains("not shown yet"), "{sent}");

        chain.at(3, 0);
        let said = json!([{ "type": "text", "text": "I see no picture yet." }]);
        model_says(chain, said, "end_turn");
        said_again(&world, "m2", 4);
        let sent = json!(sent_messages(chain)).to_string();
        assert!(sent.contains("image/jpeg"), "{sent}");
        assert!(!sent.contains("not shown yet"), "{sent}");
    }
}

#[test]
fn a_picture_a_member_could_not_finish_reading_is_words_and_no_block_reads_it() {
    let out_of_fuel = ::program::Error::new(::program::code::TRAP, "the run spent its fuel");
    let world = world();
    look_refused(&world, out_of_fuel);
    let said = json!(last_content(&world.chain)).to_string();
    assert!(!said.contains("image/jpeg"), "{said}");
    assert!(
        said.contains("reading it was stopped (trap: the run spent its fuel)"),
        "{said}"
    );
    assert!(said.contains("ask for a copy with fewer"), "{said}");
}

#[test]
fn image_view_shows_an_image_file_in_its_result_and_says_that_another_is_none() {
    let world = world();
    let chain = &world.chain;
    let bytes = png(32, 16);
    put(chain, SHOT, &bytes);
    let head = put(chain, NOTES, b"plain text");
    let thread = world.opened("m1", "look at the shot", Some(WINDOW));
    chain.at(3, 0);
    let calls = json!([
        tool_use("v1", "image_view", json!({ "path": SHOT })),
        tool_use("v2", "image_view", json!({ "path": NOTES })),
    ]);
    model_says(chain, calls, "tool_use");
    world.mention("m2", "what do they show?");
    chain.at(4, 0);
    let_call_run(chain, "v1");
    let_call_run(chain, "v2");

    let (text, failed) = result_of(chain, thread, "v1");
    assert!(!failed, "{text}");
    let seen: Value = serde_json::from_str(&text).unwrap();
    let at = abi::hex(head.digest());
    let expected = json!({
        "path": SHOT,
        "snapshot": at,
        "size": bytes.len(),
    });
    assert_eq!(seen, expected);
    let (opened, failed) = result_of(chain, thread, "v2");
    assert!(!failed, "{opened}");

    chain.at(5, 0);
    let looking = json!([{ "type": "text", "text": "Looking." }]);
    model_says(chain, looking, "end_turn");
    let content = last_content(chain);
    let heads = |block: &Value| {
        let text = block["text"].as_str().unwrap_or_default();
        text.starts_with("Result of tool call ")
    };
    let result = |call: &str| {
        let heading = format!("Result of tool call {call} (");
        let at = content
            .iter()
            .position(|block| {
                block["text"]
                    .as_str()
                    .is_some_and(|text| text.starts_with(&heading))
            })
            .unwrap_or_else(|| panic!("no result for {call}: {content:?}"));
        let rest = &content[at + 1..];
        let end = rest.iter().position(heads).unwrap_or(rest.len());
        content[at..=at + end].to_vec()
    };
    let shown = result("v1");
    assert_eq!(
        shown[0]["text"],
        Body::arrived(
            "v1",
            "image_view",
            &json!({ "path": SHOT }).to_string(),
            &text,
            false
        )
    );
    let [image] = images(&shown)[..] else {
        panic!("one image in the result: {shown:?}");
    };
    assert_eq!(decoded(image), bytes);
    let [told, why] = &result("v2")[..] else {
        panic!("the result, and why it shows nothing");
    };
    assert_eq!(
        told["text"],
        Body::arrived(
            "v2",
            "image_view",
            &json!({ "path": NOTES }).to_string(),
            &opened,
            false
        )
    );
    let why = why["text"].as_str().unwrap();
    assert!(
        why.ends_with("not shown, it is not a png, jpeg, gif or webp image"),
        "{why}"
    );
}

#[test]
fn image_view_opens_a_file_with_no_member_reading_it() {
    let world = world();
    let chain = &world.chain;
    let bytes = grained_jpeg(1200, 900, 80);
    put(chain, SHOT, &bytes);
    let thread = world.opened("m1", "look at the shot", Some(WINDOW));
    chain.at(3, 0);
    chain.serve_reads(false);
    let call = tool_use("v1", "image_view", json!({ "path": SHOT }));
    model_says(chain, json!([call]), "tool_use");
    chain.at(4, 0);
    let_call_run(chain, "v1");
    let (text, failed) = result_of(chain, thread, "v1");
    assert!(!failed, "{text}");
}

fn documents(content: &[Value]) -> Vec<Value> {
    let sent = content.iter().filter(|block| block["type"] == "document");
    sent.cloned().collect()
}

fn shown_a_pdf(world: &World, bytes: &[u8], said_meanwhile: &str) -> u64 {
    let chain = &world.chain;
    let report = "/shared/qa/report.pdf";
    put(chain, report, bytes);
    let thread = world.opened("m1", "read the report", Some(WINDOW));
    chain.at(3, 0);
    let call = tool_use("v1", "image_view", json!({ "path": report }));
    model_says(chain, json!([call]), "tool_use");
    world.mention("m2", "what does it say?");
    chain.at(4, 0);
    let_call_run(chain, "v1");
    world.mention("m3", said_meanwhile);
    chain.at(5, 0);
    let looking = json!([{ "type": "text", "text": "Looking." }]);
    model_says(chain, looking, "end_turn");
    assert_eq!(documents(&last_content(chain)).len(), 1);
    chain.at(6, 0);
    thread
}

#[test]
fn a_pdf_refused_as_the_reply_streams_is_words_in_the_request_asked_again() {
    let world = world();
    let chain = &world.chain;
    let thread = shown_a_pdf(&world, b"%PDF-1.7\n", "and who wrote it?");
    let (request, _) = open_request(chain);
    let failed = json!({ "type": "response.failed", "response": { "error": {
        "code": "invalid_value",
        "message": "The PDF could not be read.",
    }}});
    let events = told::<openai::Fold>(
        model_wire::Lane::of(openai::PROVIDER, MODEL),
        [failed.to_string().as_str()],
    );
    let sent = events
        .iter()
        .map(|event| model_wire::sse(event).into_bytes());
    adapted::stream_whole(chain, request.id, sent.collect(), Vec::new());

    let content = last_content(chain);
    assert!(documents(&content).is_empty(), "{content:?}");
    let words = texts(&content);
    assert!(
        words
            .iter()
            .any(|line| line.contains("The PDF could not be read.")),
        "{words:?}"
    );
    let told = notices(chain, thread);
    assert!(
        told.iter().any(|notice| notice.ends_with(
            "every image and file so far reaches the model as words from now on, and it is asked again"
        )),
        "{told:?}"
    );
}

#[test]
fn a_pdf_longer_than_the_window_is_left_out_before_a_longer_message() {
    let world = world();
    let chain = &world.chain;
    let bytes = [b"%PDF-1.7\n".to_vec(), b"a".repeat(8192)].concat();
    let long = "compare it with last year ".repeat(100);
    let thread = shown_a_pdf(&world, &bytes, long.trim());
    refused_as_too_long(chain);
    chain.at(7, 0);
    summarized(chain, "Ada asked for the report.");
    chain.at(8, 0);
    refused_as_too_long(chain);

    let content = last_content(chain);
    assert!(documents(&content).is_empty(), "{content:?}");
    let words = texts(&content);
    let has = |said: &str| words.iter().any(|line| line.contains(said));
    assert!(has(long.trim()), "{words:?}");
    assert!(has("not shown, as it does not fit"), "{words:?}");
    let Reply::Withheld(left_out) = chain.query(PROGRAM, &Query::Withheld { thread }).unwrap()
    else {
        panic!()
    };
    assert!(left_out.is_empty(), "{left_out:?}");
    let told = notices(chain, thread);
    assert!(
        told.last()
            .unwrap()
            .starts_with("the PDF report.pdf does not fit"),
        "{told:?}"
    );
}

#[test]
fn image_view_hands_the_model_a_pdf_whole_and_a_refusal_over_it_leaves_words() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let bytes = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n1 0 obj\n";
    let report = "/shared/qa/report.pdf";
    put(chain, report, bytes);
    let thread = world.opened("m1", "read the report", Some(WINDOW));
    chain.at(3, 0);
    let calls = json!([
        tool_use("r1", "files_read", json!({ "path": report })),
        tool_use("v1", "image_view", json!({ "path": report })),
    ]);
    model_says(chain, calls, "tool_use");
    world.mention("m2", "what does it say?");
    chain.at(4, 0);
    let_call_run(chain, "r1");
    let_call_run(chain, "v1");
    let (read, _) = result_of(chain, thread, "r1");
    assert!(read.contains("image_view"), "{read}");
    let (seen, failed) = result_of(chain, thread, "v1");
    assert!(!failed, "{seen}");
    let seen: Value = serde_json::from_str(&seen).unwrap();
    assert_eq!(seen["path"], report);
    assert_eq!(seen["size"], bytes.len());

    chain.at(5, 0);
    let looking = json!([{ "type": "text", "text": "Looking." }]);
    model_says(chain, looking, "end_turn");
    let content = last_content(chain);
    let [document] = &documents(&content)[..] else {
        panic!("one document: {content:?}");
    };
    assert_eq!(document["source"]["media_type"], model_wire::PDF);
    assert_eq!(decoded(document), bytes);

    let (request, _) = open_request(chain);
    chain.at(6, 0);
    let error = json!({
        "type": "error",
        "error": {
            "type": "invalid_request_error",
            "message": "A maximum of 100 PDF pages may be provided.",
        },
    });
    answer(chain, &request, Answer::Output(response(400, error)));
    let content = last_content(chain);
    assert!(documents(&content).is_empty(), "{content:?}");
    let words = texts(&content);
    assert!(
        words
            .iter()
            .any(|line| line.contains("A maximum of 100 PDF pages may be provided.")),
        "{words:?}"
    );
}

#[test]
fn gathered_images_stay_with_the_parent_result_held_behind_the_reply() {
    let world = world();
    let chain = &world.chain;
    let bytes = png(32, 16);
    put(chain, SHOT, &bytes);
    let thread = world.opened("m1", "gather images", Some(WINDOW));
    let image = json!({"tool":"image_view","input":{"path":SHOT}});
    chain.at(3, 0);
    model_says(
        chain,
        json!([tool_use("g", "gather", json!({"calls":[image,image]}))]),
        "tool_use",
    );
    world.mention("m2", "what do they show?");
    chain.at(4, 0);
    let_call_run(chain, "g");
    chain.at(5, 0);
    let_call_run(chain, "g-gather-0");
    let_call_run(chain, "g-gather-1");
    assert_eq!(thread_row(chain, thread).open_calls, 0);
    chain.at(6, 0);
    model_says(
        chain,
        json!([{"type":"text","text":"Looking."}]),
        "end_turn",
    );
    let content = last_content(chain);
    let shown = images(&content);
    assert_eq!(shown.len(), 2, "{content:?}");
    for image in shown {
        assert_eq!(decoded(image), bytes);
    }
    let (text, failed) = result_of(chain, thread, "g");
    assert!(!failed, "{text}");
}

#[test]
fn an_image_shown_once_is_kept_as_shown_though_files_lets_it_go_after() {
    let world = world();
    let chain = &world.chain;
    let bytes = png(640, 480);
    let shot = put(chain, SHOT, &bytes);
    mentioned(&world, vec![attached(SHOT, shot, "image/png", bytes.len())]);
    let content = last_content(chain);
    let line = texts(&content)
        .into_iter()
        .find(|line| line.starts_with("shot.png"))
        .expect("a line names the image")
        .to_owned();
    let head = match chain.query(files::PROGRAM, &files::Query::Head).unwrap() {
        files::Reply::Head(head) => head.map(|row| row.id),
        other => panic!("{other:?}"),
    };
    let commit = files::Op::Commit {
        base: head,
        message: "remove".into(),
        changes: vec![files::Change::Remove { path: SHOT.into() }],
    };
    chain.submit(signed(ADA), files::PROGRAM, &commit).unwrap();
    let_go_of_its_root(chain, shot);

    chain.at(3, 0);
    let said = json!([{ "type": "text", "text": "Seen." }]);
    model_says(chain, said, "end_turn");
    chain.at(4, 0);
    world.mention("m2", "and now?");
    let messages = sent_messages(chain);
    let first = messages[0]["content"].as_array().unwrap();
    let [again] = images(first)[..] else {
        panic!("the image shown before stays as it was shown: {first:?}");
    };
    assert_eq!(decoded(again), bytes);
    assert!(texts(first).contains(&line.as_str()), "{first:?}");
}

#[test]
fn move_pictures_moves_a_bounded_page_of_the_rows_kept_before_a_picture_named_its_source() {
    use crate::moved_pictures::{
        CALL_FILE_PICTURES, FILE_PICTURES, FilePicture, HELD_FILE_PICTURES,
    };
    use crate::pictures::{Picture, PictureSource};
    use crate::state::{CALL_PICTURES, HELD_PICTURES, PICTURES};
    let world = world();
    let chain = &world.chain;
    let at = BlobId::Sha256([7; 32]);
    let kept = |name: &str| FilePicture {
        name: name.into(),
        path: format!("/shared/qa/{name}"),
        snapshot: at,
    };
    let named = |name: &str| Picture {
        name: name.into(),
        source: PictureSource::File {
            path: format!("/shared/qa/{name}"),
            snapshot: at,
        },
    };
    let call = (1, "c1".to_owned());
    {
        let ctx = chain.host(&harness()).exec(chain.env(harness()));
        FILE_PICTURES.put(&ctx, &(1, 4), &vec![kept("a.png")]);
        HELD_FILE_PICTURES.put(&ctx, &(1, 0), &vec![kept("b.png")]);
        CALL_FILE_PICTURES.put(&ctx, &call, &vec![kept("c.png")]);
        CALL_PICTURES.put(&ctx, &call, &vec![named("d.png")]);
    }
    let moved = |after| {
        let ctx = chain.host(&harness()).exec(chain.env(harness()));
        crate::moved_pictures::moved_page(&ctx, after, 2)
            .unwrap()
            .next
    };
    let next = moved(None);
    assert!(next.is_some());
    let ctx = chain.host(&harness()).query(chain.env(harness()));
    assert_eq!(
        PICTURES.get(&ctx, &(1, 4)).unwrap(),
        Some(vec![named("a.png")])
    );
    assert_eq!(
        HELD_PICTURES.get(&ctx, &(1, 0)).unwrap(),
        Some(vec![named("b.png")])
    );
    assert!(
        CALL_FILE_PICTURES.get(&ctx, &call).unwrap().is_some(),
        "two rows a call of two"
    );
    assert!(moved(next).is_none());
    let ctx = chain.host(&harness()).query(chain.env(harness()));
    assert_eq!(
        CALL_PICTURES.get(&ctx, &call).unwrap(),
        Some(vec![named("c.png"), named("d.png")]),
        "a row kept before moves ahead of what the call added since"
    );
}

#[test]
fn a_picture_held_as_its_base64_moves_to_the_rows_read_now_and_shows_the_same() {
    use crate::Wire;
    use crate::moved_pictures::{PICTURE_PARTS, PicturePart, parts_page};
    use crate::state::{PICTURES, PICTURES_SHOWN};
    let world = world();
    let chain = &world.chain;
    let bytes = png(640, 480);
    let shot = put(chain, SHOT, &bytes);
    let thread = mentioned(&world, vec![attached(SHOT, shot, "image/png", bytes.len())]);
    let before = png(320, 240);
    {
        let ctx = chain.host(&harness()).exec(chain.env(harness()));
        let pictured = PICTURES.scan(&ctx, PICTURES.prefix_of(&thread)).unwrap();
        let [(key, _)] = &pictured[..] else {
            panic!("one frame has a picture: {pictured:?}");
        };
        let base64 = base64::engine::general_purpose::STANDARD.encode(&before);
        let part = ctx
            .blob_put(
                ::program::HashKind::Sha256,
                crate::PART,
                base64.into_bytes(),
            )
            .unwrap();
        let shown = PicturePart {
            wire: Wire::Harness,
            index: 0,
            label: "shot.png: as it was shown".into(),
            media: "image/png".into(),
            part,
        };
        PICTURE_PARTS.put(&ctx, key, &vec![shown]);
        assert!(parts_page(&ctx, None, 64).unwrap().next.is_none());
        assert_eq!(PICTURE_PARTS.get(&ctx, key).unwrap(), None);
        assert_eq!(PICTURES_SHOWN.get(&ctx, key).unwrap().unwrap().len(), 1);
    }
    let content = last_content(chain);
    let [image] = images(&content)[..] else {
        panic!("the picture as it was shown: {content:?}");
    };
    assert_eq!(decoded(image), before);
    let words = texts(&content);
    assert!(words.contains(&"shot.png: as it was shown"), "{words:?}");
}
