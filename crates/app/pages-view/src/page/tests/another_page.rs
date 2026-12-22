use std::cell::RefCell;

use pages::Titled;
use view::methods::Changes;

use super::left::seated;
use super::*;

const OPEN: PageId = 3;
const ANOTHER: PageId = 4;

fn holding(cx: &TestAppContext, another: Rc<RefCell<String>>) {
    answer(cx, Rc::new(Cell::new(true)));
    let host = cx.host();
    host.never::<view::methods::Query<hierarchy::Hierarchy>>();
    host.handle::<view::methods::Query<pages::Pages>>(move |query| {
        let titles = |items| Reply::Titles(answered(items).into());
        Ok(match query {
            Query::Page { page } => Reply::Page(Some(made_page(page))),
            Query::Blocks { .. } => Reply::Blocks(answered(vec![title()])),
            Query::Titles {
                place: Place::Shared,
                ..
            } => titles(vec![Titled {
                page: ANOTHER,
                title: another.borrow().clone(),
            }]),
            Query::Titles { .. } => titles(Vec::new()),
            _ => return Err(view::host::malformed("not asked in this test".to_owned())),
        })
    });
}

#[test]
fn an_edit_of_another_page_draws_nothing_until_its_title_moves() {
    for stands in [true, false] {
        let another = Rc::new(RefCell::new("Notes".to_owned()));
        let mut cx = TestAppContext::new();
        holding(&cx, another.clone());
        let host = cx.host();
        if !stands {
            host.stands_none();
        }
        let _blocks = host.stream::<Changes<pages::Pages>>();
        let node = host.stand::<pages::Pages>();
        let session = host.stream::<HostSession>();
        let pages = cx.open::<Pages>();
        session.send(seated(15));
        cx.run_until_parked();
        cx.update(&pages, |view, _, cx| view.open(OPEN, cx));
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages).1, Some(OPEN));

        let renders = cx.renders();
        for _ in 0..5 {
            node.moved();
            cx.run_until_parked();
        }
        assert_eq!(cx.renders(), renders, "stands: {stands}: nothing it shows");

        *another.borrow_mut() = "Notes, shipped".to_owned();
        node.moved();
        cx.run_until_parked();
        assert!(cx.renders() > renders, "stands: {stands}: the list moved");
        let titles = cx.update(&pages, |view, _, _| {
            let found = view.shared.ready().into_iter().flatten();
            found.map(|row| row.title.clone()).collect::<Vec<_>>()
        });
        assert_eq!(titles, ["Notes, shipped"]);
    }
}
