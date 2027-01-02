//! Message menus at the pointer and the edit composer under its stream.
use crate::shortcuts::{EDIT, THREAD};
use crate::words;
use crate::{CANCEL_DELETE, CONFIRM_DELETE, Conversation, Menu, Mode, Pane};
use view::prelude::*;
use view::{Anchor, AnchoredPositionMode, Edges, Point, Shortcut};

const ROW: f32 = design::height::CONTROL as f32;
const ROW_GAP: f32 = design::spacing::HAIR as f32;
const MENU_INSET: f32 = design::spacing::XS as f32;
const RULE: f32 = 1.;
const ICON_W: f32 = 20.;
const MARGIN: f32 = design::spacing::SM as f32;
const STRIP_CLEAR: f32 = super::message::STRIP_HEIGHT + design::spacing::XS as f32;
type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

pub mod card;
pub(crate) mod picker;
use picker::{picker_size, reactions};
use view::design::{Corner, Ladder};

fn prefix(pane: Pane) -> &'static str {
    match pane {
        Pane::Timeline => "chat-room-message-",
        Pane::Thread(_) => "chat-thread-message-",
    }
}
pub fn focus_key(pane: Pane, mode: Mode) -> String {
    let suffix = match mode {
        Mode::Reactions => "reaction-focus",
        Mode::Delete => return CANCEL_DELETE.into(),
        _ => "action-focus",
    };
    format!("{}{suffix}", prefix(pane))
}

pub fn floating(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let menu = chat.menu.as_ref()?;
    let (at, size) = popup_geometry(menu, &more_items(chat, menu))?;
    let id = match menu.mode {
        Mode::Reactions => format!("{}reaction-frame", prefix(menu.pane)),
        Mode::Delete => format!("{}delete-frame", prefix(menu.pane)),
        _ => focus_key(menu.pane, menu.mode),
    };
    let (frame, made) = match menu.mode {
        Mode::Reactions => (div().id(id), None),
        Mode::Delete | Mode::Proof => (div().id(id), None),
        Mode::Profile => (div().id(format!("{}card-frame", prefix(menu.pane))), None),
        _ => {
            let items = more_items(chat, menu);
            let held = menu.clone();
            let run = items.clone();
            let composite = design::composite(id, Role::Menu, words::MESSAGE_ACTIONS)
                .active(
                    chat.menu_cursor.min(items.len().saturating_sub(1)),
                    items.len(),
                )
                .on_move(cx.processor(|chat, index: usize, _, cx| {
                    chat.menu_cursor = index;
                    chat.menu_scroll.set_offset(shows_item(index));
                    cx.notify();
                }))
                .on_hand(cx.processor(|chat, index: usize, _, cx| {
                    chat.menu_cursor = index;
                    cx.notify();
                }))
                .on_press(cx.listener(move |chat, press: &design::Press, window, cx| {
                    cx.notify();
                    act(run[press.index], &held, chat, window, cx)
                }));
            let made = composite.items();
            (composite.build(), Some(made))
        }
    };
    let hangs_right = menu.mode == Mode::More && !chat.menu_at_pointer;
    let corner = match (hangs_right, chat.layout.corner(at, size)) {
        (true, Corner::TopLeft | Corner::TopRight) => Corner::TopRight,
        (true, Corner::BottomLeft | Corner::BottomRight) => Corner::BottomRight,
        (false, corner) => corner,
    };
    let ground = design::grown_ground(corner)
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
        .shadow_lg();
    let comes_whole = made.is_none();
    let rows = (made.as_ref(), corner);
    let content = message_menu(chat, menu, rows, cx, theme, ladder);
    let content = div()
        .id("chat-menu-content")
        .relative()
        .when(comes_whole, |content| {
            content.motion(design::comes_after(0))
        })
        .when(size.is_some(), |content| {
            content.size_full().overflow_hidden()
        })
        .child(content);
    let frame = design::focus_shown(frame, theme, |style| style)
        .relative()
        .when_some(size, |frame, (w, h)| frame.w(px(w)).h(px(h)).min_h(px(0.)))
        .motion(design::shuts())
        .occlude()
        .child(ground)
        .child(content);
    let (spot, placed) = match menu.keyed {
        true => (crate::state::key_spot(cx), AnchoredPositionMode::Local),
        false => (at, AnchoredPositionMode::Window),
    };
    let popup = anchored()
        .position(Point {
            x: px(spot.0),
            y: px(spot.1),
        })
        .position_mode(placed)
        .snap_to_window_with_margin(Edges::all(design::space::SM));
    let popup = match menu.mode {
        _ if hangs_right => popup.anchor(Anchor::TopRight).offset(Point {
            x: px(0.),
            y: px(STRIP_CLEAR),
        }),
        _ => popup.anchor(Anchor::TopLeft),
    };
    let frame = fitted(frame, |screen, style| {
        let margins = px(MARGIN * 2.);
        let (widest, tallest) = (screen.width - margins, screen.height - margins);
        style.max_w(widest).max_h(tallest)
    });
    Some(popup.child(frame).into_any_element())
}

type Pair = (f32, f32);

fn popup_geometry(menu: &Menu, items: &[Action]) -> Option<(Pair, Option<Pair>)> {
    let size = match menu.mode {
        Mode::More => Some(menu_size(items)),
        Mode::Reactions => Some(picker_size()),
        Mode::Delete | Mode::Profile | Mode::Proof => None,
        Mode::Toolbar | Mode::Lifted | Mode::Editing => return None,
        Mode::Reactors | Mode::Selecting => return None,
    };
    Some((menu.at, size))
}

pub fn editing(
    chat: &Conversation,
    pane: Pane,
    cx: &mut Context<Conversation>,
) -> Option<AnyElement> {
    let target = chat.editing()?;
    if chat.menu.as_ref()?.pane != pane {
        return None;
    }
    let cancel = cx.listener(|chat, event: &KeyDownEvent, window, cx| {
        if super::bare_escape(event) {
            chat.cancel_edit(window, cx);
        }
    });
    Some(
        div()
            .id("chat-message-editing")
            .role(Role::Group)
            .aria_label(words::EDITED_MESSAGE)
            .on_key_down(cancel)
            .consumes_keys(["escape"])
            .px(design::space::LG)
            .py(design::space::XXS)
            .child(crate::ui::room::composer(
                target,
                &words::EDIT_MESSAGE,
                true,
                cx,
            ))
            .into_any_element(),
    )
}

fn message_menu(
    chat: &Conversation,
    menu: &Menu,
    rows: (Option<&design::Items>, Corner),
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    match menu.mode {
        Mode::Toolbar | Mode::Lifted | Mode::More => actions(chat, menu, rows, theme),
        Mode::Reactions => reactions(chat, menu, cx, theme, ladder),
        Mode::Delete => delete(chat, cx, theme, ladder),
        Mode::Profile => card::card(chat, menu, cx, theme, ladder),
        Mode::Proof => crate::ui::proof::card(chat, menu, cx, theme, ladder),
        Mode::Editing | Mode::Reactors | Mode::Selecting => div().into_any_element(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Quote,
    CopyQuote,
    Reply,
    React,
    Save,
    CopyText,
    CopyLink,
    CopyMessageLink,
    CopyImage,
    AttachAgain,
    Proof,
    WhoCanEdit,
    Edit,
    Delete,
    Report,
    Block,
}

impl Action {
    // what is done about someone else, under a rule of its own
    fn is_about_someone(self) -> bool {
        matches!(self, Action::Report | Action::Block)
    }
}

fn more_items(chat: &Conversation, menu: &Menu) -> Vec<Action> {
    let (pane, seq) = (menu.pane, menu.seq);
    let offers = chat.offered(pane, seq);
    let open = chat.thread(seq).is_some();
    [
        (Action::Quote, chat.may_quote(pane, seq)),
        (Action::CopyQuote, chat.is_quotable(pane, seq)),
        (Action::Reply, offers.thread && !open),
        (Action::React, offers.react),
        (Action::Save, chat.may_save(pane, seq)),
        (Action::CopyText, text_of(chat, pane, seq).is_some()),
        (Action::CopyLink, chat.link_to_copy(pane, seq).is_some()),
        (Action::CopyMessageLink, chat.message_link(seq).is_some()),
        (Action::CopyImage, chat.picture_to_copy(pane, seq).is_some()),
        (
            Action::AttachAgain,
            !chat.files_to_attach(pane, seq).is_empty(),
        ),
        (Action::Proof, chat.is_sealed(pane, seq)),
        (Action::WhoCanEdit, chat.message_item(pane, seq).is_some()),
        (Action::Edit, offers.edit),
        (Action::Delete, offers.delete),
        (Action::Report, chat.reported(pane, seq).is_some()),
        (Action::Block, chat.blockable(pane, seq).is_some()),
    ]
    .into_iter()
    .filter_map(|(action, offered)| offered.then_some(action))
    .collect()
}

fn actions(
    chat: &Conversation,
    menu: &Menu,
    (made, corner): (Option<&design::Items>, Corner),
    theme: &Theme,
) -> AnyElement {
    let offered = more_items(chat, menu);
    let ruled = rule_at(&offered);
    let count = offered.len();
    let items = offered.into_iter().enumerate().map(|(index, action)| {
        let item = Item {
            role: Role::MenuItem,
            shortcut: match action {
                Action::Reply => Some(THREAD),
                Action::Edit if chat.wrote(menu.pane, menu.seq) => Some(EDIT),
                _ => None,
            },
            active: index == chat.menu_cursor,
            made_by: made.map(|made| (made.clone(), index)),
            ..action_item(action, chat, menu, theme)
        };
        let rule = (ruled == Some(index)).then(|| div().h(px(RULE)).bg(theme.border).flex_none());
        div()
            .id(("comes", index))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(ROW_GAP))
            .motion(design::comes_after(corner.turn(index, count)))
            .children(rule)
            .child(item)
    });
    div()
        .id("chat-menu-actions")
        .size_full()
        .overflow_y_scroll()
        .track_scroll(&chat.menu_scroll)
        .flex()
        .flex_col()
        .gap(px(ROW_GAP))
        .p(px(MENU_INSET))
        .children(items)
        .into_any_element()
}

fn shows_item(index: usize) -> Point<Pixels> {
    let over = index.saturating_sub(1) as f32 * (ROW + ROW_GAP);
    Point {
        x: px(0.),
        y: px(-over),
    }
}

fn rule_at(items: &[Action]) -> Option<usize> {
    (items.iter().position(|action| action.is_about_someone())).filter(|index| *index > 0)
}

fn action_item(action: Action, chat: &Conversation, menu: &Menu, theme: &Theme) -> Item {
    let seq = menu.seq;
    let press = None;
    match action {
        Action::CopyQuote => Item::new(
            "chat-menu-copy-quote",
            "clipboard-copy",
            &words::COPY_QUOTE,
            press,
            *theme,
        ),
        Action::Quote => Item::new(
            "chat-menu-quote",
            "quote",
            &words::QUOTE_MESSAGE,
            press,
            *theme,
        ),
        Action::Reply => Item::new(
            "chat-menu-reply",
            "message-square-reply",
            &words::REPLY_IN_THREAD,
            press,
            *theme,
        ),
        Action::React => Item::new(
            "chat-menu-add-reaction",
            "face-slightly-smiling-plus",
            &words::ADD_REACTION,
            press,
            *theme,
        ),
        Action::Save => match chat.is_saved(seq) {
            true => Item::new(
                "chat-menu-save",
                "bookmark-minus",
                &words::REMOVE_FROM_SAVED,
                press,
                *theme,
            ),
            false => Item::new(
                "chat-menu-save",
                "bookmark",
                &words::SAVE_MESSAGE,
                press,
                *theme,
            ),
        },
        Action::CopyText => Item::new(
            "chat-menu-copy-text",
            "copy",
            &words::COPY_TEXT,
            press,
            *theme,
        ),
        Action::CopyLink => Item::new(
            "chat-menu-copy-link-address",
            "link",
            &words::COPY_LINK_ADDRESS,
            press,
            *theme,
        ),
        Action::CopyMessageLink => Item::new(
            "chat-menu-copy-link",
            "message-square-share",
            &words::COPY_MESSAGE_LINK,
            press,
            *theme,
        ),
        Action::CopyImage => Item::new(
            "chat-menu-copy-image",
            "image",
            &words::COPY_IMAGE,
            press,
            *theme,
        ),
        Action::AttachAgain => {
            let files = chat.files_to_attach(menu.pane, seq).len();
            let label = words::attach_files_again(files);
            Item::new("chat-menu-attach-again", "paperclip", &label, press, *theme)
        }
        Action::Proof => Item::new(
            "chat-menu-encryption",
            "lock",
            &proof_view::ENCRYPTION_DETAILS,
            press,
            *theme,
        ),
        Action::WhoCanEdit => Item::new(
            "chat-menu-who-can-edit",
            "lock-keyhole",
            &policy_view::item::WHO,
            press,
            *theme,
        ),
        Action::Edit => Item::new(
            "chat-menu-edit",
            "pencil",
            &words::EDIT_MESSAGE,
            press,
            *theme,
        ),
        Action::Delete => {
            let (fg, bg) = (theme.danger, theme.background);
            Item::toned(
                "chat-menu-delete",
                &words::DELETE_MESSAGE,
                press,
                *theme,
                fg,
                bg,
            )
            .icon("trash")
        }
        Action::Report => Item::new(
            "chat-menu-report",
            "flag",
            &trust_view::words::REPORT_MESSAGE,
            press,
            *theme,
        ),
        Action::Block => {
            let who = chat.blockable(menu.pane, seq);
            let name = who.map_or_else(String::new, |who| who.name);
            let label = trust_view::words::block(&name);
            Item::new("chat-menu-block", "ban", &label, press, *theme)
        }
    }
}

fn act(
    action: Action,
    menu: &Menu,
    chat: &mut Conversation,
    window: &mut Window,
    cx: &mut Context<Conversation>,
) {
    let (pane, seq, from) = (menu.pane, menu.seq, menu.spot());
    match action {
        Action::CopyQuote => chat.copy_quote(seq, cx),
        Action::Quote => chat.quote_message(pane, seq, window, cx),
        Action::Reply => chat.reply_in_thread(chat.in_thread(pane, seq), cx),
        Action::React => chat.open_menu(pane, seq, Mode::Reactions, from, window, cx),
        Action::Proof => chat.open_menu(pane, seq, Mode::Proof, from, window, cx),
        Action::WhoCanEdit => chat.who_can_edit(pane, seq, cx),
        Action::Save => {
            chat.close_menu();
            chat.toggle_saved(seq, cx);
        }
        Action::Edit => chat.open_menu(pane, seq, Mode::Editing, from, window, cx),
        Action::Delete => chat.open_menu(pane, seq, Mode::Delete, from, window, cx),
        Action::Report => chat.report(pane, seq, window, cx),
        Action::Block => chat.block(pane, seq, window, cx),
        Action::CopyText => {
            let text = text_of(chat, pane, seq);
            chat.close_menu();
            if let Some(text) = text {
                chat.copy_text(text, &words::MESSAGE_TEXT, cx);
            }
        }
        Action::CopyLink => {
            if let Some(link) = chat.link_to_copy(pane, seq) {
                chat.copy_link(link, cx);
            }
        }
        Action::CopyMessageLink => {
            let link = chat.message_link(seq);
            chat.close_menu();
            match link {
                Some(link) => chat.copy_text(link, &words::MESSAGE_LINK, cx),
                None => cx.host().log("no message link: the session names no chain"),
            }
        }
        Action::CopyImage => {
            if let Some(file) = chat.picture_to_copy(pane, seq) {
                chat.copy_picture(file, cx);
            }
        }
        Action::AttachAgain => chat.attach_from(pane, seq, window, cx),
    }
}

fn text_of(chat: &Conversation, pane: Pane, seq: u64) -> Option<String> {
    let messages = chat.messages(pane);
    let message = messages.iter().find(|message| message.seq == seq)?;
    (!message.deleted && !message.body.is_empty()).then(|| chat.text_of(message))
}

pub(super) fn delete_track(
    chat: &Conversation,
    (id, acting): (&str, bool),
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
    act: fn(&mut Conversation, &mut Context<Conversation>),
) -> AnyElement {
    let says = design::Says {
        slide: words::SLIDE_TO_DELETE.said(),
        done: words::DELETING.said(),
        glyph: "trash",
    };
    design::slide_to(
        id,
        says,
        (chat.slid, acting),
        ladder,
        theme,
        cx,
        |chat| &mut chat.slid,
        move |chat, _, cx| act(chat, cx),
    )
}

pub(super) fn delete_asked(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let sent = chat.menu.as_ref().is_some_and(|menu| menu.sent);
    let of = (CONFIRM_DELETE, sent);
    delete_track(chat, of, cx, theme, ladder, Conversation::delete_armed)
}

fn delete(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let cancel = cx.listener(|chat, _: &ClickEvent, _, cx| {
        chat.close_menu();
        cx.notify();
    });
    let track = delete_asked(chat, cx, theme, ladder);
    let cancel = design::button(CANCEL_DELETE, words::CANCEL, ladder, theme, cancel)
        .kind(design::Kind::Quiet);
    div()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .p(design::space::MD)
        .child(
            div()
                .text_type(design::text::BODY)
                .child(words::DELETE_QUESTION),
        )
        .child(
            div()
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(words::DELETE_LEAVES),
        )
        .child(design::slide_verbs(track, cancel, ladder).mt(design::space::SM))
        .into_any_element()
}

fn menu_size(items: &[Action]) -> (f32, f32) {
    let n = items.len() as f32;
    let rule = rule_at(items).map_or(0., |_| RULE + ROW_GAP);
    let rows = n * ROW + (n - 1.).max(0.) * ROW_GAP;
    (220., MENU_INSET * 2. + rows + rule)
}
#[derive(IntoElement)]
struct Item {
    id: ElementId,
    role: Role,
    active: bool,
    icon: Option<String>,
    label: String,
    press: Option<Press>,
    made_by: Option<(design::Items, usize)>,
    shortcut: Option<Shortcut>,
    theme: Theme,
    fg: Hsla,
    bg: Hsla,
}
impl Item {
    fn new(
        id: impl Into<ElementId>,
        icon: &str,
        label: &str,
        press: Option<Press>,
        theme: Theme,
    ) -> Self {
        Self::toned(id, label, press, theme, theme.foreground, theme.background).icon(icon)
    }
    fn icon(mut self, icon: &str) -> Self {
        self.icon = Some(icon.into());
        self
    }
    fn text(id: impl Into<ElementId>, label: &str, press: Option<Press>, theme: Theme) -> Self {
        Self::toned(id, label, press, theme, theme.foreground, theme.surface)
    }
    fn toned(
        id: impl Into<ElementId>,
        label: &str,
        press: Option<Press>,
        theme: Theme,
        fg: Hsla,
        bg: Hsla,
    ) -> Self {
        Self {
            id: id.into(),
            role: Role::Button,
            active: false,
            icon: None,
            shortcut: None,
            label: label.into(),
            press,
            made_by: None,
            theme,
            fg,
            bg,
        }
    }
}
impl RenderOnce for Item {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let enabled = self.press.is_some() || self.made_by.is_some();
        let color = if enabled { self.fg } else { self.theme.muted };
        let mut row = div()
            .id(self.id)
            .w_full()
            .h(px(ROW))
            .px(design::space::SM)
            .flex()
            .items_center()
            .gap(design::space::SM)
            .bg(self.bg)
            .text_color(color)
            .role(self.role)
            .aria_label(self.label.clone())
            .aria_disabled(!enabled);
        if let Some(icon) = self.icon {
            row = row.child(
                div()
                    .w(px(ICON_W))
                    .h(px(ROW))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(design::icon(&icon, design::rem(16.)).text_color(color)),
            );
        }
        row = row
            .when(self.active, |row| row.bg(self.theme.surface_raised))
            .child(div().whitespace_nowrap().child(self.label))
            .when_some(
                self.shortcut.and_then(|shortcut| shortcut.said(cx)),
                |row, key| {
                    row.aria_keyshortcuts(key.clone()).child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .text_right()
                            .text_type(design::text::SECONDARY)
                            .text_color(self.theme.muted)
                            .child(key),
                    )
                },
            );
        match (self.made_by, self.press) {
            (Some((items, index)), _) => {
                let row = row.active(|s| s.bg(self.theme.accent_soft));
                items.item(index, row, self.role).into_any_element()
            }
            (None, Some(press)) => row
                .focusable()
                .hover(|s| s.bg(self.theme.surface_raised))
                .active(|s| s.bg(self.theme.accent_soft))
                .on_click(press)
                .into_any_element(),
            (None, None) => row.into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Spot;

    #[test]
    fn menu_and_picker_dimensions() {
        let at = |mode| Menu::new(Pane::Timeline, 1, mode, Spot::Window((617., 449.)));
        let sized = |mode, items: &[Action]| {
            let (spot, size) = popup_geometry(&at(mode), items).expect("a popup");
            assert_eq!(spot, (617., 449.));
            size
        };
        let three = [Action::Reply, Action::Edit, Action::Delete];
        let ruled = [Action::Reply, Action::Edit, Action::Report];
        let of = |items| sized(Mode::More, items).unwrap();
        assert_eq!(of(&three).0, of(&three[..2]).0, "one width");
        assert!(of(&three).1 > of(&three[..2]).1, "a row more is taller");
        assert!(of(&ruled).1 > of(&three).1, "a rule takes its own height");
        assert_eq!(of(&ruled[2..]), of(&three[2..]), "no rule over the first");
        assert_eq!(sized(Mode::Reactions, &[]), Some(picker_size()));
        assert_eq!(sized(Mode::Delete, &[]), None);
        for mode in [Mode::Toolbar, Mode::Editing] {
            assert_eq!(popup_geometry(&at(mode), &[]), None);
        }
    }
}
