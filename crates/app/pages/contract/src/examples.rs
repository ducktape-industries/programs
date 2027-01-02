//! A working value of each pages op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{
    BlockEdit, Marked, Op, PageId, PageRequest, Place, Query, Rewording, Style, TranslatedPart,
    translation_path,
};

const PAGE: PageId = 190_412_077_315;

pub(crate) fn create_page() -> Op {
    Op::CreatePage {
        page: PAGE,
        place: Place::Shared,
        parent: None,
        title: "How we deliver cakes".into(),
    }
}

pub(crate) fn remove_page() -> Op {
    Op::RemovePage { page: PAGE }
}

pub(crate) fn bring_back() -> Op {
    Op::BringBack { page: PAGE }
}

pub(crate) fn removed_by() -> Query {
    Query::RemovedBy { page: 7 }
}

pub(crate) fn removed() -> Query {
    Query::Removed {
        account: 21,
        list: PageRequest::first(20),
    }
}

pub(crate) fn edit() -> Op {
    Op::Edit {
        page: PAGE,
        tag: 1,
        edits: vec![
            BlockEdit::SetChecked {
                block: 3,
                checked: true,
            },
            BlockEdit::Move {
                block: 4,
                parent: None,
                after: Some(1),
            },
            BlockEdit::RemoveAsRead { block: 6, seq: 12 },
        ],
    }
}

fn mention_of_mina() -> Vec<Marked> {
    vec![Marked {
        start: 0,
        end: 5,
        style: Style::Mention("<@3>".into()),
    }]
}

pub(crate) fn freeze() -> Op {
    Op::Freeze {
        page: PAGE,
        note: "@mina before the new hours".into(),
        marks: mention_of_mina(),
    }
}

pub(crate) fn seen() -> Op {
    Op::Seen {
        page: PAGE,
        seq: 12,
    }
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(::store::labels::LinkPreviews {
        paths: vec![vec![PAGE.to_string()], vec![PAGE.to_string(), "2".into()]],
        page: ::store::PageRequest::first(20),
    })
}

pub(crate) fn page() -> Query {
    Query::Page { page: PAGE }
}

pub(crate) fn blocks() -> Query {
    Query::Blocks {
        page: PAGE,
        list: PageRequest::first(50),
    }
}

pub(crate) fn since() -> Query {
    Query::Since {
        page: PAGE,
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
        page: PAGE,
        list: PageRequest::first(20),
    }
}

pub(crate) fn run_heads() -> Query {
    Query::RunHeads {
        page: PAGE,
        list: PageRequest::first(20),
    }
}

pub(crate) fn run_blocks() -> Query {
    Query::RunBlocks {
        page: PAGE,
        run: 3,
        list: PageRequest::first(20),
    }
}

pub(crate) fn changed_since() -> Query {
    Query::ChangedSince {
        page: PAGE,
        n: 1,
        list: PageRequest::first(50),
    }
}

pub(crate) fn versions() -> Query {
    Query::Versions {
        page: PAGE,
        list: PageRequest::first(20),
    }
}

pub(crate) fn frozen() -> Query {
    Query::Frozen {
        page: PAGE,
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
        page: PAGE,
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
        page: PAGE,
        list: PageRequest::first(20),
    }
}

pub(crate) fn block_runs() -> Query {
    Query::BlockRuns {
        page: PAGE,
        block: 11,
        list: PageRequest::first(20),
    }
}

pub(crate) fn authors() -> Query {
    Query::Authors {
        page: PAGE,
        list: PageRequest::first(50),
    }
}

pub(crate) fn cursor() -> Query {
    Query::Cursor {
        account: 21,
        page: PAGE,
    }
}

pub(crate) fn editing_of() -> Query {
    Query::EditingOf {
        page: PAGE,
        blocks: vec![11, 12],
        list: PageRequest::first(20),
    }
}

pub(crate) fn search() -> Query {
    Query::Search {
        place: Place::Shared,
        text: "delivery".into(),
        list: PageRequest::first(20),
    }
}

pub(crate) fn discussable() -> Query {
    Query::Discussable {
        kind: "page".into(),
        id: PAGE.to_string(),
    }
}

pub(crate) fn may_post() -> Query {
    Query::MayPost {
        kind: "page".into(),
        id: PAGE.to_string(),
        sender: ::program::Principal::Account(2),
    }
}

pub(crate) fn label() -> Query {
    Query::Label {
        kind: "page".into(),
        id: PAGE.to_string(),
    }
}

pub(crate) fn hearing() -> Query {
    Query::Hearing {
        kind: "page".into(),
        id: PAGE.to_string(),
    }
}

pub(crate) fn link() -> Query {
    Query::Link {
        tail: vec![PAGE.to_string()],
    }
}

pub(crate) fn link_place() -> Query {
    Query::LinkPlace {
        tail: vec![PAGE.to_string(), "5".into()],
    }
}

pub(crate) fn part_label() -> Query {
    Query::PartLabel {
        kind: "page".into(),
        id: PAGE.to_string(),
        anchor: vec![resource_trait::Part::new("block", "5")],
    }
}

pub(crate) fn place_of() -> Query {
    Query::PlaceOf {
        kind: "block".into(),
        id: format!("{PAGE}.5"),
    }
}

pub(crate) fn write_markdown() -> Op {
    Op::WriteMarkdown {
        page: PAGE,
        parent: None,
        after: None,
        tag: 1,
        text: "Cakes ordered before 15:00 arrive the next morning.\n\n- [ ] Tell the drivers\n- [x] Change the sign".into(),
    }
}

pub(crate) fn reword() -> Op {
    let change = |block, find: &str, with: &str| Rewording {
        block,
        find: find.into(),
        with: with.into(),
    };
    Op::Reword {
        page: PAGE,
        tag: 1,
        changes: vec![
            change(2, "15:00", "**14:00**"),
            change(3, "Tell the drivers", "<@3> tells the drivers"),
        ],
    }
}

pub(crate) fn pages_of() -> Query {
    Query::PagesOf {
        place: Place::Shared,
        pages: vec![PAGE, 190_412_077_400],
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
    Op::Kept {
        rest: PAGE.to_string(),
    }
}

pub(crate) fn alone() -> Query {
    Query::Alone {
        rest: PAGE.to_string(),
        account: 15,
    }
}

pub(crate) fn words() -> Query {
    use notifier_trait::{Actor, Cause, Change, Kind, Object, Reason, Reported, Source};
    Query::Words {
        change: Box::new(Reported(Change {
            seq: 12,
            source: Source {
                program: crate::PROGRAM.into(),
                object: Object::new("block", format!("{PAGE}.3"))
                    .expect("an object has a kind and an id"),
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
    Op::PrepareLive { page: PAGE }
}

pub(crate) fn show_place() -> Op {
    Op::ShowPlace { shown: false }
}

pub(crate) fn presence() -> Query {
    Query::Presence {
        page: PAGE,
        account: 15,
    }
}

pub(crate) fn links_found() -> Query {
    Query::LinksFound(::store::found::LinksFound {
        text: "delivery".into(),
        page: PageRequest::first(20),
    })
}

pub(crate) fn link_things() -> Query {
    Query::LinkThings(::store::things::LinkThings {
        paths: vec![vec!["7".into(), "3".into()]],
        page: PageRequest::first(20),
    })
}

pub(crate) fn links_listed() -> Query {
    Query::LinksListed(::store::things::LinksListed {
        page: PageRequest::first(20),
    })
}

fn japanese() -> String {
    "ja".to_owned()
}

pub(crate) fn ask_translation() -> Op {
    Op::AskTranslation {
        page: PAGE,
        language: japanese(),
    }
}

pub(crate) fn translate() -> Op {
    Op::Translate {
        page: PAGE,
        language: japanese(),
        parts: vec![
            TranslatedPart {
                block: 0,
                of: "5d0f8c1e".into(),
                text: Some("ケーキの届け方".into()),
            },
            TranslatedPart {
                block: 1,
                of: "a34be207".into(),
                text: Some(
                    "**15時**までのご注文は[翌朝](https://example.org/van)お届けします。".into(),
                ),
            },
            TranslatedPart {
                block: 2,
                of: "0c97d1aa".into(),
                text: None,
            },
        ],
    }
}

pub(crate) fn to_translate() -> Query {
    Query::ToTranslate {
        page: PAGE,
        language: japanese(),
    }
}

pub(crate) fn translated() -> Query {
    Query::Translated {
        page: PAGE,
        language: japanese(),
        list: PageRequest::first(100),
    }
}

pub(crate) fn translations() -> Query {
    Query::Translations {
        page: PAGE,
        list: PageRequest::first(20),
    }
}

pub(crate) fn link_standings() -> Query {
    Query::LinkStandings(::store::standings::LinkStandings {
        paths: vec![translation_path(PAGE, "ja")],
        page: PageRequest::first(20),
    })
}
