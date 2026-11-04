//! A working value of each chat op and query, as `#[tool_op]` and `#[tool_query]` name them: what
//! an agent edits rather than build one from the schema.
use std::collections::BTreeMap;

use crate::message::Status;
use crate::{
    Block, Foreign, Mark, Notice, Notices, Op, PageRequest, Peer, PeerMessage, PeerWrite,
    PostPolicy, Principal, Query, Span,
};
use crate::{DeviceWrap, EpochWrap};

const ROOM: &str = "design";

fn room() -> String {
    ROOM.into()
}

fn me() -> Vec<Principal> {
    vec![Principal::Account(21)]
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
        counterpart: Foreign {
            network: [0x22; 32],
            account: 22,
        },
        name: "chief@sealpond".into(),
    }
}

pub(crate) fn rename() -> Op {
    Op::RenameChannel {
        channel_id: room(),
        name: "design review".into(),
    }
}

pub(crate) fn archive() -> Op {
    Op::SetChannelArchived {
        channel_id: room(),
        archived: true,
    }
}

pub(crate) fn post() -> Op {
    let hello = Span::plain("hello ");
    let chief = Span {
        text: "chief".into(),
        marks: vec![Mark::Mention(Principal::Account(17))],
    };
    Op::PostMessage {
        channel_id: room(),
        message_id: "m-1".into(),
        blocks: vec![Block::Paragraph(vec![hello, chief])],
        thread: None,
    }
}

pub(crate) fn edit() -> Op {
    Op::EditMessage {
        channel_id: room(),
        seq: 4,
        blocks: vec![Block::paragraph("hello again")],
        base_rev: None,
    }
}

pub(crate) fn delete() -> Op {
    Op::DeleteMessage {
        channel_id: room(),
        seq: 4,
    }
}

pub(crate) fn react() -> Op {
    Op::AddReaction {
        channel_id: room(),
        seq: 4,
        emoji: "👍".into(),
    }
}

pub(crate) fn unreact() -> Op {
    Op::RemoveReaction {
        channel_id: room(),
        seq: 4,
        emoji: "👍".into(),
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

pub(crate) fn listen() -> Op {
    Op::Listen {
        channel_id: room(),
        listening: true,
    }
}

pub(crate) fn notices() -> Op {
    Op::SetNotices {
        channel_id: room(),
        notices: Some(Notices::Mentions),
    }
}

pub(crate) fn adopt() -> Op {
    Op::AdoptOwners {
        kind: "chat.message".into(),
        after: None,
        limit: 100,
    }
}

pub(crate) fn index_text() -> Op {
    Op::IndexText {
        after: None,
        limit: 100,
    }
}

pub(crate) fn fill_posted_in() -> Op {
    Op::FillPostedIn {
        after: None,
        limit: 100,
    }
}

pub(crate) fn fold_reactions() -> Op {
    Op::FoldReactions {
        after: None,
        limit: 100,
    }
}

pub(crate) fn count_replies() -> Op {
    Op::CountReplies {
        after: None,
        limit: 100,
    }
}

pub(crate) fn fill_answered() -> Op {
    Op::FillAnswered {
        after: None,
        limit: 100,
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
        channel_id: room(),
        name: room(),
        post_policy: PostPolicy::Open,
        meta: BTreeMap::new(),
        invited: vec![crate::Principal::Account(18)],
    }
}

pub(crate) fn join_everyone() -> Op {
    Op::JoinEveryone { limit: 10 }
}

pub(crate) fn unjoin_uninvolved() -> Op {
    Op::UnjoinUninvolved {
        since: 1000,
        until: 2000,
        limit: 10,
    }
}

pub(crate) fn unjoin_revoked() -> Op {
    Op::UnjoinRevoked {
        since: 1000,
        until: 2000,
        limit: 10,
    }
}

pub(crate) fn member_counts() -> Query {
    Query::MemberCounts {
        channel_ids: vec![room()],
    }
}

pub(crate) fn set_room_names() -> Op {
    Op::SetRoomNames {
        patterns: vec!["jobs/j-*".into(), "draft/*".into(), "general".into()],
    }
}

pub(crate) fn watch() -> Op {
    Op::Watch {
        channel_id: room(),
        watching: true,
    }
}

pub(crate) fn post_text() -> Op {
    Op::Post {
        channel_id: room(),
        message_id: "m-2".into(),
        text: "hello <@17>, the **draft** is up".into(),
        thread: None,
    }
}

pub(crate) fn channels() -> Query {
    Query::Channels { page: every() }
}

pub(crate) fn channel() -> Query {
    Query::Channel { channel_id: room() }
}

pub(crate) fn by_id() -> Query {
    Query::MessageById {
        message_id: "m-1".into(),
    }
}

pub(crate) fn attention() -> Query {
    Query::ThreadAttention {
        channel_id: room(),
        author: Principal::Account(21),
    }
}

pub(crate) fn roots() -> Query {
    Query::Roots {
        channel_id: room(),
        viewer: me(),
        page: twenty(),
    }
}

pub(crate) fn around() -> Query {
    Query::MessagesAround {
        channel_id: room(),
        seq: 40,
        viewer: me(),
        page: twenty(),
    }
}

pub(crate) fn thread() -> Query {
    Query::Thread {
        channel_id: room(),
        root_seq: 4,
        viewer: me(),
        page: every(),
    }
}

pub(crate) fn members() -> Query {
    Query::Members {
        channel_id: room(),
        page: every(),
    }
}

pub(crate) fn tagged() -> Query {
    Query::TagSearch {
        tag: "release".into(),
        viewer: me(),
        channel_id: None,
        page: twenty(),
    }
}

pub(crate) fn accounts() -> Query {
    Query::Accounts { page: every() }
}

pub(crate) fn reactors() -> Query {
    Query::Reactors {
        channel_id: room(),
        seqs: vec![4, 5],
    }
}

pub(crate) fn clients() -> Query {
    Query::Clients {
        channel_id: room(),
        seqs: vec![4, 5],
    }
}

pub(crate) fn listening() -> Query {
    Query::Listening {
        account: 21,
        page: every(),
    }
}

pub(crate) fn followed() -> Query {
    Query::Followed {
        channel_id: room(),
        account: 21,
        roots: vec![4],
    }
}

pub(crate) fn cut() -> Query {
    Query::Notices {
        account: 21,
        page: every(),
    }
}

pub(crate) fn watching() -> Query {
    Query::Watching {
        account: 21,
        page: every(),
    }
}

pub(crate) fn chosen() -> Query {
    Query::Chosen {
        account: 21,
        channel_id: room(),
    }
}

pub(crate) fn names() -> Query {
    Query::Names { ids: vec![room()] }
}

pub(crate) fn posted_in() -> Query {
    Query::PostedIn {
        account: 21,
        page: every(),
    }
}

pub(crate) fn choose_for_many() -> Op {
    Op::ChooseForMany {
        accounts: vec![21, 22],
        channel_id: room(),
        listening: false,
        notices: Some(Notices::Mentions),
    }
}

pub(crate) fn chosen_by() -> Query {
    Query::ChosenBy {
        channel_id: room(),
        accounts: vec![21, 22],
    }
}

pub(crate) fn unread() -> Query {
    Query::Unread {
        account: 21,
        rooms: vec![(room(), 40)],
    }
}

pub(crate) fn text_search() -> Query {
    Query::TextSearch {
        text: "deploy".into(),
        viewer: me(),
        channel_id: None,
        page: twenty(),
    }
}

pub(crate) fn notify() -> Op {
    Op::Notify {
        channel_id: room(),
        message_id: "pods-builds-1-ended".into(),
        thread: None,
        notice: ended(),
    }
}

pub(crate) fn notify_with() -> Op {
    Op::NotifyWith {
        channel_id: room(),
        message_id: "pods-builds-1-ended".into(),
        thread: None,
        notice: ended(),
        by: Some(Principal::Account(15)),
        text: Some("The log stops at `make check`.".into()),
    }
}

fn ended() -> Notice {
    Notice {
        kind: "pod".into(),
        group: "builds-1".into(),
        subject: "pod builds-1".into(),
        link: None,
        status: Status::Failed,
        detail: "exit code 1".into(),
        concerns: vec![21],
    }
}

pub(crate) fn take() -> Op {
    Op::Take {
        channel_id: room(),
        thread: Some(4),
    }
}

pub(crate) fn release() -> Op {
    Op::Release {
        channel_id: room(),
        thread: Some(4),
    }
}

pub(crate) fn watch_places() -> Op {
    Op::WatchPlaces { deliver: vec![0] }
}

pub(crate) fn migrate() -> Op {
    Op::Migrate {
        height: 300_000,
        first: Some("ducktape-industries/wake".into()),
        last: None,
    }
}

pub(crate) fn busy() -> Query {
    Query::Busy {
        channel_id: room(),
        thread: Some(4),
        for_account: 21,
    }
}

pub(crate) fn holders() -> Query {
    Query::Holders {
        channel_id: room(),
        thread: Some(4),
        page: every(),
    }
}

pub(crate) fn break_place() -> Op {
    Op::Break {
        channel_id: room(),
        thread: Some(4),
    }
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
    let asked = Query::Roots {
        channel_id: room(),
        viewer: me(),
        page: PageRequest::default(),
    };
    Query::As {
        reader: Principal::Account(21),
        query: abi::encode(&asked),
    }
}

pub(crate) fn repliers() -> Query {
    Query::Repliers {
        channel_id: room(),
        roots: vec![4, 9],
    }
}

pub(crate) fn link() -> Op {
    Op::Link {
        channel_id: room(),
        peer: Some(Peer {
            network: [0x22; 32],
            channel_id: room(),
        }),
    }
}

pub(crate) fn from_peer() -> Op {
    Op::FromPeer {
        channel_id: room(),
        write: PeerWrite::React {
            message: PeerMessage::There("hello-1".into()),
            emoji: "👍".into(),
            on: true,
        },
    }
}

pub(crate) fn peer() -> Query {
    Query::Peer { channel_id: room() }
}

pub(crate) fn foreigners() -> Query {
    Query::Foreigners { page: twenty() }
}

fn device() -> [u8; 32] {
    [0x5e; 32]
}

fn sealed_room() -> String {
    "dm-15-21".into()
}

pub(crate) fn publish_device_key() -> Op {
    Op::PublishDeviceKey {
        key: device(),
        sig: vec![0x51; 64],
    }
}

pub(crate) fn retire_device_key() -> Op {
    Op::RetireDeviceKey { key: device() }
}

pub(crate) fn seal() -> Op {
    Op::Seal {
        channel_id: sealed_room(),
        wraps: vec![DeviceWrap {
            device: device(),
            wrapped: vec![0; 80],
        }],
    }
}

pub(crate) fn post_sealed() -> Op {
    Op::PostSealed {
        channel_id: sealed_room(),
        message_id: "hello-2".into(),
        thread: None,
        epoch: 0,
        nonce: [0; 24],
        ct: vec![0; 40],
    }
}

pub(crate) fn rekey() -> Op {
    Op::Rekey {
        channel_id: sealed_room(),
        epoch: 1,
        wraps: vec![DeviceWrap {
            device: device(),
            wrapped: vec![0; 80],
        }],
    }
}

pub(crate) fn wrap() -> Op {
    Op::Wrap {
        channel_id: sealed_room(),
        wraps: vec![EpochWrap {
            epoch: 0,
            device: device(),
            wrapped: vec![0; 80],
        }],
    }
}

pub(crate) fn unopenable() -> Op {
    Op::Unopenable {
        channel_id: sealed_room(),
        epoch: 0,
        device: device(),
    }
}

pub(crate) fn device_keys() -> Query {
    Query::DeviceKeys {
        accounts: vec![15, 21],
    }
}

pub(crate) fn sealing() -> Query {
    Query::Sealing {
        channel_ids: vec![sealed_room()],
    }
}

pub(crate) fn wraps() -> Query {
    Query::Wraps {
        channel_id: sealed_room(),
        devices: vec![device()],
    }
}

pub(crate) fn sealed() -> Query {
    Query::Sealed {
        channel_id: sealed_room(),
        seqs: vec![1, 2],
    }
}

pub(crate) fn quotes() -> Query {
    Query::Quotes {
        sources: vec![(room(), 1)],
        page: twenty(),
    }
}

pub(crate) fn prepare_live() -> Op {
    Op::PrepareLive {
        channel_id: "general".into(),
    }
}

pub(crate) fn post_also_in_channel() -> Op {
    Op::PostAlsoInChannel {
        channel_id: room(),
        message_id: "m-2".into(),
        blocks: vec![Block::Paragraph(vec![Span::plain("see the thread")])],
        thread: 1,
    }
}

pub(crate) fn post_sealed_also_in_channel() -> Op {
    Op::PostSealedAlsoInChannel {
        channel_id: sealed_room(),
        message_id: "hello-3".into(),
        thread: 1,
        epoch: 0,
        nonce: [0; 24],
        ct: vec![0; 40],
    }
}

pub(crate) fn in_timeline() -> Query {
    Query::InTimeline {
        channel_id: room(),
        seqs: vec![1, 2],
    }
}

pub(crate) fn read_counts() -> Query {
    Query::ReadCounts {
        account: 1,
        rooms: vec![("general".into(), crate::ReadPosition::at(0))],
    }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews {
        paths: vec![vec![room(), "1".into()]],
        page: twenty(),
    }
}

pub(crate) fn add_emoji() -> Op {
    Op::AddEmoji {
        name: "partyduck".into(),
        image: crate::BlobId::Sha256([0; 32]),
    }
}

pub(crate) fn remove_emoji() -> Op {
    Op::RemoveEmoji {
        name: "partyduck".into(),
    }
}

pub(crate) fn emojis() -> Query {
    Query::Emojis { page: twenty() }
}

pub(crate) fn unreads() -> Query {
    Query::Unreads {
        account: 1,
        rooms: vec![("general".into(), crate::ReadPosition::at(0))],
        rows: 3,
        page: twenty(),
    }
}

pub(crate) fn attached() -> Query {
    Query::Attached {
        path: "/chat/general/m1/plan.txt".into(),
        snapshot: [0; 32],
    }
}

pub(crate) fn asks() -> Query {
    Query::Asks {
        account: 1,
        rows: 3,
        page: twenty(),
    }
}

pub(crate) fn for_me() -> Query {
    Query::ForMe {
        account: 1,
        rooms: vec![("general".into(), crate::ReadPosition::at(0))],
        rows: 3,
        page: twenty(),
    }
}

pub(crate) fn concerned() -> Query {
    Query::Concerned {
        channel_id: "general".into(),
        after: 41,
        page: twenty(),
    }
}

pub(crate) fn save_message() -> Op {
    Op::SaveMessage {
        channel_id: room(),
        seq: 4,
        saved: true,
    }
}

pub(crate) fn saved() -> Query {
    Query::Saved {
        account: 21,
        page: twenty(),
    }
}

pub(crate) fn saved_in() -> Query {
    Query::SavedIn {
        account: 21,
        channel_id: room(),
        page: twenty(),
    }
}

pub(crate) fn answered() -> Query {
    Query::Answered {
        account: 18,
        page: twenty(),
    }
}

pub(crate) fn link_preview() -> Query {
    Query::LinkPreview {
        path: vec!["general".into(), "42".into()],
        lines: 3,
    }
}

pub(crate) fn request_key() -> Op {
    Op::RequestKey {
        channel_id: "dm-1-10".into(),
        message_id: "key-1".into(),
        label: "OPENAI_API_KEY".into(),
        recipient: [7; 32],
    }
}

pub(crate) fn answer_key() -> Op {
    Op::AnswerKey {
        channel_id: "dm-1-10".into(),
        request: 4,
        message_id: "key-1-answer".into(),
        sealed: b"age-encryption.org/v1\n".to_vec(),
    }
}

pub(crate) fn withdraw_key_request() -> Op {
    Op::WithdrawKeyRequest {
        channel_id: "dm-1-10".into(),
        request: 4,
        message_id: "key-1-withdrawn".into(),
    }
}

pub(crate) fn keys() -> Query {
    Query::Keys {
        channel_id: "dm-1-10".into(),
        seqs: vec![4, 5],
    }
}
