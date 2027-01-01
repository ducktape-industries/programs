//! The tools over the foot of the desk's paper, how large it is shown, and the menu a second button
//! opens on it, each doing what Grida's own command does.
use grida_editor::command::Command;
use grida_editor::menu::{Item, Menu};
use grida_editor::tool::{ShapeKind, Tool};

use super::hands::now;
use super::*;
use crate::editor::photos::Place;

/// The tools in their order, with the key Grida has for each.
fn tools() -> [(Command, &'static str, &'static str, &'static str); 12] {
    let shape = |kind| Command::SetTool(Tool::Shape(kind));
    let container = |tray| Command::SetTool(Tool::Container { tray });
    let line = |arrow| Command::SetTool(Tool::Line { arrow });
    [
        (
            Command::SetTool(Tool::Cursor),
            "mouse-pointer-2",
            say!(tool_cursor),
            "V",
        ),
        (Command::HandTool, "hand", say!(tool_hand), "H"),
        (container(false), "frame", say!(tool_frame), "F"),
        (container(true), "layout-panel-top", say!(tool_tray), "⇧F"),
        (
            shape(ShapeKind::Rectangle),
            "square",
            say!(tool_rectangle),
            "R",
        ),
        (shape(ShapeKind::Ellipse), "circle", say!(tool_ellipse), "O"),
        (
            shape(ShapeKind::Polygon),
            "triangle",
            say!(tool_polygon),
            "Y",
        ),
        (Command::SetTool(Tool::Text), "type", say!(text), "T"),
        (line(false), "minus", say!(tool_line), "L"),
        (line(true), "move-up-right", say!(tool_arrow), "⇧L"),
        (Command::PenTool, "pen-tool", say!(tool_pen), "P"),
        (
            Command::SetTool(Tool::Pencil),
            "pencil",
            say!(tool_pencil),
            "⇧P",
        ),
    ]
}

/// What a menu calls a command, none for one that is on no menu here.
fn name_of(command: Command, was: &'static str) -> Option<&'static str> {
    let name = match command {
        Command::Copy => say!(copy),
        Command::CopyName => say!(copy_name),
        Command::CopyId => say!(copy_id),
        Command::BringToFront => say!(bring_to_front),
        Command::SendToBack => say!(send_to_back),
        Command::Group => say!(group),
        Command::Ungroup => say!(ungroup),
        Command::GroupWithContainer => say!(put_in_a_frame),
        Command::Flatten => say!(flatten),
        Command::ZoomSelection => say!(zoom_to_selection),
        // Grida's own menu says which of the two it does.
        Command::ToggleVisible if was == "Hide" => say!(hide),
        Command::ToggleVisible => say!(show),
        Command::DeleteSelection => say!(delete),
        _ => return None,
    };
    Editing::knows(command).then_some(name)
}

/// The commands of a menu that can be done now, those of its parts among them.
fn offered(items: &[Item]) -> Vec<(Command, &'static str)> {
    let offered = items.iter().flat_map(|item| match item {
        Item::Action(action) if action.enabled => {
            let name = name_of(action.command, action.label);
            name.map(|name| (action.command, name))
                .into_iter()
                .collect()
        }
        Item::Submenu(menu) => offered(&menu.items),
        Item::Action(_) | Item::Separator | Item::Deferred(_) => Vec::new(),
    });
    offered.collect()
}

pub fn menu(
    menu: &Menu,
    at: view::Point<Pixels>,
    lit: usize,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Canvas>,
) -> design::Menu {
    let moved = cx.processor(|view: &mut Canvas, lit: usize, _, cx| view.lights(lit, cx));
    let drawn = design::menu(MENU, say!(actions), at, theme);
    let drawn = drawn.active(lit).on_move(moved);
    let offered = offered(&menu.items).into_iter();
    offered.fold(drawn, |drawn, (command, name)| {
        let does = cx.listener(move |view: &mut Canvas, _: &ClickEvent, window, cx| {
            view.commands(command, window, cx);
            window.focus(PAPER);
        });
        let id = ElementId::Name(format!("canvas/does:{}", command.name()).into());
        let item = design::menu_item(id, name, ladder, theme, does);
        drawn.item(match command {
            Command::DeleteSelection => item.danger(),
            _ => item,
        })
    })
}

impl Canvas {
    fn commands(&mut self, command: Command, window: &Window, cx: &mut Context<Self>) {
        let now = now(window);
        self.acts(cx, |desk, stage| {
            desk.takes_typed();
            desk.editing.menu = None;
            desk.editing.command(stage, command, now)
        });
    }

    pub fn tools(&self, ladder: &design::Ladder, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.global::<Theme>();
        let Some(desk) = &self.desk else {
            return div().into_any_element();
        };
        let editing = &desk.editing;
        let is_held = |command: Command| match command {
            Command::PenTool => editing.is_pen(),
            Command::HandTool => editing.is_hand(),
            Command::SetTool(tool) => {
                !editing.is_pen() && !editing.is_hand() && editing.tools.tool() == tool
            }
            _ => false,
        };
        let press =
            |command: Command, glyph: &'static str, name: String, cx: &mut Context<Self>| {
                let does = cx.listener(move |view: &mut Canvas, _: &ClickEvent, window, cx| {
                    view.commands(command, window, cx);
                    window.focus(PAPER);
                });
                let id = ElementId::Name(format!("canvas/tool:{command:?}").into());
                let glyph = design::icon(glyph, ladder.icon);
                design::icon_button(id, glyph, name, ladder, &theme, does).told_on_hover()
            };
        let tools: Vec<AnyElement> = tools()
            .into_iter()
            .map(|(command, glyph, name, key)| {
                let tool = press(command, glyph, format!("{name} {key}"), cx);
                tool.toggled(is_held(command)).into_any_element()
            })
            .collect();
        let chooses = cx.listener(|view: &mut Canvas, _: &ClickEvent, window, cx| {
            view.chooses_a_picture(Place::Seen, None, window, cx);
        });
        let glyph = design::icon("image", ladder.icon);
        let picture = design::icon_button(
            "canvas/tool:picture",
            glyph,
            say!(picture),
            ladder,
            &theme,
            chooses,
        );
        let picture = picture
            .told_on_hover()
            .toggled(matches!(desk.popup, Some(Popup::Picture(_))));
        let undo = press(Command::Undo, "undo-2", say!(undo).to_owned(), cx);
        let undo = undo.enabled(editing.editor.can_undo());
        let redo = press(Command::Redo, "redo-2", say!(redo).to_owned(), cx);
        let redo = redo.enabled(editing.editor.can_redo());
        let whole = press(
            Command::ZoomFit,
            "maximize",
            say!(whole_canvas).to_owned(),
            cx,
        );
        let percent = self.stage.percent().map(|percent| {
            let does = cx.listener(|view: &mut Canvas, _: &ClickEvent, window, cx| {
                view.commands(Command::Zoom100, window, cx);
            });
            let shown = format!("{percent}%");
            design::button("canvas/percent", shown, ladder, &theme, does).small()
        });
        let rule = || div().flex_none().w(px(1.)).h(ladder.icon).bg(theme.border);
        let bar = div()
            .id("canvas/tools")
            .role(Role::Toolbar)
            .aria_label(say!(tools))
            .occlude()
            .max_w_full()
            .overflow_x_scroll()
            .flex()
            .items_center()
            .gap(design::space::XXS)
            .p(design::space::XXS)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .shadow_md()
            .children(tools)
            .child(picture)
            .child(rule())
            .child(undo)
            .child(redo)
            .child(rule())
            .children(percent)
            .child(whole);
        bar.into_any_element()
    }

    /// The middle of the paper's foot in the window, clear of the tools.
    pub fn over_tools(&self, ladder: &design::Ladder, cx: &Context<Self>) -> view::Point<Pixels> {
        let bar = design::space::XXS + ladder.control + design::space::XXS;
        let clear = design::space::MD + bar + design::space::SM;
        let [wide, high] = self.stage.size();
        let clear = f32::from(clear.to_pixels(cx.rem_size()));
        self.stage.in_window([wide / 2., high - clear])
    }
}
