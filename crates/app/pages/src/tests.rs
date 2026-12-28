//! pages natively over `program::MockHost`: two people typing in one block both land, positions
//! keep their order, and the log and feed keep only what an anchor window can still name.
use ::program::{Env, Error, MockHost, Program, QueryCtx, code};
use identity_contract::mock::{HostIdentity as _, Roster};
use identity_contract::{Kind as Whose, Profile};

use crate::state::PLACED_NEWEST_FIRST;
use crate::text::{apply, transform};
use crate::*;

const ADA: u64 = 1;
const BO: u64 = 2;
const HARNESS: u64 = 14;
const PAGE: PageId = 7;

fn env(account: u64, height: u64) -> Env {
    Env {
        height,
        ..MockHost::env(PROGRAM).signed([account as u8; 32], Some(account))
    }
}

pub(crate) fn among_accounts() -> MockHost {
    let host = MockHost::default();
    let accounts = [
        (ADA, "Ada", Whose::User),
        (BO, "Bo", Whose::User),
        (HARNESS, "harness", Whose::System("harness".into())),
    ];
    let profiles = accounts.map(|(number, name, kind)| Profile {
        number,
        name: name.into(),
        kind,
    });
    host.identity(Roster::from(profiles.to_vec()));
    host
}

fn run(host: &MockHost, account: u64, height: u64, op: Op) -> Result<Vec<u64>, Error> {
    Pages::execute(&host.exec(env(account, height)), op)?;
    Ok(abi::decode(&host.take_output()).unwrap_or_default())
}

fn ask(host: &MockHost, query: Query) -> Reply {
    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    Pages::query(&ctx, query).unwrap()
}

fn splice(at: u32, delete: u32, insert: &str) -> Splice {
    Splice {
        at,
        delete,
        insert: insert.into(),
    }
}

fn paragraph(block: BlockId, after: Option<BlockId>, text: &str) -> BlockEdit {
    BlockEdit::Insert {
        block,
        parent: None,
        after,
        kind: Kind::Paragraph,
        text: text.into(),
        marks: Vec::new(),
    }
}

fn typed(block: BlockId, rev: u64, edits: Vec<Splice>) -> BlockEdit {
    BlockEdit::EditText { block, rev, edits }
}

fn edit(edits: Vec<BlockEdit>) -> Op {
    Op::Edit {
        page: PAGE,
        tag: 0,
        edits,
    }
}

fn shared_page(host: &MockHost) {
    let made = Op::CreatePage {
        page: PAGE,
        place: Place::Shared,
        parent: None,
        title: "Notes".into(),
    };
    run(host, ADA, 1, made).unwrap();
}

fn blocks(host: &MockHost) -> Vec<PageBlock> {
    let Reply::Blocks(page) = ask(
        host,
        Query::Blocks {
            page: PAGE,
            list: PageRequest::every(),
        },
    ) else {
        panic!()
    };
    page.items
}

fn block(host: &MockHost, id: BlockId) -> PageBlock {
    blocks(host)
        .into_iter()
        .find(|block| block.id == id)
        .unwrap()
}

fn top_level(host: &MockHost) -> Vec<BlockId> {
    let mut rows: Vec<PageBlock> = blocks(host)
        .into_iter()
        .filter(|block| (block.parent.is_none()) & (block.id != TITLE))
        .collect();
    rows.sort_by(|a, b| a.pos.cmp(&b.pos));
    rows.into_iter().map(|block| block.id).collect()
}

#[test]
fn either_side_carried_over_the_other_ends_on_one_text() {
    let base = "the quick fox";
    let cases: Vec<(Vec<Splice>, Vec<Splice>)> = vec![
        (vec![splice(4, 0, "very ")], vec![splice(4, 0, "so ")]),
        (vec![splice(4, 6, "")], vec![splice(9, 0, "brown ")]),
        (vec![splice(9, 0, "brown ")], vec![splice(4, 6, "")]),
        (vec![splice(0, 9, "a")], vec![splice(4, 6, "slow ")]),
        (vec![splice(2, 5, "")], vec![splice(4, 6, "")]),
        (
            vec![splice(13, 0, "!"), splice(0, 3, "A")],
            vec![splice(10, 3, "dog"), splice(0, 0, ">")],
        ),
        (
            vec![splice(3, 1, "_"), splice(8, 2, "")],
            vec![splice(0, 13, "")],
        ),
    ];
    for (stale, landed) in cases {
        let (stale_after, landed_after) = transform(&stale, &landed);
        let mut theirs_first = base.to_owned();
        apply(&mut theirs_first, &landed).unwrap();
        apply(&mut theirs_first, &stale_after).unwrap();
        let mut ours_first = base.to_owned();
        apply(&mut ours_first, &stale).unwrap();
        apply(&mut ours_first, &landed_after).unwrap();
        assert_eq!(theirs_first, ours_first, "{stale:?} over {landed:?}");
    }
}

#[test]
fn text_typed_at_one_place_keeps_what_landed_first_ahead() {
    let (stale, _) = transform(&[splice(4, 0, "very ")], &[splice(4, 0, "so ")]);
    let mut text = "the fox".to_owned();
    apply(&mut text, &[splice(4, 0, "so ")]).unwrap();
    apply(&mut text, &stale).unwrap();
    assert_eq!(text, "the so very fox");
}

#[test]
fn a_stale_delete_keeps_what_was_typed_inside_it_since() {
    let (stale, _) = transform(&[splice(4, 6, "")], &[splice(7, 0, "XY")]);
    let mut text = "the quick fox".to_owned();
    apply(&mut text, &[splice(7, 0, "XY")]).unwrap();
    apply(&mut text, &stale).unwrap();
    assert_eq!(text, "the XYfox");
}

#[test]
fn an_embed_holds_a_duck_link_and_nothing_else() {
    let host = MockHost::default();
    shared_page(&host);
    let frame = "duck://dognet-b5b6ea90/files/shared/design/x.grida/frame-1";
    let embed = |link: &str| Kind::Embed {
        link: link.into(),
        show: Show::Picture,
    };
    let inserted = BlockEdit::Insert {
        block: 1,
        parent: None,
        after: None,
        kind: embed(frame),
        text: String::new(),
        marks: Vec::new(),
    };
    run(&host, ADA, 2, edit(vec![inserted])).unwrap();
    assert_eq!(block(&host, 1).kind, embed(frame));
    run(&host, ADA, 3, edit(vec![paragraph(2, Some(1), "")])).unwrap();
    for link in ["https://example.com/x", "duck://", "/shared/design/x.grida"] {
        let turned = BlockEdit::SetKind {
            block: 2,
            kind: embed(link),
        };
        let refusal = host.refused(|| run(&host, ADA, 4, edit(vec![turned])));
        assert_eq!(refusal.code, code::INVALID_INPUT, "{link}");
    }
    let task = "duck://dognet-b5b6ea90/@ducktape-industries/task/1175";
    let turned = BlockEdit::SetKind {
        block: 2,
        kind: embed(task),
    };
    run(&host, ADA, 4, edit(vec![turned])).unwrap();
    assert_eq!(block(&host, 2).kind, embed(task));
    let carded = Kind::Embed {
        link: task.into(),
        show: Show::Card,
    };
    let shown = BlockEdit::SetKind {
        block: 2,
        kind: carded.clone(),
    };
    run(&host, ADA, 5, edit(vec![shown])).unwrap();
    assert_eq!(block(&host, 2).kind, carded);
}

#[test]
fn an_offset_inside_a_character_is_refused() {
    let host = MockHost::default();
    shared_page(&host);
    run(&host, ADA, 2, edit(vec![paragraph(1, None, "한글")])).unwrap();
    let inside = edit(vec![typed(1, 0, vec![splice(1, 0, "x")])]);
    let refusal = host.refused(|| run(&host, ADA, 3, inside));
    assert_eq!(refusal.code, code::INVALID_INPUT);
    run(
        &host,
        ADA,
        3,
        edit(vec![typed(1, 0, vec![splice(3, 0, "x")])]),
    )
    .unwrap();
    assert_eq!(block(&host, 1).text, "한x글");
}

#[test]
fn two_people_typing_in_one_block_from_one_revision_both_land() {
    let host = MockHost::default();
    shared_page(&host);
    run(&host, ADA, 2, edit(vec![paragraph(1, None, "the fox")])).unwrap();
    let ada = run(
        &host,
        ADA,
        3,
        edit(vec![typed(1, 0, vec![splice(4, 0, "quick ")])]),
    );
    let bo = run(
        &host,
        BO,
        3,
        edit(vec![typed(1, 0, vec![splice(7, 0, " jumps")])]),
    );
    assert_eq!(ada.unwrap(), vec![1]);
    assert_eq!(bo.unwrap(), vec![2]);
    let row = block(&host, 1);
    assert_eq!(row.text, "the quick fox jumps");
    assert_eq!(row.rev, 2);
}

#[test]
fn the_feed_tells_each_edit_as_it_was_applied_with_its_tag() {
    let host = MockHost::default();
    shared_page(&host);
    run(&host, ADA, 2, edit(vec![paragraph(1, None, "ab")])).unwrap();
    let tagged = Op::Edit {
        page: PAGE,
        tag: 99,
        edits: vec![typed(1, 0, vec![splice(1, 0, "x")])],
    };
    run(
        &host,
        BO,
        3,
        edit(vec![typed(1, 0, vec![splice(0, 0, "y")])]),
    )
    .unwrap();
    run(&host, ADA, 3, tagged).unwrap();
    let Reply::Since(Since::Events { events, more }) = ask(
        &host,
        Query::Since {
            page: PAGE,
            after: 1,
            limit: None,
        },
    ) else {
        panic!()
    };
    assert!(!more);
    assert_eq!(events.len(), 2);
    assert_eq!((events[1].by, events[1].tag), (ADA, 99));
    let landed = Change::Text {
        block: 1,
        rev: 2,
        edits: vec![splice(2, 0, "x")],
    };
    assert_eq!(events[1].changes, vec![landed]);
}

#[test]
fn blocks_stand_where_they_were_placed_however_often_one_place_is_used() {
    let host = MockHost::default();
    shared_page(&host);
    run(&host, ADA, 2, edit(vec![paragraph(1, None, "a")])).unwrap();
    run(&host, ADA, 2, edit(vec![paragraph(2, Some(1), "b")])).unwrap();
    run(&host, BO, 2, edit(vec![paragraph(3, Some(1), "c")])).unwrap();
    run(&host, BO, 2, edit(vec![paragraph(4, None, "d")])).unwrap();
    assert_eq!(top_level(&host), vec![4, 1, 3, 2]);
    let moved = BlockEdit::Move {
        block: 4,
        parent: None,
        after: Some(2),
    };
    run(&host, ADA, 3, edit(vec![moved])).unwrap();
    assert_eq!(top_level(&host), vec![1, 3, 2, 4]);
}

#[test]
fn a_block_goes_with_its_children_and_never_under_itself() {
    let host = MockHost::default();
    shared_page(&host);
    let toggle = BlockEdit::Insert {
        block: 1,
        parent: None,
        after: None,
        kind: Kind::Toggle { open: true },
        text: "more".into(),
        marks: Vec::new(),
    };
    let inside = BlockEdit::Insert {
        block: 2,
        parent: Some(1),
        after: None,
        kind: Kind::Paragraph,
        text: "hidden".into(),
        marks: Vec::new(),
    };
    run(&host, ADA, 2, edit(vec![toggle, inside])).unwrap();
    let under_itself = BlockEdit::Move {
        block: 1,
        parent: Some(2),
        after: None,
    };
    let refusal = host.refused(|| run(&host, ADA, 3, edit(vec![under_itself])));
    assert_eq!(refusal.code, code::INVALID_INPUT);
    run(&host, ADA, 3, edit(vec![BlockEdit::Remove { block: 1 }])).unwrap();
    let left: Vec<BlockId> = blocks(&host).into_iter().map(|block| block.id).collect();
    assert_eq!(left, vec![TITLE]);
}

#[test]
fn an_edit_older_than_the_anchor_window_is_refused_stale_and_a_fresh_one_lands() {
    let host = MockHost::default();
    shared_page(&host);
    run(&host, ADA, 2, edit(vec![paragraph(1, None, "ab")])).unwrap();
    run(
        &host,
        BO,
        3,
        edit(vec![typed(1, 0, vec![splice(2, 0, "c")])]),
    )
    .unwrap();
    let later = 3 + KEPT_FOR_THE_FRAME_ANCHOR_WINDOW + 1;
    run(
        &host,
        BO,
        later,
        edit(vec![typed(1, 1, vec![splice(3, 0, "d")])]),
    )
    .unwrap();
    let old = edit(vec![typed(1, 0, vec![splice(0, 0, "x")])]);
    let refusal = host.refused(|| run(&host, ADA, later, old));
    assert_eq!(refusal.code, code::STALE);
    run(
        &host,
        ADA,
        later,
        edit(vec![typed(1, 2, vec![splice(0, 0, "x")])]),
    )
    .unwrap();
    assert_eq!(block(&host, 1).text, "xabcd");
}

#[test]
fn an_edit_past_the_end_is_refused_whatever_its_bytes_add_up_to() {
    let host = MockHost::default();
    shared_page(&host);
    run(&host, ADA, 2, edit(vec![paragraph(1, None, "ab")])).unwrap();
    let landed = edit(vec![typed(1, 0, vec![splice(0, 0, "c")])]);
    run(&host, BO, 3, landed).unwrap();
    for (at, delete) in [(3, 1), (3, u32::MAX), (u32::MAX, 0), (u32::MAX, u32::MAX)] {
        for rev in [0, 1] {
            let past = edit(vec![typed(1, rev, vec![splice(at, delete, "x")])]);
            let refusal = host.refused(|| run(&host, ADA, 4, past));
            assert_eq!(refusal.code, code::INVALID_INPUT, "{at}+{delete} at {rev}");
        }
    }
    assert_eq!(block(&host, 1).text, "cab");
}

#[test]
fn a_follower_behind_the_feed_is_told_to_read_the_page_again() {
    let host = MockHost::default();
    shared_page(&host);
    run(&host, ADA, 2, edit(vec![paragraph(1, None, "a")])).unwrap();
    run(&host, ADA, 3, edit(vec![paragraph(2, Some(1), "b")])).unwrap();
    let later = 3 + KEPT_FOR_THE_FRAME_ANCHOR_WINDOW + 1;
    run(&host, ADA, later, edit(vec![paragraph(3, Some(2), "c")])).unwrap();
    let asked = Query::Since {
        page: PAGE,
        after: 0,
        limit: None,
    };
    assert_eq!(ask(&host, asked), Reply::Since(Since::Behind { seq: 3 }));
}

#[test]
fn a_style_over_words_moves_with_text_typed_before_it_since() {
    let host = MockHost::default();
    shared_page(&host);
    run(&host, ADA, 2, edit(vec![paragraph(1, None, "the fox")])).unwrap();
    run(
        &host,
        BO,
        3,
        edit(vec![typed(1, 0, vec![splice(0, 0, "see ")])]),
    )
    .unwrap();
    let bold = BlockEdit::Mark {
        block: 1,
        rev: 0,
        start: 4,
        end: 7,
        style: Style::Strong,
        on: true,
    };
    run(&host, ADA, 3, edit(vec![bold])).unwrap();
    let row = block(&host, 1);
    let marked = Marked {
        start: 8,
        end: 11,
        style: Style::Strong,
    };
    assert_eq!(row.marks, vec![marked]);
    run(
        &host,
        BO,
        4,
        edit(vec![typed(1, 2, vec![splice(11, 0, "es")])]),
    )
    .unwrap();
    assert_eq!(block(&host, 1).marks[0].end, 13);
}

#[test]
fn a_number_in_use_is_refused_naming_a_free_one() {
    let host = MockHost::default();
    shared_page(&host);
    let another = |page| Op::CreatePage {
        page,
        place: Place::Shared,
        parent: None,
        title: "More notes".into(),
    };
    run(&host, BO, 2, another(PAGE + 5)).unwrap();
    let taken = run(&host, BO, 2, another(PAGE)).unwrap_err();
    assert_eq!(taken.code, code::ALREADY_EXISTS);
    assert!(
        taken
            .message
            .contains("13 and every number above it is free"),
        "{taken:?}"
    );
    run(&host, BO, 2, another(13)).unwrap();
    run(&host, BO, 3, edit(vec![paragraph(4, None, "one")])).unwrap();
    let taken = run(&host, BO, 3, edit(vec![paragraph(4, None, "two")])).unwrap_err();
    assert_eq!(taken.code, code::ALREADY_EXISTS);
    assert!(taken.message.contains("block 4: 5 is free"), "{taken:?}");
}

#[test]
fn a_home_page_is_edited_only_by_its_account() {
    let host = among_accounts();
    let made = Op::CreatePage {
        page: PAGE,
        place: Place::Home(ADA),
        parent: None,
        title: "Mine".into(),
    };
    let by_another = host.refused(|| run(&host, BO, 1, made.clone()));
    assert_eq!(by_another.code, code::UNAUTHORIZED);
    assert!(
        by_another.message.contains("Ask Ada (account 1) "),
        "{by_another:?}"
    );
    run(&host, ADA, 1, made).unwrap();
    let written = edit(vec![paragraph(1, None, "x")]);
    let refusal = host.refused(|| run(&host, BO, 2, written.clone()));
    assert_eq!(refusal.code, code::UNAUTHORIZED);
    run(&host, ADA, 2, written).unwrap();
    let Reply::Pages(listed) = ask(
        &host,
        Query::Placed {
            place: Place::Home(ADA),
            list: PageRequest::first(10),
        },
    ) else {
        panic!()
    };
    let titles: Vec<String> = listed
        .items
        .into_iter()
        .map(|listed| listed.title)
        .collect();
    assert_eq!(titles, vec!["Mine".to_owned()]);
}

#[test]
fn an_edit_under_the_title_leaves_a_places_titles_as_they_were() {
    let host = MockHost::default();
    shared_page(&host);
    let titles = |host: &MockHost| {
        let asked = Query::Titles {
            place: Place::Shared,
            list: PageRequest::first(10),
        };
        let Reply::Titles(titled) = ask(host, asked) else {
            panic!()
        };
        titled
    };
    let before = titles(&host);
    assert_eq!(before.items.len(), 1);
    run(&host, ADA, 2, edit(vec![paragraph(1, None, "x")])).unwrap();
    assert_eq!(titles(&host), before);
}

fn made_at(host: &MockHost, height: u64, page: PageId, place: Place) {
    let made = Op::CreatePage {
        page,
        place,
        parent: None,
        title: format!("page {page}"),
    };
    run(host, ADA, height, made).unwrap();
}

fn titled(host: &MockHost, place: Place, list: PageRequest) -> (Vec<PageId>, Option<Vec<u8>>) {
    let Reply::Titles(titled) = ask(host, Query::Titles { place, list }) else {
        panic!()
    };
    let pages = titled.items.iter().map(|titled| titled.page).collect();
    (pages, titled.next)
}

#[test]
fn a_places_titles_begin_with_the_page_made_last_whatever_its_number() {
    let host = MockHost::default();
    moves::founded(&host.exec(env(ADA, 1)), crate::upgrade::MOVES);
    for (height, page) in [(2, 90), (3, 10), (4, 50), (4, 40)] {
        made_at(&host, height, page, Place::Shared);
    }
    made_at(&host, 5, 60, Place::Home(ADA));
    let typed = Op::Edit {
        page: 90,
        tag: 0,
        edits: vec![paragraph(1, None, "x")],
    };
    run(&host, ADA, 6, typed).unwrap();
    let shared = titled(&host, Place::Shared, PageRequest::every()).0;
    assert_eq!(shared, [40, 50, 10, 90], "an edit moves no page");
    assert_eq!(
        titled(&host, Place::Home(ADA), PageRequest::every()).0,
        [60]
    );

    let (first, next) = titled(&host, Place::Shared, PageRequest::first(2));
    assert_eq!(first, [40, 50]);
    made_at(&host, 7, 20, Place::Shared);
    let rest = titled(&host, Place::Shared, PageRequest::resume(next, 2)).0;
    assert_eq!(
        rest,
        [10, 90],
        "a page made since stands before what was read"
    );

    run(&host, ADA, 8, Op::RemovePage { page: 20 }).unwrap();
    let left = titled(&host, Place::Shared, PageRequest::every()).0;
    assert_eq!(left, [40, 50, 10, 90]);
}

#[test]
fn titles_leave_no_page_out_while_an_upgrade_notes_when_each_was_made() {
    let host = MockHost::default();
    let by_number: Vec<PageId> = (1..=250).collect();
    for page in &by_number {
        made_at(&host, *page, *page, Place::Shared);
    }
    let ctx = host.exec(env(ADA, 300));
    for key in PLACED_NEWEST_FIRST.all(&ctx).unwrap() {
        PLACED_NEWEST_FIRST.remove(&ctx, &key);
    }
    drop(ctx);
    let every = || titled(&host, Place::Shared, PageRequest::every()).0;
    let next = titled(&host, Place::Shared, PageRequest::first(2)).1;
    assert_eq!(every(), by_number);
    let walk = (crate::upgrade::MOVES.iter())
        .find(|each| each.name == "pages newest first")
        .unwrap();
    let after = (walk.page)(&host.exec(env(ADA, 301)), None).unwrap();
    assert!(
        after.is_some(),
        "one page of the walk does not note them all"
    );
    assert_eq!(every(), by_number);
    let after = (walk.page)(&host.exec(env(ADA, 302)), after).unwrap();
    assert_eq!(after, None);
    let newest_first: Vec<PageId> = by_number.into_iter().rev().collect();
    assert_eq!(every(), newest_first);

    let ctx: QueryCtx = host.query(MockHost::env(PROGRAM));
    let goes_on = Query::Titles {
        place: Place::Shared,
        list: PageRequest::resume(next, 2),
    };
    let refused = Pages::query(&ctx, goes_on).unwrap_err();
    assert_eq!(refused.code, code::STALE, "a reader starts over");
}

#[test]
fn a_mention_moves_whole_and_an_edit_inside_it_takes_it_out() {
    let mention = Marked {
        start: 3,
        end: 7,
        style: Style::Mention("<@15>".into()),
    };
    let mut marks = vec![mention.clone()];
    text::carry_marks(&mut marks, &[splice(0, 0, "hi ")]);
    assert_eq!((marks[0].start, marks[0].end), (6, 10));
    text::carry_marks(&mut marks, &[splice(10, 0, "!")]);
    assert_eq!((marks[0].start, marks[0].end), (6, 10));
    text::carry_marks(&mut marks, &[splice(8, 0, "x")]);
    assert!(marks.is_empty());
}

fn mention_at(start: u32, end: u32) -> Marked {
    Marked {
        start,
        end,
        style: Style::Mention("<@15>".into()),
    }
}

fn applied_around_a_mention(edits: &[Splice]) -> (String, Vec<Splice>, Vec<Marked>) {
    let mut text = "hi @bo there".to_owned();
    let mut marks = vec![mention_at(3, 6)];
    let applied = text::apply_keeping_tokens_whole(&mut text, &mut marks, edits).unwrap();
    (text, applied, marks)
}

#[test]
fn a_mention_takes_no_text_inside_it_and_a_delete_that_reaches_it_takes_it_whole() {
    assert_eq!(
        applied_around_a_mention(&[splice(5, 0, "x")]),
        (
            "hi @box there".to_owned(),
            vec![splice(6, 0, "x")],
            vec![mention_at(3, 6)]
        )
    );
    assert_eq!(
        applied_around_a_mention(&[splice(5, 3, "")]),
        ("hi here".to_owned(), vec![splice(3, 5, "")], Vec::new())
    );
    let around = [splice(6, 0, "!"), splice(3, 0, "<")];
    assert_eq!(
        applied_around_a_mention(&around),
        (
            "hi <@bo! there".to_owned(),
            around.to_vec(),
            vec![mention_at(4, 7)]
        )
    );
}

#[test]
fn the_splices_after_one_kept_off_a_mention_follow_where_it_landed() {
    let replaced = [splice(5, 4, ""), splice(5, 0, "X")];
    assert_eq!(
        applied_around_a_mention(&replaced),
        (
            "hi Xere".to_owned(),
            vec![splice(3, 6, ""), splice(3, 0, "X")],
            Vec::new()
        )
    );
    let typed_on = [splice(5, 0, "x"), splice(6, 0, "y")];
    assert_eq!(
        applied_around_a_mention(&typed_on),
        (
            "hi @boxy there".to_owned(),
            vec![splice(6, 0, "x"), splice(7, 0, "y")],
            vec![mention_at(3, 6)]
        )
    );
}

#[test]
fn a_stale_replace_that_reaches_into_a_mention_takes_it_whole_and_lands_its_text() {
    let host = MockHost::default();
    shared_page(&host);
    let made = BlockEdit::Insert {
        block: 11,
        parent: None,
        after: None,
        kind: Kind::Paragraph,
        text: "hi @bo there".into(),
        marks: vec![mention_at(3, 6)],
    };
    run(&host, ADA, 2, edit(vec![made])).unwrap();
    let ahead = typed(11, 0, vec![splice(0, 0, "so ")]);
    run(&host, ADA, 3, edit(vec![ahead])).unwrap();
    let replace = typed(11, 0, vec![splice(5, 4, "X")]);
    run(&host, BO, 4, edit(vec![replace])).unwrap();
    let landed = block(&host, 11);
    assert_eq!(landed.text, "so hi Xere");
    assert!(landed.marks.is_empty());
}

#[test]
fn an_edit_carried_into_a_mention_lands_at_its_end_and_the_mention_stays_whole() {
    let host = MockHost::default();
    shared_page(&host);
    let mention = |start, end| Marked {
        start,
        end,
        style: Style::Mention("<@2>".into()),
    };
    let made = BlockEdit::Insert {
        block: 11,
        parent: None,
        after: None,
        kind: Kind::Paragraph,
        text: "hi @bo there".into(),
        marks: vec![mention(3, 6)],
    };
    run(&host, ADA, 2, edit(vec![made])).unwrap();
    let ahead = typed(11, 0, vec![splice(0, 0, "so ")]);
    run(&host, ADA, 3, edit(vec![ahead])).unwrap();
    let inside = typed(11, 0, vec![splice(5, 0, "x")]);
    run(&host, BO, 4, edit(vec![inside])).unwrap();
    let landed = block(&host, 11);
    assert_eq!(landed.text, "so hi @box there");
    assert_eq!(landed.marks, vec![mention(6, 9)]);
    let reaching_in = typed(11, 1, vec![splice(7, 1, "")]);
    run(&host, ADA, 5, edit(vec![reaching_in])).unwrap();
    let landed = block(&host, 11);
    assert_eq!(landed.text, "so hi x there");
    assert!(landed.marks.is_empty());
}

#[test]
fn a_removed_page_alone_leaves_its_place_and_takes_no_more_writes() {
    let host = among_accounts();
    shared_page(&host);
    let other = Op::CreatePage {
        page: 8,
        place: Place::Shared,
        parent: None,
        title: "Other".into(),
    };
    run(&host, BO, 2, other).unwrap();
    let by_another = run(&host, BO, 3, Op::RemovePage { page: PAGE }).unwrap_err();
    assert_eq!(by_another.code, code::UNAUTHORIZED);
    run(&host, ADA, 4, Op::RemovePage { page: PAGE }).unwrap();
    let Reply::Pages(listed) = ask(
        &host,
        Query::Placed {
            place: Place::Shared,
            list: PageRequest::every(),
        },
    ) else {
        panic!()
    };
    let left: Vec<PageId> = (listed.items.iter()).map(|listed| listed.page.id).collect();
    assert_eq!(left, [8], "the removed page alone leaves its place");
    let Reply::Page(found) = ask(&host, Query::Page { page: PAGE }) else {
        panic!()
    };
    assert!(found.is_none());
    let late = Op::Edit {
        page: PAGE,
        tag: 0,
        edits: vec![paragraph(1, None, "late")],
    };
    assert_eq!(run(&host, ADA, 5, late).unwrap_err().code, code::NOT_FOUND);
    assert_eq!(blocks(&host).len(), 1);
}

#[test]
fn a_page_a_program_made_as_itself_sends_nobody_to_ask_for_a_signature() {
    let host = among_accounts();
    let made = Op::CreatePage {
        page: PAGE,
        place: Place::Shared,
        parent: None,
        title: "Digest".into(),
    };
    run(&host, HARNESS, 1, made).unwrap();
    let refused = run(&host, BO, 2, Op::RemovePage { page: PAGE }).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let says = "only account 14 removes page 7. Nobody signs for account 14 here";
    assert!(refused.message.starts_with(says), "{refused:?}");
}

#[test]
fn only_its_account_removes_a_home_page() {
    let host = among_accounts();
    let home = Op::CreatePage {
        page: PAGE,
        place: Place::Home(BO),
        parent: None,
        title: "Mine".into(),
    };
    run(&host, BO, 1, home).unwrap();
    let written = Op::Edit {
        page: PAGE,
        tag: 0,
        edits: vec![paragraph(1, None, "words")],
    };
    run(&host, BO, 3, written).unwrap();
    let behind = |host: &MockHost| {
        let Reply::Unread(behind) = ask(
            host,
            Query::Behind {
                account: ADA,
                place: Place::Home(BO),
                list: PageRequest::every(),
            },
        ) else {
            panic!()
        };
        behind.items.len()
    };
    assert_eq!(behind(&host), 1);
    let by_another = run(&host, ADA, 4, Op::RemovePage { page: PAGE }).unwrap_err();
    assert_eq!(by_another.code, code::UNAUTHORIZED);
    assert!(
        by_another.message.contains("Ask Bo (account 2) "),
        "{by_another:?}"
    );
    run(&host, BO, 5, Op::RemovePage { page: PAGE }).unwrap();
    assert_eq!(behind(&host), 0);
}

#[test]
fn a_table_keeps_the_widths_its_columns_were_sized_to() {
    let host = MockHost::default();
    shared_page(&host);
    let aligns = vec![String::new(), String::new()];
    let table = BlockEdit::Insert {
        block: 1,
        parent: None,
        after: None,
        kind: Kind::Table {
            aligns: aligns.clone(),
        },
        text: String::new(),
        marks: Vec::new(),
    };
    run(&host, ADA, 2, edit(vec![table])).unwrap();
    let sized = Kind::SizedTable {
        aligns,
        widths: vec![1250, 3000],
    };
    let resized = BlockEdit::SetKind {
        block: 1,
        kind: sized.clone(),
    };
    run(&host, BO, 3, edit(vec![resized])).unwrap();
    assert_eq!(block(&host, 1).kind, sized);
}

#[test]
fn a_table_kept_before_sized_tables_reads_back_as_it_was_written() {
    let kept: Vec<u8> = [
        vec![11],
        1u32.to_le_bytes().to_vec(),
        3u32.to_le_bytes().to_vec(),
        b":--".to_vec(),
    ]
    .concat();
    let table = Kind::Table {
        aligns: vec![":--".into()],
    };
    assert_eq!(borsh::to_vec(&table).unwrap(), kept);
    assert_eq!(borsh::from_slice::<Kind>(&kept).unwrap(), table);
    let sized = Kind::SizedTable {
        aligns: Vec::new(),
        widths: Vec::new(),
    };
    assert_eq!(borsh::to_vec(&sized).unwrap()[0], 17);
}
