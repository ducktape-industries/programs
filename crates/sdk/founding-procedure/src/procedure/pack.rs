//! What the pack founds a new network with, baked in as the pack held it at build: the programs and
//! views founding.toml founds, and the network and the page for public links whoever publishes the
//! pack recommends, if any.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recommended {
    pub network: [u8; 32],
    pub name: &'static str,
    pub origin: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PublicLinks {
    pub page: &'static str,
    pub through: [u8; 32],
}

include!(concat!(env!("OUT_DIR"), "/pack.rs"));
