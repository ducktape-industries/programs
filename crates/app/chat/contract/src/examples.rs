//! A working value of each chat op and query, as `#[tool_op]` and `#[tool_query]` name them: what
//! an agent edits rather than build one from the schema.
use crate::{FOREIGN, Op, PageRequest, Peer, PostPolicy, Principal, Query};
use std::collections::BTreeMap;

const ROOM: &str = "design";
const HEARD: &str = "@ducktape-industries/feeds/library-releases";

fn room() -> String {
    ROOM.into()
}

fn direct_across() -> String {
    crate::foreign_dm_channel_id(18, 7, 1)
}

fn every() -> PageRequest {
    PageRequest {
        after: None,
        limit: None,
    }
}

fn twenty() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

pub(crate) fn create() -> Op {
    Op::CreateChannel {
        channel_id: room(),
        name: room(),
        post_policy: PostPolicy::Open,
    }
}

pub(crate) fn dm() -> Op {
    Op::CreateDmChannel {
        counterpart: 17,
        name: "chief".into(),
    }
}

pub(crate) fn foreign_dm() -> Op {
    Op::CreateForeignDm {
        counterpart: FOREIGN | 1,
        name: "ada@example".into(),
    }
}

pub(crate) fn rename() -> Op {
    Op::RenameChannel {
        channel_id: room(),
        name: "design/review".into(),
    }
}

pub(crate) fn archive() -> Op {
    Op::SetChannelArchived {
        channel_id: room(),
        archived: true,
    }
}

pub(crate) fn seat() -> Op {
    Op::SetMembership {
        channel_id: room(),
        principal: Principal::Account(21),
        member: true,
    }
}

pub(crate) fn create_with_meta() -> Op {
    Op::CreateChannelWithMeta {
        channel_id: room(),
        name: room(),
        post_policy: PostPolicy::Open,
        meta: BTreeMap::from([(crate::RULES.to_owned(), "English, short.".to_owned())]),
    }
}

pub(crate) fn set_meta() -> Op {
    Op::SetChannelMeta {
        channel_id: room(),
        key: crate::RULES.into(),
        value: "English, short.".into(),
    }
}

pub(crate) fn remove_meta() -> Op {
    Op::RemoveChannelMeta {
        channel_id: room(),
        key: crate::RULES.into(),
    }
}

pub(crate) fn set_meta_over() -> Op {
    Op::SetChannelMetaOver {
        channel_id: room(),
        key: crate::RULES.into(),
        value: Some("English, short. Link what you cite.".into()),
        over: Some("English, short.".into()),
    }
}

pub(crate) fn join() -> Op {
    Op::Join {
        channel_id: room(),
        joined: true,
    }
}

pub(crate) fn create_inviting() -> Op {
    Op::CreateChannelInviting {
        channel_id: "summer-launch".into(),
        name: "summer launch".into(),
        post_policy: PostPolicy::Open,
        meta: BTreeMap::from([(
            "description".to_owned(),
            "Getting the summer release out, until it is out".to_owned(),
        )]),
        invited: vec![Principal::Account(18), Principal::Account(21)],
    }
}

pub(crate) fn member_counts() -> Query {
    Query::MemberCounts {
        channel_ids: vec![room()],
    }
}

pub(crate) fn channels() -> Query {
    Query::Channels { page: every() }
}

pub(crate) fn channel() -> Query {
    Query::Channel { channel_id: room() }
}

pub(crate) fn members() -> Query {
    Query::Members {
        channel_id: room(),
        page: every(),
    }
}

pub(crate) fn member() -> Query {
    Query::Member {
        channel_id: room(),
        principal: Principal::Account(21),
    }
}

pub(crate) fn accounts() -> Query {
    Query::Accounts { page: every() }
}

pub(crate) fn names() -> Query {
    Query::Names { ids: vec![room()] }
}

pub(crate) fn set_post_policy() -> Op {
    Op::SetPostPolicy {
        channel_id: room(),
        post_policy: PostPolicy::MembersOnly,
    }
}

pub(crate) fn seated() -> Query {
    Query::Seated {
        principal: Principal::Account(21),
        channel_ids: vec![room(), "general".into()],
    }
}

pub(crate) fn as_reader() -> Query {
    let asked = Query::Channel { channel_id: room() };
    Query::As {
        reader: Principal::Account(21),
        query: abi::encode(&asked),
    }
}

pub(crate) fn link() -> Op {
    Op::Link {
        channel_id: room(),
        peer: Some(Peer {
            link: 1,
            channel_id: room(),
        }),
    }
}

pub(crate) fn peer() -> Query {
    Query::Peer { channel_id: room() }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![vec![room(), "1".into()]],
        page: twenty(),
    })
}

pub(crate) fn link_preview() -> Query {
    Query::LinkPreview {
        path: vec!["general".into()],
        lines: 3,
    }
}

pub(crate) fn delivered() -> Op {
    Op::Delivered {
        channel_id: room(),
        message_id: "hello-1".into(),
        delivery: ::crosspond_trait::Delivery {
            to: 1,
            seq: 1,
            result: Ok(Vec::new()),
        },
    }
}

pub(crate) fn seats_delivered() -> Op {
    Op::SeatsDelivered {
        channel_id: room(),
        account: 18,
        after: 15,
        delivery: ::crosspond_trait::Delivery {
            to: 1,
            seq: 2,
            result: Ok(Vec::new()),
        },
    }
}

pub(crate) fn write_delivered() -> Op {
    Op::WriteDelivered {
        channel_id: room(),
        write: crate::SentWrite::Reaction {
            message_id: "hello-1".into(),
            account: 18,
            emoji: "👍".into(),
        },
        delivery: ::crosspond_trait::Delivery {
            to: 1,
            seq: 3,
            result: Ok(Vec::new()),
        },
    }
}

pub(crate) fn news() -> Op {
    Op::News(conversations_contract::NewsTold {
        kind: crate::discussed::ROOM.into(),
        id: direct_across(),
        ours: 18,
        theirs: FOREIGN | 7,
        news: conversations_contract::News::Asked { package: None },
        undone: Some(conversations_contract::Undone::Ask),
    })
}

pub(crate) fn news_delivered() -> Op {
    Op::NewsDelivered {
        channel_id: direct_across(),
        undone: conversations_contract::Undone::Ask,
        delivery: ::crosspond_trait::Delivery {
            to: 1,
            seq: 4,
            result: Ok(Vec::new()),
        },
    }
}

pub(crate) fn sealed_only() -> Query {
    Query::SealedOnly {
        kind: crate::discussed::ROOM.into(),
        id: direct_across(),
    }
}

pub(crate) fn seals_across() -> Query {
    Query::SealsAcross {
        channel_id: direct_across(),
    }
}

pub(crate) fn pond() -> Op {
    Op::Pond {
        greeting: conversations_contract::parse_message("Hello from our network."),
        link: 3,
    }
}

pub(crate) fn open_pond() -> Op {
    Op::OpenPond { link: 3 }
}

pub(crate) fn deliveries() -> Query {
    Query::Deliveries {
        channel_id: room(),
        message_ids: vec!["hello-1".into()],
    }
}

pub(crate) fn untaken() -> Query {
    Query::Untaken {
        channel_id: room(),
        page: every(),
    }
}

pub(crate) fn rooms_named() -> Query {
    Query::RoomsNamed {
        starts: "gen".into(),
        page: every(),
    }
}

pub(crate) fn directs() -> Query {
    Query::Directs {
        reader: Principal::Account(18),
        page: every(),
    }
}

pub(crate) fn rooms_under() -> Query {
    Query::RoomsUnder {
        starts: "team-".into(),
        page: every(),
    }
}

pub(crate) fn delivered_over() -> Query {
    Query::DeliveredOver {
        channel_id: room(),
        message_ids: vec!["hello-1".into()],
    }
}

fn reacted() -> conversations_contract::Told {
    conversations_contract::Told {
        kind: crate::discussed::ROOM.into(),
        id: room(),
        seq: 7,
        message_id: "hello-1".into(),
        author: Principal::Account(21),
        event: conversations_contract::Event::Reacted {
            emoji: "👍".into(),
            on: true,
        },
    }
}

pub(crate) fn told() -> Op {
    Op::Told(reacted())
}

pub(crate) fn written() -> Op {
    Op::Written(reacted().into())
}

pub(crate) fn handed() -> Op {
    Op::Handed { through: vec![] }
}

pub(crate) fn delete_message() -> Op {
    Op::DeleteMessage {
        channel_id: room(),
        seq: 1,
    }
}

pub(crate) fn holds() -> Query {
    Query::Holds {
        message_id: "msg-1".into(),
    }
}

pub(crate) fn label() -> Query {
    Query::Label {
        kind: crate::discussed::ROOM.into(),
        id: room(),
    }
}

pub(crate) fn hearing() -> Query {
    Query::Hearing {
        kind: crate::discussed::ROOM.into(),
        id: crate::dm_channel_id(15, 21),
    }
}

pub(crate) fn in_room() -> Query {
    Query::InRoom {
        kind: crate::discussed::ROOM.into(),
        id: room(),
        accounts: vec![15, 21],
    }
}

pub(crate) fn nameable() -> Query {
    Query::Nameable {
        kind: crate::discussed::ROOM.into(),
        id: room(),
        accounts: vec![15, FOREIGN + 18],
    }
}

pub(crate) fn held() -> Query {
    Query::Held { limit: 200 }
}

pub(crate) fn discussable() -> Query {
    Query::Discussable {
        kind: crate::discussed::ROOM.into(),
        id: room(),
    }
}

pub(crate) fn may_post() -> Query {
    Query::MayPost {
        kind: crate::discussed::ROOM.into(),
        id: room(),
        sender: Principal::Account(21),
    }
}

pub(crate) fn link_tail() -> Query {
    Query::Link {
        tail: vec![room(), "42".into()],
    }
}

pub(crate) fn withdraw_offers() -> Op {
    Op::WithdrawOffers {
        channel_id: "general".into(),
        after: None,
    }
}

pub(crate) fn fetched() -> Op {
    Op::Fetched {
        link: 1,
        request: 1,
        blob: crate::BlobId::Sha256([4; 32]),
        state: ::crosspond_trait::Carrying::Received,
    }
}

pub(crate) fn rooms() -> Query {
    Query::Rooms {
        reader: Some(Principal::Account(15)),
        page: PageRequest::every(),
        heads: false,
    }
}

pub(crate) fn rooms_of() -> Query {
    Query::RoomsOf {
        reader: Some(Principal::Account(15)),
        ids: vec![room()],
    }
}

pub(crate) fn transferred() -> Op {
    let key = crate::owned_key(&room());
    Op::Transferred {
        event: ownership_contract::KeyEvent::Transferred { key },
    }
}

pub(crate) fn set_newcomers_room() -> Op {
    Op::SetNewcomersRoom {
        channel_id: Some(room()),
    }
}

pub(crate) fn hear() -> Op {
    Op::Hear {
        channel_id: room(),
        address: HEARD.into(),
        on: true,
    }
}

pub(crate) fn hears() -> Query {
    Query::Hears {
        channel_id: room(),
        page: every(),
    }
}

pub(crate) fn heard_in() -> Query {
    Query::HeardIn {
        address: HEARD.into(),
        page: every(),
    }
}

pub(crate) fn links_found() -> Query {
    Query::LinksFound(::store::found::LinksFound {
        text: "design".into(),
        page: PageRequest::first(20),
    })
}

pub(crate) fn link_things() -> Query {
    Query::LinkThings(::store::things::LinkThings {
        paths: vec![vec!["general".into(), "120".into()]],
        page: PageRequest::first(20),
    })
}

pub(crate) fn links_listed() -> Query {
    Query::LinksListed(::store::things::LinksListed {
        page: PageRequest::first(20),
    })
}

pub(crate) fn tool() -> Query {
    Query::Tool(crate::tool::ToolQuery::Channels(
        crate::tool::ChannelsArgs {
            name: Some("design".into()),
            account: None,
            member: None,
            limit: None,
            cursor: None,
        },
    ))
}
