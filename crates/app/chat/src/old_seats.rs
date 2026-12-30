//! Seats an early build gave people of other networks, under the id of their network and their number
//! there. Such a person has an account here today, which the old key doesn't tell, so nobody reads
//! these seats, and a page of the table that holds one is refused.
use ::program::{Error, ExecCtx, Range};
use store::Set;

use crate::state::{ChannelId, MEMBERS, SEAT_COUNTS};

type NetworkId = [u8; 32];
type NumberThere = u64;

const OF_ANOTHER_NETWORK: u8 = 2;
const OLD_SEATS: Set<(ChannelId, u8, NetworkId, NumberThere)> = Set::new(MEMBERS.prefix());

pub(crate) fn let_go(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let seats = Range::prefix(MEMBERS.prefix());
    let left = match after {
        Some(seat) => seats.after(seat),
        None => seats,
    };
    let page = ctx.scan(left.limit(limit));
    for seat in &page {
        if let Ok((room, OF_ANOTHER_NETWORK, _, _)) = OLD_SEATS.key_of(&seat.key) {
            ctx.delete(seat.key.clone());
            SEAT_COUNTS.remove(ctx, &room);
        }
    }
    let is_full = page.len() as u64 == limit;
    Ok(page.last().filter(|_| is_full).map(|seat| seat.key.clone()))
}
