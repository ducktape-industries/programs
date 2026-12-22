use crate::{PageId, TITLE};

pub const PAGE: &str = "page";
pub const BLOCK: &str = "block";
pub const RUN: &str = "run";
pub const COMMENTS: &str = "comments";

pub fn resource(page: PageId) -> conversations_contract::Resource {
    conversations_contract::Resource::new(crate::PROGRAM, PAGE, &page.to_string())
}

pub fn block_address(page: PageId, block: crate::BlockId) -> conversations_contract::Address {
    if block == TITLE {
        return conversations_contract::Address::of(resource(page));
    }
    let part = conversations_contract::Part::new(BLOCK, &block.to_string());
    conversations_contract::Address::at(resource(page), vec![part])
}
