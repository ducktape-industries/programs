//! The open page's menu: Find in page, Copy as markdown and whether others see where this person is.
//! The desktop's opens under its ⋯ once that button says where it is, holds the keys while open and
//! gives them back, or to the find bar; the phone's is a sheet its title opens, with History and Delete.
use view::prelude::*;

use crate::Pages;

pub(crate) const BUTTON: &str = "pages-more";
pub(crate) const ANCHOR: &str = "pages-more-anchor";
pub(crate) const OVERLAY: &str = "pages-more-overlay";
pub(crate) const MENU: &str = "pages-more-menu";
pub(crate) const CALL_ITEM: &str = "pages-more-menu/call";
pub(crate) const FIND_ITEM: &str = "pages-more-menu/find";
pub(crate) const COPY_ITEM: &str = "pages-more-menu/copy-markdown";
pub(crate) const PLACE_ITEM: &str = "pages-more-menu/my-place";
pub(crate) const DAY_ITEM: &str = "pages-more-menu/day";
pub(crate) const HISTORY_ITEM: &str = "pages-more-menu/history";
pub(crate) const REMOVE_ITEM: &str = "pages-more-menu/remove";
pub(crate) const OUTSIDE: &str = "pages-outside";
pub(crate) const OUTSIDE_GLYPH: &str = "link";
pub(crate) const SHEET: &str = "pages-more-sheet";

/// The ⋯ menu while open: where it hangs once its button said, and the item the keys are on.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PageMenu {
    pub(crate) at: Option<Bounds<Pixels>>,
    pub(crate) active: usize,
}

impl Pages {
    pub(crate) fn open_page_menu(&mut self, cx: &mut Context<Self>) {
        self.open_page.page_menu = Some(PageMenu::default());
        cx.notify();
    }

    pub(crate) fn place_page_menu(
        &mut self,
        button: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = &mut self.open_page.page_menu else {
            return;
        };
        if menu.at.is_none() {
            menu.at = Some(button);
            self.focus_off(MENU, window);
            cx.notify();
        }
    }

    pub(crate) fn move_in_page_menu(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.open_page.page_menu {
            menu.active = index;
            cx.notify();
        }
    }

    pub(crate) fn close_page_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_page.page_menu.take().is_some() {
            self.focus_off(BUTTON, window);
            cx.notify();
        }
    }

    pub(crate) fn put_page_menu_away(&mut self, cx: &mut Context<Self>) {
        self.open_page.page_menu = None;
        cx.notify();
    }

    pub(crate) fn pick_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.put_page_menu_away(cx);
        self.find_open(window, cx);
    }

    pub(crate) fn pick_my_place(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_page_menu(window, cx);
        self.turn_my_place(cx);
    }

    /// What opens the calendar's form with the page in it, where the network keeps a calendar.
    pub(crate) fn puts_on_a_day(&self) -> Option<String> {
        days_view::ui::begins(&self.open_page.days, &self.chain)
    }

    pub(crate) fn copy_markdown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_page_menu(window, cx);
        self.copy_markdown_from(BUTTON, cx);
    }

    pub(crate) fn copy_markdown_from(&mut self, control: &'static str, cx: &mut Context<Self>) {
        if let Some(doc) = self.on_paper() {
            let markdown = doc.markdown();
            design::copies(markdown, control, |view| &mut view.open_page.answers, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use view::methods::{ClipboardWrite, Submit};
    use view::testing::TestAppContext;
    use view::wire::Node;

    use super::{ANCHOR, BUTTON, COPY_ITEM, FIND_ITEM, MENU, OVERLAY};
    use crate::Pages;
    use crate::doc::Doc;
    use crate::sync::{Sync, Tree};

    fn doc() -> Doc {
        let block = |id, kind, text: &str, pos| pages::PageBlock {
            id,
            parent: None,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 15,
        };
        let page = pages::Page {
            id: 1,
            place: pages::Place::Shared,
            parent: None,
            by: 15,
            made: 0,
            seq: 0,
        };
        let tree = Tree::of(vec![
            block(pages::TITLE, pages::Kind::Title, "Plan", 1),
            block(2, pages::Kind::Paragraph, "words", 2),
        ]);
        Doc::of(page, Sync::of(1, 0, tree), 100)
    }

    fn opened(cx: &mut TestAppContext) -> view::Entity<Pages> {
        let host = cx.host();
        host.never::<view::methods::Query<pages::Pages>>();
        host.never::<view::methods::Query<identity_role::Contract>>();
        host.never::<view::methods::Query<chat::Chat>>();
        let pages = cx.open::<Pages>();
        cx.simulate_resize(1400., 1000.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(15);
            view.doc = Some(doc());
            cx.notify();
        });
        cx.run_until_parked();
        pages
    }

    fn menu(cx: &TestAppContext) -> Option<((f32, f32), Vec<String>)> {
        fn items(menu: &Node) -> Vec<String> {
            let keys = menu.children().iter().filter_map(Node::key);
            let items = keys.filter(|key| *key != "ground");
            items.map(str::to_owned).collect()
        }
        fn find(node: &Node) -> Option<((f32, f32), Vec<String>)> {
            let here = match node {
                Node::Anchored {
                    position: Some([x, y]),
                    children,
                    ..
                } => (children.iter())
                    .find(|child| child.key() == Some(MENU))
                    .map(|menu| ((*x, *y), items(menu))),
                _ => None,
            };
            here.or_else(|| node.children().iter().find_map(find))
        }
        find(cx.root())
    }

    fn focused(cx: &TestAppContext) -> Option<&str> {
        cx.focused().and_then(Node::key)
    }

    fn opened_under_the_button(cx: &mut TestAppContext) {
        cx.simulate_click(BUTTON);
        cx.run_until_parked();
        assert_eq!(menu(cx), None, "not before the button says where it is");
        cx.simulate_bounds(ANCHOR, (900., 10.), (32., 32.));
        cx.run_until_parked();
        let items = [FIND_ITEM, COPY_ITEM].map(str::to_owned);
        assert_eq!(menu(cx), Some(((900., 46.), items.to_vec())));
        assert_eq!(focused(cx), Some(MENU), "the menu takes the keys");
    }

    #[test]
    fn copy_as_markdown_waits_in_the_more_menu_and_copies_the_page_without_writing_it() {
        let mut cx = TestAppContext::new();
        cx.host().handle::<ClipboardWrite>(|_| Ok(()));
        let pages = opened(&mut cx);
        assert!(
            cx.find("pages-copy").is_none(),
            "the header shows no copy button"
        );
        assert!(cx.find(BUTTON).is_some());
        assert_eq!(menu(&cx), None);
        opened_under_the_button(&mut cx);
        let written = cx.host().requests::<Submit<pages::Pages>>().len();
        cx.simulate_click(COPY_ITEM);
        cx.run_until_parked();
        let markdown = cx.update(&pages, |view, _, _| {
            view.doc.as_ref().map(|doc| doc.markdown())
        });
        assert_eq!(
            cx.host().requests::<ClipboardWrite>(),
            Vec::from_iter(markdown)
        );
        assert_eq!(
            cx.host().requests::<Submit<pages::Pages>>().len(),
            written,
            "copying writes nothing to the page"
        );
        assert_eq!(cx.answers(), [(1, "Copied")]);
        assert_eq!(menu(&cx), None);
        assert_eq!(focused(&cx), Some(BUTTON));
    }

    #[test]
    fn find_in_page_is_the_first_of_the_more_menu_and_takes_the_keys_to_the_find_bar() {
        let mut cx = TestAppContext::new();
        opened(&mut cx);
        opened_under_the_button(&mut cx);
        cx.simulate_key_down(MENU, "enter");
        cx.run_until_parked();
        assert_eq!(menu(&cx), None);
        assert_eq!(focused(&cx), Some(crate::find::FIELD));
    }

    #[test]
    fn escape_or_a_press_outside_closes_the_more_menu_and_copies_nothing() {
        let mut cx = TestAppContext::new();
        opened(&mut cx);
        opened_under_the_button(&mut cx);
        cx.simulate_key_down(MENU, "escape");
        cx.run_until_parked();
        assert_eq!(menu(&cx), None);
        assert_eq!(focused(&cx), Some(BUTTON));
        opened_under_the_button(&mut cx);
        cx.simulate_dismiss(OVERLAY);
        cx.run_until_parked();
        assert_eq!(menu(&cx), None);
        assert_eq!(focused(&cx), Some(BUTTON));
        assert!(cx.host().requests::<ClipboardWrite>().is_empty());
    }
}
