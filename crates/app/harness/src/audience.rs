//! Who hears what an agent says in a room. Where people talk, one conversation of the agent speaks
//! (`errands.rs`), so that they talk with one that knows the talk; a room of agents alone is where their
//! work goes on, and any of theirs speaks in it. Where another network reads, the one that speaks knows that
//! room alone (`conversations.rs`). Whoever keeps the network's rooms knows both, so it is asked.
use ::program::QueryCtx;
use ::program::within::ask;
use harness_contract::rooms::id_of;
use resource_trait::Resource;
use rooms_trait::{Query, ROOM, Reply};

/// So too in a room nobody says that of, as one that another program keeps: words for it then still reach
/// whoever talks there. In a room there is not, nobody talks, so whoever writes for it is refused.
pub(crate) fn people_talk_in(ctx: &QueryCtx, place: &Resource) -> bool {
    if place.kind != ROOM {
        return false;
    }
    let Some(room) = id_of(place) else {
        return true;
    };
    let asked = Query::HasPeople {
        room: room.to_owned(),
    };
    match ask::<rooms_trait::Op>(ctx, &asked) {
        Ok(Reply::HasPeople(people)) => people.unwrap_or(false),
        Ok(_) | Err(_) => true,
    }
}

/// Whether accounts of another network read what is said at a place.
pub(crate) fn another_network_reads(ctx: &QueryCtx, place: &Resource) -> bool {
    let Some(room) = id_of(place) else {
        return false;
    };
    let asked = Query::SharedAcross {
        room: room.to_owned(),
    };
    matches!(
        ask::<rooms_trait::Op>(ctx, &asked),
        Ok(Reply::SharedAcross(true))
    )
}
