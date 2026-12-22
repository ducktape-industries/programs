pub const ROOM: &str = "room";

pub fn resource(room: &str) -> conversations_contract::Resource {
    conversations_contract::Resource::new(crate::PROGRAM, ROOM, room)
}

pub fn room_of(key: &str) -> Option<String> {
    if conversations_contract::address::part_key(key).is_some() {
        return None;
    }
    let resource = conversations_contract::Resource::of_key(key)?;
    (resource.program == crate::PROGRAM && resource.kind == ROOM).then_some(resource.id)
}

pub fn place(at: &conversations_contract::Address) -> String {
    let own = at.timeline().is_empty();
    match own.then(|| room_of(&at.resource.key())).flatten() {
        Some(room) => room,
        None => at.place_key(),
    }
}

pub fn address_of_place(place: &str) -> conversations_contract::Address {
    conversations_contract::Address::of_place_key(place)
        .unwrap_or_else(|| conversations_contract::Address::of(resource(place)))
}

pub fn address_of_root_key(root_key: &str) -> conversations_contract::Address {
    conversations_contract::Address::of_root_key(root_key)
        .unwrap_or_else(|| conversations_contract::Address::of(resource(root_key)))
}
