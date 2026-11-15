//! Message cards and their native GPUI actions.

use view::Rems;
use view::accesskit::Action;
use view::prelude::*;
use view::{Div, FontStyle, FontWeight, HighlightStyle, Stateful, UnderlineStyle};

use crate::asks::Shown;
use crate::message::{ChatMessage, SpanStyle, SystemLine};
use crate::proposals::{Pressed, Read};
use crate::ui::badge;
use crate::{Chat, Control, Mode, Pane};
use chat::view::Names;
use chat::{Block, Principal, Span};
mod controls;
pub(crate) mod rich;
use crate::copy_picture::Holder;
use crate::find::Found;
use crate::markup::{Piece, opens, pieces};
use crate::words;
use controls::{Face, action_button, reaction_button, replies_button};
use rich::rich_line;
use view::design::Ladder;

const PENDING_OPACITY: f32 = 0.5;
const LIST_MARKER: Pixels = px(16.);

#[derive(PartialEq)]
pub(crate) struct RowDeps {
    pub message: ChatMessage,
    pub pane: Pane,
    pub active: Option<usize>,
    pub seen: Seen,
    pub shared: std::rc::Rc<Shared>,
    pub ladder: Ladder,
    // its author's face (`Faces::dep`)
    pub face: Option<(Option<abi::BlobId>, bool)>,
}

#[derive(PartialEq)]
pub(crate) struct Seen {
    pointed: crate::state::Pointed,
    ranged: bool,
    saved: bool,
    delivery: Option<chat::PeerDelivery>,
    reactors: Option<std::collections::BTreeMap<String, Vec<Principal>>>,
    files: Vec<FileSeen>,
    answering: Vec<String>,
    ask: Option<Shown>,
    proposal: Option<(Read, Option<Pressed>)>,
    armored: Option<crate::armored::Card>,
    working: Option<String>,
    current_find: bool,
    diagnostics: Option<String>,
    focused: bool,
    specs: u64,
    quotes: Vec<Option<chat::MsgRow>>,
    links: Vec<Option<u64>>,
    code_cards: (Vec<Option<crate::code_cards::Read>>, Vec<String>),
    canvases: Vec<Option<crate::canvas_cards::Read>>,
    fold: crate::folds::Fold,
    opened: Vec<String>,
}

#[derive(PartialEq)]
struct FileSeen {
    shown: Option<(Option<crate::attach::Picture>, bool, bool)>,
    unread: Option<crate::attach::Unread>,
    opening: bool,
    playing: bool,
    sound_refused: Option<String>,
    watching_paused: Option<bool>,
    watch_refused: Option<String>,
    host_plays_videos: bool,
}

impl Seen {
    pub(crate) fn of(chat: &Chat, pane: Pane, message: &ChatMessage) -> Self {
        let seq = message.seq;
        Self {
            pointed: chat.pointed((pane, seq)),
            ranged: chat.copy.is_some_and(|range| range.holds(pane, seq)),
            saved: chat.is_saved(seq),
            delivery: chat.delivery_of(message).cloned(),
            reactors: chat
                .room
                .as_ref()
                .and_then(|room| room.reactors.get(&seq))
                .cloned(),
            files: chat::every_block(&message.blocks)
                .filter_map(|block| match block {
                    Block::Attachment(file) => Some(file),
                    _ => None,
                })
                .map(|file| {
                    let key = (file.path.clone(), file.snapshot);
                    let shown = chat.shown_files.get(&key).map(|shown| {
                        let text = shown.text.is_some();
                        (shown.picture.clone(), shown.chunks.is_some(), text)
                    });
                    let unread = chat.unread_files.get(&key).map(|(_, unread)| *unread);
                    let opening = chat
                        .opening
                        .as_ref()
                        .is_some_and(|opening| opening.key == key);
                    let playing = chat
                        .playing
                        .as_ref()
                        .is_some_and(|playing| playing.key == key);
                    let sound_refused = chat
                        .sound_refused
                        .as_ref()
                        .filter(|(refused, _)| *refused == key)
                        .map(|(_, sentence)| sentence.clone());
                    let watching_paused = chat
                        .watching
                        .as_ref()
                        .filter(|watching| watching.key == key)
                        .map(|watching| watching.paused);
                    let watch_refused = chat.watch_refused.get(&key).cloned();
                    FileSeen {
                        shown,
                        unread,
                        opening,
                        playing,
                        sound_refused,
                        watching_paused,
                        watch_refused,
                        host_plays_videos: chat.host_plays_videos,
                    }
                })
                .collect(),
            answering: answering_under(chat, pane, seq),
            ask: chat.ask_shown(message),
            proposal: chat.proposal(message),
            armored: chat.armor_card(message),
            working: crate::activity::under(chat, pane, message),
            diagnostics: chat.post_debug_line(message),
            current_find: chat.find_current() == Some(seq),
            focused: chat.message_focused(pane, seq),
            specs: crate::specs::revision(chat, &message.id),
            quotes: chat.quotes_seen(&message.blocks),
            links: crate::previews::bare_links(&message.blocks)
                .into_iter()
                .map(|link| chat.link_seen(link))
                .collect(),
            code_cards: chat.code_cards_seen(&message.id, &message.blocks),
            canvases: chat.canvases_seen(&message.blocks),
            fold: chat.fold_of(pane, message),
            opened: chat.opened_under(&format!("chat-message-{}-", message.id)),
        }
    }
}

// who is answering under a message, as the channel draws it on the message's reply row
fn answering_under(chat: &Chat, pane: Pane, seq: u64) -> Vec<String> {
    match pane {
        Pane::Timeline => chat.answering_under(seq),
        Pane::Thread => Vec::new(),
    }
}

#[derive(PartialEq)]
pub(crate) struct Shared {
    names: Option<Names>,
    writable: bool,
    chain: String,
    room: String,
    find_terms: Vec<String>,
    custom: crate::custom::Custom,
}

impl Shared {
    pub(crate) fn of(chat: &Chat) -> std::rc::Rc<Self> {
        std::rc::Rc::new(Self {
            names: chat.names.ready().cloned(),
            writable: chat.may_write(),
            chain: chat.session.chain_id.clone(),
            room: chat.room_id(),
            find_terms: chat.find_terms().to_vec(),
            custom: chat.custom.clone(),
        })
    }
}
const STRIP_OVERHANG: Rems = design::rem(13.);
const RUN_GAP: Rems = design::space::SM;

struct Cells {
    active: Option<usize>,
    controls: Vec<Control>,
}

impl Cells {
    fn push(&mut self, control: Control) -> bool {
        self.controls.push(control);
        self.active == Some(self.controls.len())
    }
}

pub fn card(
    chat: &Chat,
    message: ChatMessage,
    pane: Pane,
    active: Option<usize>,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> (AnyElement, Vec<Control>) {
    let id = message.id.clone();
    let seq = message.seq;
    let press = press(pane, seq, cx);
    let mut cells = Cells {
        active,
        controls: Vec::new(),
    };
    let pointed = chat.pointed((pane, seq));
    let clicked = pointed == crate::state::Pointed::Clicked && !message.deleted && seq > 0;
    let ranged = !message.deleted && chat.copy.is_some_and(|range| range.holds(pane, seq));
    let focused = chat.message_focused(pane, seq);
    let accented = clicked || focused;
    let message_cell = div()
        .id(format!("chat-message-{id}"))
        .absolute()
        .inset_0()
        .role(view::Role::GridCell)
        .aria_label(format!("{}: {}", message.author, message.body))
        .when(cells.active == Some(0), |cell| {
            cell.aria_active_descendant()
        })
        .on_click(press);
    let picture = message
        .from
        .account()
        .and_then(|account| chat.faces.of(account, cx));
    let is_current_find = seq > 0 && chat.find_current() == Some(seq);
    let raised = ranged || pointed == crate::state::Pointed::Hover || is_current_find;
    let card = div()
        .id(format!("chat-message-{id}-card"))
        .relative()
        .flex()
        .gap(design::space::MD)
        .px_4()
        .pt(if message.show_author {
            design::space::XXS
        } else {
            design::space::HAIR
        })
        .pb(design::space::HAIR)
        .bg(if accented {
            theme.accent_soft
        } else if raised {
            theme.surface_raised
        } else {
            theme.background
        })
        .when(message.pending, |card| card.opacity(PENDING_OPACITY))
        .child(message_cell)
        .child(avatar(&message, picture, pane, &mut cells, cx, theme))
        .child(content(
            chat,
            message.clone(),
            pane,
            &mut cells,
            cx,
            theme,
            ladder,
        ));
    let strip = (!message.pending && !message.deleted && pointed != crate::state::Pointed::Rest)
        .then(|| action_strip(chat, &message, pane, &mut cells, cx, theme));
    let body = div()
        .id(format!("chat-message-{id}-body"))
        .relative()
        .w_full()
        .pt(gap(&message))
        .child(card)
        .children(strip);
    (body.into_any_element(), cells.controls)
}

pub fn row(
    chat: &Chat,
    message: &ChatMessage,
    pane: Pane,
    set: (usize, usize),
    body: AnyElement,
    cx: &mut Context<Chat>,
) -> AnyElement {
    let (id, seq) = (&message.id, message.seq);
    let focused = chat.message_focused(pane, seq);
    let mut row = div()
        .id(format!("chat-message-{id}-row"))
        .relative()
        .w_full()
        .on_hover(hovers((pane, seq), false, cx))
        .role(view::Role::Row)
        .when(focused, |row| row.aria_description("Linked message"))
        .aria_label(format!(
            "Select message, shows its actions: {}: {}",
            message.author, message.body
        ))
        .aria_position_in_set(set.0)
        .aria_size_of_set(set.1)
        .child(body);
    if !message.pending && !message.deleted && seq > 0 {
        row = pointed(row, pane, seq, message.rev, cx);
    }
    row.into_any_element()
}

fn pointed(
    row: Stateful<Div>,
    pane: Pane,
    seq: u64,
    rev: u32,
    cx: &mut Context<Chat>,
) -> Stateful<Div> {
    let open = cx.listener(move |chat, event: &MouseDownEvent, window, cx| {
        chat.layout.press = (event.position.x.into(), event.position.y.into());
        chat.open_menu(pane, seq, rev, Mode::More, window, cx);
        chat.menu_at_pointer = chat
            .menu
            .as_ref()
            .is_some_and(|menu| menu.seq == seq && menu.mode == Mode::More);
        cx.notify();
    });
    let show = cx.listener(move |chat, _: &(), window, cx| {
        chat.layout.press = chat.key_spot(pane);
        chat.open_menu(pane, seq, rev, Mode::More, window, cx);
        cx.notify();
    });
    row.on_mouse_down(MouseButton::Right, open)
        .on_a11y_action(Action::ShowContextMenu, move |_, window, app| {
            show(&(), window, app)
        })
}

fn gap(message: &ChatMessage) -> Rems {
    match message.show_author {
        true => RUN_GAP,
        false => Rems(0.),
    }
}

pub(crate) fn acts(
    pane: Pane,
    seq: u64,
    rev: u32,
    control: Control,
    cx: &mut Context<Chat>,
) -> impl Fn(&ClickEvent, &mut Window, &mut view::App) + 'static {
    cx.listener(move |chat, event: &ClickEvent, window, cx| {
        let position = event.position();
        chat.layout.press = (position.x.into(), position.y.into());
        cx.notify();
        chat.act(pane, seq, rev, control.clone(), window, cx);
    })
}

fn press(
    pane: Pane,
    seq: u64,
    cx: &mut Context<Chat>,
) -> impl Fn(&ClickEvent, &mut Window, &mut view::App) + 'static {
    cx.listener(move |chat, event: &ClickEvent, _window, cx| {
        let position = event.position();
        let at = (position.x.into(), position.y.into());
        cx.notify();
        chat.layout.press = at;
        chat.press_message(pane, seq, event.modifiers().shift);
    })
}

fn hovers(
    key: (Pane, u64),
    strip: bool,
    cx: &mut Context<Chat>,
) -> impl Fn(&bool, &mut Window, &mut view::App) + 'static {
    let at = Some(crate::state::Hovered { key, strip });
    cx.listener(move |chat, over: &bool, _window, cx| {
        if *over && chat.hovered != at {
            chat.hovered = at;
            cx.notify();
        } else if !*over && chat.hovered == at {
            chat.hovered = None;
            cx.notify();
        }
    })
}

fn cell(control_id: &str, enabled: bool, control: impl IntoElement) -> AnyElement {
    div()
        .id(format!("{control_id}-cell"))
        .role(view::Role::GridCell)
        .when(!enabled, |cell| cell.aria_disabled(true))
        .child(control)
        .into_any_element()
}

fn avatar(
    message: &ChatMessage,
    picture: Option<std::sync::Arc<view::Image>>,
    pane: Pane,
    cells: &mut Cells,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> AnyElement {
    if !message.show_author {
        return div()
            .w_7()
            .h(design::space::XXS)
            .flex_shrink_0()
            .into_any_element();
    }
    let id = format!("chat-message-{}-avatar", message.id);
    let face = div()
        .id(id.clone())
        .size_7()
        .flex()
        .items_center()
        .justify_center()
        .rounded(design::space::XS)
        .bg(theme.surface_raised)
        .text_color(theme.muted)
        .font_weight(view::FontWeight::SEMIBOLD)
        .text_size(design::text::CAPTION);
    let face = match message.agent {
        true => design::agent_tint(face, picture.is_some(), theme),
        false => face,
    };
    let face = match picture {
        Some(picture) => {
            let initial = message.initial.clone();
            let fallback = move || div().child(initial.clone()).into_any_element();
            face.child(
                img(picture)
                    .size_full()
                    .rounded(design::space::XS)
                    .object_fit(ObjectFit::Cover)
                    .with_fallback(fallback),
            )
        }
        None => face.child(message.initial.clone()),
    };
    let Principal::Account(account) = message.from else {
        return face.into_any_element();
    };
    let control = Control::Profile(account);
    let active = cells.push(control.clone());
    let open = acts(pane, message.seq, message.rev, control, cx);
    let (label, role) = match message.agent {
        true => (
            format!("Open {}’s card", message.author),
            view::Role::Button,
        ),
        false => (
            format!("Open {}’s profile", message.author),
            view::Role::Link,
        ),
    };
    let face = face
        .cursor_pointer()
        .aria_label(label)
        .on_click(open)
        .consumes_click();
    cell(&id, true, design::item(face, role, active))
}

// the face over a draft, as a post's author wears it, with nothing to press
pub(super) fn still_face(
    chat: &Chat,
    author: &Principal,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> AnyElement {
    let agent = crate::ui::answering::agent(chat, author);
    let initial = design::initial(&crate::ui::answering::name(chat, author));
    let picture = author
        .account()
        .and_then(|account| chat.faces.of(account, cx));
    let face = div()
        .size_7()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(design::space::XS)
        .bg(theme.surface_raised)
        .text_color(theme.muted)
        .font_weight(view::FontWeight::SEMIBOLD)
        .text_size(design::text::CAPTION);
    let face = match agent {
        true => design::agent_tint(face, picture.is_some(), theme),
        false => face,
    };
    match picture {
        Some(picture) => face
            .child(
                img(picture)
                    .size_full()
                    .rounded(design::space::XS)
                    .object_fit(ObjectFit::Cover),
            )
            .into_any_element(),
        None => face.child(initial).into_any_element(),
    }
}

fn action_strip(
    chat: &Chat,
    message: &ChatMessage,
    pane: Pane,
    cells: &mut Cells,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> AnyElement {
    let (id, seq) = (&message.id, message.seq);
    let rev = message.rev;
    let reacts = chat.offered(pane, seq).react;
    let strip_hover = hovers((pane, seq), true, cx);
    let actions = div()
        .id(format!("chat-message-{id}-actions"))
        .absolute()
        .right_2()
        .top(gap(message) - STRIP_OVERHANG)
        .flex()
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
        .block_mouse_except_scroll()
        .on_hover(strip_hover);
    let cell = |button: AnyElement, key: &str, enabled: bool| {
        cell(&format!("chat-message-{id}-{key}"), enabled, button)
    };
    let thread = (pane == Pane::Timeline && message.reply_count == 0).then(|| {
        let active = cells.push(Control::Thread);
        let open = acts(pane, seq, rev, Control::Thread, cx);
        let id = format!("chat-message-{id}-thread");
        cell(
            action_button(id, "💬", "Open thread", theme, true, active, open).into_any_element(),
            "thread",
            true,
        )
    });
    let thumbs = reacts && cells.push(Control::ThumbsUp);
    let react = reacts && cells.push(Control::React);
    let saves = chat.may_save(pane, seq);
    let save = saves && cells.push(Control::Save);
    let (glyph, says) = match chat.is_saved(seq) {
        true => ("bookmark-check", words::REMOVE_FROM_SAVED),
        false => ("bookmark", words::SAVE_MESSAGE),
    };
    let more = cells.push(Control::More);
    actions
        .children(thread)
        .child(cell(
            action_button(
                format!("chat-message-{id}-thumbs-up"),
                "👍",
                "React with 👍",
                theme,
                reacts,
                thumbs,
                acts(pane, seq, rev, Control::ThumbsUp, cx),
            )
            .into_any_element(),
            "thumbs-up",
            reacts,
        ))
        .child(cell(
            action_button(
                format!("chat-message-{id}-react"),
                "😀",
                "Manage reactions",
                theme,
                reacts,
                react,
                acts(pane, seq, rev, Control::React, cx),
            )
            .into_any_element(),
            "react",
            reacts,
        ))
        .when(saves, |actions| {
            actions.child(cell(
                action_button(
                    format!("chat-message-{id}-save"),
                    design::icon(glyph, design::POINTER.icon_row),
                    says,
                    theme,
                    true,
                    save,
                    acts(pane, seq, rev, Control::Save, cx),
                )
                .into_any_element(),
                "save",
                true,
            ))
        })
        .child(cell(
            action_button(
                format!("chat-message-{id}-more"),
                "⋯",
                "More message actions",
                theme,
                true,
                more,
                acts(pane, seq, rev, Control::More, cx),
            )
            .into_any_element(),
            "more",
            true,
        ))
        .into_any_element()
}

fn content(
    chat: &Chat,
    message: ChatMessage,
    pane: Pane,
    cells: &mut Cells,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let header = match message.show_author {
        true => Some(header(
            &message,
            chat.is_saved(message.seq),
            cells,
            theme,
            ladder,
        )),
        false => None,
    };
    let blocks = blocks(chat, &message, pane, cells, cx, theme);
    let blocks = match message.system.is_some() {
        true => blocks.into_iter().map(|(_, block)| block).collect(),
        false => {
            let column = || div().flex().flex_col().gap_1();
            vec![crate::folds::body(chat, pane, &message, blocks, column, cx)]
        }
    };
    let link_cards = crate::ui::link_card::cards(chat, &message, theme, ladder);
    let fold = fold_control(chat, &message, pane, cells, cx, theme, ladder);
    let ask = ask_controls(chat, &message, pane, cells, cx, theme, ladder);
    let working = crate::activity::draw_under(chat, pane, &message, theme, ladder);
    let reactions = match message.reactions.is_empty() {
        true => None,
        false => Some(reactions(chat, &message, pane, cells, cx, theme)),
    };
    let answering = answering_under(chat, pane, message.seq);
    let replies = replies(&message, pane, &answering, cells, cx, theme);
    div()
        .id(format!("chat-message-{}-contents", message.id))
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap_1()
        .children(header)
        .children(crate::post_debug::draw(chat, &message, theme, ladder))
        .children(blocks)
        .children(link_cards)
        .children(fold)
        .children(edited_mark(&message, theme))
        .children(delivery_mark(chat, &message, theme))
        .children(ask)
        .children(working)
        .children(reactions)
        .children(replies)
        .into_any_element()
}

fn ask_controls(
    chat: &Chat,
    message: &ChatMessage,
    pane: Pane,
    cells: &mut Cells,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let id = format!("chat-message-{}-ask", message.id);
    let ask = match chat.ask_shown(message)? {
        Shown::Open(ask) => ask,
        Shown::Answered(option) => {
            let said = div()
                .id(id)
                .text_size(design::text::CAPTION)
                .text_color(theme.muted)
                .child(words::answered(option.as_deref()));
            return Some(said.into_any_element());
        }
    };
    if let Some(card) = proposal_controls(chat, message, pane, cells, cx, theme, ladder) {
        return Some(card);
    }
    let (seq, rev) = (message.seq, message.rev);
    let mut row = div().id(id.clone()).flex().flex_wrap().gap_1().pt_1();
    for (at, choice) in ask.options.iter().enumerate() {
        let default = Some(at) == ask.default;
        let control = Control::Pick(at);
        let active = cells.push(control.clone());
        let pick = format!("{id}-{}", at + 1);
        let kind = match default {
            true => design::Kind::Primary,
            false => design::Kind::Outline,
        };
        let label = words::ask_option(&choice.label, default);
        let click = acts(pane, seq, rev, control, cx);
        let button = design::button(pick.clone(), label, ladder, theme, click)
            .kind(kind)
            .small()
            .item(active);
        row = row.child(cell(&pick, true, button));
    }
    let active = cells.push(Control::Other);
    let other = format!("{id}-other");
    let click = acts(pane, seq, rev, Control::Other, cx);
    let button = design::button(other.clone(), words::OTHER_ANSWER, ladder, theme, click)
        .kind(design::Kind::Quiet)
        .small()
        .item(active);
    row = row.child(cell(&other, true, button));
    Some(row.into_any_element())
}

fn proposal_controls(
    chat: &Chat,
    message: &ChatMessage,
    pane: Pane,
    cells: &mut Cells,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let proposal = chat.proposal(message)?;
    let id = format!("chat-message-{}-proposal", message.id);
    let (seq, rev) = (message.seq, message.rev);
    let sending = proposal.1 == Some(Pressed::Sending);
    let sent = matches!(proposal.1, Some(Pressed::Sent(_)));
    let readable = matches!(proposal.0, Read::Op { .. });
    let approvable = readable && !sent;
    let declinable = !sending && !sent;
    let mut verbs = div().flex().flex_wrap().gap_1();
    if approvable {
        let active = cells.push(Control::Approve);
        let approve = format!("{id}-approve");
        let click = acts(pane, seq, rev, Control::Approve, cx);
        let button = design::button(approve.clone(), words::APPROVE, ladder, theme, click)
            .kind(design::Kind::Primary)
            .small()
            .busy(sending)
            .item(active);
        verbs = verbs.child(cell(&approve, !sending, button));
    }
    if sent {
        let active = cells.push(Control::PostOutcome);
        let post = format!("{id}-post");
        let click = acts(pane, seq, rev, Control::PostOutcome, cx);
        let button = design::button(post.clone(), words::POST_OUTCOME, ladder, theme, click)
            .kind(design::Kind::Primary)
            .small()
            .item(active);
        verbs = verbs.child(cell(&post, true, button));
    }
    if declinable {
        let active = cells.push(Control::Decline);
        let decline = format!("{id}-decline");
        let click = acts(pane, seq, rev, Control::Decline, cx);
        let button = design::button(decline.clone(), words::DECLINE, ladder, theme, click)
            .kind(design::Kind::Outline)
            .small()
            .item(active);
        verbs = verbs.child(cell(&decline, true, button));
    }
    let verbs = verbs.into_any_element();
    let card = crate::ui::proposal::card(chat, &id, message, &proposal, verbs, theme, ladder);
    Some(card)
}

fn fold_control(
    chat: &Chat,
    message: &ChatMessage,
    pane: Pane,
    cells: &mut Cells,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let said = crate::folds::toggle(chat, pane, message)?;
    let id = format!("chat-message-{}-fold-toggle", message.id);
    let control = Control::Fold(message.id.clone());
    let active = cells.push(control.clone());
    let click = acts(pane, message.seq, message.rev, control, cx);
    let button = design::button(id.clone(), said, ladder, theme, click)
        .kind(design::Kind::Quiet)
        .small()
        .item(active);
    Some(
        div()
            .flex()
            .child(cell(&id, true, button))
            .into_any_element(),
    )
}

fn blocks(
    chat: &Chat,
    message: &ChatMessage,
    pane: Pane,
    cells: &mut Cells,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> Vec<(bool, AnyElement)> {
    if let Some(post) = &message.system {
        return vec![(false, program_post(chat, message, post, cells, cx, theme))];
    }
    if let Some(line) = crate::ui::join::line(message, theme, &design::POINTER) {
        return vec![(false, line)];
    }
    if let Some(card) = crate::ui::armored::card(chat, message, cx, theme, &design::POINTER) {
        return vec![(false, card)];
    }
    if message.blocks.is_empty() {
        let text = div()
            .id(format!("chat-message-{}-text", message.id))
            .cursor_text()
            .child(message.body.clone());
        return vec![(true, text.into_any_element())];
    }
    let key = format!("chat-message-{}", message.id);
    let found = Found::of(chat, message, theme);
    found_drawn(
        chat,
        &key,
        &message.blocks,
        Whose {
            author: Some(&message.from),
            holder: crate::copy_picture::holder(pane, message),
        },
        &found,
        cx,
        theme,
    )
}

#[derive(Clone, Copy)]
pub(crate) struct Whose<'a> {
    pub(crate) author: Option<&'a Principal>,
    pub(crate) holder: Option<Holder>,
}

pub(crate) fn drawn(
    chat: &Chat,
    key: &str,
    blocks: &[Block],
    author: Option<&Principal>,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> Vec<AnyElement> {
    let whose = Whose {
        author,
        holder: None,
    };
    found_drawn(chat, key, blocks, whose, &Found::default(), cx, theme)
        .into_iter()
        .map(|(_, block)| block)
        .collect()
}

fn found_drawn(
    chat: &Chat,
    key: &str,
    blocks: &[Block],
    whose: Whose<'_>,
    found: &Found,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> Vec<(bool, AnyElement)> {
    let empty = Names::empty();
    let names = chat.names.ready().unwrap_or(&empty);
    let sites = |file: &chat::message::Attachment| chat.holds_a_site(file);
    let depths = chat::list_depths(blocks);
    pieces(blocks, names, &chat.session.chain_id, whose.author, &sites)
        .into_iter()
        .map(|(index, piece)| {
            let folds = piece.folds(chat);
            let drawn = piece_view(chat, (key, index), piece, whose, found, cx, theme);
            (folds, nested(key, index, depths[index], drawn))
        })
        .collect()
}

fn nested(key: &str, index: usize, depth: usize, drawn: AnyElement) -> AnyElement {
    if depth == 0 {
        return drawn;
    }
    div()
        .id(format!("{key}-block-{index}-nested"))
        .flex()
        .gap_2()
        .children((0..depth).map(|_| div().w(LIST_MARKER).flex_none()))
        .child(div().flex_1().min_w(px(0.)).child(drawn))
        .into_any_element()
}

fn piece_view(
    chat: &Chat,
    (key, index): (&str, usize),
    piece: Piece<'_>,
    whose: Whose<'_>,
    found: &Found,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> AnyElement {
    match piece {
        Piece::Chat(block) => {
            let key = format!("{key}-block-{index}");
            block_view(chat, key, block, found, whose, cx, theme)
        }
        Piece::Gallery(files) => crate::ui::attachment::gallery::view(
            chat,
            format!("{key}-gallery"),
            &files,
            whose.holder,
            cx,
            theme,
            &design::POINTER,
        ),
        Piece::Artifact(link) => artifact(format!("{key}-block-{index}"), link)
            .w_full()
            .into_any_element(),
        Piece::Site(link) => artifact(format!("{key}-block-{index}-page"), link)
            .w_full()
            .into_any_element(),
        Piece::Linked(link, n) => artifact(format!("{key}-block-{index}-link-{n}"), link)
            .w_full()
            .into_any_element(),
        Piece::Code(url, link, n) => crate::code_cards::card(
            chat,
            &format!("{key}-block-{index}-code-{n}"),
            (url.as_str(), &link),
            false,
            cx,
            (theme, &design::POINTER),
        ),
        Piece::Canvas(url, n) => crate::canvas_cards::card(
            chat,
            &format!("{key}-block-{index}-canvas-{n}"),
            &url,
            cx,
            theme,
        ),
        Piece::Spec(source) => crate::specs::draw(
            chat,
            &format!("{key}-block-{index}"),
            source,
            &design::POINTER,
            theme,
            cx,
        ),
        Piece::Markdown(block) => {
            let key = format!("{key}-block-{index}");
            div()
                .cursor_text()
                .child(markdown::desktop::block(&key, &block, theme, &opens(cx)))
                .into_any_element()
        }
    }
}

fn delivery_mark(chat: &Chat, message: &ChatMessage, theme: &Theme) -> Option<AnyElement> {
    let delivery = chat.delivery_of(message)?;
    let mark = div()
        .id(format!("chat-message-{}-delivery", message.id))
        .text_size(design::text::CAPTION)
        .text_color(theme.muted)
        .child(words::delivery(delivery));
    Some(mark.into_any_element())
}

fn edited_mark(message: &ChatMessage, theme: &Theme) -> Option<AnyElement> {
    message.edited.then(|| {
        div()
            .text_size(design::text::CAPTION)
            .text_color(theme.muted)
            .child(words::EDITED)
            .into_any_element()
    })
}

fn replies(
    message: &ChatMessage,
    pane: Pane,
    answering: &[String],
    cells: &mut Cells,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> Option<AnyElement> {
    let mark = crate::ui::answering::mark(&message.id, answering, theme)
        .map(|mark| mark.text_size(design::text::CAPTION));
    let shown_from_its_thread = pane == Pane::Timeline && message.thread.is_some();
    if shown_from_its_thread {
        let active = cells.push(Control::Replies);
        let open = acts(pane, message.seq, message.rev, Control::Replies, cx);
        let id = format!("chat-message-{}-in-thread", message.id);
        let said = words::IN_A_THREAD.to_owned();
        let button = replies_button(id.clone(), said, theme, active, open);
        let link = div().flex().items_center().gap_2().pt_1();
        return Some(link.child(cell(&id, true, button)).into_any_element());
    }
    if message.reply_count == 0 {
        return mark.map(|mark| div().flex().pt_1().child(mark).into_any_element());
    }
    if pane == Pane::Timeline {
        let active = cells.push(Control::Replies);
        let open = acts(pane, message.seq, message.rev, Control::Replies, cx);
        let id = format!("chat-message-{}-replies", message.id);
        let replies = design::plural(message.reply_count, "reply", "replies");
        let button = replies_button(id.clone(), replies, theme, active, open);
        return Some(
            div()
                .flex()
                .items_center()
                .gap_2()
                .pt_1()
                .child(cell(&id, true, button))
                .children(mark)
                .into_any_element(),
        );
    }
    let separator = div()
        .id(format!("chat-message-{}-reply-separator", message.id))
        .flex()
        .items_center()
        .gap_2()
        .pt_1()
        .child(
            div()
                .text_size(design::text::CAPTION)
                .text_color(theme.muted)
                .child(design::plural(message.reply_count, "reply", "replies")),
        )
        .child(div().h(px(1.)).flex_1().bg(theme.border));
    Some(separator.into_any_element())
}

fn header(
    message: &ChatMessage,
    saved: bool,
    cells: &mut Cells,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let mut header = div()
        .id(format!("chat-message-{}-header", message.id))
        .flex()
        .items_center()
        .gap_1()
        .child(
            div()
                .text_size(design::text::BODY)
                .font_weight(view::FontWeight::MEDIUM)
                .child(message.author.clone()),
        );
    if let Some(origin) = crate::origins::draw(message, theme, ladder) {
        header = header.child(origin);
    }
    if let Some(label) = &message.badge {
        let (foreground, background) = match message.agent {
            true => (theme.agent, theme.agent_soft),
            false => (theme.muted, theme.surface_raised),
        };
        header = header.child(badge(
            format!("chat-message-{}-badge", message.id),
            label.clone(),
            ladder,
            foreground,
            background,
        ));
    }
    if message.time > 0 {
        let clock = design::clock(message.time);
        header = header.child(
            div()
                .id(format!("chat-message-{}-time", message.id))
                .text_size(design::text::CAPTION)
                .text_color(theme.muted)
                .whitespace_nowrap()
                .child(match message.height > 0 {
                    true => format!("{clock} ·"),
                    false => clock,
                }),
        );
    }
    if message.height > 0 {
        let href = crate::links::block_link(message.height);
        let active = cells.push(Control::Height(href.clone()));
        let id = format!("chat-message-{}-height", message.id);
        let label = format!("block {}", design::grouped(message.height));
        let link = design::link(id.clone(), label.clone(), href, ladder, theme)
            .aria_label(format!("Open {label} in Explorer"));
        header = header.child(cell(
            &id,
            true,
            design::item(link, view::Role::Link, active),
        ));
    }
    if saved {
        header = header.child(crate::saved::saved_mark(&message.id, theme, ladder));
    }
    header.into_any_element()
}

// A program's own post: what it says, quiet and mono, and a link to where the program itself
// shows the room it is about: once a run in the program's own room, on each line elsewhere.
fn program_post(
    chat: &Chat,
    message: &ChatMessage,
    post: &SystemLine,
    cells: &mut Cells,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> AnyElement {
    let mut line = div()
        .id(format!("chat-message-{}-program", message.id))
        .flex()
        .items_center()
        .gap(design::space::SM)
        .text_size(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(design::mono(post.said.clone()));
    let elsewhere = post.room != chat.room_id();
    let link = (message.show_author || elsewhere)
        .then(|| crate::links::program_link(&chat.session.chain_id, &post.program, &post.room))
        .flatten();
    if let Some(link) = link {
        let active = cells.push(Control::ProgramOpen(link.clone()));
        let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            chat.open_link(link.clone(), cx);
        });
        let theme = *theme;
        let id = format!("chat-message-{}-program-open", message.id);
        let open = div()
            .id(id.clone())
            .text_color(theme.accent)
            .cursor_pointer()
            .hover(move |style| style.text_decoration_1())
            .on_click(open)
            .consumes_click()
            .child(words::open_in(&post.program));
        line = line.child(cell(
            &id,
            true,
            design::item(open, view::Role::Link, active),
        ));
    }
    line.into_any_element()
}

fn reactions(
    chat: &Chat,
    message: &ChatMessage,
    pane: Pane,
    cells: &mut Cells,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> AnyElement {
    let (seq, rev) = (message.seq, message.rev);
    let reacts = chat.offered(pane, seq).react;
    let reactors = chat.room.as_ref().and_then(|room| room.reactors.get(&seq));
    let empty = Names::empty();
    let names = chat.names.ready().unwrap_or(&empty);
    let mut reactions = div()
        .id(format!("chat-message-{}-reactions", message.id))
        .flex()
        .flex_wrap()
        .gap_1();
    for reaction in &message.reactions {
        let control = Control::Reaction {
            emoji: reaction.emoji.clone(),
            add: !reaction.reacted_by_me,
        };
        let active = reacts && cells.push(control.clone());
        let id = format!("chat-message-{}-reaction-{}", message.id, reaction.emoji);
        let who = reactors
            .and_then(|reactors| reactors.get(&reaction.emoji))
            .into_iter()
            .flatten()
            .map(|principal| names.author(principal))
            .collect::<Vec<_>>();
        let text = design::Type::size(design::text::SECONDARY);
        let face = Face::Emoji {
            glyph: chat.custom.glyph(&reaction.emoji, text),
            emoji: &reaction.emoji,
            count: reaction.count,
            who: who.join(", "),
        };
        let click = acts(pane, seq, rev, control, cx);
        let chip = reaction_button(
            id.clone(),
            face,
            reaction.reacted_by_me,
            theme,
            reacts,
            active,
            click,
        );
        reactions = reactions.child(cell(&id, reacts, chip));
    }
    let active = reacts && cells.push(Control::AddReaction);
    let id = format!("chat-message-{}-reaction-add", message.id);
    let add = reaction_button(
        id.clone(),
        Face::Add,
        false,
        theme,
        reacts,
        active,
        acts(pane, seq, rev, Control::AddReaction, cx),
    );
    reactions = reactions.child(cell(&id, reacts, add));
    reactions.into_any_element()
}

fn block_view(
    chat: &Chat,
    key: String,
    block: &Block,
    found: &Found,
    whose: Whose<'_>,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> AnyElement {
    let empty = Names::empty();
    let names = chat.names.ready().unwrap_or(&empty);
    let id = ElementId::from(key.clone());
    match block {
        Block::Citations(citations) => {
            let rows = citations
                .iter()
                .enumerate()
                .map(|(number, citation)| {
                    let spans = crate::message::citation_spans(citation, number);
                    rich_line(
                        ElementId::from(format!("{key}-source-{}", citation.reference)),
                        &spans,
                        names,
                        &chat.custom,
                        found,
                        cx,
                        theme,
                    )
                })
                .collect::<Vec<_>>();
            div()
                .id(id)
                .flex()
                .flex_col()
                .gap_1()
                .pt_2()
                .border_t_1()
                .border_color(theme.border)
                .text_size(design::text::SECONDARY)
                .text_color(theme.muted)
                .child("Sources")
                .children(rows)
                .into_any_element()
        }
        Block::Details { summary, blocks } => {
            let said = match summary.is_empty() {
                true => vec![Span::plain(words::DETAILS)],
                false => summary.clone(),
            };
            let label: String = said.iter().map(|span| span.text.as_str()).collect();
            let said_id = ElementId::from(format!("{key}-said"));
            let summary = rich_line(said_id, &said, names, &chat.custom, found, cx, theme);
            let folded = chat.opened(&key).then(|| {
                let folded_key = format!("{key}-folded");
                let drawn = found_drawn(chat, &folded_key, blocks, whose, found, cx, theme);
                drawn.into_iter().map(|(_, block)| block).collect()
            });
            let summary = summary.into_any_element();
            crate::ui::folded::view(key, label, summary, folded, cx, theme, &design::POINTER)
        }
        Block::Divider => div()
            .id(id)
            .h(px(1.))
            .w_full()
            .bg(theme.border)
            .into_any_element(),
        // its language and Copy over the shared code panel, coloured by it
        Block::Code { lang, text } => {
            let lang = lang.as_deref().unwrap_or_default();
            let copied = text.clone();
            let copy = design::icon_button(
                format!("{key}-copy"),
                design::icon("copy", design::POINTER.caption.size),
                words::COPY_CODE,
                &design::POINTER,
                theme,
                cx.listener(move |chat, _: &ClickEvent, _, cx| {
                    chat.copy_text(copied.clone(), "code", cx)
                }),
            );
            let header = div()
                .flex()
                .items_center()
                .justify_between()
                .text_size(design::text::CAPTION)
                .text_color(theme.muted)
                .child(lang.to_owned())
                .child(copy);
            div()
                .id(id)
                .flex()
                .flex_col()
                .cursor_text()
                .child(header)
                .child(markdown::desktop::code(&key, lang, text, theme))
                .into_any_element()
        }
        Block::Quote(spans) => match chat.quoted(&key, spans) {
            Some((link, row)) => {
                let body = match row {
                    Some(row) => drawn(
                        chat,
                        &format!("{key}{}", crate::quoting::QUOTED_SOURCE),
                        &row.blocks,
                        Some(&row.author),
                        cx,
                        theme,
                    ),
                    None => Vec::new(),
                };
                crate::quoting::card(chat, &key, (link, row), body, cx, theme)
            }
            None => div()
                .border_l_2()
                .border_color(theme.border_strong)
                .pl_2()
                .cursor_text()
                .text_color(theme.muted)
                .child(rich_line(id, spans, names, &chat.custom, found, cx, theme))
                .into_any_element(),
        },
        Block::Attachment(file) => {
            crate::ui::attachment::view(chat, key, file, whose.holder, cx, theme, &design::POINTER)
        }
        Block::Notice(notice) => div()
            .id(format!("{key}-notice"))
            .flex()
            .gap_2()
            .cursor_text()
            .text_size(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(
                div()
                    .flex_none()
                    .text_color(crate::message::notice_tone(notice.status, theme))
                    .child(words::NOTICE_MARK),
            )
            .child(
                rich_line(
                    id,
                    &crate::message::notice_spans(notice, &chat.session.chain_id),
                    names,
                    &chat.custom,
                    found,
                    cx,
                    theme,
                )
                .flex_1()
                .min_w(px(0.)),
            )
            .into_any_element(),
        Block::Paragraph(spans) => match chat::list_item(spans) {
            Some((marker, item)) => div()
                .id(format!("{key}-item"))
                .cursor_text()
                .flex()
                .gap_2()
                .child(
                    div()
                        .min_w(LIST_MARKER)
                        .text_color(theme.muted)
                        .child(match marker {
                            chat::ListMarker::Bullet => "•".to_owned(),
                            chat::ListMarker::Ordered(number) => format!("{number}."),
                        }),
                )
                .child(
                    rich_line(id, &item, names, &chat.custom, found, cx, theme)
                        .flex_1()
                        .min_w(px(0.)),
                )
                .into_any_element(),
            None => rich_line(id, spans, names, &chat.custom, found, cx, theme)
                .cursor_text()
                .into_any_element(),
        },
    }
}
