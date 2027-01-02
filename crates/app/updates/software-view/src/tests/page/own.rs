//! The apps a network made itself: apart from those that are offered here, changed alone by whoever
//! holds them and asked for by anyone else, while what comes from outside goes its own way.
use view::methods::{FilePick, FileRead, FileRelease, Picked};

use super::*;

/// An app the reader made here, by the code it runs, the one before it and the one a put file has.
const STOCK: &str = "cornershop/stock";
const STOCK_NOW: u8 = 60;
const STOCK_BEFORE: u8 = 61;
const STOCK_NEXT: u8 = 7;
/// One that Eddy made here.
const SHIFTS: &str = "cornershop/shifts";
const EDDY: u64 = 1;
/// One that is not here yet, by the code its file has, and one only Eddy may put here by himself.
const GIFTS: &str = "cornershop/gift-cards";
const GIFTS_FIRST: u8 = 62;
const BAKERY: &str = "bakery/gift-cards";

const NOT_WHILE_IT_CHANGES: [&str; 3] = ["apps-choose-file", "apps-undo", "apps-remove"];

pub(super) fn is_own(name: &str) -> bool {
    [STOCK, SHIFTS].contains(&name)
}

pub(super) fn holder_of(name: &str) -> Option<Holder> {
    match name {
        STOCK => Some(Holder::Account(READER)),
        SHIFTS => Some(Holder::Account(EDDY)),
        _ => None,
    }
}

/// Whether nobody holds `name` yet.
pub(super) fn is_new(name: &str) -> bool {
    [GIFTS, BAKERY].contains(&name)
}

/// Who alone gives the names that begin as `name` does.
pub(super) fn maker_of(name: &str) -> Option<Holder> {
    (name == BAKERY).then_some(Holder::Account(EDDY))
}

fn commit_of(code_asked: &str) -> Option<&'static str> {
    let commits = [
        (STOCK_NOW, "3f2a91c04d"),
        (STOCK_BEFORE, "c81e07d55a"),
        (STOCK_NEXT, "9d04c2e71b"),
        (GIFTS_FIRST, "51ab77e0c2"),
    ];
    let mut commits = commits.into_iter();
    let (_, commit) = commits.find(|(byte, _)| code_asked == code(*byte))?;
    Some(commit)
}

pub(super) fn manifest_of(code_asked: &str) -> Option<Vec<u8>> {
    let says = r#"{"of":"shop/manifest","texts":[]}"#;
    let (name, about) = match code_asked == code(GIFTS_FIRST) {
        true => ("Gift cards", "Cards sold, and what is left on each."),
        false => ("Stock", "What is on the shelves."),
    };
    commit_of(code_asked).map(|_| manifest(name, about, says))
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
    stated_by(Stated {
        id: Some(id.to_owned()),
        ..Stated::default()
    })
}

fn stated_by(stated: Stated) -> Vec<u8> {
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
fn where_the_catalog_is_unread_nobody_can_tell_whose_an_app_is() {
    let cx = network(Network {
        otherwise: |cx| {
            cx.host()
                .refuse::<Tells<tells::Catalog>>(refusal::UNKNOWN_REQUEST, "no such method");
        },
        ..shop()
    });
    reads(&cx, &["Stock (cornershop/stock)"]);
    assert!(!cx.has_text("Made here"), "{:?}", cx.texts());
    has_none(&cx, &["apps-add-own"]);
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
            module(&[(program::view::MANIFEST_SECTION, screen.clone())]),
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

#[test]
fn an_app_still_on_its_way_here_stands_among_what_was_made_here() {
    let new = Change::Set(programs::Entry {
        program: "cornershop/gifts".into(),
        code: blob(LIVE),
        params: Vec::new(),
    });
    let mut cx = network(Network {
        waiting: vec![to_come(new, Some(READER))],
        ..Network::default()
    });
    reads(&cx, &["Made here", "Adding"]);
    press(&mut cx, "app-cornershop/gifts");
    has_none(&cx, &NOT_WHILE_IT_CHANGES);
    assert!(cx.find("apps-take-back").is_some(), "{:?}", cx.texts());
}

type Answers = fn(&TestAppContext);

/// The shop, on a host that `answers` so beside what every test's does.
fn shop_where(answers: Answers) -> Network {
    Network {
        otherwise: answers,
        ..shop()
    }
}

/// The shop with an app at hand that is not here yet.
pub(super) fn with_gifts() -> Network {
    shop_where(|cx| {
        puts_gifts(cx);
        has_a_file(cx, "gift-cards.wasm", app(GIFTS));
    })
}

fn puts_gifts(cx: &TestAppContext) {
    cx.host()
        .ends::<OpPut>(|_| Ok(Putting::Held(vec![[GIFTS_FIRST; 32]])));
}

fn adds_from(cx: &mut TestAppContext, name: &'static str, holds: Vec<u8>) {
    has_a_file(cx, name, holds);
    press(cx, "apps-add-own");
    press(cx, "apps-choose-file");
}

fn first(app: &str) -> Step {
    Step {
        change: Change::Set(programs::Entry {
            program: app.to_owned(),
            code: blob(GIFTS_FIRST),
            params: Vec::new(),
        }),
        expected: None,
        after: Vec::new(),
    }
}

#[test]
fn an_app_of_ones_own_is_added_from_its_file_with_nobody_asked() {
    for touch in [false, true] {
        let (mut cx, chain) = on_chain(Network {
            touch,
            ..shop_where(puts_gifts)
        });
        adds_from(&mut cx, "gift-cards.wasm", app(GIFTS));
        reads(
            &cx,
            &[
                "Gift cards",
                "Cards sold, and what is left on each.",
                "shop-apps, commit 51ab77e",
                "You, from the moment it runs",
                "This app’s screen can act as whoever opens it. It can change or delete data in other apps and send messages that agents may take as theirs.",
                "Add Gift cards",
            ],
        );
        has_none(&cx, &NOT_WHILE_IT_CHANGES);
        assert!(sent_alone(&cx).is_empty(), "a file chosen adds nothing");

        press(&mut cx, "apps-add");
        assert_eq!(sent_alone(&cx), [alone(first(GIFTS))]);
        assert!(started(&cx).is_empty());
        cx.host().landed();
        cx.run_until_parked();
        reads(&cx, &["Adding"]);
        has_none(&cx, &["apps-add", "apps-leave-file"]);

        comes(&mut cx, &chain, LANDS);
        reads(
            &cx,
            &["Runs now", "Update from a file…", "Remove Gift cards"],
        );
    }
}

#[test]
fn whoever_adds_an_app_reads_where_one_comes_from() {
    let mut cx = network(shop());
    press(&mut cx, "apps-add-own");
    reads(&cx, &["An app of your own", "Choose a file…"]);
    let guide = opens(&mut cx, "apps-own-guide");
    assert_eq!(guide, "https://ducktape.industries/docs/make-a-tool");
}

#[test]
fn software_leads_to_the_guide_the_workspaces_publisher_serves() {
    use profile_trait::{PUBLISHER, Query, Reply, Value};

    let mut cx = network(shop());
    cx.host().handle::<Asked<profile_trait::Asked>>(|query| {
        let Query::Entries { names } = query else {
            panic!("unexpected profile query: {query:?}");
        };
        assert_eq!(names, [PUBLISHER]);
        let site = Value::Text("https://ducktape.example.org".into());
        Ok(Reply::Entries(vec![Some(site)]))
    });
    cx.run_until_parked();
    press(&mut cx, "apps-add-own");
    let guide = opens(&mut cx, "apps-own-guide");
    assert_eq!(guide, "https://ducktape.example.org/docs/make-a-tool");
}

#[test]
fn an_app_that_is_left_before_it_is_added_leaves_no_row() {
    for touch in [false, true] {
        let mut cx = network(Network {
            touch,
            ..shop_where(puts_gifts)
        });
        adds_from(&mut cx, "gift-cards.wasm", app(GIFTS));
        press(&mut cx, "apps-leave-file");
        reads(&cx, &["Choose a file…"]);
        has_none(&cx, &["app-cornershop/gift-cards", design::OPENS_NOTHING]);
        assert!(sent_alone(&cx).is_empty());
    }
}

#[test]
fn an_app_whose_coming_is_taken_back_leaves_no_row() {
    let (mut cx, chain) = on_chain(shop_where(puts_gifts));
    adds_from(&mut cx, "gift-cards.wasm", app(GIFTS));
    press(&mut cx, "apps-add");
    cx.host().landed();
    cx.run_until_parked();
    press(&mut cx, "apps-take-back");
    let cancels = Op::Cancel {
        height: LANDS,
        program: GIFTS.to_owned(),
    };
    assert_eq!(sent_alone(&cx).last(), Some(&cancels));
    assert!(chain.borrow().waiting.is_empty());
    cx.host().landed();
    cx.run_until_parked();
    has_none(&cx, &["app-cornershop/gift-cards", design::OPENS_NOTHING]);
}

#[test]
fn an_app_under_a_name_that_is_not_the_readers_to_give_is_asked_for() {
    let mut cx = network(shop_where(puts_gifts));
    adds_from(&mut cx, "gift-cards.wasm", app(BAKERY));
    reads(&cx, &["Ask to add Gift cards"]);
    assert!(!cx.has_text("You, from the moment it runs"));
    press(&mut cx, "apps-add");
    assert!(sent_alone(&cx).is_empty());
    let says = "This adds Gift cards (bakery/gift-cards) to the workspace.";
    let asks = (vote(vec![first(BAKERY)]), says.to_owned());
    assert_eq!(started(&cx), [asks]);
    reads(&cx, &["Waiting for approval to add it"]);
}

#[test]
fn an_app_under_a_free_name_is_asked_for_if_it_also_needs_a_vote_to_run_on_computers() {
    let grants = vec![Capability::Submit, Capability::Lane];
    let mut cx = network(Network {
        takes_connections: vec![GIFTS_FIRST],
        does: grants.clone(),
        ..shop_where(puts_gifts)
    });
    let file = stated_by(Stated {
        id: Some(GIFTS.to_owned()),
        halo: Some(StatedHalo {
            grants: grants.clone(),
            targets: Vec::new(),
            optional: Vec::new(),
        }),
        ..Stated::default()
    });
    adds_from(&mut cx, "gift-cards.wasm", file);
    reads(&cx, &["Ask to add Gift cards"]);
    assert!(!cx.has_text("You, from the moment it runs"));
    press(&mut cx, "apps-add");
    assert!(sent_alone(&cx).is_empty());
    let permit = halo::Op::Permit {
        program: GIFTS.to_owned(),
        add: row(&grants),
        optional: Vec::new(),
    };
    let asked_for = Update {
        programs: [(GIFTS.to_owned(), first(GIFTS))].into(),
        powers: [(GIFTS.to_owned(), permit)].into(),
        ..Update::default()
    };
    assert_eq!(asked(&cx), [asked_for.motion().unwrap()]);
}

#[test]
fn the_file_of_an_app_that_is_here_is_its_next_version_wherever_it_is_chosen() {
    let mut cx = network(shop());
    adds_from(&mut cx, "stock.wasm", app(STOCK));
    reads(&cx, &["Stock", "New version", "Update"]);
    press(&mut cx, "apps-update-checked");
    assert_eq!(sent_alone(&cx), [alone(over_stock(STOCK_NEXT))]);
}

#[test]
fn a_file_that_is_no_app_of_the_networks_own_never_reaches_it() {
    let screen = manifest("Stock", "", "");
    let files = [
        (
            "notes.txt",
            b"bread, milk".to_vec(),
            "notes.txt is not an app. An app is one .wasm file.",
        ),
        (
            "page.wasm",
            module(&[(program::view::MANIFEST_SECTION, screen.clone())]),
            "page.wasm does not say what the app is called. Ask whoever made it for a file that does.",
        ),
        (
            "broken-page.wasm",
            module(&[
                (requires::SECTION, vec![255]),
                (program::view::MANIFEST_SECTION, screen),
            ]),
            "broken-page.wasm is not an app. An app is one .wasm file.",
        ),
        (
            "chat.wasm",
            app(CHAT),
            "chat.wasm is Chat, which is in the list already. Add or update it from there.",
        ),
        (
            "broken.wasm",
            app("Corner Shop/till"),
            "broken.wasm gives an invalid app name: Corner Shop/till.",
        ),
        (
            "till.wasm",
            app("till"),
            "till.wasm is called till. An app you add needs a maker's name of its own before the app's, like my-shop/till.",
        ),
        (
            "ours.wasm",
            app("ducktape-industries/till"),
            "ours.wasm is called ducktape-industries/till. An app you add needs a maker's name of its own before the app's, like my-shop/till.",
        ),
    ];
    for (name, holds, says) in files {
        let mut cx = network(shop());
        adds_from(&mut cx, name, holds);
        reads(&cx, &[says, "Choose a file…"]);
        assert!(cx.host().requests::<OpPut>().is_empty(), "{name}");
    }
}

#[test]
fn an_app_that_needs_a_newer_chat_is_judged_but_does_not_bring_it() {
    let mut cx = network(shop_where(|cx| {
        cx.host()
            .ends::<OpPut>(|_| Ok(Putting::Held(vec![[CALLS_CHAT; 32]])));
    }));
    adds_from(&mut cx, "gift-cards.wasm", app(GIFTS));
    reads(
        &cx,
        &[
            "Gift cards (cornershop/gift-cards): Chat has to be updated first.",
            "Choose a file…",
        ],
    );
    has_none(&cx, &["apps-add", "app-cornershop/gift-cards"]);
    assert_eq!(cx.host().requests::<OpPut>().len(), 1);
    assert!(asked(&cx).is_empty());
    assert!(sent_alone(&cx).is_empty());
}

#[test]
fn missing_declarations_are_told_without_putting_the_file() {
    let mut cx = network(Network {
        offers: vec![offered(RANK, "Rank", NEW_OWN)],
        ..shop()
    });
    let file = stated_by(Stated {
        id: Some(GIFTS.into()),
        programs: vec![RANK.into()],
        roles: vec!["redemption".into()],
        ..Stated::default()
    });
    adds_from(&mut cx, "gift-cards.wasm", file);
    reads(
        &cx,
        &[
            "Rank has to run here first.",
            "A program that fills the role redemption has to run here first.",
            "Choose a file…",
        ],
    );
    assert!(cx.host().requests::<OpPut>().is_empty());
    assert_eq!(cx.host().requests::<FileRelease>(), [vec![9]]);
    has_none(&cx, &["apps-add", "app-cornershop/gift-cards"]);
}

#[test]
fn the_first_version_lands_after_the_change_its_code_needs() {
    let mut cx = network(Network {
        waiting: vec![to_come(to(CHAT, NEW_CHAT, 8).change, None)],
        ..shop_where(|cx| {
            cx.host()
                .ends::<OpPut>(|_| Ok(Putting::Held(vec![[CALLS_CHAT; 32]])));
        })
    });
    adds_from(&mut cx, "gift-cards.wasm", app(GIFTS));
    press(&mut cx, "apps-add");
    let change = Change::Set(programs::Entry {
        program: GIFTS.into(),
        code: blob(CALLS_CHAT),
        params: Vec::new(),
    });
    let expected = Step {
        change,
        after: vec![CHAT.into()],
        ..first(GIFTS)
    };
    assert_eq!(sent_alone(&cx), [alone(expected)]);
}

#[test]
fn an_app_already_on_its_way_is_not_uploaded_again() {
    let mut cx = network(Network {
        waiting: vec![to_come(first(GIFTS).change, Some(READER))],
        ..shop()
    });
    adds_from(&mut cx, "gift-cards.wasm", app(GIFTS));
    reads(
        &cx,
        &["Another change to Gift cards is on its way already."],
    );
    assert!(cx.host().requests::<OpPut>().is_empty());
    assert!(sent_alone(&cx).is_empty());
}

#[test]
fn an_empty_catalog_still_allows_a_network_to_add_its_first_own_app() {
    let mut cx = network(shop_where(|cx| {
        cx.host().handle::<Tells<tells::Catalog>>(|_| {
            Ok(CatalogPage {
                offered: Vec::new(),
                next: None,
            })
        });
        puts_gifts(cx);
    }));
    adds_from(&mut cx, "gift-cards.wasm", app(GIFTS));
    reads(&cx, &["Add Gift cards"]);
    press(&mut cx, "apps-add");
    assert_eq!(sent_alone(&cx), [alone(first(GIFTS))]);
}

#[test]
fn dismissing_the_picker_keeps_the_add_pane_without_uploading() {
    let mut cx = network(shop());
    cx.host().handle::<FilePick>(|_| Ok(Vec::new()));
    press(&mut cx, "apps-add-own");
    press(&mut cx, "apps-choose-file");
    reads(&cx, &["An app of your own", "Choose a file…"]);
    assert!(cx.host().requests::<OpPut>().is_empty());
}

#[test]
fn back_then_return_does_not_accept_the_picker_from_the_first_visit() {
    let mut cx = network(Network {
        touch: true,
        ..shop_where(puts_gifts)
    });
    cx.host().never::<FilePick>();
    press(&mut cx, "apps-add-own");
    press(&mut cx, "apps-choose-file");
    cx.simulate_back();
    cx.run_until_parked();
    press(&mut cx, "apps-add-own");
    has_a_file(&cx, "gift-cards.wasm", app(GIFTS));
    cx.host().answer_held::<FilePick>();
    cx.run_until_parked();
    reads(&cx, &["An app of your own", "Choose a file…"]);
    assert!(cx.host().requests::<OpPut>().is_empty());
    assert_eq!(cx.host().requests::<FileRelease>(), [vec![9]]);
    has_none(&cx, &["apps-add", "app-cornershop/gift-cards"]);
}

#[test]
fn leaving_while_the_file_is_read_does_not_upload_or_show_it() {
    let mut cx = network(shop_where(puts_gifts));
    has_a_file(&cx, "gift-cards.wasm", app(GIFTS));
    cx.host().never::<FileRead>();
    press(&mut cx, "apps-add-own");
    press(&mut cx, "apps-choose-file");
    opens_app(&mut cx, STOCK);
    has_a_file(&cx, "gift-cards.wasm", app(GIFTS));
    cx.host().answer_held::<FileRead>();
    cx.run_until_parked();
    reads(&cx, &["Stock", "Update from a file…"]);
    assert!(cx.host().requests::<OpPut>().is_empty());
    assert_eq!(cx.host().requests::<FileRelease>(), [vec![9]]);
    has_none(&cx, &["apps-add", "app-cornershop/gift-cards"]);
}

#[test]
fn nobody_adds_an_app_without_an_account() {
    let mut cx = network(Network {
        account: None,
        ..shop()
    });
    press(&mut cx, "apps-add-own");
    reads(&cx, &["An app of your own"]);
    has_none(&cx, &["apps-choose-file"]);
}
