//! What a person who doesn't see the page hears of it, and how far the keys carry one who has no
//! mouse.
use super::allowed::running_files_waits;
use super::*;

const LIST: &str = "apps-list";

fn hears(cx: &TestAppContext, words: &str) -> bool {
    cx.heard().iter().any(|heard| heard.contains(words))
}

fn moves(cx: &mut TestAppContext, key: &str) {
    cx.simulate_focus(LIST);
    cx.simulate_key_down(LIST, key);
    cx.run_until_parked();
}

/// The core and its halo lead the list, then what is new.
fn to_crosspond(cx: &mut TestAppContext) {
    for _ in 0..3 {
        moves(cx, "down");
    }
}

#[test]
fn the_list_is_one_stop_and_an_arrow_shows_the_next_app_beside_it() {
    let mut cx = network(Network::default());
    let row = "app-ducktape-industries/crosspond";
    assert!(!cx.interactivity(row).aria.active_descendant);
    to_crosspond(&mut cx);
    assert!(cx.interactivity(row).aria.active_descendant);
    assert_eq!(cx.interactivity(row).aria.selected, Some(true));
    assert_eq!(
        cx.interactivity(row).aria.description.as_deref(),
        Some(format!("New version. {CROSSPOND_SAYS}").as_str())
    );
    cx.simulate_click("apps-update");
    cx.run_until_parked();
    assert_eq!(asked(&cx).len(), 1);
}

#[test]
fn on_a_phone_an_arrow_opens_nothing_and_enter_opens_the_app() {
    let mut cx = network(Network {
        touch: true,
        ..Network::default()
    });
    to_crosspond(&mut cx);
    assert!(cx.find("apps-detail").is_none(), "{:?}", cx.texts());
    moves(&mut cx, "enter");
    assert!(cx.find("apps-detail").is_some(), "{:?}", cx.texts());
}

#[test]
fn larger_letters_open_an_app_on_its_page_and_back_gives_the_keys_to_the_list() {
    let held = |cx: &TestAppContext, key: &str| {
        let held = cx.focused().and_then(view::wire::Node::identity);
        held.is_some() && held == cx.node(key).identity()
    };
    for width in [567., 353.] {
        let mut cx = network(Network::default());
        cx.simulate_resize(width, 420.);
        cx.run_until_parked();
        to_crosspond(&mut cx);
        assert!(cx.find("apps-detail").is_none(), "{width} wide");
        moves(&mut cx, "enter");
        assert!(cx.find("apps-detail").is_some(), "{width} wide");
        assert!(cx.find(LIST).is_none(), "{width} wide");
        assert!(held(&cx, "apps-app-page-back"), "{width} wide");
        press(&mut cx, "apps-app-page-back");
        assert!(held(&cx, LIST), "{width} wide");
        let left = "app-ducktape-industries/crosspond";
        assert!(
            cx.interactivity(left).aria.active_descendant,
            "{width} wide"
        );
    }
}

#[test]
fn on_a_page_of_its_own_the_head_alone_names_the_app_and_the_pane_leads_with_how_it_stands() {
    for touch in [true, false] {
        let mut cx = network(Network {
            touch,
            ..Network::default()
        });
        to_crosspond(&mut cx);
        moves(&mut cx, "enter");
        assert!(cx.find("app-detail-state").is_some(), "touch {touch}");
        assert_eq!(cx.find("apps-detail-title").is_none(), touch);
        if touch {
            for once in ["Crosspond", CROSSPOND] {
                let said = cx.texts().iter().filter(|text| *text == once).count();
                assert_eq!(said, 1, "{once}: {:?}", cx.texts());
            }
        }
    }
}

#[test]
fn a_search_says_how_many_rows_it_leaves() {
    let mut cx = network(Network::default());
    types(&mut cx, "apps-search", "crosspond");
    assert!(hears(&cx, "1 row matches"), "{:?}", cx.heard());
    types(&mut cx, "apps-search", "halo");
    assert!(cx.find("the-halo").is_some(), "{:?}", cx.texts());
    has_none(&cx, &["the-core"]);
    types(&mut cx, "apps-search", "zzz");
    assert!(hears(&cx, "Nothing here matches"), "{:?}", cx.heard());
    has_none(&cx, &[LIST]);
    types(&mut cx, "apps-search", "");
    assert!(cx.find("app-identity").is_some(), "{:?}", cx.texts());
}

#[test]
fn the_filter_counts_the_nodes_among_what_runs() {
    let mut cx = network(Network::default());
    reads(&cx, &["All 7", "Running 5", "To add 2"]);
    press(&mut cx, "apps-to-add");
    has_none(&cx, &["the-core", "app-identity"]);
    assert!(cx.find("app-programs").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_press_says_what_was_asked_and_a_refusal_says_why() {
    let why = "request stands already";
    for is_refused in [false, true] {
        let mut cx = network(running_files_waits());
        if is_refused {
            let refusal = format!("one {why}");
            cx.host().refuse::<Submit<Valset>>("wrong_state", &refusal);
        }
        press(&mut cx, "app-files");
        press(&mut cx, "apps-allow");
        let words = match is_refused {
            true => why,
            false => "Vote started: allow Files on a node",
        };
        assert!(hears(&cx, words), "{:?}", cx.heard());
    }
}

#[test]
fn an_apps_code_is_read_in_letters() {
    let mut cx = network(Network::default());
    press(&mut cx, "app-files");
    press(&mut cx, "apps-code");
    let live = code(LIVE);
    let line = format!("apps-code-Live code-{live}");
    let aria = cx.interactivity(&line).aria.clone();
    assert_eq!(aria.label.as_deref(), Some("Copy Live code"));
    let read = design::spelled(&live);
    assert_eq!(aria.description.as_deref(), Some(read.as_str()));
}

#[test]
fn a_press_on_an_apps_code_copies_the_whole_of_it() {
    let mut cx = network(Network::default());
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    press(&mut cx, "app-files");
    press(&mut cx, "apps-code");
    let live = code(LIVE);
    press(&mut cx, &format!("apps-code-Live code-{live}"));
    assert_eq!(cx.host().requests::<ClipboardWrite>(), vec![live]);
}
