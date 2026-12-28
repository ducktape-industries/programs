//! Every view that follows the chain's heads hears one in its own tests, where the test host refuses
//! a draw that shows nothing new (`crates/sdk/view/README.md`, "When a view renders"), and every view
//! that draws faces or shares settings declares what those are read and asked again with.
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

fn views() -> Vec<(String, String)> {
    let apps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app");
    let views = std::fs::read_dir(apps)
        .unwrap()
        .map(|entry| entry.unwrap().path());
    views
        .filter(|view| view.join("src").is_dir())
        .map(|view| {
            let mut text = String::new();
            let folders = ["src", "tests"].map(|folder| view.join(folder));
            for folder in folders.iter().filter(|folder| folder.is_dir()) {
                source(folder, &mut text);
            }
            (view.display().to_string(), text)
        })
        .collect()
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

#[test]
fn every_view_that_draws_faces_declares_what_their_pictures_are_read_with() {
    let mut drawing = 0;
    for (view, text) in views() {
        if text.contains("Portraits") || text.contains("faces::Faces") {
            drawing += 1;
            for declared in ["Capability::Blob", "Capability::Chain", "Capability::Host"] {
                assert!(text.contains(declared), "{view} declares no {declared}");
            }
        }
    }
    assert!(drawing > 0, "faces moved: this test reads none");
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
