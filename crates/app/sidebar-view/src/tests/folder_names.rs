//! A row of Desk with the folder it is in, in a narrow sidebar: both are whole where they fit, and
//! neither leaves the other nothing to read where they do not.
use view::testing::laid::{LETTER, laid};

use super::*;

const NARROW: f32 = 240.;
const LONG: &str = "Everything we decided about the winter release and why";

/// How wide the folder and the title are drawn, each beside how wide it is whole.
fn drawn(folder_name: &str, title: &str) -> [(f32, f32); 2] {
    let tree = Rc::new(Tree::default());
    tree.put(Parent::Top, folder(1, folder_name));
    tree.put(Parent::Folder(1), filed("chat/notes", Parent::Folder(1)));
    let mut cx = TestAppContext::new();
    workspace_host(&cx, &tree);
    seated(&mut cx).send(opened(0, "chat", "notes", title));
    cx.run_until_parked();
    let row = cx.node(&format!("row-{}", open_key("chat", "notes")));
    let said = laid(row, cx.styles(), NARROW).said();
    [folder_name, title].map(|words| {
        let words = (said.iter().find(|said| said.says == words)).expect("the row says it");
        (words.within.width().min(words.whole), words.whole)
    })
}

fn is_whole((drawn, whole): (f32, f32)) -> bool {
    drawn >= whole
}

#[test]
fn a_short_folder_and_a_short_title_are_whole() {
    for (folder, title) in [
        ("engineering", "#qa"),
        ("스펙", "사이드바 정리"),
        ("App", "#general"),
    ] {
        let both = drawn(folder, title);
        assert!(
            both.into_iter().all(is_whole),
            "{folder} / {title}: {both:?}"
        );
    }
}

#[test]
fn the_shorter_is_whole_and_the_longer_is_cut() {
    let [folder, title] = drawn("App", LONG);
    assert!(is_whole(folder) & !is_whole(title), "{folder:?} {title:?}");
    let [folder, title] = drawn(LONG, "#everyone");
    assert!(!is_whole(folder) & is_whole(title), "{folder:?} {title:?}");
}

#[test]
fn a_long_folder_and_a_long_title_share_the_row() {
    let longer = format!("{LONG}, in full");
    for (folder, title) in [(LONG, longer.as_str()), (longer.as_str(), LONG)] {
        let both = drawn(folder, title);
        let is_read = |(drawn, _): (f32, f32)| drawn >= 8. * LETTER;
        assert!(both.into_iter().all(is_read), "{both:?}");
    }
}
