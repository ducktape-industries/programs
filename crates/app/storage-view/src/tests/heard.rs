//! Storage by the keys and by a screen reader: where the keys stand after each press, and what is said of a page that
//! opened, a field that is wrong and a setting that was saved.
use blobs_contract::storage::Standing;
use setting_view::testing::hears;

use super::*;

const BACK: &str = "setting-page-back";

fn enter(cx: &mut TestAppContext, key: &str) {
    cx.simulate_enter(key);
    cx.run_until_parked();
}

fn has_the_keys(cx: &TestAppContext, key: &str) -> bool {
    let held = cx.focused().and_then(view::wire::Node::identity);
    held.is_some() & (held == cx.node(key).identity())
}

fn walk(cx: &mut TestAppContext, steps: &[(&str, &str)]) {
    for (pressed, holds) in steps {
        enter(cx, pressed);
        let focused = cx.focused().and_then(view::wire::Node::identity);
        assert!(has_the_keys(cx, holds), "{pressed}: {focused:?}");
    }
}

#[test]
fn a_page_that_opens_takes_the_keys_and_gives_them_back_as_it_closes() {
    let (mut cx, _, _) = shown(listing(1, 10, 10));
    let there_and_back = [
        ("storage-row-r2", BACK),
        ("storage-out", BACK),
        (BACK, "storage-out"),
        ("storage-change", "storage-field-address"),
        ("storage-cancel", "storage-change"),
        (BACK, "storage-row-r2"),
        ("storage-add", "storage-name"),
        ("storage-cancel", "storage-add"),
    ];
    walk(&mut cx, &there_and_back);
}

#[test]
fn what_is_asked_before_a_change_is_said_as_the_page_opens() {
    let (mut cx, _, _) = shown(listing(1, 10, 10));
    enter(&mut cx, "storage-row-r2");
    enter(&mut cx, "storage-out");
    let lost = words::taken_out_lost("r2", 10 * GB);
    hears(&cx, &format!("Take out r2? {lost}"));

    let (mut cx, _, _) = shown(listing(1, 10, 10));
    pick(&mut cx, "storage-copies", 0);
    assert!(has_the_keys(&cx, BACK), "{:?}", cx.texts());
    let title = say!(keep_every_file_on_validators);
    hears(&cx, &format!("{title} {}", words::fetches(10 * GB)));
    walk(&mut cx, &[(BACK, "storage-copies")]);
}

#[test]
fn a_field_left_empty_is_said_and_takes_the_keys() {
    let (mut cx, _, _) = shown(empty());
    enter(&mut cx, "storage-add");
    cx.simulate_input("storage-name", "r2");
    enter(&mut cx, "storage-send");
    assert!(has_the_keys(&cx, "storage-field-address"));
    hears(&cx, &say!(title_is_not_filled_in, title = "Address"));
}

#[test]
fn settings_that_were_saved_are_said() {
    let (mut cx, _, _) = shown(listing(1, 10, 10));
    for pressed in ["storage-row-r2", "storage-change", "storage-send"] {
        enter(&mut cx, pressed);
    }
    hears(&cx, &say!(settings_of_name_saved, name = "r2"));
}

#[test]
fn a_row_says_how_its_storage_does_and_who_runs_it() {
    let key = design::short_hex(&abi::hex(&node_key()));
    let run_by = format!("Bucket (R2, S3), run by computer {}", design::spelled(&key));
    let says = |cx: &TestAppContext| {
        let described = cx.interactivity("storage-row-r2").aria.description.as_ref();
        described.map(|words| words.to_string())
    };
    let (cx, _, _) = shown(listing(1, 10, 10));
    let full = format!("{}. {run_by}. Has 10.0 GiB", say!(has_every_file));
    assert_eq!(says(&cx), Some(full));

    let mut world = listing(1, 10, 10);
    world.network.storages[0].1 = Some(Open::of(&Standing {
        said: 90,
        stopped: Some(REFUSED.into()),
    }));
    let (cx, _, _) = shown(world);
    let stopped = format!("{}. {REFUSED}. {run_by}. Has 10.0 GiB", say!(stopped));
    assert_eq!(says(&cx), Some(stopped));
}

#[test]
fn large_letters_cut_no_word_of_a_storage() {
    let (mut cx, _, _) = shown(listing(1, 6, 6));
    cx.simulate_resize(300., 420.);
    cx.run_until_parked();
    let cut = cx.cut();
    for words in ["run by computer", "Has 6.0 GiB"] {
        assert!(!cut.iter().any(|line| line.contains(words)), "{cut:?}");
    }
}
