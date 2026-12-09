//! A resource's label is its program's to give: conversations asks the label hook and answers
//! it, and a program with no hook, or a resource it does not know, has none. A part of a
//! resource is labelled the same way through its program's part label hook, and an object is placed
//! through its program's place hook.
use super::rooms::{LINE, ROOMS, STRAY, place_of_tags};
use super::{ADA, GENERAL, ROOM_PROGRAM, Talk, at, room};
use crate::{Address, Label, Op, Part, Posting, Query, Reply, Resource, Tags};

fn label(talk: &Talk, resource: Resource) -> Option<Label> {
    let Reply::Label(label) = talk.ask(Query::Label { resource }) else {
        panic!("Label answers a label");
    };
    label
}

fn place_label(talk: &Talk, at: Address) -> Option<Label> {
    let Reply::Label(label) = talk.ask(Query::PlaceLabel { at }) else {
        panic!("PlaceLabel answers a label");
    };
    label
}

fn line(room_id: &str, line: &str) -> Address {
    Address::at(room(room_id), vec![Part::new(LINE, line)])
}

#[test]
fn a_resource_is_named_as_its_program_names_it() {
    let talk = Talk::with_room(Posting::Anyone);
    let named = Label {
        title: format!("Room {GENERAL}"),
        path: vec![GENERAL.to_owned()],
    };
    assert_eq!(label(&talk, room(GENERAL)), Some(named));
    assert_eq!(label(&talk, room("absent")), None);
    let unheard = Resource::new("elsewhere", "room", GENERAL);
    assert_eq!(label(&talk, unheard), None);
}

#[test]
fn a_message_is_named_as_its_conversation_and_links_to_its_place_there() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&super::ADA, "m1", "hello", None);
    let message = Resource::new(crate::PROGRAM, crate::attributed::MESSAGE, "m1");
    let named = Label {
        title: format!("Room {GENERAL}"),
        path: crate::link::path(&super::at(GENERAL, None), Some(1)),
    };
    assert_eq!(label(&talk, message), Some(named));
    let unknown = Resource::new(crate::PROGRAM, crate::attributed::MESSAGE, "absent");
    assert_eq!(label(&talk, unknown), None);
}

#[test]
fn a_part_is_named_as_its_resources_program_names_it() {
    let talk = Talk::with_room(Posting::Anyone);
    let named = Label {
        title: format!("Line 3 of room {GENERAL}"),
        path: vec![GENERAL.to_owned(), "3".to_owned()],
    };
    assert_eq!(place_label(&talk, line(GENERAL, "3")), Some(named));
    assert_eq!(place_label(&talk, line("absent", "3")), None);
    let other_part = Address::at(room(GENERAL), vec![Part::new("cell", "3")]);
    assert_eq!(place_label(&talk, other_part), None);
    let unheard = Address::at(
        Resource::new("elsewhere", "room", GENERAL),
        vec![Part::new(LINE, "3")],
    );
    assert_eq!(place_label(&talk, unheard), None);
}

#[test]
fn a_place_with_no_part_is_named_as_its_resource_and_a_thread_as_its_place() {
    let talk = Talk::with_room(Posting::Anyone);
    assert_eq!(
        place_label(&talk, Address::of(room(GENERAL))),
        label(&talk, room(GENERAL))
    );
    assert_eq!(
        place_label(&talk, at(GENERAL, Some(1))),
        label(&talk, room(GENERAL))
    );
    let mut threaded = line(GENERAL, "3").anchor;
    threaded.push(Part::new(crate::address::MESSAGE, "4"));
    assert_eq!(
        place_label(&talk, Address::at(room(GENERAL), threaded)),
        place_label(&talk, line(GENERAL, "3"))
    );
}

#[test]
fn a_part_label_hook_is_registered_by_its_program_and_never_by_a_signer() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let register = Op::RegisterPartLabel {
        part_label: Tags { query: 9, reply: 9 },
    };
    assert_eq!(talk.refused(&ADA, register), ::program::code::UNAUTHORIZED);
    assert!(place_label(&talk, line(GENERAL, "3")).is_some());
}

fn place_of(talk: &Talk, object: Resource) -> Option<Address> {
    let Reply::Place(place) = talk.ask(Query::PlaceOf { object }) else {
        panic!("PlaceOf answers a place");
    };
    place
}

#[test]
fn an_object_sits_where_its_program_places_it_and_only_in_that_programs_conversations() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let line_three = Resource::new(ROOMS, LINE, &format!("{GENERAL}.3"));
    assert_eq!(place_of(&talk, line_three.clone()), None);
    let place_of_tags = Op::RegisterPlaceOf {
        place_of: place_of_tags(),
    };
    talk.ok(&ROOM_PROGRAM, place_of_tags);
    assert_eq!(place_of(&talk, line_three), Some(line(GENERAL, "3")));
    assert_eq!(
        place_of(&talk, Resource::new(ROOMS, LINE, "absent.3")),
        None
    );
    assert_eq!(place_of(&talk, Resource::new(ROOMS, STRAY, GENERAL)), None);
    let unheard = Resource::new("elsewhere", LINE, &format!("{GENERAL}.3"));
    assert_eq!(place_of(&talk, unheard), None);
}

#[test]
fn a_place_hook_is_registered_by_its_program_and_never_by_a_signer() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let register = Op::RegisterPlaceOf {
        place_of: place_of_tags(),
    };
    assert_eq!(talk.refused(&ADA, register), ::program::code::UNAUTHORIZED);
}
