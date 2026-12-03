//! A resource's label is its program's to give: conversations asks the label hook and answers
//! it, and a program with no hook, or a resource it does not know, has none.
use super::{GENERAL, Talk, room};
use crate::{Label, Posting, Query, Reply, Resource};

fn label(talk: &Talk, resource: Resource) -> Option<Label> {
    let Reply::Label(label) = talk.ask(Query::Label { resource }) else {
        panic!("Label answers a label");
    };
    label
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
