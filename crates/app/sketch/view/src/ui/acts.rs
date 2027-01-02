//! What the board's "…" and the one beside what is chosen do: a menu beside its button, or on a phone one
//! list of both. An act that does nothing now is left out.
use super::*;
use design::{MenuAt, MenuOrigin};
use view::modal_overlay;

const MENU: &str = "sketch-menu";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Whose {
    Board,
    Chosen,
}

impl Whose {
    fn name(self) -> &'static str {
        match self {
            Whose::Board => say!(board_menu),
            Whose::Chosen => say!(more),
        }
    }
}

/// The menu open, where it stands once its button told, and the item the keys are on.
#[derive(Clone, Copy)]
pub(crate) struct Menu {
    of: Whose,
    at: MenuOrigin,
    active: usize,
}

impl Menu {
    pub(crate) fn of(of: Whose) -> Self {
        Self {
            of,
            at: MenuOrigin::Button,
            active: 0,
        }
    }
}

struct Act {
    id: &'static str,
    name: String,
    glyph: &'static str,
    is_on: Option<bool>,
    does: fn(&mut Sketches, &mut Context<Sketches>),
}

fn act(
    id: &'static str,
    name: impl Into<String>,
    glyph: &'static str,
    does: fn(&mut Sketches, &mut Context<Sketches>),
) -> Act {
    Act {
        id,
        name: name.into(),
        glyph,
        is_on: None,
        does,
    }
}

impl Sketches {
    fn of_the_board(&self, k: &Kit, cx: &Context<Self>) -> Vec<Act> {
        let e = &self.editor;
        let mut acts = vec![act("history", say!(changes), "clock", Self::history)];
        if !e.paper.scene.objects.is_empty() {
            acts.push(act("find", say!(find_object), "search", |v, _| {
                v.editor.panel = Panel::Objects;
            }));
        }
        if e.copy.is_some() {
            acts.push(act("paste", say!(paste), "clipboard-paste", |v, cx| {
                v.paste(cx);
                v.close();
            }));
        }
        let releases = shortcuts::KEEP.tip(say!(release_tool_after_drawing), cx);
        let lock = act("lock", releases, "", |v, _| {
            v.editor.hand.locked = !v.editor.hand.locked;
        });
        let multi = act("multi", say!(select_multiple), "", |v, _| {
            v.editor.hand.multi = !v.editor.hand.multi;
            v.editor.select_tool(Tool::Select);
        });
        acts.push(Act {
            is_on: Some(!e.hand.locked),
            ..lock
        });
        acts.push(Act {
            is_on: Some(e.hand.multi),
            ..multi
        });
        let has_a_title_row = k.l.touch | self.session.inline;
        if !has_a_title_row {
            acts.push(act("rename", say!(rename_board), "pencil", |v, cx| {
                v.label(Label::Title, cx);
            }));
            let boards = Self::show_my_boards;
            acts.push(act("boards", say!(my_boards), "layout-grid", boards));
        }
        acts
    }

    fn of_what_is_chosen(&self) -> Vec<Act> {
        let e = &self.editor;
        let is_one = match e.selected.len() {
            0 => return Vec::new(),
            chosen => chosen == 1,
        };
        let focus = act("focus", say!(zoom_to_selection), "scan", |v, _| {
            v.sees_what_is_chosen();
        });
        let mut acts = vec![act(COPY, say!(copy), "copy", |v, _| v.copy())];
        if is_one {
            acts.push(act("edit-name", say!(edit_text), "type", |v, cx| {
                v.types_again(cx);
            }));
        }
        acts.push(focus);
        acts.push(act(
            "front",
            say!(bring_to_front),
            "bring-to-front",
            |v, cx| {
                v.stacks(true, cx);
            },
        ));
        acts.push(act("back", say!(send_to_back), "send-to-back", |v, cx| {
            v.stacks(false, cx);
        }));
        if !is_one {
            let (left, top) = ("align-start-vertical", "align-start-horizontal");
            acts.push(act("left", say!(align_left), left, |v, cx| {
                v.align(true, cx)
            }));
            acts.push(act("top", say!(align_top), top, |v, cx| v.align(false, cx)));
            acts.push(act("group", say!(group), "group", |v, cx| {
                let id = v.session.request();
                v.style(vec![Value::Group(Some(id))], cx);
            }));
        }
        let objects = &e.paper.scene.objects;
        let is_grouped = |id: &u64| objects.get(id).is_some_and(|o| o.group().is_some());
        if e.selected.iter().any(is_grouped) {
            acts.push(act("ungroup", say!(ungroup), "ungroup", |v, cx| {
                v.style(vec![Value::Group(None)], cx);
            }));
        }
        acts
    }

    fn sees_what_is_chosen(&mut self) {
        let e = &mut self.editor;
        e.fit_to(e.paper.scene.covering(&e.selected));
        e.panel = Panel::None;
    }

    fn stacks(&mut self, is_up: bool, cx: &mut Context<Self>) {
        let layers = &self.editor.paper.scene.layers;
        let to = match is_up {
            true => layers.last().map(|last| last.0.saturating_add(1)),
            false => layers.first().map(|first| first.0.saturating_sub(1)),
        };
        self.style(vec![Value::Layer(to.unwrap_or_default())], cx);
    }

    /// The "…" that drops the menu of `whose`.
    pub(super) fn drops(&self, id: &'static str, whose: Whose, k: &Kit, cx: Cx) -> AnyElement {
        let menu = self.editor.panel.menu().filter(|menu| menu.of == whose);
        let glyph = design::icon("ellipsis", k.l.icon);
        let press = Press::Drops(menu.is_some());
        let button = k.press(id.into(), glyph, whose.name(), press, cx, move |v, _| {
            v.editor.panel = Panel::More(Menu::of(whose));
        });
        let waits = menu.is_some_and(|menu| menu.at == MenuOrigin::Button) & !k.compact;
        let placed = cx.listener(|v: &mut Self, button: &Bounds<Pixels>, w, cx| {
            let menu = v.editor.panel.menu_mut();
            if menu.is_some_and(|menu| menu.at.place(*button)) {
                w.focus(MENU);
                cx.notify();
            }
        });
        let anchor = waits.then(|| design::lies(format!("{id}-anchor")).on_bounds(placed));
        let slot = div().relative().child(button).children(anchor);
        slot.into_any_element()
    }

    fn dropped(&self, k: &Kit, cx: Cx) -> Option<design::Menu> {
        let menu = self.editor.panel.menu().filter(|_| !k.compact)?;
        let MenuOrigin::Placed(at @ MenuAt::Beside(_)) = menu.at else {
            return None;
        };
        let moved = cx.processor(|v: &mut Self, to: usize, _, cx| {
            if let Some(menu) = v.editor.panel.menu_mut() {
                menu.active = to;
                cx.notify();
            }
        });
        let drawn = design::menu(MENU, menu.of.name(), at, &k.t);
        let drawn = drawn.active(menu.active).on_move(moved);
        let acts = match menu.of {
            Whose::Board => self.of_the_board(k, cx),
            Whose::Chosen => self.of_what_is_chosen(),
        };
        let items = acts.into_iter().map(|act| {
            let does = act.does;
            let click = cx.listener(move |v: &mut Self, pressed: &ClickEvent, w, cx| {
                v.editor.panel = Panel::None;
                v.presses(pressed, w, cx, does);
                v.keys_follow(w);
            });
            let id = format!("{MENU}/{}", act.id);
            let item = design::menu_item(id, act.name, &k.l, &k.t, click);
            match act.is_on {
                Some(is_on) => item.picked(is_on),
                None => item.icon(act.glyph),
            }
        });
        Some(items.fold(drawn, design::Menu::item))
    }

    pub(super) fn under_a_menu(&self, page: AnyElement, k: &Kit, cx: Cx) -> AnyElement {
        let menu = self.dropped(k, cx);
        let name = self.editor.panel.menu().map_or("", |menu| menu.of.name());
        let closes = cx.listener(|v: &mut Self, _: &(), w, cx| {
            v.close();
            v.focus_editor(w);
            cx.notify();
        });
        modal_overlay("sketch-over", name, page, menu)
            .on_dismiss(closes)
            .into_any_element()
    }

    /// Both lists under the tools that have no room on a phone.
    pub(super) fn more(&self, k: &Kit, cx: Cx) -> Div {
        let e = &self.editor;
        let mut pane = column().child(k.tools(e, true, cx));
        let fits = e.selected.is_empty() & !e.paper.scene.objects.is_empty();
        let whole = fits.then(|| {
            let sees = |v: &mut Self, _: Cx| v.sees_what_is_chosen();
            k.button("focus", say!(zoom_to_fit), true, cx, sees)
        });
        for act in self.of_the_board(k, cx) {
            pane = pane.child(self.listed(act, k, cx));
        }
        pane = pane.children(whole);
        for act in self.of_what_is_chosen() {
            pane = pane.child(self.listed(act, k, cx));
        }
        pane
    }

    fn listed(&self, act: Act, k: &Kit, cx: Cx) -> AnyElement {
        if act.id == COPY {
            return k.copies(self.answers.of(COPY, cx), cx);
        }
        match act.is_on {
            Some(is_on) => k.switch(act.id, &act.name, is_on, cx, act.does),
            None => k.button(act.id, act.name, true, cx, act.does),
        }
    }
}
