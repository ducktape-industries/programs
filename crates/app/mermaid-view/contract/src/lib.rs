//! What a framed mermaid view tells the page it is drawn in, over `host.frame_tell`: the source it
//! judged, and drawn and how big or why it drew nothing. A crate of its own, so a page links the
//! contract and never the view's wasm entry points.
use borsh::{BorshDeserialize, BorshSerialize};

pub const KIND: &str = "mermaid";

#[derive(Clone, Debug, PartialEq, BorshSerialize, BorshDeserialize)]
pub enum Told {
    Drawn {
        source: String,
        width: f32,
        height: f32,
    },
    Failed {
        source: String,
        error: String,
    },
}

impl Told {
    pub fn source(&self) -> &str {
        match self {
            Told::Drawn { source, .. } | Told::Failed { source, .. } => source,
        }
    }
}

pub fn encode(told: &Told) -> Vec<u8> {
    borsh::to_vec(told).unwrap_or_default()
}

pub fn decode(kind: &str, body: &[u8]) -> Option<Told> {
    let is_ours = kind == KIND;
    let told = is_ours.then(|| Told::try_from_slice(body).ok());
    told.flatten()
}
