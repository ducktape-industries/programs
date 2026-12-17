use super::*;

fn row(item: &str) -> OpenItem {
    OpenItem {
        program: "notes".into(),
        item: item.into(),
        title: item.into(),
        favourite: false,
        place: 0,
        pushed: true,
    }
}

fn key(item: &str) -> String {
    open_key("notes", item)
}

fn loaded(values: Fields) -> Loaded {
    let mut members = BTreeMap::new();
    let mut stars = BTreeMap::new();
    let mut positions = BTreeMap::new();
    for (field, bytes) in values {
        if field.starts_with(MEMBER) {
            members.insert(field, methods::decode(&bytes).unwrap());
        } else if field.starts_with(STAR) {
            stars.insert(field, methods::decode(&bytes).unwrap());
        } else {
            assert!(field.starts_with(ORDER));
            positions.insert(field, methods::decode(&bytes).unwrap());
        }
    }
    Loaded::of(members, &stars, &positions)
}

fn seed() -> Fields {
    imports(
        ["a", "b", "c"]
            .into_iter()
            .map(|item| (key(item), row(item)))
            .collect(),
    )
}

fn apply(kept: &mut Fields, edits: Edits) {
    for (field, value) in edits {
        match value {
            Some(bytes) => {
                kept.insert(field, bytes);
            }
            None => {
                kept.remove(&field);
            }
        }
    }
}

#[test]
fn a_star_and_a_drag_change_disjoint_fields_even_for_equal_imported_positions() {
    let mut fields = seed();
    let Loaded { mut desk, open } = loaded(fields.clone());
    assert!(open.values().all(|item| !item.pushed));
    let mut rows = Rows {
        open,
        ..Rows::default()
    };
    let star = desk.edits(&rows, &rows.starred("notes", "c", ""));
    let place = desk.place(&mut rows, &key("c"), &key("a"));
    assert_eq!(star.keys().collect::<Vec<_>>(), [&field(STAR, &key("c"))]);
    assert_eq!(place.keys().collect::<Vec<_>>(), [&field(ORDER, &key("c"))]);
    apply(&mut fields, place);
    apply(&mut fields, star.clone());
    apply(&mut fields, star);
    let result = loaded(fields);
    assert!(result.open[&key("c")].favourite);
    assert!(result.open[&key("c")].place < result.open[&key("a")].place);
}

#[test]
fn a_late_drag_does_not_restore_a_removed_row_and_a_title_refresh_never_writes() {
    let mut fields = seed();
    let Loaded { mut desk, open } = loaded(fields.clone());
    let mut rows = Rows {
        open,
        ..Rows::default()
    };
    let mut refreshed = rows.open[&key("a")].clone();
    refreshed.title = "elsewhere".into();
    let title = Writes {
        open: vec![(key("a"), refreshed)],
        ..Writes::default()
    };
    assert!(desk.edits(&rows, &title).is_empty());
    let drag = desk.place(&mut rows, &key("b"), &key("a"));
    apply(&mut fields, desk.edits(&rows, &rows.removed(&key("b"))));
    apply(&mut fields, drag);
    assert!(!loaded(fields).open.contains_key(&key("b")));
}

#[test]
fn folding_a_starred_address_keeps_the_items_own_rank_and_does_not_replay_the_fold() {
    let mut fields = seed();
    let mut nested = row("b/2");
    nested.favourite = true;
    fields.extend(imports(BTreeMap::from([(key("b/2"), nested)])));
    let Loaded { mut desk, open } = loaded(fields.clone());
    let mut rows = Rows {
        open,
        ..Rows::default()
    };
    rows.heard_itemed(vec!["notes".into()]);
    let addresses = ["b", "b/2"].map(|address| methods::ItemOf {
        address: address.into(),
        item: "b".into(),
    });
    rows.items_told("notes", &addresses);
    let folded = rows.folded();
    let edits = desk.edits(&rows, &folded);
    assert!(!edits.contains_key(&field(ORDER, &key("b"))));
    assert!(!edits.contains_key(&field(MEMBER, &key("b"))));
    apply(&mut fields, edits);
    let loaded = loaded(fields);
    assert!(loaded.open[&key("b")].favourite);
    assert!(!loaded.open.contains_key(&key("b/2")));
    rows.open = loaded.open;
    assert!(rows.folded().is_empty());
}

#[test]
fn a_row_folded_from_a_former_id_keeps_the_rank_it_was_given() {
    let renamed = "ducktape-industries/chat";
    let mut fields = imports(BTreeMap::from([
        (
            open_key("chat", "a"),
            OpenItem {
                program: "chat".into(),
                ..row("a")
            },
        ),
        (
            key("b"),
            OpenItem {
                place: 1,
                ..row("b")
            },
        ),
        (
            open_key(renamed, "a"),
            OpenItem {
                program: renamed.into(),
                place: 2,
                ..row("a")
            },
        ),
    ]));
    let Loaded { mut desk, open } = loaded(fields.clone());
    let rows = Rows {
        open,
        ..Rows::default()
    };
    let now = BTreeMap::from([("chat".to_owned(), renamed.to_owned())]);
    let edits = desk.edits(&rows, &rows.renamed(&now));
    apply(&mut fields, edits);
    let result = loaded(fields);
    assert!(!result.open.contains_key(&open_key("chat", "a")));
    let a = &result.open[&open_key(renamed, "a")];
    assert!(a.place < result.open[&key("b")].place);
}
