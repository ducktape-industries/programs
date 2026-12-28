//! The Storage block by the keys and by a screen reader: where the keys stand after each press, and
//! what is said of a page that opened, a field that is wrong and a setting that was saved.
use super::super::heard::has_the_keys;
use super::*;

fn press(cx: &mut TestAppContext, key: &str) {
    cx.simulate_enter(key);
    cx.run_until_parked();
}

fn is_heard(cx: &TestAppContext, words: &str) -> bool {
    cx.heard().iter().any(|heard| heard.contains(words))
}

fn walk(cx: &mut TestAppContext, steps: &[(&str, &str)]) {
    for (pressed, holds) in steps {
        press(cx, pressed);
        let focused = cx.focused().and_then(view::wire::Node::identity);
        assert!(has_the_keys(cx, holds), "{pressed}: {focused:?}");
    }
}

#[test]
fn a_page_that_opens_takes_the_keys_and_gives_them_back_as_it_closes() {
    let (mut cx, _) = shown(listing(1, 10, 10));
    let there_and_back = [
        ("nodes-storage-r2", "nodes-storage-page-back"),
        ("nodes-storage-out", "nodes-storage-no"),
        ("nodes-storage-no", "nodes-storage-out"),
        ("nodes-storage-change", "nodes-storage-field-address"),
        ("nodes-storage-cancel", "nodes-storage-change"),
        ("nodes-storage-page-back", "nodes-storage-r2"),
        ("nodes-storage-add", "nodes-storage-cancel"),
        ("nodes-storage-cancel", "nodes-storage-add"),
        ("nodes-storage-add", "nodes-storage-name"),
    ];
    walk(&mut cx, &there_and_back);
}

#[test]
fn where_one_page_stands_alone_its_back_takes_the_keys() {
    let (mut cx, _) = shown(listing(1, 10, 10));
    cx.simulate_resize(567., 420.);
    cx.run_until_parked();
    press(&mut cx, "nodes-network");
    let there_and_back = [
        ("nodes-storage-r2", "nodes-storage-page-back"),
        ("nodes-storage-page-back", "nodes-storage-r2"),
    ];
    walk(&mut cx, &there_and_back);
}

#[test]
fn what_is_asked_before_a_vote_is_said_as_the_page_opens() {
    let (mut cx, _) = shown(listing(1, 10, 10));
    press(&mut cx, "nodes-storage-r2");
    press(&mut cx, "nodes-storage-out");
    let asked = format!("Take out r2? {}", words::taken_out_lost("r2", 10 * GB));
    assert!(is_heard(&cx, &asked), "{:?}", cx.heard());

    let (mut cx, _) = shown(listing(1, 10, 10));
    pick(&mut cx, "nodes-storage-copies", 0);
    assert!(has_the_keys(&cx, "nodes-storage-no"));
    let asked = format!(
        "{} {}",
        say!(keep_every_file_on_validators),
        words::fetches(10 * GB)
    );
    assert!(is_heard(&cx, &asked), "{:?}", cx.heard());
    walk(&mut cx, &[("nodes-storage-no", "nodes-storage-copies")]);
}

#[test]
fn a_rule_that_would_pass_at_once_takes_the_keys_to_its_question() {
    let (mut cx, _) = shown(with_second(listing(1, 10, 10), 10));
    pick(&mut cx, "nodes-storage-copies", 2);
    assert!(has_the_keys(&cx, "nodes-confirm-no"));
    walk(&mut cx, &[("nodes-confirm-no", "nodes-storage-copies")]);
}

#[test]
fn a_field_left_empty_is_said_and_takes_the_keys() {
    let (mut cx, _) = shown(empty());
    press(&mut cx, "nodes-storage-add");
    assert!(
        is_heard(&cx, say!(form_is_ready_to_fill)),
        "{:?}",
        cx.heard()
    );
    press(&mut cx, "nodes-storage-send");
    assert!(has_the_keys(&cx, "nodes-storage-field-address"));
    let why = words::not_filled("Address");
    assert!(is_heard(&cx, &why), "{:?}", cx.heard());
}

#[test]
fn settings_that_were_saved_are_said() {
    let (mut cx, _) = shown(listing(1, 10, 10));
    press(&mut cx, "nodes-storage-r2");
    press(&mut cx, "nodes-storage-change");
    press(&mut cx, "nodes-storage-send");
    assert!(is_heard(&cx, &words::saved("r2")), "{:?}", cx.heard());
}

#[test]
fn a_row_says_how_its_storage_does_and_who_runs_it() {
    let key = design::short_hex(&abi::hex(&node_key()));
    let run_by = format!("Bucket (R2, S3), run by node {}", design::spelled(&key));
    let says = |cx: &TestAppContext| {
        let aria = cx.interactivity("nodes-storage-r2").aria.clone();
        aria.description.map(|words| words.to_string())
    };
    let (cx, _) = shown(listing(1, 10, 10));
    let full = format!("{}. {run_by}. Has 10.0 GiB", say!(has_every_file));
    assert_eq!(says(&cx), Some(full));

    let mut world = listing(1, 10, 10);
    world.network.storages[0].1 = Some(Open::of(&Standing {
        said: 90,
        stopped: Some(REFUSED.into()),
    }));
    let (cx, _) = shown(world);
    let stopped = format!("{}. {REFUSED}. {run_by}. Has 10.0 GiB", say!(stopped));
    assert_eq!(says(&cx), Some(stopped));
}

#[test]
fn large_letters_cut_no_word_of_a_storage() {
    let (mut cx, _) = shown(listing(1, 6, 6));
    cx.simulate_resize(300., 420.);
    cx.run_until_parked();
    press(&mut cx, "nodes-network");
    let is_whole = |cx: &TestAppContext, words: &str| {
        let cut = cx.cut();
        !cut.iter().any(|line| line.contains(words))
    };
    assert!(is_whole(&cx, "run by node") && is_whole(&cx, "Has 6.0 GiB"));
}
