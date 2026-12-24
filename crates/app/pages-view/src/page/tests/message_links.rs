use super::*;
use conversations::frame::{self, Landed};
use conversations::{Address, Block, MsgRow, Notice, Principal};

const CHAIN: &str = "dognet#b5b6ea90";
const PANEL: &str = "pages-discussion-frame";
type Read = view::methods::Query<conversations::Conversations>;

fn discussion(page: u64) -> Address {
    Address::of(pages::discussed::resource(page))
}

fn opened(touch: bool) -> (TestAppContext, Entity<Pages>) {
    let mut cx = TestAppContext::new();
    answer(&cx, Rc::new(Cell::new(true)));
    let view = cx.open::<Pages>();
    cx.simulate_touch(touch);
    cx.simulate_resize(if touch { 390. } else { 2000. }, 1000.);
    cx.update(&view, |view, _, _| view.chain = CHAIN.into());
    (cx, view)
}

fn messages(cx: &TestAppContext, seqs: &'static [u64], parent_page: u64) {
    use conversations::{Query, Reply};
    cx.host().handle::<Read>(move |query| match query {
        Query::MessagesAroundAt { at, seq, page, .. } => {
            assert_eq!(at, pages::discussed::block_address(1, 7));
            assert_eq!(seq, 3);
            assert_eq!(page.limit, Some(1));
            let rows = seqs.iter().map(|&seq| MsgRow {
                root_key: at.root_key(),
                seq,
                message_id: format!("comment-{seq}"),
                ..MsgRow::by(Principal::Account(15))
            });
            Ok(Reply::Messages(rows.collect()))
        }
        Query::MessageById { message_id } => {
            assert!(seqs.contains(&3));
            let id = conversations::namespace::id(conversations::PROGRAM, "parent.comment-3");
            assert_eq!(message_id, id);
            let notice = Notice {
                kind: "activity".into(),
                group: "comment-3".into(),
                subject: String::new(),
                link: None,
                status: conversations::message::Status::Note,
                detail: String::new(),
                concerns: Vec::new(),
            };
            Ok(Reply::Message(Some(MsgRow {
                root_key: discussion(parent_page).root_key(),
                message_id,
                seq: 41,
                blocks: vec![Block::Notice(notice)],
                ..MsgRow::by(Principal::Account(15))
            })))
        }
        _ => Err(view::host::malformed("unrelated query".into())),
    });
}

fn panel(cx: &mut TestAppContext, seq: Option<u64>) {
    let view::wire::Node::Embed {
        link, body: true, ..
    } = cx.node(PANEL)
    else {
        panic!("Discussion must be a conversation");
    };
    let target = ducklink::Link::parse(link).unwrap();
    assert_eq!(target.program, conversations::PROGRAM);
    assert_eq!(target.tail, conversations::link::path(&discussion(1), seq));
}

fn took(cx: &mut TestAppContext, page: u64, seq: u64) {
    let body = frame::encode(&Landed {
        at: discussion(page),
        seq,
    });
    cx.simulate_frame_ask(PANEL, None, frame::LANDED, body);
    cx.run_until_parked();
}

#[test]
fn a_missing_block_still_lands_at_its_own_activity_not_the_same_number_in_discussion() {
    for touch in [false, true] {
        let (mut cx, view) = opened(touch);
        messages(&cx, &[1, 3], 1);
        let routes = cx.host().stream::<HostRoute>();
        let comment = "page:1/block:7/3";
        assert_eq!(super::super::item_of(comment), "1");
        routes.send(comment.into());
        cx.run_until_parked();
        assert_eq!(view.read(|view| view.open_page.talk.open), None);
        assert_eq!(cx.find("pages-discussion-sheet").is_some(), touch);
        panel(&mut cx, Some(41));
        took(&mut cx, 2, 41);
        took(&mut cx, 1, 3);
        panel(&mut cx, Some(41));
        took(&mut cx, 1, 41);
        panel(&mut cx, None);
        routes.send(comment.into());
        cx.run_until_parked();
        panel(&mut cx, Some(41));
        took(&mut cx, 1, 41);
        routes.send("page:1/41".into());
        cx.run_until_parked();
        panel(&mut cx, Some(41));
        routes.send("page:1/9".into());
        cx.run_until_parked();
        panel(&mut cx, Some(9));
    }
}

#[test]
fn a_revised_block_stays_in_the_page_but_its_notification_opens_the_message() {
    let (mut cx, view) = opened(false);
    let mut block = title();
    block.id = 7;
    block.kind = pages::Kind::Paragraph;
    block.text = "rewritten".into();
    block.rev = 2;
    block.pos = vec![2];
    cx.host()
        .handle::<view::methods::Query<pages::Pages>>(move |query| match query {
            Query::Page { page } => Ok(Reply::Page(Some(made_page(page)))),
            Query::Blocks { .. } => Ok(Reply::Blocks(answered(vec![title(), block.clone()]))),
            _ => Err(view::host::malformed("unrelated query".into())),
        });
    messages(&cx, &[3], 1);
    let routes = cx.host().stream::<HostRoute>();
    routes.send("1".into());
    cx.run_until_parked();
    routes.send("page:1/block:7/3".into());
    cx.run_until_parked();
    panel(&mut cx, Some(41));
    took(&mut cx, 1, 41);
    routes.send("1/7/comments".into());
    cx.run_until_parked();
    assert_eq!(view.read(|view| view.open_page.talk.open), Some(7));
    assert!(cx.find("pages-bubble-7").is_some());
    panel(&mut cx, None);
}

#[test]
fn a_late_lookup_cannot_take_over_a_newer_destination() {
    let (mut cx, _view) = opened(false);
    let routes = cx.host().stream::<HostRoute>();
    routes.send("page:1/block:7/3".into());
    cx.run_until_parked();
    routes.send("page:1/13".into());
    cx.run_until_parked();
    messages(&cx, &[1, 3], 1);
    cx.host().answer_held::<Read>();
    cx.run_until_parked();
    panel(&mut cx, Some(13));
}

#[test]
fn neither_a_neighbour_nor_a_row_in_another_page_is_the_destination() {
    for (source, parent) in [(&[1, 4], 1), (&[1, 3], 2)] {
        let (mut cx, view) = opened(false);
        messages(&cx, source, parent);
        cx.host()
            .stream::<HostRoute>()
            .send("page:1/block:7/3".into());
        cx.run_until_parked();
        assert!(cx.find(PANEL).is_none());
        assert!(view.read(|view| view.note.is_some()));
    }
}

#[test]
fn a_route_to_no_page_names_no_item() {
    assert_eq!(super::super::item_of("channel-1"), "");
}
