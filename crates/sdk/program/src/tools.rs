//! What a program tells an agent of each op and query, as `#[derive(Described)]` lists it, and the
//! tool files its code carries.
pub use abi::section::tools::*;

pub const FILES_SECTION: &str = "ducktape.tool-files";

pub type ToolFiles = &'static [(&'static str, &'static str)];
