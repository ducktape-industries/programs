//! The labels of a room and of its kind as a view reads them, through chat's schema and its code.
use super::*;

#[test]
fn a_room_link_reads_as_its_name_and_a_missing_room_as_none() {
    let chat = Chat::with_channel(PostPolicy::Open);
    let general = vec!["general".to_owned()];
    let missing = vec!["nowhere".to_owned()];
    for limit in [1, 20] {
        assert_eq!(
            conformance::labels::read::<crate::Chat>(
                &chat.store,
                chat.env(Origin::Root, None),
                &[missing.clone(), general.clone()],
                limit,
            ),
            vec![
                (general.clone(), Some("#general".to_owned())),
                (missing.clone(), None),
            ]
        );
    }
}

#[test]
fn the_kind_of_a_room_is_named_in_every_language_chat_brings() {
    use ::program::owns;

    const LEN: usize = owns::length(crate::Chat::OWNS);
    let section = owns::section::<crate::Chat, LEN>();
    let kinds = owns::read(&section).unwrap();
    let channels = kinds
        .iter()
        .find(|kind| kind.kind == "chat.channel")
        .unwrap();
    let names = channels
        .called
        .iter()
        .map(|(tag, name)| (tag.as_str(), name.as_str()))
        .collect::<Vec<_>>();
    let packed = crate::sentences::chat_channels
        .in_each()
        .collect::<Vec<_>>();
    assert_eq!(names, packed);
}
