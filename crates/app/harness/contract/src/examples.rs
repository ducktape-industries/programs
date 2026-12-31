//! A working value of each harness op and query an agent or a person sends, as `#[tool_op]` and
//! `#[tool_query]` name them; the ops other programs deliver take the example the schema makes.
use crate::{
    BlobId, Body, Op, PageRequest, Partial, Place, Principal, Query, Said, ServingOf, Wire,
};

fn page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

pub(crate) fn context() -> Query {
    Query::Context {
        thread: 144,
        largest: 10,
    }
}

pub(crate) fn close() -> Op {
    Op::Close { thread: 144 }
}

pub(crate) fn close_bound() -> Op {
    Op::CloseBound {
        resource: ::resource_trait::Resource::new("ducktape-industries/task", "task", "1104"),
    }
}

pub(crate) fn close_quiet() -> Op {
    Op::CloseQuiet {
        agent: 56,
        before: 5_200_000,
        limit: 64,
    }
}

pub(crate) fn tell() -> Op {
    Op::Tell {
        resource: ::resource_trait::Resource::new("ducktape-industries/task", "task", "1104"),
        agent: 21,
        by: 56,
        text: "change programs/2160 was merged into main".into(),
    }
}

pub(crate) fn unran() -> Op {
    Op::Unran {
        run: crate::OwnRun::Watch { watch: 12 },
        refused: scheduler_role::RunRefused {
            entry: 4_410,
            refusal: abi::Refusal::new("exhausted", "the run ran out of fuel"),
        },
    }
}

pub(crate) fn pick_up() -> Op {
    Op::PickUp { since: 88_210 }
}

pub(crate) fn let_go_closed() -> Op {
    Op::LetGoClosed
}

pub(crate) fn change_extensions() -> Op {
    Op::ChangeExtensions {
        add: vec![crate::Extension {
            program: "ducktape-industries/task".into(),
            deliver: vec![7],
        }],
        remove: vec!["ducktape-industries/pages".into()],
    }
}

pub(crate) fn renew() -> Op {
    Op::Renew { thread: 144 }
}

pub(crate) fn bind() -> Op {
    Op::Bind {
        thread: 144,
        place: Place::Channel {
            channel: "release-notes".into(),
        },
    }
}

pub(crate) fn bind_for() -> Op {
    Op::BindFor {
        account: 17,
        thread: 144,
        place: Place::Resource {
            resource: ::resource_trait::Resource::new("ducktape-industries/task", "task", "1330"),
            root: None,
        },
    }
}

pub(crate) fn new_thread() -> Op {
    Op::NewThread { agent: 21 }
}

pub(crate) fn fork_thread() -> Op {
    Op::ForkThread { agent: 21 }
}

pub(crate) fn open_thread() -> Op {
    Op::OpenThread {
        agent: 21,
        place: Place::Channel {
            channel: "release-notes".into(),
        },
    }
}

pub(crate) fn open_work() -> Op {
    Op::OpenWork {
        thread: 144,
        place: Place::Channel {
            channel: "release-notes".into(),
        },
        handoff:
            "Write the release notes; what they must say is at /shared/release-notes/brief.md."
                .into(),
    }
}

pub(crate) fn hand() -> Op {
    Op::Hand {
        from: 3746,
        to: 4854,
        text: "STEER: rebase on main before you ask for review again.".into(),
    }
}

pub(crate) fn book() -> Op {
    Op::Book {
        height: 170000,
        target: crate::rooms::ROWS.into(),
        payload: Vec::new(),
        thread: None,
    }
}

pub(crate) fn book_at() -> Op {
    Op::BookAt {
        time: 1_798_243_200_000,
        target: crate::PROGRAM.into(),
        payload: abi::encode(&note_to_self()),
        thread: Some(144),
    }
}

pub(crate) fn note_to_self() -> Op {
    Op::NoteToSelf {
        text: "Post in general which tasks are still open, then book tomorrow's.".into(),
    }
}

pub(crate) fn booked_for() -> Query {
    Query::BookedFor { entry: 7 }
}

pub(crate) fn unbook() -> Op {
    Op::Unbook { entry: 7 }
}

pub(crate) fn resume() -> Op {
    Op::Resume { thread: 144 }
}

pub(crate) fn retry() -> Op {
    Op::Retry { thread: 144 }
}

pub(crate) fn claim() -> Op {
    Op::ClaimConversations { agent: 21 }
}

pub(crate) fn agent() -> Query {
    Query::Agent { agent: 21 }
}

pub(crate) fn thread() -> Query {
    Query::Thread { thread: 144 }
}

pub(crate) fn threads() -> Query {
    Query::Threads {
        agent: 21,
        page: page(),
    }
}

pub(crate) fn frames() -> Query {
    Query::Frames {
        thread: 144,
        page: page(),
    }
}

pub(crate) fn held() -> Query {
    Query::Held { thread: 144 }
}

pub(crate) fn calls() -> Query {
    Query::Calls {
        thread: 144,
        page: page(),
    }
}

pub(crate) fn tools() -> Query {
    Query::Tools
}

pub(crate) fn thread_at() -> Query {
    Query::ThreadAt {
        agent: 21,
        place: "chat/release-notes".into(),
    }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![
            vec!["21".into()],
            vec![
                "21".into(),
                "ducktape-industries/chat".into(),
                "release-notes".into(),
            ],
        ],
        page: page(),
    })
}

pub(crate) fn withheld() -> Query {
    Query::Withheld { thread: 144 }
}

pub(crate) fn partial() -> Query {
    Query::Partial { thread: 144 }
}

pub(crate) fn topic() -> Query {
    Query::Topic { thread: 144 }
}

pub(crate) fn bound() -> Query {
    Query::Bound {
        agent: 21,
        page: page(),
    }
}

pub(crate) fn tally() -> Query {
    Query::Tally { thread: 144 }
}

pub(crate) fn frames_from() -> Query {
    Query::FramesFrom {
        thread: 144,
        from: 100,
        page: page(),
    }
}

pub(crate) fn call() -> Query {
    Query::Call {
        thread: 144,
        call: "toolu_01".into(),
    }
}

pub(crate) fn bookings() -> Query {
    Query::Bookings {
        agent: 21,
        page: page(),
    }
}

pub(crate) fn booking() -> Query {
    Query::Booking { entry: 7 }
}

pub(crate) fn card() -> Query {
    Query::Card { agent: 21 }
}

pub(crate) fn route() -> Query {
    Query::Route { thread: 144 }
}

pub(crate) fn routes() -> Query {
    Query::Routes { page: page() }
}

pub(crate) fn answerers() -> Query {
    Query::Answerers {
        thread: 144,
        page: page(),
    }
}

pub(crate) fn wakes() -> Query {
    Query::Wakes { thread: 144 }
}

pub(crate) fn held_inputs() -> Query {
    Query::HeldInputs {
        thread: 144,
        page: PageRequest::first(20),
    }
}

pub(crate) fn withheld_frames() -> Query {
    Query::WithheldFrames {
        thread: 144,
        page: PageRequest::first(20),
    }
}

pub(crate) fn woken_by() -> Query {
    Query::WokenBy {
        thread: 144,
        page: PageRequest::first(20),
    }
}

pub(crate) fn final_error() -> Query {
    Query::FinalError { thread: 144 }
}

pub(crate) fn agent_tools() -> Query {
    Query::AgentTools { agent: 21 }
}

pub(crate) fn tool_kinds() -> Query {
    Query::ToolKinds { agent: 21 }
}

pub(crate) fn live_feeds() -> Query {
    Query::LiveFeeds {
        conversations: vec![11],
    }
}

pub(crate) fn cards() -> Query {
    Query::Cards { page: page() }
}

pub(crate) fn agent_card() -> Query {
    Query::AgentCard { agent: 21 }
}

pub(crate) fn bound_places() -> Query {
    Query::BoundPlaces {
        conversation: 144,
        page: page(),
    }
}

pub(crate) fn set_context() -> Op {
    Op::SetContext {
        root: "/shared/network".into(),
    }
}

pub(crate) fn thread_places() -> Query {
    Query::ThreadPlaces {
        conversations: vec![2585],
        page: page(),
    }
}

pub(crate) fn opened_at() -> Query {
    Query::OpenedAt {
        conversations: vec![2585],
        page: page(),
    }
}

pub(crate) fn list_models() -> Op {
    Op::ListModels {
        provider: "anthropic".into(),
    }
}

pub(crate) fn provider_models() -> Query {
    Query::ProviderModels {
        provider: "anthropic".into(),
        page: page(),
    }
}

pub(crate) fn set_price() -> Op {
    Op::SetPrice {
        provider: "anthropic".into(),
        model: "claude-opus-5-5".into(),
        from: 0,
        price: Some(crate::Price {
            input: 4_000_000,
            output: 20_000_000,
            cache_read: 200_000,
            cache_write: 8_000_000,
        }),
        source: "https://platform.claude.com/docs/en/about-claude/pricing".into(),
    }
}

pub(crate) fn prices() -> Query {
    Query::Prices { page: page() }
}

pub(crate) fn final_errors() -> Query {
    Query::FinalErrors {
        agent: 21,
        page: page(),
    }
}

pub(crate) fn conversations() -> Query {
    Query::Conversations {
        agent: 21,
        page: page(),
    }
}

pub(crate) fn let_go() -> Op {
    let of = crate::Waited::Stream { watch: 78688 };
    Op::LetGo { of }
}

pub(crate) fn thread_card() -> Query {
    Query::ThreadCard { thread: 144 }
}

pub(crate) fn conversation_models() -> Query {
    Query::ConversationModels {
        agent: 21,
        page: page(),
    }
}

pub(crate) fn last_turn() -> Query {
    Query::LastTurn { thread: 144 }
}

pub(crate) fn sessions() -> Query {
    Query::Sessions {
        agent: 21,
        status: Some(crate::SessionStatus::Closed),
        page: page(),
    }
}

pub(crate) fn posted_work() -> Query {
    Query::PostedWork {
        channel: "general".into(),
        thread: None,
        page: page(),
    }
}

pub(crate) fn under_way() -> Query {
    Query::UnderWay {
        thread: 144,
        page: page(),
    }
}

pub(crate) fn under_way_of() -> Query {
    Query::UnderWayOf { agent: 21 }
}

pub(crate) fn at_work() -> Query {
    Query::AtWork { page: page() }
}

pub(crate) fn work_of() -> Query {
    Query::WorkOf {
        conversations: vec![2585],
        page: page(),
    }
}

pub(crate) fn asked_with() -> Query {
    Query::AskedWith {
        thread: 144,
        seq: 57,
        offset: 0,
    }
}

pub(crate) fn kept_at_work() -> Query {
    Query::KeptAtWork { agent: 21 }
}

pub(crate) fn turns_now() -> Query {
    Query::TurnsNow {
        conversations: vec![11],
    }
}

pub(crate) fn waits_on_provider() -> Query {
    Query::WaitsOnProvider {
        conversations: vec![11],
    }
}

fn encrypted_room() -> resource_trait::Resource {
    resource_trait::Resource {
        program: "ducktape-industries/chat".into(),
        kind: "room".into(),
        id: "dm-1-144".into(),
    }
}

pub(crate) fn clear_notes() -> Op {
    Op::ClearNotes {
        resource: encrypted_room(),
    }
}

pub(crate) fn look_up() -> Query {
    Query::LookUp {
        thread: 11,
        call: "toolu_01Ab".into(),
        input: r#"{"path":"/shared/clinics.md"}"#.into(),
        step: sealed_asks_trait::LookupStep::Begins,
    }
}

pub(crate) fn drafts() -> Query {
    Query::Drafts {
        held: vec![crate::DraftHeld {
            conversation: 11,
            message: Some("harness-11-call_1".into()),
            bytes: 120,
        }],
    }
}

pub(crate) fn gists() -> Query {
    Query::Gists {
        thread: 11,
        from: 1,
        page: page(),
    }
}

pub(crate) fn command_reads() -> Query {
    let read = workspace_trait::CarriedQuery {
        call: 9,
        program: "ducktape-industries/files".into(),
        query: r#""head""#.into(),
    };
    Query::CommandReads { read }
}

pub(crate) fn gists_between() -> Query {
    Query::GistsBetween {
        stretches: vec![crate::Stretch {
            thread: 11,
            since: crate::Since::Time(1_798_071_000_000),
            to: Some("harness-11-toolu_01Ab".into()),
        }],
        page: page(),
    }
}

pub(crate) fn moments() -> Query {
    Query::Moments {
        thread: 11,
        kinds: vec![crate::MomentKind::Asked, crate::MomentKind::Posted],
        page: page(),
    }
}

pub(crate) fn steps_at() -> Query {
    Query::StepsAt {
        thread: 11,
        times: vec![1_798_071_000_000, 1_798_074_600_000],
    }
}

pub(crate) fn call_end() -> Query {
    Query::CallEnd {
        thread: 144,
        call: "toolu_01".into(),
    }
}

pub(crate) fn askable() -> Query {
    Query::Askable {
        account: 15,
        page: page(),
    }
}

pub(crate) fn askable_of() -> Query {
    Query::AskableOf {
        account: 18,
        agents: vec![17, 21],
    }
}

pub(crate) fn askable_named() -> Query {
    Query::AskableNamed {
        account: 15,
        starts: "sc".into(),
        page: page(),
    }
}

pub(crate) fn marks() -> Query {
    Query::Marks {
        at: ::resource_trait::Address::of(crate::rooms::room("general")),
        page: page(),
    }
}

pub(crate) fn marks_in_parts() -> Query {
    Query::MarksInParts {
        resource: ::resource_trait::Resource::new("ducktape-industries/pages", "page", "7"),
        page: page(),
    }
}

pub(crate) fn partial_since() -> Query {
    Query::PartialSince {
        thread: 144,
        after: Some(crate::PieceAt { reply: 2, seq: 17 }),
        page: page(),
    }
}

pub(crate) fn post_fates() -> Query {
    Query::PostFates {
        posts: vec![crate::PostHeard {
            message: "harness-144-toolu_01Ab".into(),
            feed: None,
        }],
    }
}

pub(crate) fn reply_forming() -> Query {
    Query::ReplyForming { thread: 144 }
}

pub(crate) fn searched() -> Query {
    Query::Searched {
        thread: 144,
        call: "toolu_01Ab".into(),
        program: "ducktape-industries/pages".into(),
        part: crate::SearchPart::Found,
    }
}

pub(crate) fn post_details() -> Query {
    Query::PostDetails {
        messages: vec!["harness-11-post".into()],
        page: page(),
    }
}

pub(crate) fn settings() -> Query {
    Query::Settings { agent: 21 }
}

pub(crate) fn tool() -> Query {
    Query::Tool {
        thread: 7,
        call: "toolu_1".into(),
    }
}

pub(crate) fn replied() -> Query {
    Query::Replied {
        thread: 7,
        call: "toolu_1".into(),
        reply: BlobId::Sha256([0; 32]),
    }
}

pub(crate) fn look() -> Query {
    Query::Look {
        thread: 7,
        seq: 3,
        index: 0,
        wire: Wire::Harness,
    }
}

pub(crate) fn open_external() -> Op {
    Op::OpenExternal {
        agent: 24,
        place: "chat/release-notes".into(),
        topic: "Fixing the flaky test".into(),
    }
}

pub(crate) fn record() -> Op {
    Op::Record {
        thread: 144,
        from: 0,
        bodies: vec![
            Body::Post {
                author: Principal::Account(18),
                text: "Fix the flaky test".into(),
            },
            Body::Notice {
                text: "Session started on a cloud VM".into(),
            },
        ],
        forming: Some(Partial {
            said: vec![Said::ToolUse {
                id: "toolu_1".into(),
                name: "Bash".into(),
                input: "{\"command\":\"cargo test\"}".into(),
            }],
            ..Partial::new(Wire::Harness)
        }),
    }
}

pub(crate) fn set_gateway() -> Op {
    Op::SetGateway {
        name: "claude".into(),
        service: "models".into(),
        key: [0; 32],
        model: "claude-opus-5-5".into(),
    }
}

pub(crate) fn ask() -> Op {
    Op::Ask {
        thread: 144,
        gateway: "claude".into(),
        sealed: vec![0; 48],
    }
}

pub(crate) fn gateway() -> Query {
    Query::Gateway {
        name: "claude".into(),
    }
}

pub(crate) fn gateways() -> Query {
    Query::Gateways { page: page() }
}

pub(crate) fn sealed_answer() -> Query {
    Query::SealedAnswer { thread: 144 }
}

pub(crate) fn answered() -> Op {
    Op::Answered {
        at: ::resource_trait::Address::of(crate::rooms::room("general")),
        seq: 12,
    }
}

pub(crate) fn leave_unsaid() -> Op {
    Op::LeaveUnsaid { owed: 27 }
}

pub(crate) fn speak_for() -> Op {
    Op::SpeakFor {
        agent: 21,
        at: ::resource_trait::Address::of(crate::rooms::room("front-desk")),
        id: "front-desk-opens".into(),
        text: "Hello, I'm the front desk. Write here when something is missing.".into(),
    }
}

pub(crate) fn owed() -> Query {
    Query::Owed {
        agent: 21,
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn bound_here() -> Query {
    Query::BoundHere {
        at: ::resource_trait::Address::of(crate::rooms::room("release-notes")),
        page: page(),
    }
}

pub(crate) fn standing_of() -> Query {
    Query::StandingOf {
        conversations: vec![2585],
        page: page(),
    }
}

pub(crate) fn agents() -> Query {
    Query::Agents { page: page() }
}

pub(crate) fn standing_at() -> Query {
    Query::StandingAt {
        links: vec!["duck://example-0a1b2c3d/@ducktape-industries/task/1777".into()],
        page: page(),
    }
}

pub(crate) fn links_of() -> Query {
    Query::LinksOf {
        conversations: vec![2585],
        page: page(),
    }
}

pub(crate) fn claim_key() -> Query {
    Query::ClaimKey { agent: 21 }
}

pub(crate) fn may_start() -> Query {
    Query::MayStart {
        agent: 21,
        account: 15,
    }
}

pub(crate) fn session_rows() -> Query {
    Query::SessionRows {
        of: crate::SessionsOf::Named {
            conversations: vec![2585],
        },
        page: page(),
    }
}

pub(crate) fn usage_sums() -> Query {
    Query::UsageSums {
        sums: vec![crate::UsageSum {
            agent: 21,
            facet: crate::UsageFacet::Whole,
            from: 1_797_897_600_000,
            to: 1_797_901_200_000,
        }],
        spreads: None,
        page: page(),
    }
}

pub(crate) fn setups() -> Query {
    Query::Setups { page: page() }
}

pub(crate) fn agent_now() -> Query {
    Query::AgentNow { agent: 21 }
}

pub(crate) fn conversing() -> Query {
    Query::Conversing { agent: 21 }
}

pub(crate) fn conversations_opened() -> Query {
    Query::ConversationsOpened { agent: 21 }
}

pub(crate) fn session_numbers() -> Query {
    Query::SessionNumbers {
        agent: 21,
        status: crate::SessionStatus::Live,
        page: page(),
    }
}

pub(crate) fn usage_names() -> Query {
    Query::UsageNames {
        agent: 21,
        from: 1_797_897_600_000,
        to: 1_797_901_200_000,
        facets: crate::UsageFacets::Tools,
        after: None,
        limit: None,
    }
}

pub(crate) fn model_change() -> Query {
    Query::ModelChange { thread: 144 }
}

pub(crate) fn usage() -> Query {
    Query::Usage {
        agent: 21,
        from: 1_797_897_600_000,
        to: 1_797_984_000_000,
        page: page(),
    }
}

pub(crate) fn usage_egress() -> Query {
    Query::UsageEgress {
        conversation: 144,
        call: "toolu_01SGfQ".into(),
        page: page(),
    }
}

pub(crate) fn meter() -> Query {
    Query::Meter {
        hour: 499_416,
        agent: Some(21),
        page: page(),
    }
}

pub(crate) fn usage_hours() -> Query {
    Query::UsageHours {
        from: 1_797_897_600_000,
        to: 1_797_984_000_000,
        page: page(),
    }
}

pub(crate) fn usage_totals() -> Query {
    Query::UsageTotals { page: page() }
}

pub(crate) fn tool_totals() -> Query {
    Query::ToolTotals { page: page() }
}

pub(crate) fn holds() -> Query {
    Query::Holds {
        thread: 144,
        page: PageRequest::first(20),
    }
}

pub(crate) fn usage_paces() -> Query {
    Query::UsagePaces { page: page() }
}

pub(crate) fn accounts_of() -> Query {
    Query::AccountsOf {
        provider: "ducktape-industries/model-adapter-anthropic".into(),
    }
}

pub(crate) fn serving() -> Query {
    Query::Serving {
        of: ServingOf::Agent(21),
    }
}

pub(crate) fn usage_stretches() -> Query {
    Query::UsageStretches {
        from: 1_795_392_000_000,
        to: 1_797_984_000_000,
        step: 86_400_000,
        page: page(),
    }
}

pub(crate) fn usage_thread_hours() -> Query {
    Query::UsageThreadHours {
        agent: 21,
        from: 1_797_897_600_000,
        to: 1_797_984_000_000,
        page: page(),
    }
}

pub(crate) fn usage_stats() -> Query {
    Query::UsageStats {
        agent: 21,
        from: 1_797_897_600_000,
        to: 1_797_984_000_000,
        facets: crate::UsageFacets::Models,
        step: None,
        spreads: None,
        page: page(),
    }
}

pub(crate) fn usage_calls() -> Query {
    Query::UsageCalls {
        agent: 21,
        from: 1_797_897_600_000,
        to: 1_797_984_000_000,
        facet: Some(crate::UsageFacet::Tool {
            name: "post".into(),
        }),
        page: page(),
    }
}

pub(crate) fn usage_by_agent() -> Query {
    Query::UsageByAgent {
        from: 1_797_897_600_000,
        to: 1_797_984_000_000,
        page: page(),
    }
}

pub(crate) fn all_final_errors() -> Query {
    Query::AllFinalErrors { page: page() }
}

pub(crate) fn inherited() -> Query {
    Query::Inherited { thread: 144 }
}

pub(crate) fn carried() -> Query {
    Query::Carried {
        thread: 144,
        call: "toolu_01SGfQ".into(),
        page: page(),
    }
}

pub(crate) fn change_model() -> Op {
    Op::ChangeModel {
        thread: 144,
        expected: crate::ModelKept {
            model: "claude-haiku-4-5-20251001".into(),
            max_tokens: 32_000,
            thinking: None,
            compact_at: None,
            provider: "anthropic".into(),
            service: None,
        },
        destination: crate::ModelKept {
            model: "a-model-the-provider-lists".into(),
            max_tokens: 32_000,
            thinking: Some(crate::config::Thinking::High),
            compact_at: None,
            provider: "anthropic".into(),
            service: None,
        },
        compact: false,
    }
}

pub(crate) fn follow_size() -> Op {
    Op::FollowSize { thread: 144 }
}

pub(crate) fn set_extensions() -> Op {
    Op::SetExtensions {
        extensions: vec![crate::Extension {
            program: "ducktape-industries/task".into(),
            deliver: vec![7],
        }],
    }
}

pub(crate) fn revise() -> Op {
    Op::Revise {
        path: "/home/ada/ada.md".into(),
        source: crate::PromptSource {
            channel: "launch".into(),
            seq: 31,
        },
        reason: "Mina asked for shorter answers".into(),
        model_of: None,
    }
}

pub(crate) fn link_glances() -> Query {
    Query::LinkGlances(::store::glance::LinkGlances {
        paths: vec![Vec::new()],
        page: page(),
    })
}
