use crate::{PageId, TITLE};

pub const PAGE: &str = "page";
pub const BLOCK: &str = "block";
pub const RUN: &str = "run";
pub const COMMENTS: &str = "comments";

pub fn resource(page: PageId) -> resource_trait::Resource {
    resource_trait::Resource::new(crate::PROGRAM, PAGE, &page.to_string())
}

pub fn block_address(page: PageId, block: crate::BlockId) -> resource_trait::Address {
    if block == TITLE {
        return resource_trait::Address::of(resource(page));
    }
    let part = resource_trait::Part::new(BLOCK, &block.to_string());
    resource_trait::Address::at(resource(page), vec![part])
}
