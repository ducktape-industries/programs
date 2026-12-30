//! What a call answered whole comes back as: the computer it was made on, and what the tool said there
//! as an HTTP response, whose media type tells a picture from words.
use abi::role::halo::http::Response;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};

/// The type of an answer whose body is a [`Picture`], as JSON.
pub const PICTURE: &str = "application/x-ducktape-picture";

/// `output` holds a `Response`, in Borsh.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Answered {
    pub node: Vec<u8>,
    pub output: Vec<u8>,
}

/// An image a tool found or a PDF's page it drew, of type `media`: `size` bytes, in the `chunk`
/// blobs named here in hex, each files' chunk size but the last. The node put them and lets them go
/// once this answer has landed, so whoever wants the picture holds them in the call it hears it in. Where
/// `plain` is true it is a JPEG any reader takes, whole and of a common coding, so whoever shows it by its
/// sides and size need not read it first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    pub media: String,
    pub size: u64,
    pub chunks: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default)]
    pub plain: bool,
}

pub fn is_picture(response: &Response) -> bool {
    let named = response
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        .and_then(|(_, value)| value.split(';').next())
        .is_some_and(|value| value.trim().eq_ignore_ascii_case(PICTURE));
    named & (200..300).contains(&response.status)
}
