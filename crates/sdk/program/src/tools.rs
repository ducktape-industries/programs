//! What a program tells an agent of each op and query, as `#[derive(Described)]` lists it, and the
//! tool files its code carries.
pub use abi::section::tools::*;

pub const FILES_SECTION: &str = "ducktape.tool-files";

pub type ToolFiles = &'static [(&'static str, &'static str)];

/// What the interface of a role (`crates/roles`) says of its variant of this name, for the program that
/// fills the role to say of its own.
pub fn of_role<R: Described>(variant: &str) -> Tool {
    let told = R::tools().into_iter().find(|tool| tool.variant == variant);
    told.unwrap_or_else(|| panic!("the role's interface has no {variant}"))
}
