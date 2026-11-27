//! A conversation's room as harness keys it: a chat room by its id, any other resource by '/' and
//! its key (a chat room's id holds no '/'), so harness hears, routes and posts every resource's
//! conversation as it does a chat room's.
use conversations::{MsgRow, Resource};

pub(crate) fn room(row: &MsgRow) -> String {
    of(&resource(row))
}

pub(crate) fn resource(row: &MsgRow) -> Resource {
    Resource::of_key(&row.root_key).unwrap_or_else(|| chat::room(&row.root_key))
}

pub(crate) fn of(resource: &Resource) -> String {
    chat::room_of(&resource.key()).unwrap_or_else(|| format!("/{}", resource.key()))
}

pub(crate) fn resource_of(room: &str) -> Resource {
    room.strip_prefix('/')
        .and_then(Resource::of_key)
        .unwrap_or_else(|| chat::room(room))
}
