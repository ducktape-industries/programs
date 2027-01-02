//! The apps a network made itself: apart from those that are offered here, changed alone by whoever
//! holds them and asked for by anyone else, while what comes from outside goes its own way.
use view::methods::{FilePick, FileRead, Picked};

use super::*;

/// An app the reader made here, by the code it runs, the one before it and the one a put file has.
const STOCK: &str = "cornershop/stock";
const STOCK_NOW: u8 = 60;
const STOCK_BEFORE: u8 = 61;
const STOCK_NEXT: u8 = 7;
/// One that Eddy made here.
const SHIFTS: &str = "cornershop/shifts";
const EDDY: u64 = 1;
/// One that is not here yet, whose name nobody holds.
const GIFTS: &str = "cornershop/gift-cards";

const NOT_WHILE_IT_CHANGES: [&str; 3] = ["apps-choose-file", "apps-undo", "apps-remove"];

pub(super) fn is_own(name: &str) -> bool {
    [STOCK, SHIFTS].contains(&name)
}

pub(super) fn is_new(name: &str) -> bool {
    name == GIFTS
}

pub(super) fn holder_of(name: &str) -> Option<Holder> {
    match name {
        STOCK => Some(Holder::Account(READER)),
        SHIFTS => Some(Holder::Account(EDDY)),
        _ => None,
    }
}

fn commit_of(code_asked: &str) -> Option<&'static str> {
    let commits = [
        (STOCK_NOW, "3f2a91c04d"),
        (STOCK_BEFORE, "c81e07d55a"),
        (STOCK_NEXT, "9d04c2e71b"),
    ];
    let mut commits = commits.into_iter();
    let (_, commit) = commits.find(|(byte, _)| code_asked == code(*byte))?;
    Some(commit)
}

pub(super) fn manifest_of(code_asked: &str) -> Option<Vec<u8>> {
    let says = r#"{"of":"stock/manifest","texts":[]}"#;
    commit_of(code_asked).map(|_| manifest("Stock", "What is on the shelves.", says))
}

pub(super) fn source_of(code_asked: &str) -> Option<Vec<u8>> {
    let source = commit_of(code_asked).map(|commit| program::source::Source {
        repo: "shop-apps".to_owned(),
        commit: commit.to_owned(),
    });
    source.map(|source| abi::encode(&source))
}

fn shop() -> Network {
    Network {
        runs: vec![
            ("identity", 5),
            (CROSSPOND, 6),
            (CHAT, 8),
            (STOCK, 3),
            (SHIFTS, 4),
        ],
        ran: vec![(STOCK, STOCK_NOW, STOCK_BEFORE)],
        ..Network::default()
    }
}

/// The shop, whose reader has the next version of Stock at hand.
pub(super) fn with_a_new_stock() -> Network {
    Network {
        otherwise: |cx| has_a_file(cx, "stock.wasm", app(STOCK)),
        ..shop()
    }
}

/// A file of code that has `sections` in it, as a build writes them.
fn module(sections: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let leb = |mut len: usize| {
        let mut bytes = Vec::new();
        while len > 0x7f {
            bytes.push((len & 0x7f) as u8 | 0x80);
            len >>= 7;
        }
        bytes.push(len as u8);
        bytes
    };
    let mut file = program::section::MODULE.to_vec();
    for (name, holds) in sections {
        let named = [leb(name.len()), name.as_bytes().to_vec()].concat();
        file.push(program::section::CUSTOM);
        file.extend(leb(named.len() + holds.len()));
        file.extend([named, holds.clone()].concat());
    }
    file
}

/// The code of an app that states `id`.
fn app(id: &str) -> Vec<u8> {
    let stated = Stated {
        id: Some(id.to_owned()),
        ..Stated::default()
    };
    module(&[(requires::SECTION, requires::write(&stated))])
}

fn has_a_file(cx: &TestAppContext, name: &'static str, holds: Vec<u8>) {
    let picked = Picked {
        file: 9,
        name: name.into(),
        size: holds.len() as u64,
    };
    cx.host()
        .handle::<FilePick>(move |_| Ok(vec![picked.clone()]));
    cx.host().handle::<FileRead>(move |asked| {
        let from = asked.offset as usize;
        Ok(holds[from..from + asked.len as usize].to_vec())
    });
}

fn opens_app(cx: &mut TestAppContext, app: &str) {
    press(cx, &format!("app-{app}"));
}

fn chooses_stock(cx: &mut TestAppContext) {
    has_a_file(cx, "stock.wasm", app(STOCK));
    opens_app(cx, STOCK);
    press(cx, "apps-choose-file");
}

/// What the reader sent to change what runs, with nobody asked.
fn sent_alone(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Programs>>()
}

fn alone(step: Step) -> Op {
    Op::Schedule {
        blocks: NOTICE,
        changes: vec![step],
    }
}

fn over_stock(code: u8) -> Step {
    Step {
        expected: Some(blob(STOCK_NOW)),
        ..to(STOCK, code, 3)
    }
}

fn takes_off(app: &str, runs: u8) -> Step {
    Step {
        change: Change::Remove(app.to_owned()),
        expected: Some(blob(runs)),
        after: Vec::new(),
    }
}

fn place_of(cx: &TestAppContext, text: &str) -> usize {
    let texts = cx.texts();
    let place = texts.iter().position(|shown| shown == text);
    place.unwrap_or_else(|| panic!("{text}: {texts:?}"))
}

#[test]
fn what_a_network_made_itself_stands_over_what_is_offered() {
    for touch in [false, true] {
        let cx = network(Network { touch, ..shop() });
        reads(
            &cx,
            &["Made here", "Stock", "What is on the shelves.", "Shifts"],
        );
        assert!(place_of(&cx, "Made here") < place_of(&cx, "Stock"));
        assert!(place_of(&cx, "Stock") < place_of(&cx, "Computers"));
        assert!(place_of(&cx, "Computers") < place_of(&cx, "Accounts"));
    }
    let cx = network(Network::default());
    assert!(!cx.has_text("Made here"), "{:?}", cx.texts());
}

#[test]
fn where_nothing_is_offered_nobody_can_tell_whose_an_app_is() {
    let cx = network(Network {
        otherwise: |cx| {
            cx.host()
                .refuse::<Tells<tells::Catalog>>(refusal::UNKNOWN_REQUEST, "no such method");
        },
        ..shop()
    });
    reads(&cx, &["Stock (cornershop/stock)"]);
    assert!(!cx.has_text("Made here"), "{:?}", cx.texts());
}

#[test]
fn while_one_part_of_what_is_offered_is_unread_nobody_can_tell_whose_an_app_is() {
    let followed = |otherwise: fn(&TestAppContext)| {
        let board = releases::noted(3, releases::new_code("mallard/board", LIVE), "Pins stay.");
        let sent = Releases {
            arrivals: vec![board],
            ..Releases::default()
        };
        network(Network {
            runs: vec![
                ("identity", 5),
                (CROSSPOND, 6),
                (release::PROGRAM, releases::RELEASE_RUNS),
                ("mallard/board", 8),
                (STOCK, 3),
            ],
            otherwise,
            ..releases::on_release(sent)
        })
    };
    let cx = followed(|_| {});
    reads(&cx, &["Made here"]);
    assert!(place_of(&cx, "Stock") < place_of(&cx, "Computers"));
    let boards = |cx: &TestAppContext| cx.find("app-mallard/board").is_some();
    assert!(boards(&cx), "{:?}", cx.texts());

    let no_catalog = followed(|cx| {
        cx.host()
            .refuse::<Tells<tells::Catalog>>("internal", "the node is busy");
    });
    let no_release = followed(|cx| {
        cx.host()
            .refuse::<Asked<Release>>("internal", "release is behind");
    });
    for cx in [no_catalog, no_release] {
        assert!(boards(&cx), "{:?}", cx.texts());
        assert!(!cx.has_text("Made here"), "{:?}", cx.texts());
    }
}

#[test]
fn an_app_named_as_another_publishers_by_its_network_alone_is_still_theirs() {
    let cx = network(Network {
        runs: vec![("identity", 5), ("mallard/chat", 8)],
        renames: vec![(CHAT, "mallard/chat")],
        ..Network::default()
    });
    assert!(!cx.has_text("Made here"), "{:?}", cx.texts());
}

#[test]
fn its_pane_says_what_runs_who_put_it_on_and_what_ran_before() {
    for touch in [false, true] {
        let mut cx = network(Network { touch, ..shop() });
        opens_app(&mut cx, STOCK);
        reads(
            &cx,
            &[
                "Versions",
                "Today, 3:39 PM",
                "by tech · shop-apps, commit 3f2a91c",
                "Runs now",
                "The version before",
                "shop-apps, commit c81e07d",
                "Go back to this",
                "Who looks after it",
                "You. You change it by yourself, and anyone else has to ask.",
                "Everything it keeps is deleted with it, and nothing brings that back.",
                "Remove Stock",
            ],
        );
    }
}

#[test]
fn a_new_version_goes_on_from_a_file_with_nobody_asked() {
    for touch in [false, true] {
        let (mut cx, chain) = on_chain(Network { touch, ..shop() });
        chooses_stock(&mut cx);
        reads(
            &cx,
            &[
                "New version",
                "shop-apps, commit 9d04c2e",
                "It fits what runs here. Everything Stock keeps stays, and the version that runs now can come back later.",
                "Update",
            ],
        );
        has_none(&cx, &NOT_WHILE_IT_CHANGES);
        assert!(sent_alone(&cx).is_empty(), "a file chosen changes nothing");

        press(&mut cx, "apps-update-checked");
        assert_eq!(sent_alone(&cx), [alone(over_stock(STOCK_NEXT))]);
        assert!(started(&cx).is_empty());
        cx.host().landed();
        cx.run_until_parked();
        reads(&cx, &["Updating", "Until then it runs as it does now."]);
        has_none(&cx, &NOT_WHILE_IT_CHANGES);

        comes(&mut cx, &chain, LANDS);
        reads(
            &cx,
            &[
                "by tech · shop-apps, commit 9d04c2e",
                "shop-apps, commit 3f2a91c",
                "Go back to this",
            ],
        );
    }
}

#[test]
fn a_file_is_left_with_nothing_sent() {
    let mut cx = network(shop());
    chooses_stock(&mut cx);
    press(&mut cx, "apps-leave-file");
    reads(&cx, &["Go back to this", "Update from a file…"]);
    has_none(&cx, &["apps-update-checked", "apps-leave-file"]);
    assert!(sent_alone(&cx).is_empty());
    assert!(started(&cx).is_empty());
}

#[test]
fn a_file_that_is_no_version_of_the_app_never_reaches_the_network() {
    let screen = manifest("Stock", "", "");
    let files = [
        (
            "notes.txt",
            b"bread, milk".to_vec(),
            "notes.txt is not an app. An app is one .wasm file.",
        ),
        (
            "empty.wasm",
            module(&[]),
            "empty.wasm is not an app. An app is one .wasm file.",
        ),
        (
            "shifts.wasm",
            app(SHIFTS),
            "shifts.wasm is the app cornershop/shifts, not Stock.",
        ),
        (
            "page.wasm",
            module(&[(program::view::MANIFEST_SECTION, screen)]),
            "page.wasm does not say which app it is, so nobody can tell whether it is Stock.",
        ),
    ];
    for (name, holds, says) in files {
        let mut cx = network(shop());
        has_a_file(&cx, name, holds);
        opens_app(&mut cx, STOCK);
        press(&mut cx, "apps-choose-file");
        reads(&cx, &[says, "Update from a file…"]);
        assert!(cx.host().requests::<OpPut>().is_empty(), "{name}");
    }
}

#[test]
fn the_file_of_the_version_that_runs_is_no_new_one() {
    let mut cx = network(Network {
        otherwise: |cx| {
            cx.host()
                .ends::<OpPut>(|_| Ok(Putting::Held(vec![[STOCK_NOW; 32]])));
        },
        ..shop()
    });
    chooses_stock(&mut cx);
    reads(&cx, &["This is the version that runs now."]);
    has_none(&cx, &["apps-update-checked", "apps-leave-file"]);
}

#[test]
fn a_change_the_network_refused_says_why_beside_its_file() {
    let (mut cx, chain) = on_chain(shop());
    chooses_stock(&mut cx);
    press(&mut cx, "apps-update-checked");
    chain.borrow_mut().waiting.clear();
    let refused = (STOCK, STOCK_NEXT, "its code does not load");
    chain.borrow_mut().refused.push(refused);
    comes(&mut cx, &chain, LANDS);
    reads(
        &cx,
        &[
            "Not updated",
            "It was not updated, and runs as it did before.",
        ],
    );
    press(&mut cx, "apps-leave-file");
    has_none(&cx, &["apps-did-not-change"]);
    reads(&cx, &["Running", "Update from a file…"]);
}

#[test]
fn going_back_is_one_press_and_the_file_puts_that_update_on_again() {
    let (mut cx, chain) = on_chain(shop());
    opens_app(&mut cx, STOCK);
    press(&mut cx, "apps-undo");
    assert_eq!(sent_alone(&cx), [alone(over_stock(STOCK_BEFORE))]);
    assert!(started(&cx).is_empty());
    comes(&mut cx, &chain, LANDS);
    reads(
        &cx,
        &[
            "The last update was undone here, so this runs the version from before it. To put that update on again, choose its file.",
        ],
    );
    has_none(&cx, &["apps-undo"]);

    cx.host()
        .ends::<OpPut>(|_| Ok(Putting::Held(vec![[STOCK_NOW; 32]])));
    chooses_stock(&mut cx);
    press(&mut cx, "apps-update-checked");
    let again = Step {
        expected: Some(blob(STOCK_BEFORE)),
        ..to(STOCK, STOCK_NOW, 3)
    };
    assert_eq!(sent_alone(&cx).last(), Some(&alone(again)));
}

#[test]
fn an_app_is_taken_off_by_whoever_holds_it() {
    let (mut cx, chain) = on_chain(shop());
    opens_app(&mut cx, STOCK);
    press(&mut cx, "apps-remove");
    assert_eq!(sent_alone(&cx), [alone(takes_off(STOCK, STOCK_NOW))]);
    assert!(started(&cx).is_empty());
    cx.host().landed();
    cx.run_until_parked();
    has_none(&cx, &NOT_WHILE_IT_CHANGES);
    comes(&mut cx, &chain, LANDS);
    has_none(&cx, &["app-cornershop/stock", design::OPENS_NOTHING]);
}

#[test]
fn what_somebody_else_holds_is_asked_for() {
    let mut cx = network(shop());
    opens_app(&mut cx, SHIFTS);
    reads(
        &cx,
        &[
            "Eddy, who changes it without asking. What you ask for here goes to whoever approves changes in this workspace.",
            "Ask to remove Shifts",
        ],
    );
    press(&mut cx, "apps-remove");
    assert!(sent_alone(&cx).is_empty());
    let says = "This removes Shifts (cornershop/shifts) from this workspace and deletes everything it keeps. Nothing brings that back.";
    let gone = vote(vec![takes_off(SHIFTS, LIVE)]);
    assert_eq!(started(&cx), [(gone, says.to_owned())]);
    reads(
        &cx,
        &["Waiting for approval", "Waiting for approval to remove it"],
    );
    has_none(&cx, &NOT_WHILE_IT_CHANGES);
}

#[test]
fn a_new_version_of_what_somebody_else_holds_is_asked_for_by_its_file() {
    let mut cx = network(shop());
    has_a_file(&cx, "shifts.wasm", app(SHIFTS));
    opens_app(&mut cx, SHIFTS);
    press(&mut cx, "apps-choose-file");
    reads(&cx, &["Ask to update"]);
    press(&mut cx, "apps-update-checked");
    assert!(sent_alone(&cx).is_empty());
    let says =
        "This puts a new version of Shifts (cornershop/shifts) on, from the file shifts.wasm.";
    let next = vote(vec![to(SHIFTS, STOCK_NEXT, 4)]);
    assert_eq!(started(&cx), [(next, says.to_owned())]);
    reads(&cx, &["Waiting for approval"]);
}

#[test]
fn an_app_in_a_role_is_taken_off_only_once_that_is_approved() {
    let mut cx = network(Network {
        fills: vec![("shop/till", STOCK)],
        ..shop()
    });
    opens_app(&mut cx, STOCK);
    reads(&cx, &["Ask to remove Stock"]);
    press(&mut cx, "apps-remove");
    assert!(sent_alone(&cx).is_empty());
    assert_eq!(asked(&cx), [vote(vec![takes_off(STOCK, STOCK_NOW)])]);
}

#[test]
fn a_reader_with_no_account_changes_nothing() {
    let mut cx = network(Network {
        account: None,
        ..shop()
    });
    opens_app(&mut cx, STOCK);
    reads(&cx, &["Versions", "Runs now"]);
    has_none(&cx, &NOT_WHILE_IT_CHANGES);
}

#[test]
fn one_press_for_everything_new_leaves_out_what_was_made_here() {
    let mut cx = network(Network {
        runs: vec![("identity", 5), (CROSSPOND, 6), (STOCK, 3)],
        ..shop()
    });
    reads(&cx, &["2 new versions"]);
    chooses_stock(&mut cx);
    reads(&cx, &["2 new versions"]);
    press(&mut cx, "apps-update-all");
    has_none(&cx, &["apps-goes-cornershop/stock"]);
    press(&mut cx, "apps-update-checked");
    assert_eq!(asked(&cx), [vote(both())]);
    assert!(sent_alone(&cx).is_empty());
}

/// The shop, where the file put next calls what only a newer Chat answers.
fn whose_stock_calls_chat() -> Network {
    Network {
        otherwise: |cx| {
            cx.host()
                .ends::<OpPut>(|_| Ok(Putting::Held(vec![[CALLS_CHAT; 32]])));
        },
        ..shop()
    }
}

#[test]
fn an_app_made_here_waits_for_an_update_from_outside_and_never_brings_it() {
    let mut cx = network(whose_stock_calls_chat());
    chooses_stock(&mut cx);
    reads(
        &cx,
        &[
            "The new code does not fit what runs here, so this app stays on the code it runs.",
            "Chat has to be updated first.",
        ],
    );
    has_none(&cx, &["apps-update", "apps-update-checked"]);
    assert!(asked(&cx).is_empty());
    assert!(sent_alone(&cx).is_empty());
    press(&mut cx, "apps-leave-file");
    reads(&cx, &["Update from a file…"]);
}

#[test]
fn why_a_version_waits_is_said_in_the_readers_language() {
    let mut cx = network(whose_stock_calls_chat());
    cx.simulate_locale(&["ko"]);
    chooses_stock(&mut cx);
    assert!(says(&cx, "먼저 업데이트해야 합니다."), "{:?}", cx.texts());
}

#[test]
fn an_app_made_here_goes_in_behind_an_update_from_outside_on_its_way_with_nobody_asked() {
    let mut cx = network(Network {
        waiting: vec![to_come(to(CHAT, NEW_CHAT, 8).change, None)],
        ..whose_stock_calls_chat()
    });
    chooses_stock(&mut cx);
    assert!(!cx.has_text("Ask to update"), "{:?}", cx.texts());
    press(&mut cx, "apps-update-checked");
    let behind_chat = Step {
        after: vec![CHAT.to_owned()],
        ..over_stock(CALLS_CHAT)
    };
    assert_eq!(sent_alone(&cx), [alone(behind_chat)]);
    assert!(asked(&cx).is_empty());
}

#[test]
fn an_update_from_outside_that_an_app_made_here_needs_is_not_undone_under_it() {
    let mut cx = network(Network {
        ran: vec![(CHAT, NEW_CHAT, LIVE), (STOCK, CALLS_CHAT, CALLS_CHAT)],
        ..shop()
    });
    opens_app(&mut cx, CHAT);
    press(&mut cx, "apps-undo");
    reads(
        &cx,
        &["This update cannot be undone: Stock (cornershop/stock) needs this version."],
    );
    assert!(asked(&cx).is_empty());
}

#[test]
fn both_change_at_once_and_taking_one_back_leaves_the_other() {
    let changing = || Network {
        waiting: vec![
            to_come(to(STOCK, STOCK_NEXT, 3).change, Some(READER)),
            to_come(to(CROSSPOND, NEW_CROSSPOND, 6).change, None),
        ],
        ..shop()
    };
    let mut cx = network(changing());
    opens_app(&mut cx, STOCK);
    press(&mut cx, "apps-take-back");
    let cancels = Op::Cancel {
        height: LANDS,
        program: STOCK.to_owned(),
    };
    assert_eq!(sent_alone(&cx), [cancels]);
    assert!(asked(&cx).is_empty());

    let mut cx = network(changing());
    opens_app(&mut cx, CROSSPOND);
    press(&mut cx, "apps-take-back");
    assert_eq!(asked(&cx), [takes_back(&[CROSSPOND])]);
    assert!(sent_alone(&cx).is_empty());
}

fn gifts_on_their_way() -> Network {
    let new = Change::Set(programs::Entry {
        program: GIFTS.into(),
        code: blob(LIVE),
        params: Vec::new(),
    });
    Network {
        waiting: vec![to_come(new, Some(READER))],
        ..Network::default()
    }
}

#[test]
fn an_app_still_on_its_way_here_stands_among_what_was_made_here() {
    let mut cx = network(gifts_on_their_way());
    reads(&cx, &["Made here", "Adding"]);
    press(&mut cx, "app-cornershop/gift-cards");
    has_none(&cx, &NOT_WHILE_IT_CHANGES);
    assert!(cx.find("apps-take-back").is_some(), "{:?}", cx.texts());
}

#[test]
fn an_app_whose_coming_is_taken_back_leaves_the_reader_at_the_list() {
    let (mut cx, chain) = on_chain(gifts_on_their_way());
    press(&mut cx, "app-cornershop/gift-cards");
    press(&mut cx, "apps-take-back");
    let cancels = Op::Cancel {
        height: LANDS,
        program: GIFTS.to_owned(),
    };
    assert_eq!(sent_alone(&cx), [cancels]);
    assert!(chain.borrow().waiting.is_empty());
    cx.host().landed();
    cx.run_until_parked();
    has_none(&cx, &["app-cornershop/gift-cards", design::OPENS_NOTHING]);
}
