//! A working value of each conversations op and query, as `#[tool_op]` and `#[tool_query]` name
//! them: what an agent edits rather than build one from the schema.
use crate::message::Status;
use crate::{
    Address, Block, DraftWrite, Hooks, Mark, Notice, Notices, Op, PageRequest, Part, Principal,
    Query, Resource, Span, Tags,
};

fn folder() -> Resource {
    Resource::new("ducktape-industries/files", "files.path", "/shared/design")
}

fn room() -> Resource {
    Resource::new("ducktape-industries/chat", "room", "design")
}

fn sealed_room() -> Resource {
    Resource::new("ducktape-industries/chat", "room", "dm-7-8")
}

fn thread_of(resource: Resource, root: u64) -> Address {
    Address::at(
        resource,
        vec![Part::new(crate::address::MESSAGE, &root.to_string())],
    )
}

fn me() -> Vec<Principal> {
    vec![Principal::Account(21)]
}

fn twenty() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

fn hello() -> Vec<Block> {
    vec![Block::Paragraph(vec![
        Span::plain("Reorganize this folder by area, "),
        Span {
            text: "@tech".into(),
            marks: vec![Mark::Mention(Principal::Account(21))],
        },
    ])]
}

pub(crate) fn post() -> Op {
    Op::Post {
        at: Address::of(folder()),
        message_id: "design-1".into(),
        blocks: hello(),
        in_timeline: false,
    }
}

pub(crate) fn post_text() -> Op {
    Op::PostText {
        at: thread_of(room(), 4),
        message_id: "design-2".into(),
        text: "Done: the folder is sorted by area.".into(),
    }
}

pub(crate) fn notify() -> Op {
    Op::Notify {
        at: Address::of(room()),
        message_id: "pods-builds-1-ended".into(),
        notice: Notice {
            kind: "pod".into(),
            group: "builds-1".into(),
            subject: "pod builds-1".into(),
            link: None,
            status: Status::Failed,
            detail: "exit code 1".into(),
            concerns: vec![21],
        },
        by: Some(Principal::Account(15)),
        text: Some("The log stops at `make check`.".into()),
    }
}

pub(crate) fn edit() -> Op {
    Op::Edit {
        resource: folder(),
        seq: 1,
        blocks: hello(),
        base_rev: Some(0),
    }
}

pub(crate) fn edit_over() -> Op {
    Op::EditOver {
        resource: folder(),
        seq: 1,
        blocks: hello(),
        over: vec![Block::paragraph("hello")],
    }
}

pub(crate) fn delete() -> Op {
    Op::Delete {
        resource: folder(),
        seq: 1,
    }
}

pub(crate) fn report() -> Op {
    Op::Report {
        resource: room(),
        seq: Some(42),
        note: Some("It threatens someone.".into()),
    }
}

pub(crate) fn settle_report() -> Op {
    Op::SettleReport { number: 1 }
}

pub(crate) fn keep_drafts() -> Op {
    Op::KeepDrafts {
        drafts: vec![DraftWrite {
            place: [7; 32],
            over: None,
            sealed: Some(vec![1, 2, 3]),
        }],
    }
}

pub(crate) fn kept_drafts() -> Query {
    Query::KeptDrafts {
        account: 7,
        places: vec![[7; 32]],
    }
}

pub(crate) fn reports() -> Query {
    Query::Reports { page: twenty() }
}

pub(crate) fn new_reports() -> Query {
    Query::NewReports
}

pub(crate) fn speakers() -> Query {
    Query::Speakers {
        at: thread_of(room(), 12),
        page: twenty(),
    }
}

pub(crate) fn started() -> Query {
    Query::Started {
        at: Address::of(room()),
        after: 12,
        before: None,
        limit: 5,
    }
}

pub(crate) fn react() -> Op {
    Op::React {
        resource: folder(),
        seq: 1,
        emoji: "👍".into(),
        on: true,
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

pub(crate) fn save() -> Op {
    Op::Save {
        resource: folder(),
        seq: 1,
        saved: true,
    }
}

pub(crate) fn listen() -> Op {
    Op::Listen {
        resource: folder(),
        listening: true,
    }
}

pub(crate) fn set_notices() -> Op {
    Op::SetNotices {
        resource: room(),
        notices: Some(Notices::Off),
    }
}

pub(crate) fn watch() -> Op {
    Op::Watch {
        resource: room(),
        watching: true,
    }
}

pub(crate) fn choose_for_many() -> Op {
    Op::ChooseForMany {
        accounts: vec![21, 56],
        resource: room(),
        listening: true,
        notices: None,
    }
}

pub(crate) fn follow() -> Op {
    Op::Follow {
        resource: folder(),
        account: 21,
        following: true,
    }
}

pub(crate) fn take() -> Op {
    Op::Take {
        resource: room(),
        thread: Some(4),
    }
}

pub(crate) fn release() -> Op {
    Op::Release {
        resource: room(),
        thread: Some(4),
    }
}

pub(crate) fn break_hold() -> Op {
    Op::Break {
        resource: room(),
        thread: Some(4),
    }
}

pub(crate) fn watch_places() -> Op {
    Op::WatchPlaces { deliver: vec![] }
}

pub(crate) fn watch_posts() -> Op {
    Op::WatchPosts { deliver: vec![] }
}

pub(crate) fn publish_key_packages() -> Op {
    Op::PublishKeyPackages {
        program: "ducktape-industries/chat".into(),
        key_packages: vec![vec![0; 294]],
        last_resort: Some(vec![0; 294]),
    }
}

pub(crate) fn seal_group() -> Op {
    Op::SealGroup {
        resource: sealed_room(),
    }
}

pub(crate) fn restart_group() -> Op {
    Op::RestartGroup {
        resource: sealed_room(),
        generation: 1,
    }
}

pub(crate) fn commit() -> Op {
    Op::Commit {
        resource: sealed_room(),
        commit: vec![0; 1401],
        welcome: Some(vec![0; 2380]),
    }
}

pub(crate) fn post_mls() -> Op {
    Op::PostMls {
        at: Address::of(sealed_room()),
        message_id: "sealed-1".into(),
        message: vec![0; 160],
        in_timeline: false,
    }
}

pub(crate) fn enter() -> Op {
    Op::Enter {
        resource: sealed_room(),
        commit: vec![0; 32],
    }
}

pub(crate) fn open_door() -> Op {
    Op::OpenDoor {
        resource: sealed_room(),
        group_info: vec![0; 32],
    }
}

pub(crate) fn rejoin() -> Op {
    Op::Rejoin {
        resource: sealed_room(),
    }
}

pub(crate) fn sweep() -> Op {
    Op::Sweep { limit: 100 }
}

pub(crate) fn prepare_live() -> Op {
    Op::PrepareLive { resource: room() }
}

pub(crate) fn register() -> Op {
    Op::Register {
        hooks: Hooks {
            discussable: Tags {
                query: 60,
                reply: 50,
            },
            may_post: Some(Tags {
                query: 61,
                reply: 51,
            }),
            told: Some(70),
            link: Some(Tags {
                query: 61,
                reply: 61,
            }),
            hand: None,
            label: None,
        },
    }
}

pub(crate) fn register_hearing() -> Op {
    Op::RegisterHearing {
        hearing: Tags {
            query: 62,
            reply: 52,
        },
    }
}

pub(crate) fn register_members() -> Op {
    Op::RegisterMembers {
        members: Tags {
            query: 68,
            reply: 67,
        },
    }
}

pub(crate) fn register_written() -> Op {
    Op::RegisterWritten { written: 81 }
}

pub(crate) fn register_naming() -> Op {
    Op::RegisterNaming {
        naming: Tags {
            query: 69,
            reply: 68,
        },
    }
}

pub(crate) fn label() -> Query {
    Query::Label { resource: room() }
}

pub(crate) fn hearing() -> Query {
    Query::Hearing { resource: folder() }
}

pub(crate) fn hears() -> Query {
    Query::Hears {
        resource: room(),
        accounts: vec![15, 21],
    }
}

pub(crate) fn hearers() -> Query {
    Query::Hearers {
        resource: room(),
        page: twenty(),
    }
}

pub(crate) fn members() -> Query {
    Query::Members {
        resource: room(),
        accounts: vec![15, 21],
    }
}

pub(crate) fn nameable() -> Query {
    Query::Nameable {
        resource: room(),
        accounts: vec![15, 21],
    }
}

pub(crate) fn register_part_label() -> Op {
    Op::RegisterPartLabel {
        part_label: Tags {
            query: 63,
            reply: 53,
        },
    }
}

pub(crate) fn place_label() -> Query {
    Query::PlaceLabel {
        at: Address::at(
            Resource::new("ducktape-industries/pages", "page", "7"),
            vec![Part::new("block", "5")],
        ),
    }
}

pub(crate) fn register_place_of() -> Op {
    Op::RegisterPlaceOf {
        place_of: Tags {
            query: 28,
            reply: 26,
        },
    }
}

pub(crate) fn register_link_place() -> Op {
    Op::RegisterLinkPlace {
        link_place: Tags {
            query: 36,
            reply: 26,
        },
    }
}

pub(crate) fn register_linking() -> Op {
    Op::RegisterLinking {
        linking: Tags {
            query: 36,
            reply: 25,
        },
    }
}

pub(crate) fn register_sealing() -> Op {
    Op::RegisterSealing {
        sealed_only: Tags {
            query: 40,
            reply: 34,
        },
        news: 30,
    }
}

fn dm_across() -> Resource {
    Resource::new("ducktape-industries/chat", "room", "dm-15-18@5")
}

pub(crate) fn ask_keys() -> Op {
    Op::AskKeys {
        resource: dm_across(),
    }
}

pub(crate) fn take_news() -> Op {
    Op::TakeNews {
        resource: dm_across(),
        ours: 15,
        theirs: crate::FOREIGN | 1,
        news: crate::News::Asked {
            package: Some(vec![0; 306]),
        },
    }
}

pub(crate) fn news_refused() -> Op {
    Op::NewsRefused {
        resource: dm_across(),
        undone: crate::Undone::Group { generation: 1 },
        why: abi::Refusal::new(::program::code::WRONG_STATE, "that room is not here"),
        told: true,
    }
}

pub(crate) fn archive_there() -> Op {
    Op::ArchiveThere {
        resource: dm_across(),
        room: 1,
        epoch: 3,
        generation: 0,
        devices_epoch: 1,
        sealed: vec![0; 4096],
    }
}

pub(crate) fn answer_asks() -> Op {
    Op::AnswerAsks {
        program: "ducktape-industries/chat".into(),
        account: 15,
    }
}

pub(crate) fn across() -> Query {
    Query::Across {
        resource: dm_across(),
    }
}

pub(crate) fn group_there() -> Query {
    Query::GroupThere {
        resource: dm_across(),
        generation: None,
    }
}

pub(crate) fn commits_there() -> Query {
    Query::CommitsThere {
        resource: dm_across(),
        generation: 1,
        from: 0,
        limit: 10,
    }
}

pub(crate) fn welcome_there() -> Query {
    Query::WelcomeThere {
        resource: dm_across(),
        generation: 1,
        epoch: 0,
    }
}

pub(crate) fn last_resort() -> Query {
    Query::LastResort {
        program: "ducktape-industries/chat".into(),
        account: 15,
    }
}

pub(crate) fn archived_there() -> Query {
    Query::ArchivedThere {
        resource: dm_across(),
        room: 1,
        account: 15,
        from: 0,
        limit: 10,
    }
}

pub(crate) fn place_of() -> Query {
    Query::PlaceOf {
        object: Resource::new("ducktape-industries/pages", "block", "7.5"),
    }
}

pub(crate) fn switch() -> Op {
    Op::Switch {
        switch: crate::Switch::Threads,
        on: false,
    }
}

pub(crate) fn linked() -> Query {
    Query::Linked {
        link: "duck://example-0a1b2c3d/@ducktape-industries/chat/design/42".into(),
    }
}

pub(crate) fn linked_at() -> Query {
    Query::LinkedAt {
        link: "duck://example-0a1b2c3d/@ducktape-industries/conversations/%40ducktape-industries/pages/page/7/block:5".into(),
    }
}

pub(crate) fn switches() -> Query {
    Query::Switches {
        program: "ducktape-industries/pages".into(),
    }
}

pub(crate) fn move_history() -> Op {
    Op::Move {
        program: "ducktape-industries/chat".into(),
        limit: 200,
    }
}

pub(crate) fn retell() -> Op {
    Op::Retell {
        kind: "room".into(),
        id: "design".into(),
    }
}

pub(crate) fn relay() -> Op {
    Op::Relay {
        resource: room(),
        author: Principal::Account(crate::FOREIGN | 1),
        write: crate::Carried::Post {
            thread: None,
            message_id: "chat:3:hello-1".into(),
            blocks: hello(),
        },
    }
}

pub(crate) fn migrate() -> Op {
    Op::Migrate {
        height: 300_000,
        first: Some("ducktape-industries/task".into()),
        last: None,
    }
}

pub(crate) fn fill_discussions() -> Op {
    Op::FillDiscussions {
        from: None,
        limit: 500,
    }
}

pub(crate) fn retire_turns() -> Op {
    Op::RetireTurns { limit: 20 }
}

pub(crate) fn index_seats() -> Op {
    Op::IndexSeats { limit: 20 }
}

pub(crate) fn index_thread_links() -> Op {
    Op::IndexThreadLinks { limit: 100 }
}

pub(crate) fn thread_links() -> Query {
    Query::ThreadLinks {
        at: crate::Address::in_thread(
            crate::Resource::new("ducktape-industries/chat", "room", "general"),
            Some(12),
        ),
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn linking() -> Query {
    let room = crate::Resource::new("ducktape-industries/chat", "room", "general");
    Query::Linking {
        at: crate::Address::of(room),
        between: vec![crate::Between {
            from: 12,
            before: None,
        }],
        page: twenty(),
    }
}

pub(crate) fn reread() -> Query {
    Query::Reread {
        read: crate::Rows::Thread {
            resource: room(),
            root_seq: 4,
            viewer: me(),
            page: twenty(),
        },
        held: vec![crate::RowHeld {
            seq: 5,
            digest: [7; 16],
        }],
    }
}

pub(crate) fn by_id() -> Query {
    Query::MessageById {
        message_id: "design-1".into(),
    }
}

pub(crate) fn refused() -> Query {
    Query::Refused {
        message_id: "design-1".into(),
    }
}

pub(crate) fn attention() -> Query {
    Query::ThreadAttention {
        resource: room(),
        author: Principal::Account(21),
    }
}

pub(crate) fn roots() -> Query {
    Query::Roots {
        at: Address::of(folder()),
        viewer: me(),
        page: twenty(),
    }
}

pub(crate) fn roots_between() -> Query {
    Query::RootsBetween {
        at: Address::of(room()),
        viewer: me(),
        from: 1,
        before: Some(42),
        limit: 20,
    }
}

pub(crate) fn around() -> Query {
    Query::MessagesAround {
        resource: room(),
        seq: 42,
        viewer: me(),
        page: twenty(),
    }
}

pub(crate) fn around_at() -> Query {
    Query::MessagesAroundAt {
        at: crate::Address::of(room()),
        seq: 42,
        viewer: me(),
        page: twenty(),
    }
}

pub(crate) fn thread_page() -> Query {
    Query::Thread {
        resource: room(),
        root_seq: 4,
        viewer: me(),
        page: twenty(),
    }
}

pub(crate) fn tag_search() -> Query {
    Query::TagSearch {
        tag: "roadmap".into(),
        viewer: me(),
        resource: None,
        page: twenty(),
    }
}

pub(crate) fn text_search() -> Query {
    Query::TextSearch {
        text: "folder by area".into(),
        viewer: me(),
        resource: Some(folder()),
        page: twenty(),
    }
}

pub(crate) fn reactors() -> Query {
    Query::Reactors {
        resource: room(),
        seqs: vec![4, 5],
    }
}

pub(crate) fn some_reactors() -> Query {
    Query::SomeReactors {
        resource: room(),
        seqs: vec![4, 5],
        each: 20,
    }
}

pub(crate) fn reactors_of() -> Query {
    Query::ReactorsOf {
        resource: room(),
        seq: 4,
        emoji: "👍".into(),
        page: twenty(),
    }
}

pub(crate) fn writers() -> Query {
    Query::Writers {
        at: crate::Address::of(room()),
        page: twenty(),
    }
}

pub(crate) fn replies_between() -> Query {
    Query::RepliesBetween {
        resource: room(),
        root_seq: 4,
        viewer: me(),
        from: 0,
        before: Some(9),
        page: twenty(),
    }
}

pub(crate) fn replies_from() -> Query {
    Query::RepliesFrom {
        resource: room(),
        root_seq: 4,
        viewer: me(),
        from: 7,
        page: twenty(),
    }
}

pub(crate) fn listening() -> Query {
    Query::Listening {
        account: 21,
        page: twenty(),
    }
}

pub(crate) fn followed() -> Query {
    Query::Followed {
        resource: room(),
        account: 21,
        roots: vec![4],
    }
}

pub(crate) fn notices() -> Query {
    Query::Notices {
        account: 21,
        page: twenty(),
    }
}

pub(crate) fn watching() -> Query {
    Query::Watching {
        account: 21,
        page: twenty(),
    }
}

pub(crate) fn chosen() -> Query {
    Query::Chosen {
        account: 21,
        resource: room(),
    }
}

pub(crate) fn chosen_by() -> Query {
    Query::ChosenBy {
        resource: room(),
        accounts: vec![21, 56],
    }
}

pub(crate) fn has_posted() -> Query {
    Query::HasPosted {
        account: 21,
        resource: room(),
    }
}

pub(crate) fn posted_in() -> Query {
    Query::PostedIn {
        account: 21,
        page: twenty(),
    }
}

pub(crate) fn reached() -> Query {
    Query::Reached {
        message_id: "general-4".into(),
        page: twenty(),
    }
}

pub(crate) fn busy() -> Query {
    Query::Busy {
        resource: room(),
        thread: Some(4),
        for_account: 21,
    }
}

pub(crate) fn holders() -> Query {
    Query::Holders {
        resource: room(),
        thread: Some(4),
        page: twenty(),
    }
}

pub(crate) fn clients() -> Query {
    Query::Clients {
        resource: room(),
        seqs: vec![4],
    }
}

pub(crate) fn repliers() -> Query {
    Query::Repliers {
        resource: room(),
        roots: vec![4],
    }
}

pub(crate) fn in_timeline() -> Query {
    Query::InTimeline {
        resource: room(),
        seqs: vec![4, 5],
    }
}

pub(crate) fn in_timeline_at() -> Query {
    Query::InTimelineAt {
        at: crate::Address::of(room()),
        seqs: vec![4, 5],
    }
}

pub(crate) fn quotes() -> Query {
    Query::Quotes {
        sources: vec![(room(), 4)],
        page: twenty(),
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
        resource: room(),
        page: twenty(),
    }
}

pub(crate) fn attached() -> Query {
    Query::Attached {
        path: "/chat/general/m1/plan.txt".into(),
        snapshot: [0; 32],
    }
}

pub(crate) fn attached_in() -> Query {
    Query::AttachedIn {
        resource: room(),
        page: twenty(),
    }
}

pub(crate) fn voices() -> Query {
    Query::Voices {
        resource: room(),
        seqs: vec![42],
    }
}

pub(crate) fn write_down() -> Op {
    Op::WriteDown {
        resource: room(),
        seq: 42,
    }
}

pub(crate) fn web_pages() -> Query {
    Query::WebPages {
        resource: room(),
        seqs: vec![42],
    }
}

pub(crate) fn show_web_page() -> Op {
    let page = crate::WebPage {
        title: "How the post came about".into(),
        description: Some("What the post is about.".into()),
        picture: None,
    };
    Op::ShowWebPage {
        resource: room(),
        seq: 42,
        address: "https://example.com/post".into(),
        page: Some(page.into()),
    }
}

pub(crate) fn transcribed() -> Op {
    let said = transcripts_contract::Said::Words("Shall we meet at three?".into());
    Op::Transcribed {
        message_id: "design-hello-1".into(),
        said: said.into(),
    }
}

pub(crate) fn emojis() -> Query {
    Query::Emojis { page: twenty() }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![vec![
            "@ducktape-industries".into(),
            "files".into(),
            "files.path".into(),
            "/shared/design".into(),
            "1".into(),
        ]],
        page: twenty(),
    })
}

pub(crate) fn link_preview() -> Query {
    Query::LinkPreview {
        path: vec![
            "@ducktape-industries".into(),
            "files".into(),
            "files.path".into(),
            "/shared/design".into(),
            "1".into(),
        ],
        lines: 3,
    }
}

pub(crate) fn access() -> Query {
    Query::Access { resource: folder() }
}

pub(crate) fn as_reader() -> Query {
    let asked = Query::Roots {
        at: Address::of(sealed_room()),
        viewer: me(),
        page: PageRequest::default(),
    };
    Query::As {
        reader: Principal::Account(21),
        query: abi::encode(&asked),
    }
}

pub(crate) fn sealing() -> Query {
    Query::Sealing {
        resources: vec![sealed_room(), room()],
    }
}

pub(crate) fn heads() -> Query {
    Query::Heads {
        resources: vec![room(), sealed_room()],
    }
}

pub(crate) fn newest() -> Query {
    Query::Newest {
        resources: vec![room(), sealed_room()],
    }
}

pub(crate) fn spoken_at() -> Query {
    Query::SpokenAt {
        resources: vec![room(), sealed_room()],
    }
}

pub(crate) fn unread() -> Query {
    Query::Unread {
        places: vec![
            (Address::at(room(), vec![]), crate::ReadPosition::at(41)),
            (thread_of(room(), 4), crate::ReadPosition::at(7)),
        ],
    }
}

pub(crate) fn renamed() -> Query {
    Query::Renamed { page: twenty() }
}

pub(crate) fn kept_as() -> Query {
    Query::KeptAs {
        program: "ducktape-industries/files".into(),
    }
}

pub(crate) fn parts() -> Query {
    Query::Parts {
        resource: room(),
        page: twenty(),
    }
}

pub(crate) fn part_heads() -> Query {
    Query::PartHeads {
        resource: room(),
        parts: vec![vec![crate::Part::new("block", "3")]],
        page: twenty(),
    }
}

pub(crate) fn wraps() -> Query {
    Query::Wraps {
        resource: sealed_room(),
        devices: vec![[0x5e; 32]],
    }
}

pub(crate) fn sealed() -> Query {
    Query::Sealed {
        resource: sealed_room(),
        seqs: vec![1],
    }
}

pub(crate) fn group() -> Query {
    Query::Group {
        resource: sealed_room(),
    }
}

pub(crate) fn commits() -> Query {
    Query::Commits {
        resource: sealed_room(),
        from: 0,
        limit: 10,
    }
}

pub(crate) fn welcome() -> Query {
    Query::Welcome {
        resource: sealed_room(),
        epoch: 1,
    }
}

pub(crate) fn door() -> Query {
    Query::Door {
        resource: sealed_room(),
    }
}

pub(crate) fn old_seats() -> Query {
    Query::OldSeats {
        program: "ducktape-industries/chat".into(),
        after: None,
        limit: 20,
    }
}

pub(crate) fn key_packages() -> Query {
    Query::KeyPackages {
        program: "ducktape-industries/chat".into(),
        devices: vec![vec![0x5e; 32]],
    }
}

pub(crate) fn mls_sealed() -> Query {
    Query::MlsSealed {
        resource: sealed_room(),
        after: 0,
        limit: 20,
    }
}

pub(crate) fn swept() -> Query {
    Query::Swept
}

pub(crate) fn seal_devices() -> Op {
    Op::SealDevices {
        program: "ducktape-industries/chat".into(),
        generation: 0,
    }
}

pub(crate) fn commit_devices() -> Op {
    Op::CommitDevices {
        program: "ducktape-industries/chat".into(),
        commit: vec![0; 1401],
        welcome: Some(vec![0; 2380]),
        chain: vec![0; 60],
    }
}

pub(crate) fn archive() -> Op {
    Op::Archive {
        resource: sealed_room(),
        epoch: 3,
        generation: 0,
        devices_epoch: 1,
        sealed: vec![0; 4096],
    }
}

pub(crate) fn archive_at() -> Op {
    Op::ArchiveAt {
        resource: sealed_room(),
        room: 1,
        epoch: 3,
        generation: 0,
        devices_epoch: 1,
        sealed: vec![0; 4096],
    }
}

pub(crate) fn account_key() -> Op {
    Op::AccountKey {
        program: "ducktape-industries/chat".into(),
        generation: 0,
        epoch: 2,
        mls_signature_key: [0; 32],
        sealed: vec![0; 88],
    }
}

pub(crate) fn publish_account_key_packages() -> Op {
    Op::PublishAccountKeyPackages {
        program: "ducktape-industries/chat".into(),
        key_packages: vec![vec![0; 306]],
        last_resort: None,
        upload: vec![0; 120],
    }
}

pub(crate) fn post_account_mls() -> Op {
    Op::PostAccountMls {
        at: Address::of(sealed_room()),
        message_id: "sealed-2".into(),
        message: vec![0; 220],
        in_timeline: true,
        generation_id: vec![0; 32],
    }
}

pub(crate) fn account_uploads() -> Query {
    Query::AccountUploads {
        program: "ducktape-industries/chat".into(),
        account: 15,
        from: 0,
        limit: 10,
    }
}

pub(crate) fn account_pool() -> Query {
    Query::AccountPool {
        program: "ducktape-industries/chat".into(),
        account: 15,
    }
}

pub(crate) fn pool_uploads() -> Query {
    Query::PoolUploads {
        program: "ducktape-industries/chat".into(),
        account: 15,
        from: 0,
        limit: 10,
    }
}

pub(crate) fn leaf_keys() -> Query {
    Query::LeafKeys {
        program: "ducktape-industries/chat".into(),
        accounts: vec![15, 18],
    }
}

pub(crate) fn account_key_query() -> Query {
    Query::AccountKey {
        program: "ducktape-industries/chat".into(),
        account: 15,
    }
}

pub(crate) fn device_group() -> Query {
    Query::DeviceGroup {
        program: "ducktape-industries/chat".into(),
        account: 15,
    }
}

pub(crate) fn device_commits() -> Query {
    Query::DeviceCommits {
        program: "ducktape-industries/chat".into(),
        account: 15,
        generation: 0,
        from: 0,
        limit: 10,
    }
}

pub(crate) fn device_welcome() -> Query {
    Query::DeviceWelcome {
        program: "ducktape-industries/chat".into(),
        account: 15,
        generation: 0,
        epoch: 1,
    }
}

pub(crate) fn archive_chain() -> Query {
    Query::ArchiveChain {
        program: "ducktape-industries/chat".into(),
        account: 15,
        generation: 0,
        from: 1,
        limit: 10,
    }
}

pub(crate) fn group_at() -> Query {
    Query::GroupAt {
        resource: sealed_room(),
        generation: 1,
    }
}

pub(crate) fn commits_at() -> Query {
    Query::CommitsAt {
        resource: sealed_room(),
        generation: 1,
        from: 0,
        limit: 10,
    }
}

pub(crate) fn welcome_at() -> Query {
    Query::WelcomeAt {
        resource: sealed_room(),
        generation: 1,
        epoch: 0,
    }
}

pub(crate) fn archived_at() -> Query {
    Query::ArchivedAt {
        resource: sealed_room(),
        room: 1,
        account: 15,
        from: 0,
        limit: 10,
    }
}

pub(crate) fn restarts() -> Query {
    Query::Restarts {
        resource: sealed_room(),
        from: 1,
        limit: 10,
    }
}

pub(crate) fn archived() -> Query {
    Query::Archived {
        resource: sealed_room(),
        account: 15,
        from: 0,
        limit: 10,
    }
}

fn reported() -> Box<notifications_contract::Reported> {
    use notifications_contract::{Actor, Cause, Change, Kind, Reason, Reported, Source};
    Box::new(Reported(Change {
        seq: 12,
        source: Source {
            program: crate::PROGRAM.into(),
            object: notifications_contract::Object::new(crate::attributed::MESSAGE, "design-1")
                .expect("a message has a kind and an id"),
        },
        revision: 0,
        recipient: 21,
        reason: Reason::Mention,
        kind: Kind::Added,
        detail: Vec::new(),
        actor: Actor::Account(17),
        cause: Cause::Direct,
        height: 4_200_000,
    }))
}

pub(crate) fn words() -> Query {
    Query::Words { change: reported() }
}

pub(crate) fn drawn() -> Query {
    Query::Drawn { change: reported() }
}

pub(crate) fn link_ends() -> Query {
    Query::LinkEnds(::store::ends::LinkEnds {
        paths: vec![vec![
            "@ducktape-industries".into(),
            "chat".into(),
            "room".into(),
            "general".into(),
        ]],
        page: PageRequest {
            after: None,
            limit: Some(1),
        },
    })
}
