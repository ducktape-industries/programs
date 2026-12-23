use std::cell::RefCell;

use pages::{Change, Event, Since};
use view::methods::Changes;
use view::testing::Standings;

use super::left::seated;
use super::*;

const OPEN: PageId = 3;

type Feed = Rc<RefCell<Vec<Event>>>;

fn todo(id: u64) -> pages::PageBlock {
    pages::PageBlock {
        id,
        pos: vec![id as u8],
        kind: pages::Kind::Todo { indent: 0 },
        ..title()
    }
}

fn ticked(seq: u64, by: u64, tag: u64) -> Event {
    let (block, parent) = (5, None);
    let moved = Change::Moved {
        block,
        rev: 1,
        parent,
        pos: vec![9],
    };
    let checked = Change::Checked {
        block,
        rev: 2,
        checked: true,
    };
    Event {
        seq,
        height: seq,
        by,
        tag,
        changes: vec![moved, checked],
    }
}

fn opened(cx: &mut TestAppContext, feed: &Feed) -> (Standings<pages::Pages>, impl Sized + use<>) {
    answer(cx, Rc::new(Cell::new(true)));
    let host = cx.host();
    host.never::<view::methods::Query<hierarchy::Hierarchy>>();
    let feed = feed.clone();
    host.handle::<view::methods::Query<pages::Pages>>(move |query| {
        let feed = feed.borrow();
        Ok(match query {
            Query::Page { page } => Reply::Page(Some(pages::Page {
                seq: feed.len() as u64,
                ..made_page(page)
            })),
            Query::Blocks { .. } => {
                let todos = (5..8).map(todo);
                Reply::Blocks(answered(std::iter::once(title()).chain(todos).collect()))
            }
            Query::Since { after, .. } => {
                let events = feed.iter().filter(|event| event.seq > after);
                Reply::Since(Since::Events {
                    events: events.cloned().collect(),
                    more: false,
                })
            }
            Query::Titles { .. } => Reply::Titles(answered(Vec::new()).into()),
            _ => return Err(view::host::malformed("not asked in this test".to_owned())),
        })
    });
    let blocks = host.stream::<Changes<pages::Pages>>();
    let node = host.stand::<pages::Pages>();
    let session = host.stream::<HostSession>();
    let pages = cx.open::<Pages>();
    session.send(seated(15));
    cx.run_until_parked();
    cx.update(&pages, |view, _, cx| view.open(OPEN, cx));
    cx.run_until_parked();
    (node, (blocks, session))
}

#[test]
fn what_another_person_ticks_is_struck_on_every_screen_it_is_open_on() {
    let feed = Feed::default();
    let mut cx = TestAppContext::new();
    let (node, _streams) = opened(&mut cx, &feed);
    assert!(cx.find("pages-row-5-strikes").is_none());
    feed.borrow_mut().push(ticked(1, 17, 9));
    node.moved();
    cx.run_until_parked();
    assert!(cx.find("pages-row-5-strikes").is_some());
}

#[test]
fn a_tick_taken_back_before_it_landed_is_not_struck_as_it_lands() {
    let feed = Feed::default();
    let mut cx = TestAppContext::new();
    let (node, _streams) = opened(&mut cx, &feed);
    let host = cx.host();
    host.never::<Submit<pages::Pages>>();
    for _ in 0..2 {
        cx.simulate_click("pages-check-5");
        cx.run_until_parked();
    }
    let sent = host.requests::<Submit<pages::Pages>>().into_iter();
    let mut tags = sent.filter_map(|op| match op {
        pages::Op::Edit { tag, .. } => Some(tag),
        _ => None,
    });
    let tag = tags.next().expect("the tick is out");
    feed.borrow_mut().push(ticked(1, 15, tag));
    host.handle::<Submit<pages::Pages>>(|_| {
        Ok(Submitted::Applied {
            frame: FRAME,
            until: UNTIL,
            output: Vec::new(),
        })
    });
    host.answer_held::<Submit<pages::Pages>>();
    node.moved();
    cx.run_until_parked();
    assert!(cx.find("pages-row-5-strikes").is_none());
}
