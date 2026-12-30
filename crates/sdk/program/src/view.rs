//! What a view's module carries for a reader without its code: its manifests, and the names of its sentences with their
//! English, a line of JSON for each crate it draws with and one for what its manifest shows. The packer lifts each beside
//! the view in its program's code under the same name.
pub const MANIFEST_SECTION: &str = "ducktape.view.manifest";
pub const NOTIFIER_MANIFEST_SECTION: &str = "ducktape.notify.manifest";
pub const ANSWERS_MANIFEST_SECTION: &str = "ducktape.answers.manifest";
pub const WORDS_SECTION: &str = "ducktape.words";
