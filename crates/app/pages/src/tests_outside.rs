//! What the blocks of a page link outside: an embed keeps an address of the web as its thing's link, and
//! whoever keeps those things is told of each block that links one while everyone reads the page.
use ::program::{Env, Error, MockHost, Outcome, Program, Sibling, code, invalid};

use crate::tests_kept::{
    ORTHORY, TECH, beside_a_workspace, orthory_keeps_page_seven, with_workspace,
};
use crate::*;

const KEEPS_OUTSIDE: &str = "keeps-outside";
const SITE: &str = "https://example.org/bread";
const ITS_LINK: &str = "duck://net-725bcad1/keeps-outside/https%3A/example.org/bread";
const PAGE: PageId = 8;
const KEPT_PAGE: PageId = 7;

fn beside_a_keeper(env: Env) -> Env {
    let env = with_workspace(env);
    let roles = MockHost::roles_and(env.roles.clone(), abi::role::CROSSPOND, "crosspond");
    let roles = MockHost::roles_and(roles, outside_trait::NAME, KEEPS_OUTSIDE);
    Env { roles, ..env }
}

fn host() -> MockHost {
    let host = beside_a_workspace(orthory_keeps_page_seven);
    let crosspond: Sibling = Box::new(|_, asked| crate::tests_shareable::crosspond(asked));
    let outside: Sibling = Box::new(|_, asked| Ok(outside_trait::mock::answers(asked, &[])));
    let siblings = [("crosspond", crosspond), (KEEPS_OUTSIDE, outside)];
    for (program, answers) in siblings {
        host.borrow_mut().siblings.insert(program.into(), answers);
    }
    for (page, owner) in [(KEPT_PAGE, ORTHORY), (PAGE, TECH)] {
        let made = Op::CreatePage {
            page,
            place: Place::Shared,
            parent: None,
            title: "Bread".into(),
        };
        send(&host, owner, made).unwrap();
    }
    host.take_emitted();
    host
}

fn send(host: &MockHost, account: u64, op: Op) -> Result<(), Error> {
    let signed = MockHost::env(PROGRAM).signed([account as u8; 32], Some(account));
    host.attempt(|| Pages::execute(&host.exec(beside_a_keeper(signed)), op))
}

fn edit(host: &MockHost, account: u64, page: PageId, edit: BlockEdit) -> Result<(), Error> {
    let edits = vec![edit];
    send(
        host,
        account,
        Op::Edit {
            page,
            tag: 1,
            edits,
        },
    )
}

fn write(host: &MockHost, account: u64, page: PageId, text: &str) {
    let written = Op::WriteMarkdown {
        page,
        parent: None,
        after: None,
        tag: 1,
        text: text.into(),
    };
    send(host, account, written).unwrap();
}

fn card(link: &str) -> Kind {
    Kind::Embed {
        link: link.into(),
        show: Show::Card,
    }
}

fn inserted(block: BlockId, kind: Kind) -> BlockEdit {
    BlockEdit::Insert {
        block,
        parent: None,
        after: None,
        kind,
        text: String::new(),
        marks: Vec::new(),
    }
}

fn kinds(host: &MockHost, page: PageId) -> Vec<(BlockId, Kind)> {
    let ctx = host.query(beside_a_keeper(MockHost::env(PROGRAM)));
    let rows = crate::state::BLOCKS.scan(&ctx, crate::state::BLOCKS.prefix_of(&page));
    let rows = rows.unwrap().into_iter();
    rows.map(|((_, block), row)| (block, row.kind)).collect()
}

/// What was told since the last look: the page, the block in it, who linked there, and what.
fn told(host: &MockHost) -> Vec<(String, String, u64, Vec<String>)> {
    let sent = host.take_emitted().into_iter();
    let sent = sent.filter(|emitted| emitted.message.target == KEEPS_OUTSIDE);
    let told = sent.map(|emitted| outside_trait::mock::told(&emitted.message.payload));
    told.map(|told| match told {
        outside_trait::Op::Links { at, by, links } => {
            let [part] = at.anchor.as_slice() else {
                panic!("a block is one part of its page: {at:?}");
            };
            (at.resource.id, part.id.clone(), by, links)
        }
        other => panic!("pages tells what it links: {other:?}"),
    })
    .collect()
}

fn of(block: BlockId, links: &[&str]) -> (String, String, u64, Vec<String>) {
    let links = links.iter().map(|link| (*link).to_owned()).collect();
    (PAGE.to_string(), block.to_string(), TECH, links)
}

#[test]
fn an_embed_keeps_an_address_as_its_things_link_and_tells_the_address() {
    let host = host();
    edit(&host, TECH, PAGE, inserted(1, card(SITE))).unwrap();
    assert!(kinds(&host, PAGE).contains(&(1, card(ITS_LINK))));
    assert_eq!(told(&host), [of(1, &[SITE])]);

    let kind = Kind::Embed {
        link: ITS_LINK.into(),
        show: Show::Live,
    };
    edit(&host, TECH, PAGE, BlockEdit::SetKind { block: 1, kind }).unwrap();
    assert_eq!(told(&host), [], "it links what it linked");
    edit(&host, TECH, PAGE, BlockEdit::Remove { block: 1 }).unwrap();
    assert_eq!(told(&host), [of(1, &[])]);
}

#[test]
fn an_address_counts_where_it_reads_as_itself_in_the_words() {
    let host = host();
    let source = format!("Bake it by [this one]({SITE}/sources).\n\nBake it by {SITE} on Monday.");
    write(&host, TECH, PAGE, &source);
    assert_eq!(told(&host), [of(2, &[SITE])]);
}

#[test]
fn markdown_makes_a_card_of_an_address_alone_on_a_line_where_it_has_a_thing() {
    let host = host();
    write(&host, TECH, PAGE, &format!("- one\n\n<{SITE}>"));
    assert!(kinds(&host, PAGE).contains(&(2, card(ITS_LINK))));
    assert_eq!(told(&host), [of(2, &[SITE])]);

    let alone = MockHost::default();
    let env = |account: u64| MockHost::env(PROGRAM).signed([account as u8; 32], Some(account));
    let made = Op::CreatePage {
        page: PAGE,
        place: Place::Shared,
        parent: None,
        title: "Bread".into(),
    };
    Pages::execute(&alone.exec(env(TECH)), made).unwrap();
    let written = Op::WriteMarkdown {
        page: PAGE,
        parent: None,
        after: None,
        tag: 1,
        text: format!("<{SITE}>"),
    };
    Pages::execute(&alone.exec(env(TECH)), written).unwrap();
    assert!(kinds(&alone, PAGE).contains(&(1, Kind::Paragraph)));
}

#[test]
fn a_page_kept_for_one_account_tells_nothing_until_everyone_reads_it() {
    let host = host();
    edit(&host, ORTHORY, KEPT_PAGE, inserted(1, card(SITE))).unwrap();
    assert_eq!(told(&host), []);
    let long = format!("{SITE}/{}", "a".repeat(300));
    let refused = edit(&host, ORTHORY, KEPT_PAGE, inserted(2, card(&long))).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT, "{refused:?}");

    let kept_for = |owner: Option<u64>| {
        let env = MockHost::env(PROGRAM).from_program("workspace-tree", None);
        let told = || crate::kept::kept_for(&host.exec(beside_a_keeper(env)), "7", owner);
        host.attempt(told).unwrap();
    };
    let of_the_block = |links: &[&str]| {
        let (_, block, _, links) = of(1, links);
        (KEPT_PAGE.to_string(), block, ORTHORY, links)
    };
    kept_for(None);
    assert_eq!(told(&host), [of_the_block(&[ITS_LINK])]);
    kept_for(Some(ORTHORY));
    assert_eq!(told(&host), [of_the_block(&[])]);
}

#[test]
fn a_refusal_of_what_was_told_undoes_no_edit_and_any_other_does() {
    let host = host();
    let answered = |by: &str| {
        let env = beside_a_keeper(MockHost::env(PROGRAM).from_program(by, None));
        let id = ::program::MessageId {
            program: PROGRAM.into(),
            seq: 1,
        };
        Pages::reply(&host.exec(env), &id, &Outcome::Rejected(invalid("not now")))
    };
    assert_eq!(answered(KEEPS_OUTSIDE), Ok(()));
    assert!(answered("workspace-tree").is_err());
}
