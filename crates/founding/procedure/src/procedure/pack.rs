//! What the pack founds a new network with, baked in as the pack held it at build: the programs and
//! views founding.toml founds, and the network and the page for public links whoever publishes the
//! pack recommends, if any; and the pictures of the tutorials.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recommended {
    pub network: [u8; 32],
    pub name: &'static str,
    pub origin: &'static str,
    /// The repository there that holds the source of its apps, where it lets every network copy it.
    pub code: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicLinks {
    pub page: &'static str,
    pub through: [u8; 32],
}

/// A picture of the tutorials by its name, drawn in each language of the founding's own pack.
pub type Picture = (&'static str, &'static [(&'static str, &'static [u8])]);

include!(concat!(env!("OUT_DIR"), "/pack.rs"));
