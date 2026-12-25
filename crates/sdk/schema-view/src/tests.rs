use borsh::BorshSchema;
use borsh::schema::BorshSchemaContainer;
use serde::{Deserialize, Serialize};
use view::testing::TestAppContext;

use super::*;

#[allow(dead_code, reason = "a type exists for its schema alone")]
#[derive(BorshSchema)]
enum Op {
    Post {
        room: String,
        thread: Option<Named>,
        blocks: Vec<Block>,
    },
    Seats(u64),
    Ping,
}

#[allow(dead_code, reason = "a type exists for its schema alone")]
#[derive(BorshSchema)]
enum Named {
    Here(String),
    There(String),
}

#[allow(dead_code, reason = "a type exists for its schema alone")]
#[derive(BorshSchema)]
struct Block {
    text: String,
    by: Named,
}

#[allow(dead_code, reason = "a type exists for its schema alone")]
#[derive(BorshSchema)]
enum Answer {
    Taken,
}

#[allow(dead_code, reason = "a type exists for its schema alone")]
#[derive(BorshSchema)]
struct Interface {
    op: Op,
    answer: Answer,
}

fn record_of<T: BorshSchema>() -> Vec<u8> {
    protocol::baseline(&BorshSchemaContainer::for_type::<T>()).unwrap()
}

fn names(fields: &[Field]) -> Vec<(Option<&str>, &str, Option<&str>)> {
    fields
        .iter()
        .map(|f| (f.name.as_deref(), f.ty.as_str(), f.opens.as_deref()))
        .collect()
}

#[test]
fn a_protocol_record_reads_as_its_op_and_answer_and_its_sha256() {
    let bytes = record_of::<(Op, Answer)>();
    let record = Record::read(&bytes).unwrap();
    assert_eq!(record.declaration(), "(Op, Answer)");
    assert_eq!(record.sha256, protocol::version_of(&bytes));
    let parts: Vec<String> = record.parts().into_iter().map(|p| p.name).collect();
    assert_eq!(parts, ["Op", "Answer"]);
    assert!(record.types() > 4);
}

#[test]
fn a_struct_record_reads_as_its_named_fields() {
    let record = Record::read(&record_of::<Interface>()).unwrap();
    let parts: Vec<(String, String)> = record.parts().into_iter().map(|p| (p.name, p.ty)).collect();
    assert_eq!(
        parts,
        [
            ("op".to_owned(), "Op".to_owned()),
            ("answer".to_owned(), "Answer".to_owned())
        ]
    );
}

#[test]
fn a_field_opens_the_enum_or_struct_through_its_options_and_sequences() {
    let record = Record::read(&record_of::<(Op, Answer)>()).unwrap();
    let Shape::Enum(variants) = record.shape("Op") else {
        panic!("Op is an enum");
    };
    let tags: Vec<(i64, &str)> = variants.iter().map(|v| (v.tag, v.name.as_str())).collect();
    assert_eq!(tags, [(0, "Post"), (1, "Seats"), (2, "Ping")]);
    assert_eq!(
        names(&variants[0].fields),
        [
            (Some("room"), "String", None),
            (Some("thread"), "Option<Named>", Some("Named")),
            (Some("blocks"), "Vec<Block>", Some("Block")),
        ]
    );
    assert_eq!(names(&variants[1].fields), [(None, "u64", None)]);
    assert!(variants[2].fields.is_empty());
    let Shape::Enum(named) = record.shape("Named") else {
        panic!("Named is an enum");
    };
    assert_eq!(names(&named[0].fields), [(None, "String", None)]);
    assert_eq!(record.shape("String"), Shape::Named);
}

#[test]
fn bytes_that_are_no_record_read_as_none() {
    assert!(Record::read(b"{\"declaration\": 3}").is_none());
    assert!(Record::read(b"not json").is_none());
}

fn flips(key: &str) -> Turn {
    Turn::Flips {
        key: key.to_owned(),
        by_keys: false,
    }
}

#[test]
fn a_flip_opens_and_closes_a_field_of_one_file_at_a_time() {
    let mut folds = Folds::default();
    folds.turns("/a.schema", &flips("Op/Post/1"));
    assert!(folds.held_in("/a.schema").is_open("Op/Post/1"));
    assert!(!folds.held_in("/b.schema").is_open("Op/Post/1"));
    folds.turns("/a.schema", &flips("Op/Post/1"));
    assert!(!folds.held_in("/a.schema").is_open("Op/Post/1"));
    folds.turns("/a.schema", &flips("Op/Post/2"));
    folds.turns("/b.schema", &flips("Op/Seats/0"));
    assert!(!folds.held_in("/a.schema").is_open("Op/Post/2"));
    assert!(folds.held_in("/b.schema").is_open("Op/Seats/0"));
}

#[derive(Default, Serialize, Deserialize)]
struct Shown {
    #[serde(skip)]
    folds: Folds,
}

impl View for Shown {
    const NAME: &'static str = "Shown";
}

impl Render for Shown {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let record = Record::read(&record_of::<(Op, Answer)>()).unwrap();
        let turns: OnTurn = Rc::new(cx.listener(|shown: &mut Self, turn: &Turn, _, cx| {
            shown.folds.turns("/a.schema", turn);
            cx.notify();
        }));
        let held = self.folds.held_in("/a.schema");
        let (ladder, theme) = (&design::POINTER, &Theme::light());
        draw("record", &record, held, &turns, ladder, theme)
    }
}

fn shown() -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.open::<Shown>();
    cx.run_until_parked();
    cx
}

fn met_by(cx: &mut TestAppContext, key: &str) -> Vec<&'static str> {
    cx.simulate_key_down("record", key);
    cx.run_until_parked();
    let fields = ["Op/Post/1", "Op/Post/2", "Op/Post/2/1"];
    let is_met = |field: &&str| {
        let row = format!("record-{field}");
        cx.find(&row).is_some() && cx.interactivity(&row).aria.active_descendant
    };
    fields.into_iter().filter(is_met).collect()
}

#[test]
fn a_record_is_one_tab_stop_and_the_arrows_open_a_field_go_into_it_and_come_out() {
    let mut cx = shown();
    cx.simulate_tab(true);
    assert_eq!(cx.focused().and_then(|node| node.key()), Some("record"));
    assert_eq!(met_by(&mut cx, "down"), ["Op/Post/2"]);
    assert_eq!(met_by(&mut cx, "right"), ["Op/Post/2"], "it opens");
    assert!(cx.find("record-Op/Post/2-opened").is_some());
    assert_eq!(met_by(&mut cx, "right"), ["Op/Post/2/1"], "into it");
    assert_eq!(met_by(&mut cx, "left"), ["Op/Post/2"], "out of it");
    assert_eq!(met_by(&mut cx, "enter"), ["Op/Post/2"], "it shuts");
    assert!(!cx.interactivity("record-Op/Post/2").aria.expanded.unwrap());
}

#[test]
fn a_field_met_alone_says_its_type_and_where_it_stands_and_each_variant_is_a_heading() {
    let cx = shown();
    let heard = |key: &str| {
        let at = cx.interactivity(key);
        (
            at.role,
            at.aria.label.clone().unwrap_or_default().to_string(),
        )
    };
    assert_eq!(
        heard("record-Op/Post/2"),
        (
            Some(Role::TreeItem),
            "blocks: Vec<Block>, in Post".to_owned()
        )
    );
    assert_eq!(
        heard("record-Op/Post/0"),
        (Some(Role::Label), "room: String".to_owned())
    );
    assert_eq!(
        heard("record-Op/Ping-head"),
        (Some(Role::Heading), "Ping, 2, no fields".to_owned())
    );
}
