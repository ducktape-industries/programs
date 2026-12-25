//! A working value of each pages op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{BlockEdit, Kind, Marked, Op, PageRequest, Place, Query, Rewording, Style};

pub(crate) fn create_page() -> Op {
    Op::CreatePage {
        page: 7,
        place: Place::Shared,
        parent: None,
        title: "Notes".into(),
    }
}

pub(crate) fn remove_page() -> Op {
    Op::RemovePage { page: 7 }
}

pub(crate) fn edit() -> Op {
    Op::Edit {
        page: 7,
        tag: 1,
        edits: vec![
            BlockEdit::Insert {
                block: 11,
                parent: None,
                after: None,
                kind: Kind::Paragraph,
                text: "Hello".into(),
                marks: Vec::new(),
            },
            BlockEdit::SetChecked {
                block: 6,
                checked: true,
            },
        ],
    }
}

fn mention_of_tech() -> Vec<Marked> {
    vec![Marked {
        start: 0,
        end: 5,
        style: Style::Mention("<@21>".into()),
    }]
}

pub(crate) fn freeze() -> Op {
    Op::Freeze {
        page: 7,
        note: "@tech first draft done".into(),
        marks: mention_of_tech(),
    }
}

pub(crate) fn seen() -> Op {
    Op::Seen { page: 7, seq: 12 }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![vec!["7".into()], vec!["7".into(), "12".into()]],
        page: ::store::PageRequest::first(20),
    })
}

pub(crate) fn page() -> Query {
    Query::Page { page: 7 }
}

pub(crate) fn blocks() -> Query {
    Query::Blocks {
        page: 7,
        list: PageRequest::first(50),
    }
}

pub(crate) fn since() -> Query {
    Query::Since {
        page: 7,
        after: 0,
        limit: None,
    }
}

pub(crate) fn placed() -> Query {
    Query::Placed {
        place: Place::Shared,
        list: PageRequest::first(20),
    }
}

pub(crate) fn runs() -> Query {
    Query::Runs {
        page: 7,
        list: PageRequest::first(20),
    }
}

pub(crate) fn run_heads() -> Query {
    Query::RunHeads {
        page: 7,
        list: PageRequest::first(20),
    }
}

pub(crate) fn run_blocks() -> Query {
    Query::RunBlocks {
        page: 7,
        run: 3,
        list: PageRequest::first(20),
    }
}

pub(crate) fn changed_since() -> Query {
    Query::ChangedSince {
        page: 7,
        n: 1,
        list: PageRequest::first(50),
    }
}

pub(crate) fn versions() -> Query {
    Query::Versions {
        page: 7,
        list: PageRequest::first(20),
    }
}

pub(crate) fn frozen() -> Query {
    Query::Frozen {
        page: 7,
        n: 1,
        list: PageRequest::first(50),
    }
}

pub(crate) fn shapes() -> Query {
    Query::Shapes {
        hashes: vec![[0; 32]],
        list: PageRequest::first(20),
    }
}

pub(crate) fn unseen() -> Query {
    Query::Unseen {
        account: 21,
        page: 7,
        list: PageRequest::first(20),
    }
}

pub(crate) fn behind() -> Query {
    Query::Behind {
        account: 21,
        place: Place::Shared,
        list: PageRequest::first(20),
    }
}

pub(crate) fn editing() -> Query {
    Query::Editing {
        page: 7,
        list: PageRequest::first(20),
    }
}

pub(crate) fn index_history() -> Op {
    Op::IndexHistory {
        list: PageRequest::first(50),
    }
}

pub(crate) fn block_runs() -> Query {
    Query::BlockRuns {
        page: 7,
        block: 11,
        list: PageRequest::first(20),
    }
}

pub(crate) fn authors() -> Query {
    Query::Authors {
        page: 7,
        list: PageRequest::first(50),
    }
}

pub(crate) fn cursor() -> Query {
    Query::Cursor {
        account: 21,
        page: 7,
    }
}

pub(crate) fn editing_of() -> Query {
    Query::EditingOf {
        page: 7,
        blocks: vec![11, 12],
        list: PageRequest::first(20),
    }
}

pub(crate) fn index_words() -> Op {
    Op::IndexWords {
        list: PageRequest::first(200),
    }
}

pub(crate) fn search() -> Query {
    Query::Search {
        place: Place::Shared,
        text: "listening rules".into(),
        list: PageRequest::first(20),
    }
}

pub(crate) fn discuss() -> Op {
    Op::Discuss
}

pub(crate) fn handed() -> Op {
    Op::Handed { through: vec![] }
}

pub(crate) fn discussable() -> Query {
    Query::Discussable {
        kind: "page".into(),
        id: "7".into(),
    }
}

pub(crate) fn may_post() -> Query {
    Query::MayPost {
        kind: "page".into(),
        id: "7".into(),
        sender: ::program::Principal::Account(2),
    }
}

pub(crate) fn label() -> Query {
    Query::Label {
        kind: "page".into(),
        id: "7".into(),
    }
}

pub(crate) fn hearing() -> Query {
    Query::Hearing {
        kind: "page".into(),
        id: "7".into(),
    }
}

pub(crate) fn link() -> Query {
    Query::Link {
        tail: vec!["7".into()],
    }
}

pub(crate) fn link_place() -> Query {
    Query::LinkPlace {
        tail: vec!["7".into(), "5".into()],
    }
}

pub(crate) fn part_label() -> Query {
    Query::PartLabel {
        kind: "page".into(),
        id: "7".into(),
        anchor: vec![conversations_contract::Part::new("block", "5")],
    }
}

pub(crate) fn place_of() -> Query {
    Query::PlaceOf {
        kind: "block".into(),
        id: "7.5".into(),
    }
}

pub(crate) fn held() -> Query {
    Query::Held { limit: 100 }
}

pub(crate) fn holds() -> Query {
    Query::Holds {
        message_id: "pages-7-1-0".into(),
    }
}

pub(crate) fn write_markdown() -> Op {
    Op::WriteMarkdown {
        page: 7,
        parent: None,
        after: None,
        tag: 1,
        text: "## Sources\n\n- [NSA advisory](https://www.nsa.gov/)\n- [x] read it".into(),
    }
}

pub(crate) fn reword() -> Op {
    let change = |block, find: &str, with: &str| Rewording {
        block,
        find: find.into(),
        with: with.into(),
    };
    Op::Reword {
        page: 7,
        tag: 1,
        changes: vec![
            change(2, "at 9:30", "at **10:00**"),
            change(4, "Someone brings", "<@12> brings"),
        ],
    }
}

pub(crate) fn register_existing() -> Op {
    Op::RegisterExisting {
        list: PageRequest::first(50),
    }
}

pub(crate) fn pages_of() -> Query {
    Query::PagesOf {
        place: Place::Shared,
        pages: vec![7, 3],
        list: PageRequest::first(20),
    }
}

pub(crate) fn titles() -> Query {
    Query::Titles {
        place: Place::Shared,
        list: PageRequest::first(20),
    }
}

pub(crate) fn kept() -> Op {
    Op::Kept { rest: "7".into() }
}

pub(crate) fn index_writers() -> Op {
    Op::IndexWriters { limit: 20 }
}

pub(crate) fn retell_kept() -> Op {
    Op::RetellKept {
        list: PageRequest::first(50),
    }
}

pub(crate) fn alone() -> Query {
    Query::Alone {
        rest: "7".into(),
        account: 15,
    }
}

pub(crate) fn words() -> Query {
    use notifications_contract::{Actor, Cause, Change, Kind, Object, Reason, Reported, Source};
    Query::Words {
        change: Box::new(Reported(Change {
            seq: 12,
            source: Source {
                program: crate::PROGRAM.into(),
                object: Object::new("block", "7.3").expect("an object has a kind and an id"),
            },
            revision: 1,
            recipient: 18,
            reason: Reason::Mention,
            kind: Kind::Added,
            detail: Vec::new(),
            actor: Actor::Account(21),
            cause: Cause::Direct,
            height: 4_200_000,
        })),
    }
}

pub(crate) fn prepare_live() -> Op {
    Op::PrepareLive { page: 7 }
}

pub(crate) fn show_place() -> Op {
    Op::ShowPlace { shown: false }
}

pub(crate) fn presence() -> Query {
    Query::Presence {
        page: 7,
        account: 15,
    }
}
