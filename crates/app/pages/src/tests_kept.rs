//! Pages kept in a Personal Workspace over a MockHost: the owner alone reads and changes one, its
//! conversation is read by the owner alone, the workspace's Kept retells it, and a page is one
//! account's alone only when that account made it and alone has written it.
use std::collections::BTreeMap;

use ::program::implements::Called;
use ::program::{Env, Error, ExecCtx, MockHost, Program, Sibling};
use identity_contract::mock::{HostIdentity as _, Roster};
use store::PageRequest;
use store::things::Thing;

use crate::state::{WRITERS, WRITERS_PASS, WRITTEN_THROUGH, WritersPass};
use crate::*;

/// Who keeps the conversations, in `MockHost`'s roles.
const TALKS: &str = "ducktape-industries/conversations";
const WORKSPACE: &str = "workspace-tree";
pub(crate) const ORTHORY: u64 = 15;
pub(crate) const TECH: u64 = 21;
const KEPT_PAGE: &str = "@ducktape-industries/pages/7";

fn key(account: u64) -> Vec<u8> {
    vec![account as u8; 32]
}

pub(crate) fn with_workspace(env: Env) -> Env {
    let roles = (env.roles.iter())
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain([(hierarchy_trait::NAME.to_owned(), WORKSPACE.to_owned())])
        .collect();
    Env {
        height: 77,
        roles,
        ..env
    }
}

pub(crate) fn orthory_keeps_page_seven(request: &[u8]) -> Result<Vec<u8>, Error> {
    let keeper = |address: &str| (address == KEPT_PAGE).then_some(ORTHORY);
    Ok(hierarchy_trait::mock::kept(request, keeper))
}

fn host() -> MockHost {
    beside_a_workspace(orthory_keeps_page_seven)
}

pub(crate) fn beside_a_workspace(
    keeps: impl Fn(&[u8]) -> Result<Vec<u8>, Error> + 'static,
) -> MockHost {
    let host = MockHost::default();
    host.identity(Roster {
        keys: BTreeMap::from([(key(ORTHORY), ORTHORY), (key(TECH), TECH)]),
        profiles: BTreeMap::new(),
    });
    let workspace: Sibling = Box::new(move |_, request| keeps(request));
    host.borrow_mut()
        .siblings
        .insert(WORKSPACE.into(), workspace);
    host
}

pub(crate) fn send(host: &MockHost, account: u64, op: Op) -> Result<(), Error> {
    let env = with_workspace(MockHost::env(PROGRAM).signed(key(account), Some(account)));
    host.attempt(|| Pages::execute(&host.exec(env), op))
}

pub(crate) fn ask(host: &MockHost, account: u64, query: Query) -> Result<Reply, Error> {
    let env = with_workspace(MockHost::env(PROGRAM).signed(key(account), None));
    Pages::query(&host.query(env), query)
}

pub(crate) fn told(host: &MockHost, page: PageId) -> Result<(), Error> {
    let from_the_workspace = with_workspace(MockHost::env(PROGRAM).from_program(WORKSPACE, None));
    let kept = Op::Kept {
        rest: page.to_string(),
    };
    host.attempt(|| Pages::execute(&host.exec(from_the_workspace), kept))
}

pub(crate) fn make(page: PageId, place: Place) -> Op {
    Op::CreatePage {
        page,
        place,
        parent: None,
        title: format!("page {page}"),
    }
}

fn write(page: PageId) -> Op {
    Op::WriteMarkdown {
        page,
        parent: None,
        after: None,
        tag: 1,
        text: "a line".into(),
    }
}

fn placed(host: &MockHost, account: u64) -> Vec<PageId> {
    let list = PageRequest {
        after: None,
        limit: Some(20),
    };
    let query = Query::Placed {
        place: Place::Shared,
        list,
    };
    let Reply::Pages(listed) = ask(host, account, query).unwrap() else {
        panic!("placed answers pages");
    };
    let mut pages: Vec<PageId> = listed.items.iter().map(|row| row.page.id).collect();
    pages.sort_unstable();
    pages
}

fn alone(host: &MockHost, page: PageId, account: u64) -> bool {
    let query = Query::Alone {
        rest: page.to_string(),
        account,
    };
    let the_workspace = with_workspace(MockHost::env(PROGRAM).from_program(WORKSPACE, None));
    match Pages::query(&host.query(the_workspace), query).unwrap() {
        Reply::Alone(alone) => alone,
        other => panic!("{other:?}"),
    }
}

fn hook(host: &MockHost, query: Query) -> Reply {
    asked_by(host, TALKS, query)
}

fn asked_by(host: &MockHost, program: &str, query: Query) -> Reply {
    let env = MockHost::env(PROGRAM).from_program(program, None);
    Pages::query(&host.query(with_workspace(env)), query).unwrap()
}

#[test]
fn a_program_that_shows_what_is_done_there_is_told_who_reads_a_kept_page_and_never_its_title() {
    let host = host();
    send(&host, ORTHORY, make(7, Place::Shared)).unwrap();
    told(&host, 7).unwrap();
    let (kind, id) = ("page".to_owned(), "7".to_owned());
    let runs_agents = "ducktape-industries/harness";
    let who_reads_it = Query::Discussable {
        kind: kind.clone(),
        id: id.clone(),
    };
    let Reply::Discussable(Some(access)) = asked_by(&host, runs_agents, who_reads_it) else {
        panic!("told of no page, it would show everyone the work done there");
    };
    assert_eq!(
        access.readers,
        resource_trait::Readers::Peers(vec![ORTHORY])
    );
    let title = asked_by(&host, runs_agents, Query::Label { kind, id });
    assert!(matches!(title, Reply::Label(None)));
}

fn retold(host: &MockHost) -> Vec<messaging_trait::Op> {
    let told = host.take_emitted().into_iter();
    told.filter(|emitted| emitted.message.target == TALKS)
        .filter_map(|emitted| Called::opened::<messaging_trait::Op, _>(&emitted.message.payload))
        .collect()
}

fn read_again(page: PageId) -> messaging_trait::Op {
    messaging_trait::Op::Changed {
        resource: crate::discussed::resource(page),
        news: messaging_trait::News::Access,
    }
}

fn readers(host: &MockHost, page: PageId) -> resource_trait::Readers {
    let query = Query::Discussable {
        kind: "page".into(),
        id: page.to_string(),
    };
    match hook(host, query) {
        Reply::Discussable(Some(access)) => access.readers,
        other => panic!("{other:?}"),
    }
}

fn index_writers(host: &MockHost) -> bool {
    crate::kept::index_writers_page(&host.exec(MockHost::env(PROGRAM)), 1).unwrap()
}

fn index_every_writer(host: &MockHost) {
    while !index_writers(host) {}
}

fn retitle(page: PageId) -> Op {
    Op::Edit {
        page,
        tag: 1,
        edits: vec![BlockEdit::EditText {
            block: TITLE,
            rev: 0,
            edits: vec![Splice {
                at: 0,
                delete: 0,
                insert: "the ".into(),
            }],
        }],
    }
}

fn state(host: &MockHost) -> ExecCtx {
    host.exec(MockHost::env(PROGRAM).signed(key(TECH), Some(TECH)))
}

fn under_a_build_that_kept_no_writers(host: &MockHost, account: u64, page: PageId, op: Op) {
    let ctx = state(host);
    let writers_before = WRITERS.scan(&ctx, WRITERS.prefix_of(&page)).unwrap();
    let written_through_before = WRITTEN_THROUGH.get(&ctx, &page).unwrap();
    send(host, account, op).unwrap();
    let ctx = state(host);
    for writer in WRITERS.scan(&ctx, WRITERS.prefix_of(&page)).unwrap() {
        let kept_before = writers_before.contains(&writer);
        if !kept_before {
            WRITERS.remove(&ctx, &writer);
        }
    }
    match written_through_before {
        Some(seq) => WRITTEN_THROUGH.put(&ctx, &page, &seq),
        None => WRITTEN_THROUGH.remove(&ctx, &page),
    }
}

fn walking(host: &MockHost) -> Option<WritersPass> {
    WRITERS_PASS.get(&state(host)).unwrap()
}

#[test]
fn a_kept_page_is_read_and_changed_by_its_owner_alone() {
    let host = host();
    send(&host, ORTHORY, make(7, Place::Shared)).unwrap();
    send(&host, ORTHORY, make(8, Place::Shared)).unwrap();
    told(&host, 7).unwrap();

    assert!(ask(&host, ORTHORY, Query::Page { page: 7 }).is_ok());
    assert!(ask(&host, TECH, Query::Page { page: 7 }).is_err());
    assert!(ask(&host, TECH, Query::Page { page: 8 }).is_ok());
    assert_eq!(placed(&host, ORTHORY), [7, 8]);
    assert_eq!(placed(&host, TECH), [8]);

    assert!(send(&host, TECH, write(7)).is_err());
    assert!(send(&host, ORTHORY, write(7)).is_ok());
    assert!(send(&host, TECH, write(8)).is_ok());

    assert_eq!(
        readers(&host, 7),
        resource_trait::Readers::Peers(vec![ORTHORY])
    );
    assert_eq!(readers(&host, 8), resource_trait::Readers::Anyone);
}

#[test]
fn the_workspace_alone_tells_pages_a_page_went_in_or_came_out() {
    let host = host();
    send(&host, ORTHORY, make(7, Place::Shared)).unwrap();
    assert!(send(&host, TECH, Op::Kept { rest: "7".into() }).is_err());
    host.take_emitted();

    told(&host, 7).unwrap();
    assert_eq!(retold(&host), [read_again(7)]);
}

#[test]
fn a_page_is_ones_alone_when_it_made_it_and_alone_wrote_it() {
    let host = host();
    send(&host, ORTHORY, make(8, Place::Shared)).unwrap();
    send(&host, ORTHORY, write(8)).unwrap();
    send(&host, ORTHORY, make(9, Place::Home(ORTHORY))).unwrap();
    send(&host, TECH, make(10, Place::Shared)).unwrap();

    assert!(alone(&host, 9, ORTHORY), "a Home page of its own");
    assert!(
        alone(&host, 8, ORTHORY),
        "a page made and written under this build has its writers whole from the start"
    );
    assert!(!alone(&host, 8, TECH));
    assert!(!alone(&host, 10, ORTHORY));

    send(&host, TECH, write(8)).unwrap();
    assert!(!alone(&host, 8, ORTHORY));
}

#[test]
fn the_writers_walk_is_pages_own_so_no_call_ends_it_early() {
    let host = host();
    for page in [8, 9] {
        send(&host, ORTHORY, make(page, Place::Shared)).unwrap();
        under_a_build_that_kept_no_writers(&host, ORTHORY, page, write(page));
    }
    assert!(!index_writers(&host), "one row of several is not the end");
    assert!(
        !alone(&host, 9, ORTHORY),
        "nothing answers alone before the walk has read its writers"
    );
    index_every_writer(&host);
    assert!(alone(&host, 8, ORTHORY));
    assert!(alone(&host, 9, ORTHORY));
}

#[test]
fn a_pass_over_pages_whole_already_answers_true_and_a_call_after_starts_another() {
    let host = host();
    send(&host, ORTHORY, make(8, Place::Shared)).unwrap();
    under_a_build_that_kept_no_writers(&host, ORTHORY, 8, write(8));
    let mut calls = 0;
    while !index_writers(&host) {
        calls += 1;
    }
    assert!(calls > 0, "the pass that writes is followed by one more");
    assert!(walking(&host).is_none(), "a pass that ended keeps no place");
    assert!(
        index_writers(&host),
        "a new pass over a page whole already answers true at once"
    );
    assert!(alone(&host, 8, ORTHORY));
}

#[test]
fn an_edit_a_build_keeping_no_writers_made_after_the_walk_ended_is_never_read_as_one_writers() {
    let host = host();
    send(&host, ORTHORY, make(8, Place::Shared)).unwrap();
    send(&host, ORTHORY, write(8)).unwrap();
    index_every_writer(&host);
    assert!(alone(&host, 8, ORTHORY));

    under_a_build_that_kept_no_writers(&host, TECH, 8, write(8));
    assert!(
        !alone(&host, 8, ORTHORY),
        "an edit whose writer pages has not read"
    );
    send(&host, ORTHORY, write(8)).unwrap();
    assert!(
        !alone(&host, 8, ORTHORY),
        "an edit under this build after it leaves the page short still"
    );
    index_every_writer(&host);
    assert!(
        !alone(&host, 8, ORTHORY),
        "the walk reads the writer it missed"
    );
    assert!(!alone(&host, 8, TECH));
}

#[test]
fn a_page_its_maker_alone_wrote_under_a_build_keeping_no_writers_is_its_alone_once_walked() {
    let host = host();
    send(&host, ORTHORY, make(8, Place::Shared)).unwrap();
    under_a_build_that_kept_no_writers(&host, ORTHORY, 8, write(8));
    assert!(!alone(&host, 8, ORTHORY));
    index_every_writer(&host);
    assert!(alone(&host, 8, ORTHORY));
}

#[test]
fn an_edit_a_build_keeping_no_writers_made_behind_a_running_walk_is_read_before_it_ends() {
    let host = host();
    for page in [8, 9] {
        send(&host, ORTHORY, make(page, Place::Shared)).unwrap();
        under_a_build_that_kept_no_writers(&host, ORTHORY, page, write(page));
    }
    while walking(&host).map(|pass| pass.page) != Some(9) {
        assert!(!index_writers(&host));
    }
    under_a_build_that_kept_no_writers(&host, TECH, 8, write(8));
    index_every_writer(&host);
    assert!(
        !alone(&host, 8, ORTHORY),
        "a page the walk had passed when the edit landed"
    );
    assert!(alone(&host, 9, ORTHORY));
}

#[test]
fn an_edit_a_build_keeping_no_writers_made_behind_the_walks_place_in_a_page_is_read() {
    let host = host();
    send(&host, ORTHORY, make(8, Place::Shared)).unwrap();
    under_a_build_that_kept_no_writers(&host, ORTHORY, 8, write(8));
    under_a_build_that_kept_no_writers(&host, ORTHORY, 8, write(8));
    assert!(!index_writers(&host));
    let pass = walking(&host).unwrap();
    assert_eq!(pass.page, 8, "the walk stands inside page 8");
    assert!(pass.after.is_some(), "past its first author");
    under_a_build_that_kept_no_writers(&host, TECH, 8, retitle(8));
    index_every_writer(&host);
    assert!(
        !alone(&host, 8, ORTHORY),
        "the newer run sorts before where the walk stood"
    );
}

#[test]
fn a_writer_whose_blocks_were_removed_since_is_still_read_by_the_walk() {
    let host = host();
    send(&host, ORTHORY, make(8, Place::Shared)).unwrap();
    under_a_build_that_kept_no_writers(&host, TECH, 8, write(8));
    let removed = Op::Edit {
        page: 8,
        tag: 1,
        edits: vec![BlockEdit::Remove { block: 1 }],
    };
    send(&host, ORTHORY, removed).unwrap();
    index_every_writer(&host);
    assert!(
        !alone(&host, 8, ORTHORY),
        "a run keeps its author when the blocks it wrote go"
    );
}

fn label(host: &MockHost, account: u64, page: PageId) -> Option<resource_trait::Label> {
    let query = Query::Label {
        kind: "page".into(),
        id: page.to_string(),
    };
    match ask(host, account, query).unwrap() {
        Reply::Label(label) => label,
        other => panic!("{other:?}"),
    }
}

fn may_post(host: &MockHost, page: PageId, account: u64) -> bool {
    let query = Query::MayPost {
        kind: "page".into(),
        id: page.to_string(),
        sender: ::program::Principal::Account(account),
    };
    match hook(host, query) {
        Reply::MayPost(may) => may,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_kept_pages_walk_has_conversations_read_each_kept_page_again_and_no_other() {
    let host = host();
    for page in [6, 7, 8] {
        send(&host, ORTHORY, make(page, Place::Shared)).unwrap();
    }
    told(&host, 7).unwrap();
    host.take_emitted();
    let mut after = None;
    loop {
        let list = PageRequest {
            after,
            limit: Some(2),
        };
        let run = &host.exec(MockHost::env(PROGRAM));
        after = crate::kept::retell_kept_page(run, list).unwrap();
        if after.is_none() {
            break;
        }
    }
    assert_eq!(retold(&host), [read_again(7)]);
}

#[test]
fn a_kept_pages_conversation_and_title_are_its_owners_alone() {
    let host = host();
    send(&host, ORTHORY, make(7, Place::Shared)).unwrap();
    send(&host, ORTHORY, make(8, Place::Shared)).unwrap();
    told(&host, 7).unwrap();
    let query = Query::Discussable {
        kind: "page".into(),
        id: "7".into(),
    };
    let Reply::Discussable(Some(access)) = hook(&host, query) else {
        panic!("a page is discussable");
    };
    assert_eq!(access.posting, resource_trait::Posting::Asked);
    assert!(may_post(&host, 7, ORTHORY));
    assert!(!may_post(&host, 7, TECH), "no one else posts in it");
    assert!(may_post(&host, 8, TECH));

    assert!(label(&host, TECH, 7).is_none());
    assert!(label(&host, ORTHORY, 7).is_some());
    assert!(label(&host, TECH, 8).is_some());
}

#[test]
fn conversations_is_told_a_kept_pages_names_to_show_its_owner_and_a_stranger_is_not() {
    let host = host();
    send(&host, ORTHORY, make(7, Place::Shared)).unwrap();
    send(&host, ORTHORY, write(7)).unwrap();
    told(&host, 7).unwrap();
    let list = PageRequest::every();
    let Reply::Blocks(blocks) = ask(&host, ORTHORY, Query::Blocks { page: 7, list }).unwrap()
    else {
        panic!("a page has blocks");
    };
    let written = blocks.items[0].id.to_string();
    let (kind, id) = ("page".to_owned(), "7".to_owned());
    let title = Query::Label {
        kind: kind.clone(),
        id: id.clone(),
    };
    let block = Query::PartLabel {
        kind,
        id,
        anchor: vec![resource_trait::Part::new("block", &written)],
    };
    for asked in [title, block] {
        let named = |reply| match reply {
            Reply::Label(label) => label.is_some(),
            other => panic!("{other:?}"),
        };
        assert!(named(hook(&host, asked.clone())), "{asked:?}");
        assert!(named(ask(&host, ORTHORY, asked.clone()).unwrap()));
        assert!(!named(ask(&host, TECH, asked).unwrap()));
    }
}

#[test]
fn a_kept_pages_title_is_told_conversations_only_for_what_it_knows_the_readers_of() {
    let host = host();
    for page in [7, 8] {
        send(&host, ORTHORY, make(page, Place::Shared)).unwrap();
        send(&host, ORTHORY, write(page)).unwrap();
    }
    told(&host, 7).unwrap();
    let named = |reply| match reply {
        Reply::Label(label) => label.is_some(),
        other => panic!("{other:?}"),
    };
    let objects = |page: PageId| {
        [
            (crate::discussed::PAGE, page.to_string()),
            (crate::discussed::BLOCK, format!("{page}.1")),
            (crate::notes::VERSION, format!("{page}.v1")),
        ]
        .map(|(kind, id)| (kind.to_owned(), id))
    };
    for (kind, id) in objects(7) {
        let title = Query::Label {
            kind: kind.clone(),
            id: id.clone(),
        };
        let discussable = Query::Discussable { kind, id };
        let is_told = named(hook(&host, title.clone()));
        let has_readers = matches!(
            hook(&host, discussable),
            Reply::Discussable(Some(access)) if access.readers == resource_trait::Readers::Peers(vec![ORTHORY])
        );
        assert_eq!(is_told, has_readers, "{title:?}");
        assert!(named(ask(&host, ORTHORY, title.clone()).unwrap()));
        assert!(!named(ask(&host, TECH, title).unwrap()));
    }
    for (kind, id) in objects(8) {
        let title = Query::Label { kind, id };
        assert!(named(hook(&host, title.clone())), "{title:?}");
    }
}

fn as_an_older_build_left_it(host: &MockHost) {
    let state = state(host);
    crate::state::KEEPERS.learned.remove(&state);
    for page in 1..=25 {
        crate::state::KEEPERS.kept.remove(&state, &page);
    }
}

#[test]
fn a_network_upgraded_to_kept_rows_learns_them_a_page_of_pages_an_op_and_shows_none_unasked() {
    let host = host();
    for page in 1..=25 {
        send(&host, ORTHORY, make(page, Place::Shared)).unwrap();
    }
    as_an_older_build_left_it(&host);
    let reads = |role: Option<&str>, account: u64, page: PageId| {
        with_the_role(&host, role, account, Query::Page { page }).is_some()
    };
    assert!(!reads(Some(WORKSPACE), TECH, 7), "asked while not learned");
    assert!(reads(Some(WORKSPACE), TECH, 25));

    send(&host, ORTHORY, write(8)).unwrap();
    assert!(!reads(None, TECH, 7), "learned before the role emptied");
    assert!(reads(None, ORTHORY, 7));
    assert!(reads(None, TECH, 8));
    assert!(!reads(None, TECH, 25), "whom it is kept for is not known");

    send(&host, ORTHORY, write(9)).unwrap();
    assert!(reads(None, TECH, 25));
    assert!(!reads(None, TECH, 7));
}

#[test]
fn a_network_that_never_filled_the_hierarchy_role_reads_every_page() {
    let host = MockHost::default();
    host.identity(Roster {
        keys: BTreeMap::from([(key(ORTHORY), ORTHORY), (key(TECH), TECH)]),
        profiles: BTreeMap::new(),
    });
    let made = MockHost::env(PROGRAM).signed(key(ORTHORY), Some(ORTHORY));
    let make = make(7, Place::Shared);
    host.attempt(|| Pages::execute(&host.exec(made), make))
        .unwrap();
    assert!(with_the_role(&host, None, TECH, Query::Page { page: 7 }).is_some());
}

fn with_the_role(host: &MockHost, role: Option<&str>, account: u64, query: Query) -> Option<Reply> {
    let env = MockHost::env(PROGRAM).signed(key(account), None);
    let roles = (env.roles.iter())
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .chain(role.map(|program| (hierarchy_trait::NAME.to_owned(), program.to_owned())))
        .collect();
    Pages::query(&host.query(Env { roles, ..env }), query).ok()
}

#[test]
fn a_page_told_kept_stays_its_owners_once_the_hierarchy_role_is_empty_or_another_program_fills_it()
{
    let host = host();
    let another: Sibling =
        Box::new(|_, request| Ok(hierarchy_trait::mock::kept(request, |_| None)));
    host.borrow_mut().siblings.insert("another".into(), another);
    send(&host, ORTHORY, make(7, Place::Shared)).unwrap();
    send(&host, ORTHORY, write(7)).unwrap();
    told(&host, 7).unwrap();
    let list = || PageRequest {
        after: None,
        limit: Some(20),
    };
    let named = || {
        let (kind, id) = ("page".to_owned(), "7".to_owned());
        [
            Query::Page { page: 7 },
            Query::Blocks {
                page: 7,
                list: list(),
            },
            Query::Runs {
                page: 7,
                list: list(),
            },
            Query::Authors {
                page: 7,
                list: list(),
            },
            Query::Placed {
                place: Place::Shared,
                list: list(),
            },
            Query::PagesOf {
                place: Place::Shared,
                pages: vec![7],
                list: list(),
            },
            Query::Label {
                kind: kind.clone(),
                id: id.clone(),
            },
            Query::Discussable {
                kind: kind.clone(),
                id: id.clone(),
            },
            Query::Hearing {
                kind: kind.clone(),
                id: id.clone(),
            },
            Query::PlaceOf { kind, id },
        ]
    };
    let shows = |reply: Option<Reply>| match reply {
        None => false,
        Some(Reply::Pages(pages)) => !pages.items.is_empty(),
        Some(Reply::Label(label)) => label.is_some(),
        Some(Reply::Discussable(access)) => access.is_some(),
        Some(Reply::Hearing(hearing)) => hearing.is_some(),
        Some(Reply::Place(place)) => place.is_some(),
        Some(_) => true,
    };
    for role in [Some(WORKSPACE), None, Some("another")] {
        for query in named() {
            let to_a_stranger = with_the_role(&host, role, TECH, query.clone());
            assert!(!shows(to_a_stranger), "{role:?} {query:?}");
            let to_its_owner = with_the_role(&host, role, ORTHORY, query.clone());
            assert!(shows(to_its_owner), "{role:?} {query:?}");
        }
    }
}

#[test]
fn an_upgrade_walks_every_move_over_what_an_earlier_build_kept() {
    let host = host();
    send(&host, ORTHORY, make(7, Place::Shared)).unwrap();
    send(&host, ORTHORY, write(7)).unwrap();
    let run = || host.exec(with_workspace(MockHost::env(PROGRAM)));
    moves::walked(run, crate::upgrade::MOVES);
    assert!(index_writers(&host));
}

fn reader(account: u64) -> Env {
    with_workspace(MockHost::env(PROGRAM).signed(key(account), None))
}

fn line(page: PageId) -> Thing {
    Thing::named(vec![page.to_string()], format!("page {page}"))
}

#[test]
fn a_link_into_a_page_leads_to_its_line_and_one_removed_or_kept_by_another_leaves_every_list() {
    let host = host();
    send(&host, ORTHORY, make(7, Place::Shared)).unwrap();
    told(&host, 7).unwrap();
    send(&host, TECH, make(8, Place::Home(TECH))).unwrap();
    send(&host, TECH, make(9, Place::Shared)).unwrap();
    send(&host, TECH, Op::RemovePage { page: 9 }).unwrap();
    let unnamed = Op::CreatePage {
        page: 10,
        place: Place::Shared,
        parent: None,
        title: " ".into(),
    };
    send(&host, TECH, unnamed).unwrap();
    let said = |account, paths: &[&[&str]]| {
        conformance::things::of::<Pages>(&host, reader(account), paths)
    };
    let gone = |page: PageId| Some(Thing::named(vec![page.to_string()], "").leaves_lists());
    let untitled = Some(Thing::named(vec!["10".into()], ""));
    let nowhere = Some(Thing::default());
    let paths: [&[&str]; 6] = [&["7", "3"], &["8"], &["9"], &["10"], &["12"], &["new"]];
    let to_its_keeper = [
        Some(line(7).found()),
        Some(line(8)),
        gone(9),
        untitled.clone(),
        None,
        nowhere.clone(),
    ];
    assert_eq!(said(ORTHORY, &paths), to_its_keeper);
    let to_another = [
        gone(7),
        Some(line(8).found()),
        gone(9),
        untitled,
        None,
        nowhere,
    ];
    assert_eq!(said(TECH, &paths), to_another);
}

#[test]
fn the_shared_pages_are_listed_and_then_the_readers_own_as_titles_orders_each() {
    let host = host();
    let founding = with_workspace(MockHost::env(PROGRAM).signed(key(TECH), Some(TECH)));
    moves::founded(&host.exec(founding), crate::upgrade::MOVES);
    send(&host, ORTHORY, make(7, Place::Shared)).unwrap();
    told(&host, 7).unwrap();
    for (who, page, place) in [
        (TECH, 3, Place::Shared),
        (TECH, 5, Place::Home(TECH)),
        (ORTHORY, 6, Place::Home(ORTHORY)),
    ] {
        send(&host, who, make(page, place)).unwrap();
    }
    for limit in [1, 20] {
        let listed = |account| conformance::things::listed::<Pages>(&host, reader(account), limit);
        let of = |pages: &[PageId]| -> Vec<Thing> {
            pages.iter().map(|page| line(*page).found()).collect()
        };
        assert_eq!(listed(ORTHORY), of(&[3, 7, 6]), "{limit} at a time");
        assert_eq!(listed(TECH), of(&[3, 5]), "{limit} at a time");
    }
}
