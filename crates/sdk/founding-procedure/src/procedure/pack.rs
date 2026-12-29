//! What the pack founds a new network with, baked in as the pack held it at build: the programs and
//! views founding.toml founds, what each is called, and the network whoever publishes the pack recommends, if any.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recommended {
    pub network: [u8; 32],
    pub name: &'static str,
    pub origin: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/pack.rs"));
