use crate::ChannelRow;
use store::{Kind, Map, Owned};

pub type ChannelId = String;

pub const CHANNELS: Map<ChannelId, Owned<ChannelRow>> = Map::new("channel/");

impl Kind for ChannelRow {
    const KIND: &'static str = "chat.channel";
}
