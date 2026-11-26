//! The `sidebar` program: it keeps nothing on chain. It exists so the app's sidebar view rides its
//! code and the network's `sidebar` role can name it; the view keeps the user's rows on the device.
mod program;

pub use program::Sidebar;

pub const PROGRAM: &str = "sidebar";

pub type Op = ();
pub type Query = ();
pub type Reply = ();

pub fn describe((): &Op) -> describe::Description {
    describe::Description {
        title: "Nothing: the sidebar program takes no op".to_owned(),
        fields: Vec::new(),
    }
}

describe::export!(Op, describe);
