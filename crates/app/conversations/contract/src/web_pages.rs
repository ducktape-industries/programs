//! What a web page a message links says of itself, as the app of whoever wrote the message read it
//! and `WebPages` answers it.
use ::program::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::Block;
use crate::message::bare_links;

pub const WEB_PICTURE: &str = "web-picture";

/// The picture a web page shows itself with, a JPEG blob, and its size in pixels.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct PagePicture {
    pub blob: BlobId,
    pub width: u32,
    pub height: u32,
}

/// What a web page says of itself: its title, what it is about and its picture.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct WebPage {
    pub title: String,
    pub description: Option<String>,
    pub picture: Option<PagePicture>,
}

/// The page at `address`, which the message at `seq` links.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct LinkedPage {
    pub seq: u64,
    pub address: String,
    pub page: WebPage,
}

pub fn web_links(blocks: &[Block]) -> Vec<&str> {
    let says_its_address = |said: &str, link: &str| said == link;
    let mut links = bare_links(blocks, &says_its_address);
    links.retain(|link| link.starts_with("https://"));
    links
}
