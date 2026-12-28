//! Resources under a finger: its title with what is done there, over the apps.
use view::design::{self, Ladder};
use view::prelude::*;

use super::{bare_word, out_to_the_edge, title};
use crate::apps::{Drawing, Sections, names_to_come};
use crate::{Sidebar, words};

impl Sidebar {
    pub(super) fn phone_resources(
        &self,
        theme: &Theme,
        ladder: &Ladder,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let sections = self.app_sections();
        let acts = self.apps_acts(&sections, theme, ladder, cx);
        let title = title(words::RESOURCES, None, Some(acts), theme, ladder);
        let column = self
            .pulled_column(title, theme, ladder)
            .children(self.phone_refused(theme, ladder, cx));
        let drawing = Drawing::of(theme, ladder, cx);
        let column = match sections.is_empty() {
            true => column.child(names_to_come(&drawing)),
            false => column.children(self.apps_drawn(&sections, &drawing, cx)),
        };
        self.place("phone-resources", column, theme, cx)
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
        let find = self.find_button(ladder, theme, cx).mr(out_to_the_edge());
        div()
            .flex()
            .flex_none()
            .items_center()
            .children(put)
            .child(find)
            .into_any_element()
    }
}
