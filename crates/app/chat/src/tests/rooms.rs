//! How an op reads in the explorer (`describe`).
use super::channels::meta;
use super::*;
use crate::describe;

#[test]
fn a_channels_meta_reads_as_its_keys_and_values() {
    use describe::{Value, field};
    let created = describe(&Op::CreateChannelWithMeta {
        channel_id: "channel-1".into(),
        name: "j-020".into(),
        post_policy: PostPolicy::Open,
        meta: meta(&[("category", "Jobs")]),
    });
    assert_eq!(created.title, "Create channel · #j-020");
    let entries = field("meta", Value::List(vec![Value::text("category: Jobs")]));
    assert!(created.fields.contains(&entries));
    let set = describe(&Op::SetChannelMeta {
        channel_id: "j-020".into(),
        key: "category".into(),
        value: "Jobs".into(),
    });
    assert_eq!(set.title, "Set channel meta · #j-020");
    let value = field("value", Value::text("Jobs"));
    assert!(set.fields.contains(&value));
    let removed = describe(&Op::RemoveChannelMeta {
        channel_id: "j-020".into(),
        key: "category".into(),
    });
    assert_eq!(removed.title, "Remove channel meta · #j-020");
    let key = field("key", Value::text("category"));
    assert!(removed.fields.contains(&key));
}

#[test]
fn a_room_that_stands_is_told_as_an_item_chat_can_name_and_no_other_room_is() {
    use describe::{Value, field};
    let channel_of = |op: Op| {
        let told = describe(&op).fields.into_iter();
        let mut channels = told.filter(|field| field.label == "channel");
        channels.next().expect("the room it is about")
    };
    let item = field(
        "channel",
        Value::Item {
            program: crate::PROGRAM.into(),
            path: vec!["j-020".into()],
            said: "#j-020".into(),
        },
    );
    let archive = |id: &str| Op::SetChannelArchived {
        channel_id: id.into(),
        archived: true,
    };
    assert_eq!(channel_of(archive("j-020")), item);
    let newcomers = Op::SetNewcomersRoom {
        channel_id: Some("j-020".into()),
    };
    assert_eq!(channel_of(newcomers), item);
    let direct = channel_of(archive("dm-15-17"));
    assert_eq!(direct, field("channel", Value::text("DM")));
    let made = channel_of(Op::CreateChannel {
        channel_id: "j-020".into(),
        name: "launch".into(),
        post_policy: PostPolicy::Open,
    });
    assert_eq!(made, field("channel", Value::text("#j-020")));
}
