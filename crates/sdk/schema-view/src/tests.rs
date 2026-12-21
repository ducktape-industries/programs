use borsh::BorshSchema;
use borsh::schema::BorshSchemaContainer;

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

#[test]
fn a_flip_opens_and_closes_a_field_of_one_file_at_a_time() {
    let mut folds = Folds::default();
    folds.flip("/a.schema", "Op/Post/1");
    assert!(folds.open_in("/a.schema").contains("Op/Post/1"));
    assert!(folds.open_in("/b.schema").is_empty());
    folds.flip("/a.schema", "Op/Post/1");
    assert!(folds.open_in("/a.schema").is_empty());
    folds.flip("/a.schema", "Op/Post/2");
    folds.flip("/b.schema", "Op/Seats/0");
    assert!(folds.open_in("/a.schema").is_empty());
    assert!(folds.open_in("/b.schema").contains("Op/Seats/0"));
}
