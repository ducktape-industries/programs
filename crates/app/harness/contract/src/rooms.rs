//! Rooms as agents' settings, harness's rows and a [`Place`] name them: by id alone, whose program is
//! whichever fills the role `rooms`. The rows have one name for that program ([`ROWS`]) whoever it is, so
//! they stand as the role passes on; a resource is spelled so as it comes in ([`named_in_rows`]) and by
//! the name the program runs under as it goes out ([`named_now`]).
use crate::Place;
use ::program::{Error, invalid};
use resource_trait::{Address, Part, Resource};

/// How the rows name the program that fills the role `rooms`, whichever it is. They began while one
/// program of this name kept every room.
pub const ROWS: &str = "ducktape-industries/chat";
// the program that really runs under that name, where another fills the role
const BESIDE: &str = "~ducktape-industries/chat";

pub fn room(id: &str) -> Resource {
    rooms_trait::room(ROWS, id)
}

/// The room's id, for a resource the rows name.
pub fn id_of(resource: &Resource) -> Option<&str> {
    let is_a_room = resource.program == ROWS && resource.kind == rooms_trait::ROOM;
    is_a_room.then_some(resource.id.as_str())
}

/// The program a resource of the rows is of, `rooms` being the one that fills the role now.
pub fn program_now<'a>(in_rows: &'a str, rooms: Option<&'a str>) -> &'a str {
    match in_rows {
        ROWS => rooms.unwrap_or(ROWS),
        BESIDE => ROWS,
        other => other,
    }
}

pub fn program_in_rows<'a>(now: &'a str, rooms: Option<&str>) -> &'a str {
    match (now, rooms) {
        (now, Some(rooms)) if now == rooms => ROWS,
        (ROWS, Some(_)) => BESIDE,
        (now, _) => now,
    }
}

pub fn named_now(resource: Resource, rooms: Option<&str>) -> Resource {
    let program = program_now(&resource.program, rooms).to_owned();
    Resource {
        program,
        ..resource
    }
}

pub fn named_in_rows(resource: Resource, rooms: Option<&str>) -> Resource {
    let program = program_in_rows(&resource.program, rooms).to_owned();
    Resource {
        program,
        ..resource
    }
}

pub fn of(at: &Address) -> String {
    match Place::of(at.clone(), None) {
        Place::Channel { channel } => channel,
        Place::Thread { .. } | Place::Resource { .. } | Place::Part { .. } => at.place_key(),
    }
}

pub fn address_of(room: &str) -> Result<Address, Error> {
    if room.starts_with('/') {
        return Address::of_place_key(room)
            .ok_or_else(|| invalid(format!("{room} names no conversations place")));
    }
    Ok(Address::of(self::room(room)))
}

pub fn thread_at(mut at: Address, root: Option<u64>) -> Address {
    if let Some(root) = root {
        let part = Part::new(resource_trait::address::MESSAGE, &root.to_string());
        at.anchor.push(part);
    }
    at
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    const BOARD: &str = "a/board";

    fn room_at(program: &str) -> Resource {
        rooms_trait::room(program, "general")
    }

    #[test]
    fn a_room_of_whichever_program_fills_the_role_is_a_channel_and_goes_out_by_its_name() {
        for rooms in [ROWS, BOARD, "o/chat"] {
            let kept = named_in_rows(room_at(rooms), Some(rooms));
            let place = Place::of(Address::of(kept.clone()), Some(4));
            assert_eq!(place.key(), "chat/general/4", "{rooms}");
            assert_eq!(place.resource(), kept, "{rooms}");
            assert_eq!(named_now(kept, Some(rooms)), room_at(rooms));
        }
        let kept = named_in_rows(room_at(ROWS), None);
        assert_eq!(id_of(&kept), Some("general"), "nothing fills the role yet");
        assert_eq!(named_now(kept, None), room_at(ROWS));
    }

    #[test]
    fn a_room_of_a_program_the_role_passed_from_is_a_resource_as_any_other() {
        for beside in [ROWS, BOARD] {
            let rooms = Some(if beside == ROWS { BOARD } else { ROWS });
            let kept = named_in_rows(room_at(beside), rooms);
            let place = Place::of(Address::of(kept.clone()), None);
            assert!(!place.is_a_room(), "{beside}");
            assert_eq!(Place::of_key(&place.key()), Some(place));
            assert_eq!(named_now(kept, rooms), room_at(beside));
        }
    }
}
