//! borsh-json's `decode` against every program's committed interface and one type that holds
//! itself: the first byte picks the interface, in file-name order with the recursive type last, the
//! next two (little-endian) the declaration, of every one its schema defines, and the rest are the bytes.
#![no_main]

use std::fs;
use std::sync::LazyLock;

use borsh::schema::{BorshSchemaContainer, Definition};
use borsh_json::Interface;
use libfuzzer_sys::fuzz_target;

static READ: LazyLock<Vec<(BorshSchemaContainer, Vec<String>)>> = LazyLock::new(|| {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../crates/sdk/founding/interfaces"
    );
    let mut paths: Vec<_> = fs::read_dir(dir)
        .expect("the committed interfaces")
        .map(|entry| entry.expect("an interface").path())
        .collect();
    paths.sort();
    let mut read: Vec<_> = paths
        .iter()
        .map(|path| {
            let baseline = fs::read(path).expect("an interface reads");
            let schema = protocol::from_baseline(&baseline).expect("a committed interface is one");
            let section = borsh::to_vec(&schema).expect("a schema encodes");
            let interface = Interface::read(&section).expect("a committed interface is one");
            named(interface.schema)
        })
        .collect();
    let nested = Definition::Enum {
        tag_width: 1,
        variants: vec![
            (0, "Leaf".into(), "()".into()),
            (1, "Held".into(), "Nested".into()),
        ],
    };
    let definitions = [
        ("()".to_owned(), Definition::Primitive(0)),
        ("Nested".to_owned(), nested),
    ];
    read.push(named(BorshSchemaContainer::new(
        "Nested".into(),
        definitions.into(),
    )));
    read
});

fn named(schema: BorshSchemaContainer) -> (BorshSchemaContainer, Vec<String>) {
    let declarations = schema.definitions().map(|(name, _)| name.clone()).collect();
    (schema, declarations)
}

fuzz_target!(|data: &[u8]| {
    let [which, low, high, bytes @ ..] = data else {
        return;
    };
    let (schema, declarations) = &READ[usize::from(*which) % READ.len()];
    let index = usize::from(u16::from_le_bytes([*low, *high])) % declarations.len();
    let _ = borsh_json::decode(schema, &declarations[index], "value", bytes);
});
