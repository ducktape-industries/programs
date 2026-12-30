//! The greeting chat's guide gives crosspond's door is one crosspond keeps and chat reads.
use ::program::schema::interface;
use borsh::schema::BorshSchemaContainer;
use borsh_json::Interface;
use conversations::{Block, Mark, Principal};
use serde_json::{Value, json};

fn written(schema: BorshSchemaContainer, op: &Value) -> Vec<u8> {
    let shapes = Interface::read(&borsh::to_vec(&schema).unwrap()).unwrap();
    shapes
        .encode_op(op)
        .unwrap_or_else(|fault| panic!("{fault}: {op}"))
}

#[test]
fn the_door_of_chats_guide_greets_a_newcomer_with_words_that_tag_an_agent() {
    let guide = include_str!("../../../chat/README.md");
    let (_, told) = guide
        .split_once("\n## Have an agent answer whoever comes through the door\n")
        .unwrap();
    let (_, shown) = told.split_once("```json\n").unwrap();
    let (shown, _) = shown.split_once("```").unwrap();
    let mut shown: Value = serde_json::from_str(shown).unwrap();
    let carried = &mut shown["open_door"]["greeting"]["op"];
    *carried = json!(abi::hex(&written(interface::<chat::Chat>(), carried)));

    let opens: crosspond::Op =
        abi::decode(&written(interface::<crosspond::Crosspond>(), &shown)).unwrap();
    let crosspond::Op::OpenDoor {
        greeting: Some(greeting),
        ..
    } = opens
    else {
        panic!("it opens the door with a greeting: {opens:?}");
    };
    assert_eq!(greeting.role, chat::ROLE);
    let chat::Op::Pond { greeting, link: 0 } = abi::decode(&greeting.op).unwrap() else {
        panic!("it is chat's greeting, for a link still to come");
    };
    let [Block::Paragraph(spans)] = greeting.as_slice() else {
        panic!("one paragraph: {greeting:?}");
    };
    let tags = |mark: &Mark| matches!(mark, Mark::Mention(Principal::Account(_)));
    assert!(spans.iter().flat_map(|span| &span.marks).any(tags));
}
