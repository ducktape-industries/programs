//! What a reader settled on a screen, kept on their device for them alone.
use std::collections::BTreeMap;

use super::*;
use crate::Setting;
use crate::settled::{Record, mark};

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
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Host, Capability::Program, Capability::Store];
}

impl Render for Reads {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<view::Theme>();
        let setting = Setting {
            asks_its_reader: true,
            ..Setting::default()
        };
        (self.surfaces).draw_as(setting, "doc", VIEW_SPEC, &design::POINTER, &theme, cx)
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
    a_network_of_no_programs(&cx);
    let reads = cx.open::<Reads>();
    read_by(&mut cx, &reads, "ada");
    assert_eq!(cx.interactivity("doc-send").aria.expanded, Some(false));
    cx.simulate_click("doc-send");
    cx.run_until_parked();
    assert_eq!(cx.interactivity("doc-send").aria.expanded, Some(true));
    cx.simulate_click("doc-approval-cancel");
    cx.run_until_parked();
    assert!(cx.has_text("Cancelled"), "{:?}", cx.texts());
    let kept: Option<Marks> = cx.host().kept("reader/ada/settled/marks");
    assert_eq!(kept, Some([(mark("doc", PING), false)].into()));
    read_by(&mut cx, &reads, "bo");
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
fn an_op_still_on_its_way_as_its_view_closes_is_not_offered_again() {
    let mut cx = TestAppContext::new();
    let reads = cx.open::<Reads>();
    read_by(&mut cx, &reads, "ada");
    cx.update(&reads, |reads, _, cx| {
        let surface = reads.surfaces.get("doc", cx);
        let ping = [json!({"action": "op", "params": {"program": "chat", "op": {"ping": {}}}})];
        surface.update(cx, |surface, cx| {
            surface.handle(&[], &ping, &Scope::default());
            assert_eq!(surface.approve(OPEN).len(), 1);
            surface.keep(&cx.host());
            cx.notify();
        });
    });
    cx.run_until_parked();
    assert!(cx.has_text("Sending…"), "{:?}", cx.texts());
    read_by(&mut cx, &reads, "bo");
    assert!(cx.has_text("Reject"), "bo is offered it: {:?}", cx.texts());
    read_by(&mut cx, &reads, "ada");
    assert!(cx.has_text("Not confirmed"), "{:?}", cx.texts());
    assert!(!cx.has_text("Reject"), "{:?}", cx.texts());
}

#[test]
fn a_record_of_sent_or_not_reads_as_it_was_kept_and_grows_by_what_is_in_doubt() {
    let mut cx = TestAppContext::new();
    let marks: Marks = [(mark("doc", PING), false), (mark("doc", "b"), true)].into();
    cx.host().keep("reader/ada/settled/marks", &marks);
    let reads = cx.open::<Reads>();
    read_by(&mut cx, &reads, "ada");
    assert!(cx.has_text("Cancelled"), "{:?}", cx.texts());
    let record = Record::at(Some("reader/bo/settled".into()));
    record.take(BTreeMap::new());
    let settled = [Settled::Cancelled, Settled::Approved, Settled::InDoubt];
    for (op, settled) in ["a", "b", "c"].into_iter().zip(settled) {
        record.settle(mark("doc", op), settled);
    }
    cx.update(&reads, |_, _, cx| record.save(&cx.host()));
    cx.run_until_parked();
    let kept: Option<BTreeMap<[u8; 32], u8>> = cx.host().kept("reader/bo/settled/marks");
    let expected = [("a", 0), ("b", 1), ("c", 2)].map(|(op, kept)| (mark("doc", op), kept));
    assert_eq!(kept, Some(expected.into()));
}
