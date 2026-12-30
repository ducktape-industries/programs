//! What a view's module carries for a reader without its code: its manifests, and the names of its sentences with their
//! English, a line of JSON for each crate it draws with and one for what its manifest shows. The packer lifts each beside
//! the view in its program's code under the same name.
pub const MANIFEST_SECTION: &str = "ducktape.view.manifest";
pub const NOTIFIER_MANIFEST_SECTION: &str = "ducktape.notify.manifest";
pub const ANSWERS_MANIFEST_SECTION: &str = "ducktape.answers.manifest";
pub const WORDS_SECTION: &str = "ducktape.words";

/// Where the manifest has a view's name in English, and where it has each of its texts in every language the
/// view brings, a line of JSON (view-wire's `manifest::LINES`, which holds both against this).
pub const NAME_LINE: usize = 1;
pub const SAYS_LINE: usize = 26;

/// What a view is called in `language` by its manifest, else in English; none where it says no name.
#[cfg(feature = "titles")]
pub fn title(manifest: &str, language: &str) -> Option<String> {
    use serde_json::Value;
    let line = |at: usize| manifest.split('\n').nth(at).unwrap_or_default();
    let english = line(NAME_LINE);
    if english.is_empty() {
        return None;
    }
    let says: Value = serde_json::from_str(line(SAYS_LINE)).unwrap_or_default();
    let said_in = |text: &Value, tag: &str| {
        let mut lines = text["lines"].as_array()?.iter();
        let line = lines.find(|line| line[0] == tag)?;
        Some(line[1].as_str()?.to_owned())
    };
    let mut texts = says["texts"].as_array().into_iter().flatten();
    let named = texts.find(|text| said_in(text, "en").as_deref() == Some(english));
    let title = named.and_then(|text| said_in(text, language));
    Some(title.unwrap_or_else(|| english.to_owned()))
}

#[cfg(all(test, feature = "titles"))]
#[test]
fn a_view_is_called_by_its_manifest_in_the_language_asked_for_else_in_english() {
    let mut lines = vec![String::new(); SAYS_LINE + 1];
    lines[0] = MANIFEST_SECTION.to_owned();
    lines[NAME_LINE] = "Pages".to_owned();
    let bare = lines.join("\n");
    lines[SAYS_LINE] = r#"{"of":"pages-view/manifest","texts":[
        {"name":"new","lines":[["en","New page"],["ko","새 페이지"]]},
        {"name":"pages","lines":[["en","Pages"],["ko","페이지"]]}]}"#
        .replace('\n', "");
    let says = lines.join("\n");
    let called = |manifest: &str, language: &str| title(manifest, language).unwrap();
    assert_eq!(called(&says, "ko"), "페이지");
    assert_eq!(called(&says, "en"), "Pages");
    assert_eq!(called(&says, "fr"), "Pages");
    assert_eq!(called(&bare, "ko"), "Pages");
    assert_eq!(title("", "ko"), None);
}
