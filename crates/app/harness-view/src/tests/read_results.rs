//! A read tool's result is the text of the blob harness kept it as: a call's box says it reads
//! until that blob lands, then shows its text, read once, on the desktop and on a phone.
use super::*;
use view::methods::BlobGet;

const SAID: &str = "c41a90e2 payments: timeout 3s -> 0.8s\n9b20d1aa payments: retry once";
const FIRST: &str = "c41a90e2 payments: timeout 3s -> 0.8s";
const READING: &str = "Reading this result from the network";
const BLOB: BlobId = BlobId::Sha256([7; 32]);

fn named() -> String {
    format!("sha256:{}", "07".repeat(32))
}

fn kept_as_blob() -> Net {
    let mut net = Net::default();
    let (_, result) = net
        .frames
        .iter_mut()
        .find(|(thread, frame)| *thread == 7 && frame.seq == 3)
        .unwrap();
    result.body = Body::Read {
        call: "toolu_01".into(),
        tool: "forge_log".into(),
        blob: BLOB,
        len: 80,
        at: 9_003,
    };
    net
}

fn escaped(text: &str) -> Vec<u8> {
    let quoted = serde_json::to_string(text).unwrap();
    quoted.as_bytes()[1..quoted.len() - 1].to_vec()
}

fn opens(cx: &mut TestAppContext) {
    cx.host().never::<BlobGet>();
    for key in ["agent-12", "agent-tab-conversations", "thread-7"] {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
    assert!(cx.has_text(READING), "{:?}", cx.texts());
    assert!(!cx.has_text(FIRST), "{:?}", cx.texts());
}

fn lands(cx: &mut TestAppContext) {
    let name = named();
    cx.host()
        .handle::<BlobGet>(move |id| Ok((id == name).then(|| escaped(SAID))));
    cx.host().answer_held::<BlobGet>();
    cx.run_until_parked();
    assert!(cx.has_text(FIRST), "{:?}", cx.texts());
    assert!(!cx.has_text(READING), "{:?}", cx.texts());
    let asked = cx.host().requests::<BlobGet>();
    let reads = asked.iter().filter(|id| **id == named()).count();
    assert_eq!(reads, 1, "the result's blob is read once: {asked:?}");
}

fn detail(cx: &mut TestAppContext) {
    cx.simulate_click("payload-result-3");
    cx.run_until_parked();
}

#[test]
fn a_read_results_box_says_it_reads_until_its_blob_lands_then_shows_its_text() {
    let (mut cx, _) = seated(kept_as_blob(), EDDY);
    opens(&mut cx);
    lands(&mut cx);
    let label = format!("Result · {}", crate::words::size_words(SAID));
    assert!(cx.has_text(&label), "{:?}", cx.texts());
    detail(&mut cx);
    assert!(cx.has_text(SAID), "{:?}", cx.texts());
}

#[test]
fn a_read_results_detail_opened_while_it_reads_shows_its_text_once_the_blob_lands() {
    let (mut cx, _) = seated(kept_as_blob(), EDDY);
    opens(&mut cx);
    detail(&mut cx);
    assert!(cx.has_text(READING), "{:?}", cx.texts());
    let name = named();
    cx.host()
        .handle::<BlobGet>(move |id| Ok((id == name).then(|| escaped(SAID))));
    cx.host().answer_held::<BlobGet>();
    cx.run_until_parked();
    assert!(cx.has_text(SAID), "{:?}", cx.texts());
    assert!(!cx.has_text(READING), "{:?}", cx.texts());
}

#[test]
fn on_a_phone_a_read_results_box_shows_the_text_its_blob_holds() {
    let (mut cx, _) = seated(kept_as_blob(), EDDY);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    opens(&mut cx);
    lands(&mut cx);
    detail(&mut cx);
    assert!(cx.has_text(SAID), "{:?}", cx.texts());
}

#[test]
fn a_result_whose_blob_could_not_be_read_says_why_and_is_asked_again_once_its_thread_moves() {
    let (mut cx, _) = seated(kept_as_blob(), EDDY);
    let changes = cx.host().stream::<Changes<harness::Harness>>();
    cx.host()
        .refuse::<BlobGet>("unavailable", "the read was dropped");
    for key in ["agent-12", "agent-tab-conversations", "thread-7"] {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
    let why = "Could not read this result: the read was dropped";
    assert!(cx.has_text(why), "{:?}", cx.texts());
    assert!(
        !cx.has_text("The network no longer holds this result"),
        "{:?}",
        cx.texts()
    );
    let asked = cx.host().requests::<BlobGet>().len();
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<BlobGet>().len(),
        asked,
        "a refused read is not asked again by drawing it"
    );
    let name = named();
    cx.host()
        .handle::<BlobGet>(move |id| Ok((id == name).then(|| escaped(SAID))));
    changes.send(Some(Change {
        height: 10,
        keys: vec![Written::Thread(7).key()],
    }));
    cx.run_until_parked();
    assert!(cx.has_text(FIRST), "{:?}", cx.texts());
    assert!(!cx.has_text(why), "{:?}", cx.texts());
}
