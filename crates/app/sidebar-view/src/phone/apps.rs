//! Resources under a finger: its title with what is done there, over the apps, and the page over that
//! one where an app is looked for by its name, with every app in it whatever stands on top.
use view::design::{self, Ladder, space};
use view::prelude::*;
use view::{Div, Stateful};

use super::{back, bare_word, column, out_to_the_edge, page, title};
use crate::apps::{Drawing, Sections, names_to_come};
use crate::{Sidebar, words};

const FIND: &str = "app-find";
const NONE_BY_THAT_NAME: Words = Words::new("No app by that name", "그 이름의 앱이 없습니다");
const FIND_AN_APP: Words = Words::new("Find an app", "앱 찾기");

impl Sidebar {
    pub(super) fn find_apps(&mut self, finds: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.phone.find = finds.then(|| TextField::new(""));
        if finds {
            window.focus(FIND);
        }
        cx.notify();
    }

    pub(super) fn phone_resources(
        &self,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let sections = self.app_sections();
        let acts = self.apps_acts(&sections, theme, ladder, cx);
        let column = column(title(words::RESOURCES, None, Some(acts), theme, ladder))
            .children(self.phone_refused(theme, ladder, cx));
        let drawing = Drawing::of(theme, ladder, cx);
        let column = match sections.is_empty() {
            true => column.child(names_to_come(&drawing)),
            false => column.children(self.apps_drawn(&sections, &drawing, cx)),
        };
        page("phone-resources", 0, column, theme)
    }

    pub(super) fn phone_find(
        &self,
        find: &TextField,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let leaves = cx.listener(|view, _: &ClickEvent, window, cx| {
            view.find_apps(false, window, cx);
        });
        let line = find_line(find, back(ladder, theme, leaves), theme, ladder);
        let words = find.text().trim().to_lowercase();
        let mut apps = self.apps_by_name();
        apps.retain(|row| row.label.to_lowercase().contains(&words) | row.program.contains(&words));
        let found = match apps.is_empty() {
            true => says(NONE_BY_THAT_NAME, theme, ladder),
            false => {
                let drawing = Drawing::of(theme, ladder, cx);
                self.app_names(None, &apps, &drawing, cx)
            }
        };
        page("phone-find", 1, column(line).child(found), theme)
    }

    fn apps_acts(
        &self,
        sections: &Sections,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let put = self.may_put_apps_on_desk(sections).then(|| {
            let press = cx.listener(|view, _: &ClickEvent, window, cx| {
                view.turn_putting_on_desk(window, cx);
            });
            let word = bare_word("apps-put", self.put_word(), theme, ladder).text_type(ladder.body);
            design::pressed(word.on_click(press), ladder)
        });
        let look = (!sections.is_empty()).then(|| {
            let press = cx.listener(|view, _: &ClickEvent, window, cx| {
                view.find_apps(true, window, cx);
            });
            let glyph = design::icon("search", ladder.icon);
            design::icon_button("apps-find", glyph, FIND_AN_APP, ladder, theme, press)
                .mr(out_to_the_edge())
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .children(put)
            .children(look)
            .into_any_element()
    }
}

fn find_line(find: &TextField, back: AnyElement, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let input = Input::new(FIND, find, FIND_AN_APP)
        .placeholder(FIND_AN_APP)
        .virtual_keyboard(VirtualKeyboard::Search)
        .input_action(TextInputAction::Search);
    let field = design::field(input, ladder, theme).lead("search");
    let row = design::TitleRow {
        back: true,
        rises: false,
    };
    design::title_row("app-find-line", row, ladder, theme)
        .stays()
        .px(space::BLOCK)
        .child(back)
        .child(design::drawn_out(field, find.is_blank(), ladder))
}

fn says(words: Words, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    div()
        .id("apps-none")
        .p(space::BLOCK)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(words)
}
