use super::*;

#[test]
fn a_message_id_names_the_conversation_and_the_call_it_was_made_of() {
    for call in ["toolu_01Ab", "answer-7-2"] {
        assert_eq!(call_of(&message_id(41, call)), Some((41, call)));
    }
    for id in ["m1", "harness-41", "harness-x-toolu_01Ab"] {
        assert_eq!(call_of(id), None, "{id}");
    }
}
