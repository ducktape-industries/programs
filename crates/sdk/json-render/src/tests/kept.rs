//! What a reader settled on a screen, kept on their device for them alone.
use std::collections::BTreeMap;

use super::*;
use crate::settled::{self, SettledOps, mark};

const PING: &str = r#"chat {"ping":{}}"#;

type Marks = BTreeMap<[u8; 32], bool>;
type Words = BTreeMap<String, BTreeMap<String, bool>>;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Reads {
    #[serde(skip)]
    surfaces: Surfaces,
}

impl View for Reads {
    const NAME: &'static str = "Reads";
    const CAPABILITIES: &'static [Capability] = &[Capability::Store];
}

impl Render for Reads {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<view::Theme>();
        (self.surfaces).draw("doc", VIEW_SPEC, &design::POINTER, &theme, cx)
    }
}

fn read_by(cx: &mut TestAppContext, reads: &Entity<Reads>, reader: &str) {
    let key = format!("reader/{reader}/settled");
    cx.update(reads, |reads, _, cx| reads.surfaces.keep_at(Some(key), cx));
    cx.run_until_parked();
}

#[test]
fn an_op_a_reader_cancelled_stays_so_for_them_and_is_offered_to_another() {
    let mut cx = TestAppContext::new();
    let reads = cx.open::<Reads>();
    read_by(&mut cx, &reads, "ada");
    cx.simulate_click("doc-send");
    cx.run_until_parked();
    cx.simulate_click("doc-approval-cancel");
    cx.run_until_parked();
    assert!(cx.has_text("Cancelled"), "{:?}", cx.texts());
    let kept: Option<Marks> = cx.host().kept("reader/ada/settled/marks");
    assert_eq!(kept, Some([(mark("doc", PING), false)].into()));
    let seen = cx.update(&reads, |reads, _, _| reads.surfaces.revision_under("doc"));
    read_by(&mut cx, &reads, "bo");
    let now = cx.update(&reads, |reads, _, _| reads.surfaces.revision_under("doc"));
    assert!(now > seen, "a row kept as ada saw it draws again for bo");
    assert!(!cx.has_text("Cancelled"), "{:?}", cx.texts());
    read_by(&mut cx, &reads, "ada");
    assert!(cx.has_text("Cancelled"), "{:?}", cx.texts());
}

#[test]
fn a_record_kept_in_words_is_known_again_and_its_words_leave_the_device() {
    let mut cx = TestAppContext::new();
    let words: Words = [("doc".into(), [(PING.into(), false)].into())].into();
    cx.host().keep("reader/ada/settled", &words);
    let reads = cx.open::<Reads>();
    read_by(&mut cx, &reads, "ada");
    assert!(cx.has_text("Cancelled"), "{:?}", cx.texts());
    assert_eq!(cx.host().kept::<Words>("reader/ada/settled"), None);
    let kept: Option<Marks> = cx.host().kept("reader/ada/settled/marks");
    assert_eq!(kept, Some([(mark("doc", PING), false)].into()));
}

#[test]
fn an_op_still_sending_is_not_kept() {
    let mut cx = TestAppContext::new();
    let reads = cx.open::<Reads>();
    let [sending, sent, cancelled] = ["a", "b", "c"].map(|op| mark("doc", op));
    let settled = SettledOps::default();
    settled.borrow_mut().extend([
        (sending, Settled::Sending),
        (sent, Settled::Approved),
        (cancelled, Settled::Cancelled),
    ]);
    cx.update(&reads, |_, _, cx| {
        settled::keep(&cx.host(), "ada", &settled)
    });
    cx.run_until_parked();
    let kept: Option<Marks> = cx.host().kept("ada/marks");
    assert_eq!(kept, Some([(sent, true), (cancelled, false)].into()));
}
