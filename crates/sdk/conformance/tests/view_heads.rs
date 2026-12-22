//! Every view that follows the chain's heads hears one in its own tests, where the test host refuses
//! a draw that shows nothing new (`crates/sdk/view/README.md`, "When a view renders").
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

#[test]
fn every_view_following_the_chains_heads_hears_one_in_its_tests() {
    let names = |text: &str, calls: &[&str]| {
        let heads = ["ChainHeads", "view::methods::ChainHeads"];
        let named =
            |call: &&str| (heads.iter()).any(|heads| text.contains(&format!("{call}::<{heads}>")));
        calls.iter().any(named)
    };
    let apps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app");
    let mut following = 0;
    for entry in std::fs::read_dir(apps).unwrap() {
        let view = entry.unwrap().path().join("src");
        if !view.is_dir() {
            continue;
        }
        let mut text = String::new();
        source(&view, &mut text);
        if names(&text, &["follow", "follow_then", "subscribe"]) {
            following += 1;
            let hears = names(&text, &["stream"]);
            assert!(hears, "{} hears no head in its tests", view.display());
        }
    }
    assert!(following > 0, "the views moved: this test reads none");
}
