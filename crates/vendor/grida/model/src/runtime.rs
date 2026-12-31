//! What the model asks of Grida's runtime: the kinds of change, and a font repository, which layout
//! only hands on to whoever measures text.
#[path = "../../upstream/grida/src/runtime/invalidation/mod.rs"]
pub mod invalidation;

pub mod font_repository {
    #[derive(Default)]
    pub struct FontRepository;
}
