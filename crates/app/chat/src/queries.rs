//! One function per room [`Query`](crate::Query), each named by [`Chat::query`](crate::Chat)'s
//! match and each a read of the tables in `state.rs`. Chat's listings only grow, so a page cursor
//! from any height resumes where it left off.
use ::program::{Error, QueryCtx};
use store::{PageRequest, PageResponse};

use crate::state::{CHANNEL_META, CHANNELS};
use crate::{ChannelInfo, ChannelRow};

fn info(ctx: &QueryCtx, channel: ChannelRow) -> Result<ChannelInfo, Error> {
    let meta = CHANNEL_META.get(ctx, &channel.id)?.unwrap_or_default();
    Ok(ChannelInfo { channel, meta })
}

pub(crate) fn channels(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<ChannelInfo>, Error> {
    CHANNELS
        .range(ctx, page)?
        .try_map(|(_, channel)| info(ctx, channel))
}

pub(crate) fn channel(ctx: &QueryCtx, id: &String) -> Result<Option<ChannelInfo>, Error> {
    CHANNELS
        .get(ctx, id)?
        .map(|channel| info(ctx, channel))
        .transpose()
}

pub(crate) fn names(ctx: &QueryCtx, ids: &[String]) -> Result<Vec<(String, String)>, Error> {
    let mut named = Vec::new();
    for id in ids {
        if let Some(channel) = CHANNELS.get(ctx, id)? {
            named.push((channel.id, channel.name));
        }
    }
    Ok(named)
}
