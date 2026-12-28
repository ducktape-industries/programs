//! A working value of each task op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{AnswerPart, Op, PageRequest, Query, Recommended, StageMark, Stages, Status};

fn first_page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

pub(crate) fn set_now() -> Op {
    Op::SetNow {
        task: 1104,
        now: "Videos play in chat; pages come next".into(),
    }
}

pub(crate) fn set_status() -> Op {
    Op::SetStatus {
        task: 1104,
        status: Status::Active,
    }
}

pub(crate) fn hand() -> Op {
    Op::Hand {
        task: 1330,
        owner: 21,
        conversation: 4871,
    }
}

pub(crate) fn assign() -> Op {
    Op::Assign {
        task: 1104,
        owner: Some(21),
    }
}

pub(crate) fn retitle() -> Op {
    Op::Retitle {
        task: 1104,
        title: "Inline video playback in chat and pages".into(),
    }
}

pub(crate) fn link() -> Op {
    Op::Link {
        task: 1104,
        link: "duck://example-0a1b2c3d/@ducktape-industries/forge/programs/change/1500".into(),
    }
}

pub(crate) fn unlink() -> Op {
    Op::Unlink {
        task: 1104,
        link: "duck://example-0a1b2c3d/@ducktape-industries/forge/programs/change/1500".into(),
    }
}

pub(crate) fn open() -> Op {
    Op::Open {
        title: "Inline video playback in chat".into(),
        owner: Some(21),
        requester: Some(18),
        now: "Trying two ways to play a video in place; the simpler one goes in next".into(),
        links: vec!["duck://example-0a1b2c3d/@ducktape-industries/pages/7".into()],
        brief: "Videos in chat play in place, without opening a file window.".into(),
    }
}

pub(crate) fn set_brief() -> Op {
    Op::SetBrief {
        task: 1104,
        brief: "Videos in chat and pages play in place.".into(),
    }
}

pub(crate) fn write_brief() -> Op {
    Op::WriteBrief {
        task: 1104,
        brief: "Videos in chat and pages play in place.".into(),
        over: Some(5_817_886),
    }
}

pub(crate) fn await_on() -> Op {
    Op::Await {
        task: 1638,
        link: "duck://example-0a1b2c3d/@ducktape-industries/task/1624".into(),
        awaited: None,
    }
}

pub(crate) fn await_also() -> Op {
    Op::AwaitAlso {
        task: 1638,
        link: "duck://example-0a1b2c3d/@ducktape-industries/forge/programs/change/2400".into(),
        awaited: None,
    }
}

pub(crate) fn recommend() -> Op {
    let part = |name: &str, can_be_undone| AnswerPart {
        name: name.into(),
        can_be_undone,
    };
    Op::Recommend {
        task: 1638,
        link: "duck://example-0a1b2c3d/@ducktape-industries/task/1638/4".into(),
        recommended: Some(Recommended {
            answer: "Go ahead with the ones I ticked".into(),
            can_be_undone: true,
            parts: vec![
                part("Videos play in place", true),
                part("Delete the old player's files", false),
            ],
        }),
        over: None,
    }
}

pub(crate) fn answer() -> Op {
    Op::Answer {
        task: 1638,
        link: "duck://example-0a1b2c3d/@ducktape-industries/task/1638/4".into(),
        recommended: Recommended {
            answer: "Go ahead with the ones I ticked".into(),
            can_be_undone: true,
            parts: vec![AnswerPart {
                name: "Videos play in place".into(),
                can_be_undone: true,
            }],
        },
        takes: vec!["Videos play in place".into()],
    }
}

pub(crate) fn keep_open() -> Op {
    Op::KeepOpen {
        task: 1638,
        until: Some(
            "duck://example-0a1b2c3d/@ducktape-industries/forge/programs/change/2400".into(),
        ),
    }
}

pub(crate) fn hold() -> Op {
    Op::Hold {
        task: 1638,
        link: "duck://example-0a1b2c3d/@ducktape-industries/chat/engineering/760".into(),
        until: 15,
    }
}

pub(crate) fn clear() -> Op {
    Op::Clear {
        task: 1638,
        link: "duck://example-0a1b2c3d/@ducktape-industries/task/1638/4".into(),
        account: 15,
        asked: 6_145_992,
    }
}

pub(crate) fn holds() -> Query {
    Query::Holds {
        tasks: vec![1638],
        page: first_page(),
    }
}

pub(crate) fn kept_open() -> Query {
    Query::KeptOpen {
        tasks: vec![1638],
        page: first_page(),
    }
}

pub(crate) fn recommendations() -> Query {
    Query::Recommendations {
        tasks: vec![1638],
        page: first_page(),
    }
}

pub(crate) fn waits() -> Query {
    Query::Waits {
        tasks: vec![1638],
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn awaited_by() -> Query {
    Query::AwaitedBy {
        account: 18,
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn asks() -> Query {
    Query::Asks(notifications_contract::PanelsFor {
        account: 18,
        rows: 20,
    })
}

pub(crate) fn panels() -> Query {
    Query::Panels(notifications_contract::PanelsFor {
        account: 18,
        rows: 3,
    })
}

pub(crate) fn note() -> Op {
    Op::Note {
        task: 1104,
        text: "ada picked mp4 over webm".into(),
    }
}

pub(crate) fn task() -> Query {
    Query::Task { task: 1104 }
}

pub(crate) fn steps() -> Query {
    Query::Steps {
        task: 1104,
        page: first_page(),
    }
}

pub(crate) fn river() -> Query {
    Query::River { page: first_page() }
}

pub(crate) fn candidates() -> Query {
    Query::Candidates {
        skip: Some(vec![crate::Status::Done, crate::Status::Cancelled]),
        page: first_page(),
    }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![vec!["1104".into()]],
        page: first_page(),
    })
}

pub(crate) fn link_standings() -> Query {
    Query::LinkStandings(::store::standings::LinkStandings {
        paths: vec![vec!["1104".into()]],
        page: first_page(),
    })
}

pub(crate) fn linked() -> Query {
    Query::Link {
        tail: vec!["1104".into()],
    }
}

pub(crate) fn discussable() -> Query {
    Query::Discussable {
        kind: crate::TASK.into(),
        id: "1104".into(),
    }
}

pub(crate) fn hearing() -> Query {
    Query::Hearing {
        kind: crate::TASK.into(),
        id: "1104".into(),
    }
}

pub(crate) fn may_post() -> Query {
    Query::MayPost {
        kind: crate::TASK.into(),
        id: "1104".into(),
        sender: ::program::Principal::Account(15),
    }
}

pub(crate) fn label() -> Query {
    Query::Label {
        kind: crate::TASK.into(),
        id: "1104".into(),
    }
}

pub(crate) fn involved() -> Query {
    Query::Involved {
        account: 21,
        page: first_page(),
    }
}

pub(crate) fn finished() -> Query {
    Query::Finished {
        account: 21,
        since: 1_800_000_000_000,
        page: first_page(),
    }
}

pub(crate) fn newest_steps() -> Query {
    Query::NewestSteps {
        task: 1104,
        page: first_page(),
    }
}

pub(crate) fn brief() -> Query {
    Query::Brief { task: 1104 }
}

pub(crate) fn link_stamps() -> Query {
    Query::LinkStamps {
        task: 1104,
        page: first_page(),
    }
}

pub(crate) fn participants() -> Query {
    Query::Participants {
        task: 1104,
        page: first_page(),
    }
}

pub(crate) fn participants_of() -> Query {
    Query::ParticipantsOf {
        tasks: vec![1104, 1105],
        each: 5,
        page: first_page(),
    }
}

pub(crate) fn linking() -> Query {
    let room = conversations_contract::Resource::new("ducktape-industries/chat", "room", "general");
    Query::Linking {
        at: conversations_contract::Address::of(room),
        between: vec![conversations_contract::Between {
            from: 12,
            before: None,
        }],
        page: first_page(),
    }
}

pub(crate) fn set_link_kind() -> Op {
    Op::SetLinkKind {
        task: 1104,
        link: "duck://example-0a1b2c3d/@ducktape-industries/pages/8".into(),
        kind: "Specification".into(),
    }
}

pub(crate) fn set_threads() -> Op {
    Op::SetThreads { on: true }
}

pub(crate) fn newest_in_status() -> Query {
    Query::NewestInStatus {
        status: Status::Active,
        page: first_page(),
    }
}

pub(crate) fn numbered() -> Query {
    Query::Numbered {
        tasks: vec![1104, 1105],
        page: first_page(),
    }
}

pub(crate) fn counts() -> Query {
    Query::Counts
}

pub(crate) fn kinded_links() -> Query {
    Query::KindedLinks {
        task: 1104,
        page: first_page(),
    }
}

pub(crate) fn kinded_links_of() -> Query {
    Query::KindedLinksOf {
        task: 1104,
        links: vec!["duck://example-0a1b2c3d/@ducktape-industries/pages/9".into()],
        page: first_page(),
    }
}

pub(crate) fn open_under() -> Op {
    Op::OpenUnder {
        title: "File a new task under the room it was asked in".into(),
        owner: Some(21),
        requester: Some(15),
        now: "Finding where a new task gets its place; then it goes under its room".into(),
        links: vec!["duck://example-0a1b2c3d/@ducktape-industries/pages/1796200001".into()],
        brief: "A task made in a work room sits under that room in Workspace.".into(),
        parent: "@ducktape-industries/chat/general/42".into(),
    }
}

pub(crate) fn kept() -> Op {
    Op::Kept {
        rest: "1610".into(),
    }
}

pub(crate) fn alone() -> Query {
    Query::Alone {
        rest: "1610".into(),
        account: 15,
    }
}

fn stage(name: &str, icon: &str, color: [u8; 3]) -> StageMark {
    StageMark {
        name: name.into(),
        icon: Some(icon.into()),
        color: Some(color),
    }
}

fn reading_draft_and_check() -> Vec<StageMark> {
    vec![
        stage("Reading", "📖", [0x6d, 0x3f, 0xd0]),
        stage("Draft", "✍️", [0x6d, 0x3f, 0xd0]),
        stage("Check", "🔎", [0x2e, 0x7d, 0x32]),
    ]
}

pub(crate) fn set_stages() -> Op {
    Op::SetStages {
        task: 1104,
        stages: reading_draft_and_check(),
        at: 0,
    }
}

pub(crate) fn write_stages() -> Op {
    let read = Stages {
        all: vec![stage("Reading", "📖", [0x6d, 0x3f, 0xd0])],
        at: 0,
    };
    Op::WriteStages {
        task: 1104,
        stages: reading_draft_and_check(),
        at: 0,
        over: Some(read),
    }
}

pub(crate) fn reach_named_stage() -> Op {
    Op::ReachNamedStage {
        task: 1104,
        at: 1,
        name: Some("Draft".into()),
    }
}

pub(crate) fn reach_stage() -> Op {
    Op::ReachStage { task: 1104, at: 1 }
}

pub(crate) fn stages() -> Query {
    Query::Stages { task: 1104 }
}

pub(crate) fn link_progress() -> Query {
    Query::LinkProgress(::store::progress::LinkProgress {
        paths: vec![vec!["1104".into()]],
        page: first_page(),
    })
}

pub(crate) fn link_said() -> Query {
    Query::LinkSaid(::store::said::LinkSaid {
        path: vec!["1104".into()],
        page: first_page(),
    })
}

pub(crate) fn link_glances() -> Query {
    Query::LinkGlances(::store::glance::LinkGlances {
        paths: vec![Vec::new()],
        page: first_page(),
    })
}

pub(crate) fn finished_between() -> Query {
    Query::FinishedBetween {
        from: 1_796_774_400_000,
        until: 1_796_860_800_000,
        page: first_page(),
    }
}

pub(crate) fn search() -> Query {
    Query::Search {
        text: "op cards".into(),
        page: first_page(),
    }
}

pub(crate) fn link_ends() -> Query {
    Query::LinkEnds(::store::ends::LinkEnds {
        paths: vec![vec!["1".into()]],
        page: first_page(),
    })
}

pub(crate) fn links_found() -> Query {
    Query::LinksFound(::store::found::LinksFound {
        text: "op cards".into(),
        page: PageRequest::first(20),
    })
}
