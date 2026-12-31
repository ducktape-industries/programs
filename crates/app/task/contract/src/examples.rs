//! A working value of each task op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{AnswerPart, Op, PageRequest, Query, Recommended, Size, StageMark, Stages, Status};

fn first_page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

pub(crate) fn set_now() -> Op {
    Op::SetNow {
        task: 41,
        now: "Videos play in chat now. Pages come next, and then you get both with one update"
            .into(),
    }
}

pub(crate) fn set_status() -> Op {
    Op::SetStatus {
        task: 41,
        status: Status::Active,
    }
}

pub(crate) fn assign() -> Op {
    Op::Assign {
        task: 41,
        owner: Some(7),
    }
}

pub(crate) fn retitle() -> Op {
    Op::Retitle {
        task: 41,
        title: "Inline video playback in chat and pages".into(),
    }
}

pub(crate) fn link() -> Op {
    Op::Link {
        task: 41,
        link: "duck://example-0a1b2c3d/@ducktape-industries/forge/website/change/12".into(),
    }
}

pub(crate) fn unlink() -> Op {
    Op::Unlink {
        task: 41,
        link: "duck://example-0a1b2c3d/@ducktape-industries/forge/website/change/12".into(),
    }
}

pub(crate) fn open() -> Op {
    Op::Open {
        title: "The meeting notes page says who does what by when".into(),
        owner: Some(7),
        requester: Some(7),
        now: "Reading the last four meetings' notes; the page changes after that".into(),
        links: vec!["duck://example-0a1b2c3d/@ducktape-industries/pages/7".into()],
        brief: "Whoever reads the linked page after a meeting finds each thing somebody took on, with a name and a day. Today the last four pages say it in passing, and two things were forgotten. The page's own headings stay. It works when next week's notes need no question.".into(),
    }
}

pub(crate) fn set_brief() -> Op {
    Op::SetBrief {
        task: 41,
        brief: "Videos in chat and pages play in place.".into(),
    }
}

pub(crate) fn write_brief() -> Op {
    Op::WriteBrief {
        task: 41,
        brief: "Videos in chat and in pages play where they stand, on a phone too. Decided: mp4 alone. Pages were added after chat was done; the player is the same one. It works when the clip on the linked page plays on a phone.".into(),
        over: Some(5_817_886),
    }
}

pub(crate) fn await_on() -> Op {
    Op::Await {
        task: 42,
        link: "duck://example-0a1b2c3d/@ducktape-industries/task/40".into(),
        awaited: None,
    }
}

pub(crate) fn await_also() -> Op {
    Op::AwaitAlso {
        task: 42,
        link: "duck://example-0a1b2c3d/@ducktape-industries/forge/website/change/12".into(),
        awaited: None,
    }
}

pub(crate) fn await_instead() -> Op {
    Op::AwaitInstead {
        task: 42,
        link: "duck://example-0a1b2c3d/@ducktape-industries/task/42/9".into(),
        awaited: 3,
        instead_of: vec!["duck://example-0a1b2c3d/@ducktape-industries/task/42/4".into()],
    }
}

pub(crate) fn recommend() -> Op {
    let part = |name: &str, can_be_undone| AnswerPart {
        name: name.into(),
        can_be_undone,
    };
    Op::Recommend {
        task: 42,
        link: "duck://example-0a1b2c3d/@ducktape-industries/task/42/4".into(),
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
        task: 42,
        link: "duck://example-0a1b2c3d/@ducktape-industries/task/42/4".into(),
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
        task: 42,
        until: Some("duck://example-0a1b2c3d/@ducktape-industries/forge/website/change/12".into()),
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
        tasks: vec![42],
        page: first_page(),
    }
}

pub(crate) fn recommendations() -> Query {
    Query::Recommendations {
        tasks: vec![42],
        page: first_page(),
    }
}

pub(crate) fn waits() -> Query {
    Query::Waits {
        tasks: vec![42],
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn awaited_by() -> Query {
    Query::AwaitedBy {
        account: 3,
        page: PageRequest {
            after: None,
            limit: Some(20),
        },
    }
}

pub(crate) fn asks() -> Query {
    Query::Asks(notifier_trait::PanelsFor {
        account: 3,
        rows: 20,
    })
}

pub(crate) fn panels() -> Query {
    Query::Panels(notifier_trait::PanelsFor {
        account: 3,
        rows: 3,
    })
}

pub(crate) fn note() -> Op {
    Op::Note {
        task: 41,
        text: "ada picked mp4 over webm".into(),
    }
}

pub(crate) fn task() -> Query {
    Query::Task { task: 41 }
}

pub(crate) fn steps() -> Query {
    Query::Steps {
        task: 41,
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
        paths: vec![vec!["41".into()]],
        page: first_page(),
    })
}

pub(crate) fn link_standings() -> Query {
    Query::LinkStandings(::store::standings::LinkStandings {
        paths: vec![vec!["41".into()]],
        page: first_page(),
    })
}

pub(crate) fn linked() -> Query {
    Query::Link {
        tail: vec!["41".into()],
    }
}

pub(crate) fn discussable() -> Query {
    Query::Discussable {
        kind: crate::TASK.into(),
        id: "41".into(),
    }
}

pub(crate) fn hearing() -> Query {
    Query::Hearing {
        kind: crate::TASK.into(),
        id: "41".into(),
    }
}

pub(crate) fn may_post() -> Query {
    Query::MayPost {
        kind: crate::TASK.into(),
        id: "41".into(),
        sender: ::program::Principal::Account(15),
    }
}

pub(crate) fn label() -> Query {
    Query::Label {
        kind: crate::TASK.into(),
        id: "41".into(),
    }
}

pub(crate) fn involved() -> Query {
    Query::Involved {
        account: 7,
        page: first_page(),
    }
}

pub(crate) fn finished() -> Query {
    Query::Finished {
        account: 7,
        since: 1_800_000_000_000,
        page: first_page(),
    }
}

pub(crate) fn newest_steps() -> Query {
    Query::NewestSteps {
        task: 41,
        page: first_page(),
    }
}

pub(crate) fn brief() -> Query {
    Query::Brief { task: 41 }
}

pub(crate) fn link_stamps() -> Query {
    Query::LinkStamps {
        task: 41,
        page: first_page(),
    }
}

pub(crate) fn participants() -> Query {
    Query::Participants {
        task: 41,
        page: first_page(),
    }
}

pub(crate) fn participants_of() -> Query {
    Query::ParticipantsOf {
        tasks: vec![41, 43],
        each: 5,
        page: first_page(),
    }
}

pub(crate) fn linking() -> Query {
    let room = resource_trait::Resource::new("ducktape-industries/chat", "room", "general");
    Query::Linking {
        at: resource_trait::Address::of(room),
        between: vec![resource_trait::Between {
            from: 12,
            before: None,
        }],
        page: first_page(),
    }
}

pub(crate) fn set_link_kind() -> Op {
    Op::SetLinkKind {
        task: 41,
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
        tasks: vec![41, 43],
        page: first_page(),
    }
}

pub(crate) fn counts() -> Query {
    Query::Counts
}

pub(crate) fn kinded_links() -> Query {
    Query::KindedLinks {
        task: 41,
        page: first_page(),
    }
}

pub(crate) fn kinded_links_of() -> Query {
    Query::KindedLinksOf {
        task: 41,
        links: vec!["duck://example-0a1b2c3d/@ducktape-industries/pages/9".into()],
        page: first_page(),
    }
}

pub(crate) fn open_under() -> Op {
    Op::OpenUnder {
        title: "Invoices open on a phone without a download".into(),
        owner: Some(7),
        requester: Some(3),
        now: "Finding out why the phone asks to download them; the reader chat has goes in after that"
            .into(),
        links: vec!["duck://example-0a1b2c3d/@ducktape-industries/pages/7".into()],
        brief: "Mina sends invoices from her phone. At the end she taps one in the app and reads it there. They are PDFs of two to five pages, listed on the linked page, and chat draws the same files. Decided: chat's reader, no new screen. How invoices are made and numbered stays. It works when the three on that page open on her phone and still open on a computer.".into(),
        parent: "@ducktape-industries/chat/general/42".into(),
    }
}

pub(crate) fn open_sized() -> Op {
    Op::OpenSized {
        title: "The opening hours on the website are the winter ones".into(),
        owner: Some(7),
        requester: Some(3),
        now: "Changing the hours on the front page and in the footer".into(),
        links: vec!["duck://example-0a1b2c3d/@ducktape-industries/forge/website".into()],
        brief: "From 1 December the shop opens at 10:00 and closes at 17:00, Sundays closed. The front page and the footer still say 9:00 to 19:00. Nothing else changes. It works when both say the winter hours on a phone.".into(),
        parent: Some("@ducktape-industries/chat/general/57".into()),
        size: Size::Small,
    }
}

pub(crate) fn set_size() -> Op {
    Op::SetSize {
        task: 42,
        size: Size::Small,
    }
}

pub(crate) fn set_rules() -> Op {
    Op::SetRules {
        rules: Some("Before you begin, write in the task how you understood it and what you do first, in a sentence or two. Customers read the results, so prices are checked against the list in Billing before anything is called done.".into()),
        over: "Before you begin, write in the task how you understood it and what you do first, in a sentence or two.".into(),
    }
}

pub(crate) fn kept() -> Op {
    Op::Kept { rest: "39".into() }
}

pub(crate) fn alone() -> Query {
    Query::Alone {
        rest: "39".into(),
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
        task: 41,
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
        task: 41,
        stages: reading_draft_and_check(),
        at: 0,
        over: Some(read),
    }
}

pub(crate) fn reach_named_stage() -> Op {
    Op::ReachNamedStage {
        task: 41,
        at: 1,
        name: Some("Draft".into()),
    }
}

pub(crate) fn reach_stage() -> Op {
    Op::ReachStage { task: 41, at: 1 }
}

pub(crate) fn stages() -> Query {
    Query::Stages { task: 41 }
}

pub(crate) fn link_progress() -> Query {
    Query::LinkProgress(::store::progress::LinkProgress {
        paths: vec![vec!["41".into()]],
        page: first_page(),
    })
}

pub(crate) fn link_said() -> Query {
    Query::LinkSaid(::store::said::LinkSaid {
        path: vec!["41".into()],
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
        text: "invoice".into(),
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
        text: "invoice".into(),
        page: PageRequest::first(20),
    })
}

pub(crate) fn link_things() -> Query {
    Query::LinkThings(::store::things::LinkThings {
        paths: vec![vec!["2668".into(), "4".into()]],
        page: PageRequest::first(20),
    })
}

pub(crate) fn links_listed() -> Query {
    Query::LinksListed(::store::things::LinksListed {
        page: PageRequest::first(20),
    })
}

pub(crate) fn unfinished() -> Query {
    Query::Unfinished { page: first_page() }
}

pub(crate) fn link_sizes() -> Query {
    Query::LinkSizes(::store::sizes::LinkSizes {
        paths: vec![vec!["41".into()]],
        page: first_page(),
    })
}

pub(crate) fn sizes() -> Query {
    Query::Sizes {
        tasks: vec![41, 42],
        page: first_page(),
    }
}
