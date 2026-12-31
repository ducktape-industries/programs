//! What a room holds its players' input numbers to. A number is the tick the player last heard plus
//! one, or one past its last number, so an input runs once, in the stay in the room it was signed
//! in, and a room keeps nothing of a player who left.
use abi::session::{Call, Event};
use program::schema::{Table, table_at};
use program::{Error, ExecCtx};

/// Where a room keeps the least number each player in it may use next.
pub const FLOORS: &[u8] = b"floor/1/";

pub const TABLE: Table = table_at::<u64>(FLOORS);

/// Whether the room runs `call`, for a player it `holds` or not: the call's number is no lower
/// than the tick the player joined at, higher than its last and no higher than the tick itself.
/// A player held from before the room asked this starts at this tick.
pub fn takes(ctx: &ExecCtx, call: &Call, holds: bool) -> Result<bool, Error> {
    let key = [FLOORS, &abi::encode(&call.input.account)].concat();
    let sent = match &call.input.event {
        Event::Joined => {
            ctx.put(key, &call.tick);
            return Ok(true);
        }
        Event::Left => {
            ctx.delete(key);
            return Ok(true);
        }
        Event::Sent(_) if !holds => return Ok(false),
        Event::Sent(sent) => sent,
    };
    let Some(floor) = ctx.record::<u64>(&key)? else {
        ctx.put(key, &call.tick);
        return Ok(false);
    };
    let in_turn = (floor..=call.tick).contains(&sent.seq);
    if in_turn {
        ctx.put(key, &(sent.seq + 1));
    }
    Ok(in_turn)
}

#[cfg(test)]
mod tests {
    use abi::session::{Input, Sent};
    use program::{MockHost, Range};

    use super::*;

    const PLAYER: u64 = 5;

    fn takes_of(host: &MockHost, tick: u64, event: Event, holds: bool) -> bool {
        let input = Input {
            account: PLAYER,
            event,
        };
        let ctx = host.exec(MockHost::env("square").root());
        takes(&ctx, &Call { tick, input }, holds).expect("the floor decodes")
    }

    fn sent(seq: u64) -> Event {
        Event::Sent(Sent {
            seq,
            body: Vec::new(),
            scheme: abi::Scheme::Ed25519,
            key: Vec::new(),
            proof: Vec::new(),
        })
    }

    fn kept(host: &MockHost) -> usize {
        let ctx = host.exec(MockHost::env("square").root());
        ctx.scan(Range::prefix(b"")).len()
    }

    #[test]
    fn an_input_runs_once_in_the_stay_it_was_numbered_in() {
        let host = MockHost::default();
        assert!(!takes_of(&host, 10, sent(10), false), "not in the room");
        assert_eq!(kept(&host), 0);
        assert!(takes_of(&host, 10, Event::Joined, false));
        assert!(
            !takes_of(&host, 12, sent(9), true),
            "signed before it joined"
        );
        assert!(
            !takes_of(&host, 12, sent(13), true),
            "numbered past its tick"
        );
        assert!(takes_of(&host, 12, sent(11), true));
        assert!(!takes_of(&host, 13, sent(11), true), "ran already");
        assert!(takes_of(&host, 13, sent(12), true));
        assert!(takes_of(&host, 20, Event::Left, true));
        assert_eq!(kept(&host), 0, "nothing is kept of who left");
        assert!(takes_of(&host, 30, Event::Joined, false));
        for of_the_stay_before in 0..30 {
            assert!(!takes_of(&host, 31, sent(of_the_stay_before), true));
        }
        assert!(takes_of(&host, 31, sent(31), true));
    }

    #[test]
    fn a_player_held_from_before_the_room_asked_starts_at_the_tick_it_is_first_heard() {
        let host = MockHost::default();
        assert!(!takes_of(&host, 40, sent(7), true));
        assert!(
            !takes_of(&host, 41, sent(8), true),
            "it counts its inputs from zero"
        );
        assert!(takes_of(&host, 42, sent(41), true));
    }
}
