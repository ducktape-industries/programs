use files::delivery::{Admission, Personal, State};

use super::envelope::Keys;
use super::*;

fn device(name: &[u8]) -> Admission {
    Admission {
        signer: name.to_vec(),
        generation: 1,
    }
}

fn declared() -> Declared {
    Declared::new(vec![
        field("emoji/tone", Kind::Number),
        children("desk/", Kind::Flag),
    ])
    .unwrap()
}

fn number(value: u64) -> Value {
    Some(borsh::to_vec(&value).unwrap())
}

fn flag(value: bool) -> Value {
    Some(borsh::to_vec(&value).unwrap())
}

fn entry(key: &str, kind: Kind) -> Entry {
    Entry {
        key: key.into(),
        kind,
    }
}

#[test]
fn a_declaration_refuses_empty_overlapping_or_open_ended_families() {
    assert!(Declared::new(vec![field("", Kind::Flag)]).is_err());
    assert!(Declared::new(vec![field("a", Kind::Flag), field("a", Kind::Text)]).is_err());
    assert!(Declared::new(vec![children("desk", Kind::Flag)]).is_err());
    assert!(
        Declared::new(vec![
            children("desk/", Kind::Flag),
            field("desk/a", Kind::Flag)
        ])
        .is_err()
    );
    assert!(Declared::new(vec![field("a", Kind::Flag).joins_with("b")]).is_err());
    let declared = declared();
    assert_eq!(declared.entry("desk/a"), Some(entry("desk/a", Kind::Flag)));
    assert_eq!(declared.entry("desk/a/b"), None);
    assert_eq!(declared.entry("theme"), None);
}

#[test]
fn an_edit_refuses_an_undeclared_field_or_a_value_of_another_kind() {
    let mut values = Values::default();
    let declared = declared();
    let theme = [("theme".to_owned(), flag(true))];
    assert!(values.keep(&declared, Write::Edit, theme).is_err());
    let text = [(
        "emoji/tone".to_owned(),
        Some(borsh::to_vec("light").unwrap()),
    )];
    assert!(values.keep(&declared, Write::Edit, text).is_err());
    assert_eq!(values, Values::default());
}

#[test]
fn this_devices_first_values_never_replace_what_the_account_already_holds() {
    let declared = declared();
    let mut values = Values::default();
    let held = Arrived::from([(
        "id1".to_owned(),
        Some((entry("emoji/tone", Kind::Number), number(3))),
    )]);
    assert_eq!(
        values.arrive(&declared, 4, held, None),
        vec!["emoji/tone".to_owned()]
    );
    let first = [
        ("emoji/tone".to_owned(), number(1)),
        ("desk/a".to_owned(), flag(true)),
    ];
    let changed = values.keep(&declared, Write::Offer, first).unwrap();
    assert_eq!(changed, vec!["desk/a".to_owned()]);
    assert_eq!(values.value(&declared, "emoji/tone"), number(3));
    let batch = values.stage(device(b"phone"), 0, 10).unwrap().unwrap();
    assert_eq!(batch.mode, WriteMode::Initial);
    assert_eq!(
        batch
            .values
            .keys()
            .map(|e| e.key.as_str())
            .collect::<Vec<_>>(),
        ["desk/a"]
    );
}

#[test]
fn fields_that_join_together_give_way_together_to_an_account_that_keeps_one_of_them() {
    let declared = Declared::new(vec![
        children("row/", Kind::Flag),
        children("star/", Kind::Flag).joins_with("row/"),
        field("emoji/tone", Kind::Number),
    ])
    .unwrap();
    let mut values = Values::default();
    let set = [
        ("star/walk".to_owned(), flag(true)),
        ("emoji/tone".to_owned(), number(1)),
    ];
    values.keep(&declared, Write::Edit, set).unwrap();
    values.start_joining(false);
    let held = Arrived::from([(
        "id1".to_owned(),
        Some((entry("row/plan", Kind::Flag), flag(true))),
    )]);
    values.arrive(&declared, 1, held, None);
    values.join(&declared);
    assert_eq!(values.found_at_joining("row/"), Some(true));
    assert_eq!(values.found_at_joining("emoji/tone"), Some(false));
    assert!(values.keys(&declared, "star/").is_empty());
    assert_eq!(values.value(&declared, "emoji/tone"), number(1));
    let first = [("star/walk".to_owned(), flag(true))];
    let changed = values.keep(&declared, Write::Offer, first).unwrap();
    assert_eq!(changed, Vec::<String>::new());
}

#[test]
fn a_family_was_kept_from_its_first_value_on_whatever_became_of_it_since() {
    let declared = declared();
    let mut values = Values::default();
    let tone = [("emoji/tone".to_owned(), number(5))];
    values.keep(&declared, Write::Edit, tone).unwrap();
    assert!(!values.has_ever_kept("desk/"));
    let row = [("desk/a".to_owned(), flag(true))];
    values.keep(&declared, Write::Edit, row).unwrap();
    assert!(values.has_ever_kept("desk/"));
    let gone = [("desk/a".to_owned(), None)];
    values.keep(&declared, Write::Edit, gone).unwrap();
    let batch = values.stage(device(b"laptop"), 0, 10).unwrap().unwrap();
    assert!(values.has_ever_kept("desk/"), "while its removal flies");
    values.arrive(&declared, 1, Arrived::new(), Some(&batch));
    assert!(values.keys(&declared, "desk/").is_empty());
    assert!(values.has_ever_kept("desk/"), "and once it landed");

    let mut another = Values::default();
    let removal = Some((entry("desk/a", Kind::Flag), None));
    let held = Arrived::from([("id1".to_owned(), removal)]);
    another.arrive(&declared, 1, held, None);
    assert!(another.has_ever_kept("desk/"), "on every device");
}

#[test]
fn an_edit_stays_visible_while_its_batch_flies_and_lands_as_the_received_value() {
    let declared = declared();
    let mut values = Values::default();
    let edit = [("emoji/tone".to_owned(), number(5))];
    values.keep(&declared, Write::Edit, edit).unwrap();
    let batch = values.stage(device(b"laptop"), 7, 10).unwrap().unwrap();
    assert_eq!((batch.sequence, batch.mode), (8, WriteMode::Edit));
    assert_eq!(
        values.stage(device(b"laptop"), 7, 10).unwrap(),
        Some(batch.clone())
    );
    assert_eq!(values.value(&declared, "emoji/tone"), number(5));
    let landed = Arrived::from([(
        "id1".to_owned(),
        Some((entry("emoji/tone", Kind::Number), number(5))),
    )]);
    assert!(values.arrive(&declared, 9, landed, Some(&batch)).is_empty());
    assert_eq!(values.flight(), None);
    assert_eq!(values.through(), 9);
    assert_eq!(values.value(&declared, "emoji/tone"), number(5));
    assert_eq!(values.stage(device(b"laptop"), 8, 10).unwrap(), None);
}

#[test]
fn another_devices_change_and_removal_reach_this_device_by_their_file_id() {
    let declared = declared();
    let mut values = Values::default();
    let added = Arrived::from([(
        "id1".to_owned(),
        Some((entry("desk/a", Kind::Flag), flag(true))),
    )]);
    assert_eq!(
        values.arrive(&declared, 1, added, None),
        vec!["desk/a".to_owned()]
    );
    assert_eq!(
        values.keys(&declared, "desk/"),
        ["desk/a".to_owned()].into()
    );
    let removed = Arrived::from([("id1".to_owned(), None)]);
    assert_eq!(
        values.arrive(&declared, 2, removed, None),
        vec!["desk/a".to_owned()]
    );
    assert!(values.keys(&declared, "desk/").is_empty());
    let stranger = Arrived::from([(
        "id2".to_owned(),
        Some((entry("theme", Kind::Flag), flag(true))),
    )]);
    assert!(values.arrive(&declared, 3, stranger, None).is_empty());
    assert!(values.keys(&declared, "").is_empty());
}

#[test]
fn a_batch_another_registration_staged_returns_to_the_queue_when_released() {
    let declared = declared();
    let mut values = Values::default();
    values
        .keep(&declared, Write::Edit, [("desk/a".to_owned(), flag(true))])
        .unwrap();
    let batch = values.stage(device(b"old"), 0, 10).unwrap().unwrap();
    values.release(&batch);
    assert_eq!(values.flight(), None);
    let again = values.stage(device(b"new"), 3, 10).unwrap().unwrap();
    assert_eq!(
        (again.sequence, again.device.signer.as_slice()),
        (4, &b"new"[..])
    );
    assert_eq!(again.values, batch.values);
}

#[test]
fn a_batch_carries_at_most_its_limit_and_the_rest_waits_for_the_next() {
    let declared = declared();
    let mut values = Values::default();
    let edits = ["desk/a", "desk/b", "desk/c"].map(|key| (key.to_owned(), flag(true)));
    values.keep(&declared, Write::Edit, edits).unwrap();
    let first = values.stage(device(b"laptop"), 0, 2).unwrap().unwrap();
    assert_eq!(first.values.len(), 2);
    let landed = first
        .values
        .iter()
        .enumerate()
        .map(|(n, (entry, value))| (format!("id{n}"), Some((entry.clone(), value.clone()))));
    assert!(
        values
            .arrive(&declared, 1, landed.collect(), Some(&first))
            .is_empty()
    );
    let second = values.stage(device(b"laptop"), 1, 2).unwrap().unwrap();
    assert_eq!(
        second
            .values
            .keys()
            .map(|e| e.key.as_str())
            .collect::<Vec<_>>(),
        ["desk/c"]
    );
    assert!(values.stage(device(b"laptop"), 1, 0).is_ok());
}

fn arrived(rows: &[(&str, Value)]) -> Arrived {
    let rows = rows.iter().map(|(key, value)| {
        let row = (entry(key, Kind::Flag), value.clone());
        (format!("id of {key}"), Some(row))
    });
    rows.collect()
}

fn set(rows: &[(&str, Value)]) -> Vec<(String, Value)> {
    let rows = rows.iter();
    rows.map(|(key, value)| ((*key).to_owned(), value.clone()))
        .collect()
}

fn staged(values: &mut Values) -> Option<(WriteMode, Vec<String>)> {
    let batch = values.stage(device(b"phone"), 0, 10).unwrap()?;
    let keys = batch.values.into_keys().map(|entry| entry.key);
    Some((batch.mode, keys.collect()))
}

#[test]
fn a_device_that_joins_lets_go_of_what_it_set_beside_a_field_the_account_keeps() {
    let declared = declared();
    let mut values = Values::default();
    values.start_joining(false);
    let own = set(&[("desk/a", flag(false)), ("desk/own", flag(true))]);
    values.keep(&declared, Write::Edit, own).unwrap();
    let tone = [("emoji/tone".to_owned(), number(1))];
    values.keep(&declared, Write::Edit, tone).unwrap();
    let account = arrived(&[("desk/a", flag(true)), ("desk/gone", None)]);
    values.arrive(&declared, 3, account, None);
    let seen = set(&[("desk/a", None)]);
    values.keep(&declared, Write::Edit, seen).unwrap();
    values.join(&declared);
    assert!(values.keys(&declared, "desk/").is_empty());
    assert_eq!(values.value(&declared, "emoji/tone"), number(1));
    let shared = vec!["desk/a".to_owned(), "emoji/tone".to_owned()];
    assert_eq!(staged(&mut values), Some((WriteMode::Edit, shared)));
}

#[test]
fn a_device_an_earlier_build_kept_values_on_has_joined_if_it_ever_published() {
    let declared = declared();
    let kept = || {
        let mut values = Values::default();
        let own = set(&[("desk/a", flag(false)), ("desk/own", flag(true))]);
        values.arrive(&declared, 3, arrived(&[("desk/a", flag(true))]), None);
        values.keep(&declared, Write::Edit, own).unwrap();
        values
    };
    let mut published = kept();
    published.start_joining(true);
    published.join(&declared);
    let own = vec!["desk/a".to_owned(), "desk/own".to_owned()];
    assert_eq!(published.found_at_joining("desk/"), Some(false));
    assert_eq!(staged(&mut published), Some((WriteMode::Edit, own)));

    let mut never = kept();
    never.start_joining(false);
    never.join(&declared);
    assert_eq!(never.found_at_joining("desk/"), Some(true));
    assert_eq!(never.value(&declared, "desk/a"), flag(true));
    assert_eq!(staged(&mut never), None);
}

#[test]
fn an_added_value_gives_way_to_the_accounts_and_an_edit_does_not() {
    let declared = declared();
    let mut values = Values::default();
    values.start_joining(true);
    let had = arrived(&[("desk/held", flag(true)), ("desk/gone", None)]);
    values.arrive(&declared, 1, had, None);
    let rows = [
        "desk/held",
        "desk/gone",
        "desk/new",
        "desk/late",
        "desk/set",
    ];
    let added = rows.map(|key| (key.to_owned(), flag(false)));
    values.keep(&declared, Write::Add, added).unwrap();
    let edited = set(&[("desk/set", flag(false))]);
    values.keep(&declared, Write::Edit, edited).unwrap();
    let late = arrived(&[("desk/late", flag(true)), ("desk/set", flag(true))]);
    values.arrive(&declared, 2, late, None);
    assert_eq!(values.value(&declared, "desk/held"), flag(true));
    assert_eq!(values.value(&declared, "desk/late"), flag(true));
    let shared = ["desk/gone", "desk/new", "desk/set"].map(str::to_owned);
    assert_eq!(
        staged(&mut values),
        Some((WriteMode::Edit, shared.to_vec()))
    );
}

fn keys(epoch: u64, rotation_needed: bool) -> Keys {
    Keys {
        network: b"testnet-0a1b2c3d".to_vec(),
        state: State {
            folder: "/home/ada/Personal-chat".into(),
            personal: Personal {
                account: 1,
                epoch,
                verifier: vec![1],
            },
            rotation_needed,
        },
        keys: (0..=epoch).map(|at| (at, [at as u8 + 1; 32])).collect(),
    }
}

fn sealed(keys: &Keys, seed: u8, contents: &[u8]) -> Row {
    let rows = [(b"a place".to_vec(), contents.to_vec())];
    keys.seal_rows([seed; 32], rows).unwrap().remove(0)
}

#[test]
fn a_thing_has_one_name_whichever_device_seals_it_and_a_name_of_its_own() {
    let first = keys(0, false);
    let (row, again) = (sealed(&first, 1, b"12"), sealed(&first, 3, b"12"));
    assert_eq!(row.id, again.id);
    assert_ne!(row.sealed, again.sealed);
    let two = [(b"a".to_vec(), Vec::new()), (b"b".to_vec(), Vec::new())];
    let two = first.seal_rows([4; 32], two).unwrap();
    assert_ne!(two[0].id, two[1].id);
}

#[test]
fn a_device_that_left_makes_out_no_name_made_since() {
    let (left, next) = (keys(0, false), keys(1, false));
    let (before, after) = (sealed(&left, 1, b"12"), sealed(&next, 2, b"30"));
    let names = left.row_names(b"a place").unwrap();
    assert_eq!(names, [before.id]);
    assert!(!names.contains(&after.id));
    let whole = next.row_names(b"a place").unwrap();
    assert_eq!(
        whole,
        [after.id, before.id],
        "the name it has now comes first"
    );
    assert_eq!(next.open_row(&before).unwrap(), b"12");
    assert_eq!(next.open_row(&after).unwrap(), b"30");
}

#[test]
fn a_row_opens_only_as_the_row_it_was_sealed_as_and_waits_for_the_key_it_is_under() {
    let (first, next) = (keys(0, false), keys(1, false));
    let row = sealed(&next, 1, b"12");
    assert_eq!(first.open_row(&row), Err(Unopened::Newer));
    let elsewhere = Row {
        id: [9; 32],
        ..row.clone()
    };
    assert_eq!(next.open_row(&elsewhere), Err(Unopened::Foreign));
    let mut stranger = keys(1, false);
    stranger.keys.insert(1, [7; 32]);
    assert_eq!(stranger.open_row(&row), Err(Unopened::Foreign));
    let nothing = Row {
        sealed: b"nothing they wrote".to_vec(),
        ..row
    };
    assert_eq!(next.open_row(&nothing), Err(Unopened::Foreign));
}
