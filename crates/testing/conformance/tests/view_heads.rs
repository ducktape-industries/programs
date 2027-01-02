//! Every view that follows the chain's heads hears one in its own tests, where the test host refuses
//! a draw that shows nothing new (`crates/sdk/view/README.md`, "When a view renders"), and every view
//! that shares settings declares the blocks an unanswered pass goes on at, every
//! view that opens links says in its tests what one that opens nothing there shows, every view
//! with tabs turns one in its tests, where the test host refuses it as a step of the window's history,
//! and every view that numbers its visits names the page alone to a phone.
use std::path::Path;

fn source(folder: &Path, text: &mut String) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            source(&path, text);
        } else if path.extension().is_some_and(|kind| kind == "rs") {
            text.push_str(&std::fs::read_to_string(&path).unwrap());
        }
    }
}

// The source and the tests of each program's views, those that ship and those built into one that does.
fn views() -> Vec<(String, String)> {
    let crates = checkout::root().join("crates");
    let of_programs = ["app", "system"].map(|group| checkout::crates_under(&crates.join(group)));
    let views = of_programs.into_iter().flatten();
    let views = views.filter(|it| it.is_view());
    let read = views.map(|view| {
        let mut text = String::new();
        let folders = ["src", "tests"].map(|folder| view.folder.join(folder));
        for folder in folders.iter().filter(|folder| folder.is_dir()) {
            source(folder, &mut text);
        }
        (view.name, text)
    });
    read.collect()
}

#[test]
fn every_view_following_the_chains_heads_hears_one_in_its_tests() {
    let names = |text: &str, calls: &[&str]| {
        let heads = ["ChainHeads", "view::methods::ChainHeads"];
        let named =
            |call: &&str| (heads.iter()).any(|heads| text.contains(&format!("{call}::<{heads}>")));
        calls.iter().any(named)
    };
    let mut following = 0;
    for (view, text) in views() {
        if names(&text, &["follow", "follow_then", "subscribe"]) {
            following += 1;
            let hears = names(&text, &["stream"]);
            assert!(hears, "{view} hears no head in its tests");
        }
    }
    assert!(following > 0, "the views moved: this test reads none");
}

/// The views whose links need no such line, each for its own reason.
const SAID_WITHOUT_THE_LINE: [&str; 4] = [
    // A room that is not there has a page of its own, which says that nothing is at the link.
    "chat-view",
    // The path a link names is shown as one where nothing is any more.
    "files-view",
    // One list and nothing in it a link could name: a link leads to its top.
    "notices-view",
    // Drawn beside every page: no link opens it.
    "sidebar-view",
];

#[test]
fn every_view_that_opens_links_says_in_its_tests_what_one_that_opens_nothing_shows() {
    let mut opening = 0;
    for (view, text) in views() {
        let follows = ["HostRoute>((),", "Visits::follow_links("];
        let opens_links = follows.iter().any(|follow| text.contains(follow));
        let is_said_without = SAID_WITHOUT_THE_LINE.contains(&view.as_str());
        if opens_links && !is_said_without {
            opening += 1;
            let says = ["simulate_link_to_nothing(", "This link opens nothing here"];
            assert!(
                says.iter().any(|said| text.contains(said)),
                "{view} opens links, and no test of it opens one that names nothing it shows \
                 (crates/sdk/view/README.md, \"The window's history\")"
            );
        }
    }
    assert!(opening > 0, "the views moved: this test reads none");
}

#[test]
fn every_view_with_tabs_turns_one_in_its_tests_and_adds_no_step_by_it() {
    let mut tabbed = 0;
    for (view, text) in views() {
        let has_tabs = text.contains("design::tab(") && text.contains("Visits::follow(");
        if has_tabs {
            tabbed += 1;
            assert!(
                text.contains("simulate_turn("),
                "{view} draws tabs, and no test of it turns one \
                 (crates/sdk/view/README.md, \"The window's history\")"
            );
        }
    }
    assert!(tabbed > 0, "the views moved: this test reads none");
}

#[test]
fn every_view_that_numbers_its_visits_names_the_page_alone_under_a_finger() {
    let mut numbered = 0;
    for (view, text) in views() {
        if text.contains("VisitNumber") {
            numbered += 1;
            assert!(
                text.contains("Stands::visit("),
                "{view} tells two visits to a page apart and never says which page it is, so Back \
                 on a phone shows it twice (crates/sdk/view/README.md, \"The window's history\")"
            );
        }
    }
    assert!(numbered > 0, "the views moved: this test reads none");
}

#[test]
fn every_view_that_shares_settings_declares_the_blocks_an_unanswered_pass_goes_on_at() {
    let mut sharing = 0;
    for (view, text) in views() {
        if text.contains("Sharing for ") {
            sharing += 1;
            let declared = "Capability::Chain";
            assert!(text.contains(declared), "{view} declares no {declared}");
        }
    }
    assert!(sharing > 0, "shared settings moved: this test reads none");
}
