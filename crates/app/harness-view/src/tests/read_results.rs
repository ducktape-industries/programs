//! A read tool's result is the text of the blob harness kept it as: it is read as its call is
//! unfolded, stands to come until that blob lands and then shows its text, read once, in a window
//! and on a phone.
use super::*;
use view::methods::BlobGet;

const SAID: &str = "c41a90e2 payments: timeout 3s -> 0.8s\n9b20d1aa payments: retry once";
const TO_COME: &str = "step-2-1-back-loading";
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

fn reads(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<BlobGet>();
    asked.iter().filter(|id| **id == named()).count()
}

fn unfolds(cx: &mut TestAppContext) {
    cx.host().never::<BlobGet>();
    opens_the_conversation(cx);
    assert_eq!(reads(cx), 0, "nobody looks at it");
    presses(cx, &["step-2-1-press"]);
    assert!(cx.find(TO_COME).is_some(), "{:?}", cx.texts());
}

fn lands(cx: &mut TestAppContext) {
    let name = named();
    cx.host()
        .handle::<BlobGet>(move |id| Ok((id == name).then(|| escaped(SAID))));
    cx.host().answer_held::<BlobGet>();
    cx.run_until_parked();
    assert!(cx.has_text(SAID), "{:?}", cx.texts());
    assert!(cx.find(TO_COME).is_none(), "{:?}", cx.texts());
    assert_eq!(reads(cx), 1, "the result's blob is read once");
}

#[test]
fn a_read_result_stands_to_come_until_its_blob_lands_then_shows_its_text() {
    for phone in [false, true] {
        let (mut cx, _) = seated(kept_as_blob(), EDDY);
        if phone {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
            cx.run_until_parked();
        }
        unfolds(&mut cx);
        lands(&mut cx);
        presses(&mut cx, &["payload-step-2-1-back"]);
        let whole = written(&cx, "payload-detail");
        assert!(whole.iter().any(|said| said == SAID), "{whole:?}");
    }
}

#[test]
fn a_result_whose_blob_could_not_be_read_says_why_and_is_asked_again_once_its_thread_moves() {
    let (mut cx, shared) = seated(kept_as_blob(), EDDY);
    let changes = cx.host().stand::<harness::Harness>();
    cx.host()
        .refuse::<BlobGet>("unavailable", "the read was dropped");
    opens_the_conversation(&mut cx);
    presses(&mut cx, &["step-2-1-press"]);
    let why = "Could not read this result: the read was dropped";
    assert!(cx.has_text(why), "{:?}", cx.texts());
    assert!(
        !cx.has_text("The workspace no longer holds this result"),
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
    shared.borrow_mut().threads[0].last_time += 1;
    changes.moved();
    cx.run_until_parked();
    assert!(cx.has_text(SAID), "{:?}", cx.texts());
    assert!(!cx.has_text(why), "{:?}", cx.texts());
}
