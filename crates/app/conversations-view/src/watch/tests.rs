use super::item_of;

#[test]
fn a_conversation_its_messages_and_its_threads_are_one_item() {
    let key = "ducktape-industries/pages page 7\0block:5";
    let at = conversations::Address::of_root_key(key).unwrap();
    let thread = crate::place::in_thread(&at.place_key(), Some(42));
    for route in [
        conversations::link::path(&at, None).join("/"),
        conversations::link::path(&at, Some(42)).join("/"),
        conversations::link::path(&thread, Some(7)).join("/"),
    ] {
        assert_eq!(item_of(&route), at.place_key(), "{route}");
    }
}

#[test]
fn a_route_naming_no_room_is_its_own_item() {
    assert_eq!(item_of(""), "");
}
