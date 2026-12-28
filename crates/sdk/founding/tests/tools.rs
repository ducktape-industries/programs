use std::collections::BTreeSet;

use borsh::schema::{BorshSchemaContainer, Definition, Fields};
use borsh_json::discover::{Side, unfold};
use borsh_json::tools::{check, read, section};
use borsh_json::{Interface, decode, encode, spelled, variants};
use serde_json::Value;

fn every() -> impl Iterator<Item = &'static str> {
    founding::PROGRAMS
        .iter()
        .map(|(program, _)| *program)
        .chain(founding::UNVIEWED.iter().copied())
        .chain(founding::UNFOUNDED.iter().copied())
}

#[test]
fn every_program_describes_each_op_and_query_with_examples_of_its_own() {
    for program in every() {
        let tools =
            founding::tools(program).unwrap_or_else(|| panic!("{program} has no interface"));
        let schema = borsh::to_vec(&founding::schema(program).unwrap()).unwrap();
        let interface = Interface::read(&schema).unwrap();
        let written = section(&interface, &tools).unwrap_or_else(|why| panic!("{program}: {why}"));
        let problems = check(&interface, &read(&written).unwrap());
        assert!(problems.is_empty(), "{program}: {problems:#?}");
    }
}

// An example shows bytes that are text as {"utf8": text}, and a decoded value every byte as hex.
fn as_read(shown: &Value) -> Value {
    match shown {
        Value::Array(items) => items.iter().map(as_read).collect(),
        Value::Object(fields) => match (fields.len(), fields.get("utf8")) {
            (1, Some(Value::String(text))) => Value::String(abi::hex(text.as_bytes())),
            _ => fields
                .iter()
                .map(|(name, value)| (name.clone(), as_read(value)))
                .collect(),
        },
        other => other.clone(),
    }
}

#[test]
fn every_example_network_schema_shows_encodes_and_reads_back_as_itself() {
    let mut broken = Vec::new();
    for program in every() {
        let schema = borsh::to_vec(&founding::schema(program).unwrap()).unwrap();
        let interface = Interface::read(&schema).unwrap();
        let tools = founding::tools(program).unwrap();
        let told = read(&section(&interface, &tools).unwrap()).unwrap();
        for (side, declaration, root) in [
            (Side::Op, interface.op.as_str(), "op"),
            (Side::Query, interface.query.as_str(), "query"),
        ] {
            for name in variants(&interface.schema, declaration) {
                let Ok(unfolded) = unfold(program, &interface, &told, side, &spelled(&name)) else {
                    broken.push(format!("{program} {root} {name}: does not unfold"));
                    continue;
                };
                let Some(example) = unfolded.get("example") else {
                    if unfolded.get("deprecated").is_none() {
                        broken.push(format!("{program} {root} {name}: no example"));
                    }
                    continue;
                };
                let round = encode(&interface.schema, declaration, root, example)
                    .map_err(|fault| fault.to_string())
                    .and_then(|bytes| {
                        decode(&interface.schema, declaration, root, &bytes)
                            .map_err(|fault| fault.to_string())
                    });
                match round {
                    Ok(again) if again == as_read(example) => {}
                    Ok(again) => broken.push(format!(
                        "{program} {root} {name}: {example} reads back as {again}"
                    )),
                    Err(why) => broken.push(format!("{program} {root} {name}: {example}: {why}")),
                }
            }
        }
    }
    assert!(broken.is_empty(), "{broken:#?}");
}

const NAMED_AS_WHAT_IT_HEARS: [(&str, &str); 5] = [
    ("chat", "Peer"),
    ("conversations", "Linked"),
    ("forge", "Status"),
    ("forge-sync", "Unpackable"),
    ("programs", "Landed"),
];

fn word(text: &str) -> &str {
    let part = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
    let end = text.find(|letter| !part(letter)).unwrap_or(text.len());
    &text[..end]
}

fn fields(body: &str) -> Option<BTreeSet<&str>> {
    let (mut depth, mut from) = (0_i32, 0);
    let mut fields = BTreeSet::new();
    for (at, letter) in body.char_indices() {
        let ends = depth == 0 && matches!(letter, ',' | '}');
        if ends {
            let field = body[from..at].trim();
            let name = word(field);
            let named = field[name.len()..].is_empty() || field[name.len()..].starts_with(':');
            if named && !name.is_empty() {
                fields.insert(name);
            }
            from = at + 1;
        }
        match letter {
            '}' if depth == 0 => return Some(fields),
            '{' | '[' | '(' | '<' => depth += 1,
            '}' | ']' | ')' | '>' => depth -= 1,
            _ => {}
        }
    }
    None
}

fn written(guide: &str) -> impl Iterator<Item = (&str, BTreeSet<&str>)> {
    guide.match_indices('{').filter_map(|(at, _)| {
        let before = guide[..at].trim_end_matches(' ');
        let name = before
            .rsplit(|letter: char| !letter.is_ascii_alphanumeric() && letter != '_')
            .next()?;
        let of_a_path = before[..before.len() - name.len()].ends_with(':');
        let fields = fields(&guide[at + 1..])?;
        let is_written = !name.is_empty() && !of_a_path && !fields.is_empty();
        is_written.then_some((name, fields))
    })
}

fn takes<'s>(schema: &'s BorshSchemaContainer, declaration: &str) -> Option<BTreeSet<&'s str>> {
    let Definition::Struct { fields } = schema.get_definition(declaration)? else {
        return None;
    };
    match fields {
        Fields::NamedFields(fields) => Some(fields.iter().map(|(name, _)| name.as_str()).collect()),
        Fields::UnnamedFields(fields) => match fields.as_slice() {
            [only] => takes(schema, only),
            _ => None,
        },
        Fields::Empty => Some(BTreeSet::new()),
    }
}

fn shapes(schema: &BorshSchemaContainer) -> Vec<(String, BTreeSet<&str>)> {
    let mut shapes = Vec::new();
    for (declaration, definition) in schema.definitions() {
        let named = match definition {
            Definition::Enum { variants, .. } => {
                variants.iter().map(|(_, name, of)| (name, of)).collect()
            }
            Definition::Struct { .. } => vec![(declaration, declaration)],
            _ => Vec::new(),
        };
        let taking = named
            .into_iter()
            .filter_map(|(name, of)| Some((spelled(name), takes(schema, of)?)));
        shapes.extend(taking);
    }
    shapes
}

#[test]
fn a_guide_writes_an_op_or_a_query_with_the_fields_it_takes() {
    let old = "| `Repos { cursor: None, limit: 20 }` | and `Pick { path: b\"a\".to_vec(), page }`";
    let read: Vec<_> = written(old).collect();
    assert_eq!(
        read,
        [
            ("Repos", BTreeSet::from(["cursor", "limit"])),
            ("Pick", BTreeSet::from(["path", "page"])),
        ]
    );
    let mut wrong = Vec::new();
    for program in every() {
        let schema = founding::schema(program).unwrap();
        let interface = Interface::read(&borsh::to_vec(&schema).unwrap()).unwrap();
        let mut acts = variants(&schema, &interface.op);
        acts.extend(variants(&schema, &interface.query));
        let shapes = shapes(&schema);
        for (name, fields) in written(founding::guide(program)) {
            let is_act = acts.iter().any(|act| spelled(act) == spelled(name));
            if !is_act || NAMED_AS_WHAT_IT_HEARS.contains(&(program, name)) {
                continue;
            }
            let named = shapes.iter().filter(|(shape, _)| *shape == spelled(name));
            let taken: Vec<&BTreeSet<&str>> = named.map(|(_, taken)| taken).collect();
            let fits = taken.is_empty() || taken.iter().any(|taken| fields.is_subset(taken));
            if !fits {
                wrong.push(format!(
                    "{program}: {name} {fields:?}, which takes {taken:?}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn no_enum_of_any_program_has_two_variants_spelled_the_same() {
    let mut clashes = Vec::new();
    for program in every() {
        let schema = founding::schema(program).unwrap();
        for (declaration, definition) in schema.definitions() {
            let borsh::schema::Definition::Enum { variants, .. } = definition else {
                continue;
            };
            let mut seen = std::collections::BTreeSet::new();
            for (_, name, _) in variants {
                if !seen.insert(borsh_json::spelled(name)) {
                    clashes.push(format!("{program} {declaration}: {name}"));
                }
            }
        }
    }
    assert!(clashes.is_empty(), "{clashes:#?}");
}

// The ops and queries that answer nobody of this build's, each with who or what still needs it to stand.
// A network founded later carries every one of them for good, so this list only ever shrinks: a row
// goes, and its variant with it, the tag kept, once what it names is gone.
const KEPT_FOR_OLDER: &[(&str, &str, &str)] = &[
    ("crosspond", "Introduce", LETTERS),
    ("crosspond", "Connect", LETTERS),
    ("crosspond", "DiscoveryFailed", LETTERS),
    ("crosspond", "Discovered", LETTERS),
    ("crosspond", "Serve", LETTERS),
    ("crosspond", "ServeRows", LETTERS),
    ("crosspond", "Said", LETTERS),
    ("crosspond", "Written", LETTERS),
    (
        "egress",
        "Injects",
        "the last tag of Query: a schema without it would give the tag to the next query",
    ),
    ("conversations", "DropWatches", KEPT_WATCH),
    ("files", "DropWatch", KEPT_WATCH),
    ("forge", "DropWatch", KEPT_WATCH),
    ("model", "Hand", HARNESS_OF_BEFORE),
    ("model", "WaysHanded", HARNESS_OF_BEFORE),
    (
        "programs",
        "ScheduleTold",
        "a release from before ScheduleOverIn, which updates its network's programs with it",
    ),
    (
        "release",
        "SetEnded",
        "a change such a release scheduled, which ends after its code moved on",
    ),
    (
        "release",
        "Settle",
        "an apps page from before release heard how each change ended",
    ),
    ("secrets", "Stored", VAULT_OF_BEFORE),
    ("secrets", "Waiting", VAULT_OF_BEFORE),
];
const HARNESS_OF_BEFORE: &str = "a harness built while model still handed work to a program, such as release 434 of duckpond's stable: it says that it may send both, and a network leaves it behind where model reads neither";
const VAULT_OF_BEFORE: &str = "the vault of a build before the query Sealed, which a node runs until the build after it loads there: it asks for waiting values by this and has to be refused them";
const KEPT_WATCH: &str = "a network that ran before the subscriptions role, whose programs kept a watch there: harness, task";
const LETTERS: &str = "the letters between linked networks, which carry the whole of Op as it grew";

#[test]
fn an_op_or_a_query_nobody_needs_is_deleted_and_one_an_older_party_needs_is_named_with_it() {
    let mut found = BTreeSet::new();
    let mut unmarked = Vec::new();
    for program in every() {
        let schema = borsh::to_vec(&founding::schema(program).unwrap()).unwrap();
        let interface = Interface::read(&schema).unwrap();
        let written = section(&interface, &founding::tools(program).unwrap()).unwrap();
        let told = read(&written).unwrap();
        let short = program.rsplit('/').next().unwrap();
        for (name, tool) in told.ops.iter().chain(&told.queries) {
            let says_it_is_dead = ["Refused", "Retired", "Always empty", "Does nothing"]
                .iter()
                .any(|dead| tool.description.starts_with(dead));
            match tool.deprecated.is_some() {
                true => {
                    found.insert((short, name.clone()));
                }
                false if says_it_is_dead => unmarked.push(format!("{program} {name}")),
                false => {}
            }
        }
    }
    let named: BTreeSet<(&str, String)> = (KEPT_FOR_OLDER.iter())
        .map(|(program, name, _)| (*program, (*name).to_owned()))
        .collect();
    assert_eq!(found, named, "delete a variant nobody needs, its tag kept");
    assert!(
        unmarked.is_empty(),
        "delete these, or mark and name them: {unmarked:#?}"
    );
}

const EXAMPLE_NETWORK: &str = "example-0a1b2c3d/";

fn linked(text: &str) -> impl Iterator<Item = &str> {
    text.split("duck://").skip(1)
}

#[test]
fn no_link_a_program_publishes_names_a_network_that_exists() {
    let mut named = Vec::new();
    for program in every() {
        let schema = borsh::to_vec(&founding::schema(program).unwrap()).unwrap();
        let interface = Interface::read(&schema).unwrap();
        let written = section(&interface, &founding::tools(program).unwrap()).unwrap();
        let told = String::from_utf8(written).unwrap();
        let elsewhere = linked(&told).filter(|link| !link.starts_with(EXAMPLE_NETWORK));
        named.extend(
            elsewhere
                .filter(|link| link.starts_with(|first: char| first.is_ascii_alphanumeric()))
                .map(|link| format!("{program}: {}", link.chars().take(60).collect::<String>())),
        );
    }
    assert!(named.is_empty(), "{named:#?}");
}

const NAMES_ANOTHER_THING: [&str; 8] = [
    "kind", "name", "place", "port", "provider", "role", "roles", "wire",
];

fn is_an_owner(part: &str, run: &BTreeSet<String>) -> bool {
    let marked = part.starts_with('@') && !part.contains('/');
    let mut owners = run.iter().filter_map(|id| id.split_once('/'));
    marked || owners.any(|(owner, _)| owner == part)
}

fn misnamed(
    example: &Value,
    field: &str,
    own: &str,
    run: &BTreeSet<String>,
    found: &mut Vec<String>,
) {
    match example {
        Value::String(text) => {
            let path = text
                .strip_prefix("duck://")
                .and_then(|link| link.split_once('/'))
                .map_or(text.as_str(), |(_, path)| path);
            let first = path.split('/').next().unwrap_or_default();
            let short = !run.contains(first)
                && run
                    .iter()
                    .any(|id| id.contains('/') && pack::catalog::crate_of(id) == first);
            let names_a_program = !text.is_empty() && !NAMES_ANOTHER_THING.contains(&field);
            let unrun = field == "program" && text != own && !run.contains(text);
            if names_a_program && (short || unrun) {
                found.push(format!("{field}: {text}"));
            }
        }
        Value::Array(items) => {
            let mut owner = false;
            for item in items {
                if !owner {
                    misnamed(item, field, own, run, found);
                }
                owner = item.as_str().is_some_and(|text| is_an_owner(text, run));
            }
        }
        Value::Object(fields) => fields
            .iter()
            .for_each(|(field, value)| misnamed(value, field, own, run, found)),
        _ => {}
    }
}

#[test]
fn every_example_names_another_program_as_a_founding_runs_it() {
    let run: BTreeSet<String> = pack::catalog::offers(founding::CATALOG)
        .unwrap()
        .into_iter()
        .map(|offer| offer.id)
        .collect();
    let mut wrong = Vec::new();
    for program in every() {
        let schema = borsh::to_vec(&founding::schema(program).unwrap()).unwrap();
        let interface = Interface::read(&schema).unwrap();
        let told = section(&interface, &founding::tools(program).unwrap()).unwrap();
        let told: Value = serde_json::from_slice(&told).unwrap();
        let own = format!("ducktape-industries/{program}");
        for side in ["ops", "queries"] {
            for (name, variant) in told[side].as_object().into_iter().flatten() {
                let mut found = Vec::new();
                misnamed(&variant["example"], "", &own, &run, &mut found);
                if !found.is_empty() {
                    wrong.push(format!("{program} {side} {name}: {found:?}"));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "an example is sent as it stands, so it names a program by its whole id: {wrong:#?}"
    );
}
