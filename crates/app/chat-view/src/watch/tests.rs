use super::item_of;

#[test]
fn a_room_its_messages_and_its_threads_are_one_item() {
    assert_eq!(item_of("general"), "general");
    assert_eq!(item_of("general/42"), "general");
    assert_eq!(item_of("general/42/7"), "general");
}

#[test]
fn a_route_naming_no_room_is_its_own_item() {
    assert_eq!(item_of(""), "");
}
