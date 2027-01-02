//! Message cards and their native GPUI actions.

use std::borrow::Cow;

use view::Rems;
use view::accesskit::Action;
use view::prelude::*;
use view::{Div, FontStyle, FontWeight, HighlightStyle, Stateful, UnderlineStyle};

use crate::message::{ChatMessage, Comes, Newest, SpanStyle, SystemLine};
use crate::threads_open::StripShows;
use crate::ui::columns::{BADGE_YIELDS, CUT_TO, Head, ORIGIN_YIELDS};
use crate::ui::reply_mark::{Replies, ThreadButton};
use crate::ui::{badge, floating, full, proof};
use crate::{Control, Conversation, Mode, Pane};
use conversations_contract::Principal;
use conversations_contract::frame::Slot;
use conversations_contract::{Block, MsgRow, SomeReactors, Span};
use view::accounts::Names;
mod cells;
mod controls;
pub(crate) mod rich;
use crate::fences::message_key;
use crate::find::Found;
use crate::in_place::says_it_shows_more;
use crate::markup::{Drawn, Part, Piece, Standing, folded_key, nested, opens, pieces, standing};
use crate::pressed_on::Holder;
use crate::state::Spot;
use crate::words;
use crate::worn::Beside;
use cells::Cells;
pub(crate) use cells::controls;
pub(super) use controls::STRIP_HEIGHT;
use controls::{Face, REPLIES_HEIGHT, action_button, reaction_button, replies_button};
use fence_view::{Fence, Key, Source};
use rich::{rich_line, written_line};
use view::design::Ladder;

const LIST_MARKER: Pixels = px(16.);

#[derive(PartialEq)]
pub(crate) struct RowDeps {
    pub message: ChatMessage,
    pub pane: Pane,
    pub active: Option<usize>,
    pub seen: Seen,
    pub shared: std::rc::Rc<Shared>,
    pub ladder: Ladder,
    pub works_elsewhere: bool,
    pub heard: Option<SharedString>,
}

#[derive(PartialEq)]
pub(crate) struct Seen {
    delivery: Option<(crate::delivery::Stage, Option<String>)>,
    has_the_menu: bool,
    ranged: bool,
    saved: bool,
    reactors: Option<std::collections::BTreeMap<String, SomeReactors>>,
    files: Vec<FileSeen>,
    answering: Vec<String>,
    proposal: Option<crate::proposals::Card>,
    current_find: bool,
    diagnostics: Option<String>,
    focused: bool,
    quotes: Vec<Option<conversations_contract::MsgRow>>,
    remarks: Vec<(Option<String>, Option<conversations_contract::MsgRow>)>,
    tagged: Vec<view::faces::Wearer>,
    links: Vec<Option<u64>>,
    web_pages: Vec<Option<conversations_contract::WebPage>>,
    embeds: bool,
    labels: Vec<Option<String>>,
    cards: Vec<Option<crate::cards::MessageCard>>,
    offers: Vec<crate::offers::Stands>,
    linking: Vec<String>,
    fold: crate::folds::Fold,
    accessories: Vec<crate::accessories::Held>,
    opened: Vec<String>,
    answers: Vec<design::Answered>,
    threaded: bool,
    hangs: bool,
    replies: Replies,
    counted: bool,
    strip: crate::threads_open::StripShows,
    status: crate::statuses::Status,
    waits_for: Option<String>,
    arrives: bool,
    comes: Option<Comes>,
}

#[derive(PartialEq)]
struct FileSeen {
    shown: Option<(Option<crate::attach::Picture>, bool, bool)>,
    photo: Option<std::sync::Arc<view::Image>>,
    unread: Option<crate::attach::Unread>,
    opening: bool,
    downloading: bool,
    playing: bool,
    sound_refused: Option<String>,
    watched: Option<(crate::attach::Origin, crate::attach::Place, u64)>,
    moved: u64,
    watch_refused: Option<crate::attach::files::VideoRefusal>,
    host_plays_videos: bool,
    up: bool,
    host_shrinks_pictures: bool,
    voice: Option<crate::voice::Seen>,
    spoken: Option<crate::spoken::Stands>,
}

impl Seen {
    pub(crate) fn of(
        chat: &Conversation,
        pane: Pane,
        message: &ChatMessage,
        cx: &mut Context<Conversation>,
    ) -> Self {
        let seq = message.seq;
        let holder = crate::pressed_on::holder(pane, message);
        let files = chat.files();
        let words = crate::markup::words_in(chat, &message.blocks, Some(&message.from));
        let written: Vec<&String> = words.iter().flat_map(|words| &words.cards).collect();
        let made = crate::ui::story::made(chat, message);
        let linking = chat.linking_under(seq);
        let own = words.iter().filter(|words| words.of.is_none());
        let quotes = own.flat_map(|words| chat.quotes_seen(words.blocks));
        let quotes: Vec<_> = quotes.collect();
        let remarks: Vec<_> = (written.iter())
            .filter_map(|link| chat.remark(link))
            .map(|remark| (remark.place.map(str::to_owned), remark.said.cloned()))
            .collect();
        let tagged = chat.tagged_in(words.iter().map(|words| words.blocks));
        let carded = || {
            let links = written.iter().copied().chain(made).chain(linking);
            links.map(String::as_str)
        };
        Self {
            delivery: pending_delivery(chat, message)
                .map(|post| (post.stage.clone(), chat.says_what_it_waits_for(&post))),
            has_the_menu: chat.has_the_menu((pane, seq)),
            ranged: chat.copy.is_some_and(|range| range.holds(pane, seq)),
            saved: chat.is_saved(seq),
            reactors: chat
                .room
                .as_ref()
                .and_then(|room| room.reactors.get(&seq))
                .cloned(),
            files: (words.iter())
                .flat_map(|words| words.blocks.iter().map(|block| (words.of.is_none(), block)))
                .filter_map(|(is_own, block)| match block {
                    Block::Attachment(file) => Some((file, holder.filter(|_| is_own))),
                    _ => None,
                })
                .map(|(file, holder)| {
                    let key = (file.path.clone(), file.snapshot);
                    let shown = files.shown(file).map(|shown| {
                        let text = shown.text.is_some();
                        (shown.picture.clone(), shown.chunks.is_some(), text)
                    });
                    let unread = files.unread(file);
                    let opening = chat
                        .opening
                        .as_ref()
                        .is_some_and(|opening| opening.key == key);
                    let playing = files.listened(file).is_some();
                    let sound_refused = files.sound_refused(file).map(str::to_owned);
                    let watched = files
                        .watching
                        .as_ref()
                        .filter(|watching| watching.key == key)
                        .and_then(|watching| {
                            Some((
                                watching.origin.clone()?,
                                watching.at,
                                watching.played.turn(),
                            ))
                        });
                    let moved = files.picture_played(&key).turn();
                    let watch_refused = files.watch_refused.get(&key).cloned();
                    FileSeen {
                        shown,
                        photo: chat.photo_sent_as(file),
                        unread,
                        opening,
                        downloading: chat.is_downloading(file),
                        playing,
                        sound_refused,
                        watched,
                        moved,
                        watch_refused,
                        host_plays_videos: files.host_plays_videos,
                        up: chat.picture_up().is_some_and(|up| up.shows(file)),
                        host_shrinks_pictures: files.host_shrinks_pictures,
                        voice: chat.voice_seen(file),
                        spoken: holder.and_then(|holder| chat.spoken(file, holder, cx)),
                    }
                })
                .collect(),
            answering: answering_under(chat, pane, seq),
            proposal: chat.proposal(message),
            diagnostics: chat.post_debug_line(message),
            current_find: chat.find_current() == Some(seq),
            focused: chat.marked_as_linked(pane, seq),
            quotes,
            remarks,
            tagged,
            links: chat
                .bare_links(&message.blocks)
                .into_iter()
                .map(|link| chat.link_seen(link))
                .collect(),
            web_pages: conversations_contract::web_links(&message.blocks)
                .into_iter()
                .map(|link| chat.web_page(message.seq, link).cloned())
                .collect(),
            embeds: chat.host_draws_embeds,
            labels: (words.iter())
                .flat_map(|words| chat.bare_links(words.blocks))
                .map(|link| Some(chat.link_reads(link)))
                .chain(carded().map(|link| chat.card_title(link).map(Cow::into_owned)))
                .collect(),
            cards: carded().map(|link| chat.message_card(link)).collect(),
            offers: carded().map(|link| chat.offer_stands(link)).collect(),
            linking: linking.to_vec(),
            fold: chat.fold_of(pane, message),
            accessories: chat.accessories_of(&message.id).to_vec(),
            opened: chat.opened_under(&format!("chat-message-{}-", message.id)),
            answers: (chat.answers).under(&format!("chat-message-{}-", message.id), cx),
            threaded: chat.threaded(pane, seq),
            hangs: chat.hangs(pane),
            replies: Replies::of(chat, seq),
            counted: Replies::counted(chat, seq),
            strip: chat.strip_shows(pane, seq),
            status: chat.status(pane, message, cx),
            waits_for: super::story::waits_for(chat, message),
            arrives: chat.arrives(pane, &message.id),
            comes: chat.comes_in_turn(pane, message),
        }
    }
}

// who is answering under a message, as the channel draws it on the message's reply row
fn answering_under(chat: &Conversation, pane: Pane, seq: u64) -> Vec<String> {
    match pane {
        Pane::Timeline => chat.answering_under(seq),
        Pane::Thread(_) => Vec::new(),
    }
}

#[derive(PartialEq)]
pub(crate) struct Shared {
    full_width: bool,
    floats: bool,
    said_alone: bool,
    narrow: bool,
    me: Option<Principal>,
    names: Names,
    names_are_refused: bool,
    writable: bool,
    only_reads: bool,
    takes_thread_replies: bool,
    chain: String,
    room: String,
    find_terms: Vec<String>,
    custom: crate::custom::Custom,
    draws_ranges: bool,
}

impl Shared {
    pub(crate) fn of(chat: &Conversation) -> std::rc::Rc<Self> {
        std::rc::Rc::new(Self {
            full_width: chat.full_width,
            floats: chat.floats,
            said_alone: chat.said_alone,
            narrow: chat.layout.narrow(),
            me: chat.me(),
            names: chat.names().clone(),
            names_are_refused: chat.accounts.refused().is_some(),
            writable: chat.may_write(),
            only_reads: chat.only_reads(),
            takes_thread_replies: chat.takes_thread_replies(),
            chain: chat.session.chain_id.clone(),
            room: chat.room_id(),
            find_terms: chat.find_terms().to_vec(),
            custom: chat.custom.clone(),
            draws_ranges: chat.host_draws_ranges,
        })
    }
}
/// How far the action strip hangs over the row above a message with no name over its words: half over,
/// clear of their first line.
const STRIP_OVER_WORDS: Rems = design::rem(13.);
const RUN_GAP: Rems = design::space::SM;
const HEADED_TOP: Rems = design::space::XXS;
const HEAD_TAKES: Rems = Rems(RUN_GAP.0 + HEADED_TOP.0 - design::space::HAIR.0);
const UNDER_HEAD: Rems = Rems(0.25);
const FULL_RUN_GAP: Rems = Rems(full::TURN.0 - HEADED_TOP.0);
const FULL_GAP: Rems = design::space::XXS;
const FULL_HEAD_TAKES: Rems =
    Rems(FULL_RUN_GAP.0 - FULL_GAP.0 + HEADED_TOP.0 - design::space::HAIR.0);
const FULL_OWN_TAKES: Rems = Rems(FULL_HEAD_TAKES.0 - UNDER_HEAD.0);

pub fn card(
    chat: &Conversation,
    message: ChatMessage,
    pane: Pane,
    (active, worn, heard): (Option<usize>, Beside, SharedString),
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = message.id.clone();
    let seq = message.seq;
    let press = press(pane, seq, cx);
    let cells = Cells::of(chat, &message, pane, active);
    let has_the_menu = chat.has_the_menu((pane, seq)) && !message.deleted && seq > 0;
    let ranged = !message.deleted && chat.copy.is_some_and(|range| range.holds(pane, seq));
    let focused = chat.marked_as_linked(pane, seq);
    let accented = has_the_menu || focused;
    let message_cell = div()
        .id(format!("chat-message-{id}"))
        .absolute()
        .inset_0()
        .role(view::Role::GridCell)
        .aria_label(heard)
        .when(ranged, |cell| cell.aria_selected(true))
        .when(cells.on_the_words(), |cell| cell.aria_active_descendant())
        .cursor_default()
        .on_click(press);
    let is_acted_on = !message.pending && !message.deleted && seq > 0;
    let message_cell = match is_acted_on && chat.opens_over() {
        true => with_its_menu(message_cell, pane, seq, cx),
        false => message_cell,
    };
    let is_current_find = seq > 0 && chat.find_current() == Some(seq);
    let raised = ranged || is_current_find;
    if chat.floats {
        let theme = &theme.on_any_ground();
        let drawn = floating::Drawn {
            said: said(chat, &message, pane, &cells, cx, theme, ladder),
            under: under(chat, &message, pane, &cells, cx, theme, ladder),
            pressed_by: Some(message_cell),
        };
        let body = floating::message(chat, &message, drawn, cx, (theme, ladder));
        let body = full::inset(body, chat, pane).pt(floating::BETWEEN);
        return body
            .id(format!("chat-message-{id}-body"))
            .when(accented || raised, |body| body.bg(theme.accent_soft))
            .into_any_element();
    }
    let rests = !accented && !raised;
    let (rest, lit) = (theme.background, theme.surface_raised);
    let on_the_row = theme.on_any_ground();
    let theme = &on_the_row;
    let row_group = format!("chat-message-{id}-row");
    let gutter = match message.show_author {
        true => None,
        false => accessory(
            chat,
            &message,
            Slot::Gutter,
            pane,
            &cells,
            cx,
            (theme, ladder),
        ),
    };
    let locked = (!message.show_author)
        .then(|| lock(chat, &message, pane, &cells, cx, theme, ladder))
        .flatten()
        .map(|lock| beside_the_first_line(lock, ladder));
    let drawn = in_gutter(chat, &message, theme, ladder);
    let gutter = drawn.or(locked).or(gutter);
    let gutter = gutter.map(|mark| super::below::beside_the_words(chat, pane, mark));
    let is_own = full::is_own(chat, &message);
    let is_full = chat.full_width;
    let said = said(chat, &message, pane, &cells, cx, theme, ladder);
    let under = under(chat, &message, pane, &cells, cx, theme, ladder);
    let words = div()
        .id(format!("chat-message-{id}-contents"))
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap(UNDER_HEAD);
    let took = message.took.head;
    let head = (id.as_str(), "head");
    let standing = !message.pending && !message.deleted;
    let strip = standing.then(|| action_strip(chat, &message, pane, &cells, cx, theme));
    let strip = strip.flatten();
    let (in_the_names_line, over_the_words) = match message.stands_headed() && !is_own {
        true => (strip, None),
        false => (None, strip),
    };
    let edge = full::edge_or(chat, pane, EDGE);
    let (face, margin, words) = match (is_full, is_own) {
        (false, _) => {
            let look = Head::of(chat, pane, ladder).face;
            let face = avatar((&message, worn), look, gutter, pane, &cells, cx, theme);
            let face = taken(took, (&id, "face"), (HEAD_TAKES, Rems(0.)), face);
            let face = match (chat.holds_a_thread_below(pane, seq), took) {
                (true, _) => super::below::from_the_face(&id, face, theme).into_any_element(),
                (false, true) => {
                    let column = div().w(look.side).flex_shrink_0();
                    column.child(face).into_any_element()
                }
                (false, false) => face,
            };
            let header = message.show_author.then(|| {
                let header = header(chat, (&message, None), pane, &cells, cx, theme, ladder);
                let header = with_the_strip(header, in_the_names_line, edge);
                taken(took, head, (HEAD_TAKES, UNDER_HEAD), header)
            });
            let said = super::below::said(chat, &message, pane, said, theme);
            (Some(face), None, words.children(header).children(said))
        }
        (true, false) => {
            let header = message.show_author.then(|| {
                let look = Head::of(chat, pane, ladder).face;
                let face = avatar((&message, worn), look, None, pane, &cells, cx, theme);
                let named = (&message, Some(face));
                let header = header(chat, named, pane, &cells, cx, theme, ladder);
                let header = with_the_strip(header, in_the_names_line, edge);
                taken(took, head, (FULL_HEAD_TAKES, UNDER_HEAD), header)
            });
            let margin = gutter.map(|mark| full::margin(&id, mark, ladder));
            let said = super::below::said(chat, &message, pane, said, theme);
            (None, margin, words.children(header).children(said))
        }
        (true, true) => {
            let aside = message.show_author.then(|| {
                let held = full::room_for_the_time_it_lands_with(chat, &message, pane);
                let beside = after_the_name(chat, &message, pane, &cells, cx, theme, ladder);
                full::aside(theme, ladder).children(held).children(beside)
            });
            let line = full::own(chat, &message, said, aside, (theme, ladder));
            let opens = took.then(|| taken(took, head, (FULL_OWN_TAKES, UNDER_HEAD), div()));
            let unsent = full::unsent(chat, &message, cx, theme, ladder);
            let words = words.items_end().children(opens).child(line);
            let margin = gutter.map(|mark| full::margin(&id, mark, ladder));
            (None, margin, words.children(unsent))
        }
    };
    let card = div()
        .id(format!("chat-message-{id}-card"))
        .relative()
        .flex()
        .gap(design::space::MD)
        .px(edge)
        .pt(match message.stands_headed() {
            true => HEADED_TOP,
            false => design::space::HAIR,
        })
        .pb(design::space::HAIR)
        .bg(if accented {
            theme.accent_soft
        } else if raised {
            lit
        } else {
            rest
        })
        .when(rests, |card| {
            card.group_hover(row_group, move |style| style.bg(lit))
        })
        .child(message_cell)
        .children(face)
        .child(words.children(under))
        .children(margin);
    let gap = gap(chat, &message, pane);
    let strip = over_the_words.map(|strip| {
        let top = gap - STRIP_OVER_WORDS;
        strip.drawn.top(top).right(design::space::SM)
    });
    let body = div()
        .id(format!("chat-message-{id}-body"))
        .relative()
        .w_full()
        .pt(gap)
        .child(card)
        .children(strip);
    body.into_any_element()
}

pub fn row(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    at: usize,
    body: AnyElement,
    cx: &mut Context<Conversation>,
) -> AnyElement {
    let (id, seq) = (&message.id, message.seq);
    let focused = chat.marked_as_linked(pane, seq);
    let row = div()
        .id(format!("chat-message-{id}-row"))
        .when_some(chat.rises(pane, id), |row, motion| row.motion(motion))
        .group(format!("chat-message-{id}-row"))
        .relative()
        .w_full()
        .on_hover(hovers((pane, seq), false, cx))
        .role(view::Role::Row)
        .when(focused, |row| row.aria_description(say!(linked_message)))
        .aria_label(message.spoken.clone())
        .map(|row| chat.placed(pane, at, row))
        .children(chat.appearance(pane, message, cx))
        .child(body);
    let is_acted_on = !message.pending && !message.deleted && seq > 0;
    match is_acted_on && chat.opens_over() {
        true => pointed(row, pane, seq, cx).into_any_element(),
        false => row.into_any_element(),
    }
}

fn pointed(
    row: Stateful<Div>,
    pane: Pane,
    seq: u64,
    cx: &mut Context<Conversation>,
) -> Stateful<Div> {
    let open = cx.listener(move |chat, event: &MouseDownEvent, window, cx| {
        chat.layout.press = (event.position.x.into(), event.position.y.into());
        chat.open_menu(pane, seq, Mode::More, chat.layout.pressed(), window, cx);
        chat.menu_at_pointer = chat
            .menu
            .as_ref()
            .is_some_and(|menu| menu.seq == seq && menu.mode == Mode::More);
        cx.notify();
    });
    row.on_mouse_down(MouseButton::Right, open)
}

fn with_its_menu(
    words: Stateful<Div>,
    pane: Pane,
    seq: u64,
    cx: &mut Context<Conversation>,
) -> Stateful<Div> {
    let show = cx.listener(move |chat, _: &(), window, cx| {
        chat.open_menu(pane, seq, Mode::More, Spot::Keys, window, cx);
        cx.notify();
    });
    words.on_a11y_action(Action::ShowContextMenu, move |_, window, app| {
        show(&(), window, app)
    })
}

fn gap(chat: &Conversation, message: &ChatMessage, pane: Pane) -> Rems {
    match (message.stands_headed(), chat.full_width) {
        (true, true) => FULL_RUN_GAP,
        (true, false) => RUN_GAP,
        (false, true) => FULL_GAP,
        (false, false) => super::below::over_a_bubble(chat, pane),
    }
}

pub(crate) fn taken(
    took: bool,
    (id, part): (&str, &str),
    (over, under): (Rems, Rems),
    what: impl IntoElement,
) -> AnyElement {
    if !took {
        return what.into_any_element();
    }
    let what = div().w_full().pt(over).pb(under).child(what);
    super::dust::opens_behind(format!("chat-message-{id}-{part}-taken"), what)
        .mb(Rems(-under.0))
        .into_any_element()
}

pub(crate) fn acts(
    pane: Pane,
    seq: u64,
    control: Control,
    cx: &mut Context<Conversation>,
) -> impl Fn(&ClickEvent, &mut Window, &mut view::App) + 'static {
    cx.listener(move |chat, event: &ClickEvent, window, cx| {
        let position = event.position();
        chat.layout.press = (position.x.into(), position.y.into());
        cx.notify();
        let from = chat.layout.pressed();
        chat.act((pane, seq), control.clone(), from, window, cx);
    })
}

fn press(
    pane: Pane,
    seq: u64,
    cx: &mut Context<Conversation>,
) -> impl Fn(&ClickEvent, &mut Window, &mut view::App) + 'static {
    cx.listener(move |chat, event: &ClickEvent, _window, cx| {
        cx.notify();
        chat.press_message(pane, seq, event);
    })
}

fn hovers(
    key: (Pane, u64),
    strip: bool,
    cx: &mut Context<Conversation>,
) -> impl Fn(&bool, &mut Window, &mut view::App) + 'static {
    let at = Some(crate::state::Hovered { key, strip });
    cx.listener(move |chat, over: &bool, _window, _cx| match *over {
        true => chat.hovered = at,
        false if chat.hovered == at => chat.hovered = None,
        false => {}
    })
}

fn marks(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cells: &Cells,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let look = (theme, ladder);
    let marks = crate::working::marks(
        chat,
        (pane, message),
        cells.active().cloned(),
        cx,
        look,
        mark,
    );
    marks.map(IntoElement::into_any_element)
}

fn mark(
    chat: &Conversation,
    under: crate::working::Under<'_>,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> AnyElement {
    let crate::working::Under { id, shown, .. } = &under;
    let control = Control::Work {
        agent: shown.agent,
        conversation: shown.conversation,
    };
    let active = under.on == Some(&control);
    let open = acts(under.pane, under.seq, control, cx);
    let link = chat.work_link(shown.agent, shown.conversation);
    let face = working_view::mark(id.clone(), shown, theme, ladder)
        .when_some(link, |face, link| face.resource(link))
        .on_click(open)
        .consumes_click();
    cell(id, true, design::item(face, view::Role::Button, active))
}

fn accessory(
    chat: &Conversation,
    message: &ChatMessage,
    slot: Slot,
    pane: Pane,
    cells: &Cells,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> Option<AnyElement> {
    let drawn = crate::ui::accessory::drawn(chat, message, slot, theme, ladder)?;
    if !crate::ui::accessory::pressable(chat, message, slot) {
        return Some(drawn.into_any_element());
    }
    let control = crate::ui::accessory::control(message, slot);
    let active = cells.on(&control);
    let press = acts(pane, message.seq, control, cx);
    let button = drawn.on_click(press).consumes_click();
    let id = crate::ui::accessory::key(message, slot);
    Some(cell(
        &id,
        true,
        design::item(button, view::Role::Button, active),
    ))
}

fn cell(control_id: &str, enabled: bool, control: impl IntoElement) -> AnyElement {
    grid_cell(control_id, enabled, control).into_any_element()
}

fn grid_cell(control_id: &str, enabled: bool, control: impl IntoElement) -> Stateful<Div> {
    div()
        .id(format!("{control_id}-cell"))
        .max_w_full()
        .role(view::Role::GridCell)
        .when(!enabled, |cell| cell.aria_disabled(true))
        .child(control)
}

fn avatar(
    (message, worn): (&ChatMessage, Beside),
    look: design::Face,
    gutter: Option<AnyElement>,
    pane: Pane,
    cells: &Cells,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> AnyElement {
    if !message.show_author {
        let column = div().w(look.side).flex_shrink_0();
        return match gutter {
            Some(gutter) => column
                .flex()
                .justify_center()
                .child(gutter)
                .into_any_element(),
            None => column.h(design::space::XXS).into_any_element(),
        };
    }
    let id = format!("chat-message-{}-avatar", message.id);
    let face = worn.drawn(id.clone(), look, theme);
    let Principal::Account(account) = message.from else {
        return face.into_any_element();
    };
    let control = Control::Profile(account);
    let active = cells.on(&control);
    let open = acts(pane, message.seq, control, cx);
    let face = face
        .aria_label(words::opens_the_card_of(&message.spoken))
        .on_click(open)
        .consumes_click();
    let face = cell(&id, true, design::item(face, view::Role::Button, active));
    design::network_badge(face, message.home(), look.side, theme).into_any_element()
}

pub(crate) const FACE: view::Rems = view::Rems(1.75);
pub(super) const EDGE: view::Rems = view::Rems(1.);

pub(super) fn corners() -> design::Face {
    design::Face::from(FACE).boxed(design::space::XS)
}

// the face over a draft, as a post's author wears it, with nothing to press
pub(super) fn still_face(
    chat: &Conversation,
    author: &Principal,
    look: design::Face,
    theme: &Theme,
) -> AnyElement {
    let face = design::face(chat.faces().by(author), look, theme);
    let network = chat.names().network(author);
    design::network_badge(face, network, look.side, theme).into_any_element()
}

struct Strip {
    drawn: Stateful<Div>,
    width: Rems,
}

/// A name's line that ends with the message's actions. What is written there is never under them:
/// where the pane has no room for both on one line, they hang over it.
fn with_the_strip(header: AnyElement, strip: Option<Strip>, edge: Rems) -> AnyElement {
    let Some(Strip { drawn, width }) = strip else {
        return header;
    };
    let past_the_words = design::space::SM - edge;
    let strip = drawn.bottom(px(0.)).right(past_the_words);
    div()
        .w_full()
        .flex()
        .flex_wrap_reverse()
        .justify_end()
        .items_start()
        .child(div().flex_auto().min_w(px(0.)).child(header))
        .child(div().relative().flex_none().w(width).h(px(0.)).child(strip))
        .into_any_element()
}

fn action_strip(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cells: &Cells,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Option<Strip> {
    let (id, seq) = (&message.id, message.seq);
    let reacts = chat.offered(pane, seq).react;
    let strip_hover = hovers((pane, seq), true, cx);
    let shows = chat.strip_shows(pane, seq);
    let actions = div()
        .id(format!("chat-message-{id}-actions"))
        .absolute()
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
        .on_hover(strip_hover);
    let actions = super::dropped::keeps_the_pointer(chat, actions, pane, cx);
    let actions = match shows {
        StripShows::Always => actions.flex(),
        StripShows::UnderPointer => actions
            .flex()
            .invisible()
            .group_hover(format!("chat-message-{id}-row"), |style| style.visible())
            .hover(|style| style.visible()),
    };
    let cell = |button: AnyElement, key: &str, enabled: bool| match shows {
        StripShows::Always => grid_cell(&format!("chat-message-{id}-{key}"), enabled, button)
            .flex_1()
            .into_any_element(),
        StripShows::UnderPointer => button,
    };
    let thread = chat.offered(pane, seq).thread.then(|| {
        let at = message.in_thread();
        let active = cells.on(&Control::Thread(at));
        let open = acts(pane, seq, Control::Thread(at), cx);
        let id = format!("chat-message-{id}-thread");
        cell(
            action_button(
                id,
                design::icon("message-square", design::POINTER.icon_row),
                &words::OPEN_THREAD,
                theme,
                true,
                active,
                open,
            )
            .into_any_element(),
            "thread",
            true,
        )
    });
    let thumbs = cells.on(&Control::ThumbsUp);
    let react = cells.on(&Control::React);
    let saves = chat.may_save(pane, seq);
    let save = cells.on(&Control::Save);
    let is_saved = chat.is_saved(seq);
    let says = match is_saved {
        true => words::REMOVE_FROM_SAVED,
        false => words::SAVE_MESSAGE,
    };
    let more = cells.on(&Control::More);
    let reacting = !chat.only_reads();
    let thumbs_up = reacting.then(|| {
        cell(
            action_button(
                format!("chat-message-{id}-thumbs-up"),
                "👍",
                say!(react_with),
                theme,
                reacts,
                thumbs,
                acts(pane, seq, Control::ThumbsUp, cx),
            )
            .into_any_element(),
            "thumbs-up",
            reacts,
        )
    });
    let react = (reacting & chat.opens_over()).then(|| {
        cell(
            action_button(
                format!("chat-message-{id}-react"),
                design::icon("face-slightly-smiling-plus", design::POINTER.icon_row),
                say!(manage_reactions),
                theme,
                reacts,
                react,
                acts(pane, seq, Control::React, cx),
            )
            .into_any_element(),
            "react",
            reacts,
        )
    });
    let save = saves.then(|| {
        cell(
            action_button(
                format!("chat-message-{id}-save"),
                design::swapped_icon(
                    design::icon("bookmark", design::POINTER.icon_row),
                    design::icon("bookmark-check", design::POINTER.icon_row),
                    is_saved,
                    design::POINTER.icon_row,
                ),
                &says,
                theme,
                true,
                save,
                acts(pane, seq, Control::Save, cx),
            )
            .into_any_element(),
            "save",
            true,
        )
    });
    let more = chat.opens_over().then(|| {
        cell(
            action_button(
                format!("chat-message-{id}-more"),
                design::icon("ellipsis", design::POINTER.icon_row),
                say!(more_message_actions),
                theme,
                true,
                more,
                acts(pane, seq, Control::More, cx),
            )
            .into_any_element(),
            "more",
            true,
        )
    });
    let buttons = [thread, thumbs_up, react, save, more];
    let buttons: Vec<_> = buttons.into_iter().flatten().collect();
    let width = design::size::ROW * buttons.len() as f32;
    (!buttons.is_empty()).then(|| Strip {
        drawn: actions.w(width).h(px(STRIP_HEIGHT)).children(buttons),
        width,
    })
}

fn said(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cells: &Cells,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<(Part, AnyElement)> {
    let press: crate::ui::story::Press = &mut |id, control, drawn, cx| {
        let active = cells.on(&control);
        let link = super::story::leads_to(chat, &control);
        let click = acts(pane, message.seq, control, cx);
        let drawn = drawn.on_click(click).consumes_click();
        let drawn = drawn.when_some(link, |drawn, link| drawn.resource(link));
        cell(&id, true, design::item(drawn, view::Role::Button, active))
    };
    let story = super::story::over_the_words(chat, message, press, cx, (theme, ladder));
    let blocks = blocks(chat, message, pane, cells, cx, theme);
    let blocks = match message.system.is_some() {
        true => (blocks.into_iter())
            .map(|drawn| (Part::Words, drawn.piece))
            .collect(),
        false => {
            let between = full::between(chat, message);
            let column = || div().flex().flex_col().gap(between);
            crate::folds::body(chat, pane, message, blocks, column, cx)
        }
    };
    let is_unconfirmed = message.unconfirmed();
    let blocks = blocks
        .into_iter()
        .map(|(part, piece)| match is_unconfirmed {
            true => (part, full::unconfirmed(piece, theme)),
            false => (part, piece),
        });
    let debug = crate::post_debug::draw(chat, message, theme, ladder);
    let proposal = proposal_controls(chat, message, pane, cells, cx, theme, ladder);
    let link_cards = crate::ui::link_card::cards(chat, message, pane, cx, theme, ladder);
    let linking = crate::ui::embedded::linking(chat, message, pane, cx, theme, ladder);
    let fold = fold_control(chat, message, pane, cells, cx, theme, ladder);
    let look = (theme, ladder);
    let under = accessory(chat, message, Slot::Under, pane, cells, cx, look);
    let over = debug.into_iter().chain(story);
    let things = proposal.into_iter().chain(link_cards).chain(linking);
    let marks = (fold.into_iter())
        .chain(edited_mark(message, theme))
        .chain(open_mark(message, theme))
        .chain(under);
    (over.map(|told| (Part::Over, told)))
        .chain(blocks)
        .chain(things.map(|thing| (Part::Thing, thing)))
        .chain(marks.map(|mark| (Part::Mark, mark)))
        .collect()
}

fn under(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cells: &Cells,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let marked = match super::strip::stands(chat) {
        true => None,
        false => marks(chat, message, pane, cells, cx, theme, ladder),
    };
    let reactions = match message.reactions.is_empty() {
        true => None,
        false => Some(reactions(chat, message, pane, cells, cx, theme)),
    };
    let replies = replies(chat, message, pane, cells, cx, theme);
    (marked.into_iter())
        .chain(reactions)
        .chain(replies)
        .collect()
}

fn fold_control(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cells: &Cells,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let (said, is_open) = crate::folds::toggle(chat, pane, message)?;
    let id = format!("chat-message-{}-fold-toggle", message.id);
    let control = Control::Fold(message.id.clone());
    let active = cells.on(&control);
    let click = acts(pane, message.seq, control, cx);
    let button = design::button(id.clone(), said, ladder, theme, click)
        .kind(design::Kind::Quiet)
        .small()
        .item(active);
    let button = says_it_shows_more(chat, Some(pane), button, is_open);
    Some(
        div()
            .flex()
            .child(cell(&id, true, button))
            .into_any_element(),
    )
}

fn proposal_controls(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cells: &Cells,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let card = chat.proposal(message)?;
    let id = format!("chat-message-{}-proposal", message.id);
    let mut verbs = div().flex().flex_wrap().gap(design::space::XXS);
    for verb in crate::ui::proposal::verbs(&card) {
        let active = cells.on(&verb.control);
        let pressed = format!("{id}-{}", verb.suffix);
        let click = acts(pane, message.seq, verb.control, cx);
        let button = design::button(pressed.clone(), verb.said, ladder, theme, click)
            .kind(verb.kind)
            .small()
            .busy(verb.busy)
            .item(active);
        verbs = verbs.child(cell(&pressed, !verb.busy, button));
    }
    let verbs = verbs.into_any_element();
    let drawn = crate::ui::proposal::card(chat, &id, message, &card, verbs, theme, ladder);
    Some(drawn)
}

fn blocks(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cells: &Cells,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Vec<Drawn> {
    if let Some(post) = &message.system {
        let post = program_post(chat, message, post, cells, cx, theme);
        return vec![Drawn::alone(false, post)];
    }
    if let Some(line) = crate::ui::joined::line(message, theme, &chat.layout.ladder) {
        return vec![Drawn::alone(false, line)];
    }
    if message.blocks.is_empty() {
        let text = div()
            .id(format!("chat-message-{}-text", message.id))
            .cursor_text()
            .child(message.body.clone());
        return vec![Drawn::alone(true, text.into_any_element())];
    }
    let key = message_key(&message.id);
    let found = Found::of(chat, message, theme);
    let whose = Whose::of(chat, message, pane, &key);
    found_drawn(chat, &key, &message.blocks, whose, &found, cx, theme)
}

/// The message whose blocks are drawn, the key its elements go under there, and what that place adds.
#[derive(Clone, Copy)]
pub(crate) struct Whose<'a> {
    message_id: &'a str,
    drawn_as: &'a str,
    pub(crate) author: Option<&'a Principal>,
    pub(crate) holder: Option<Holder>,
    /// The message whose menu a press in its words opens, a message it quotes included.
    pub(crate) menu_of: Option<Holder>,
    pub(crate) carded: Option<&'a conversations_contract::message::Attachment>,
    pub(crate) arrives: bool,
    pub(crate) pane: Pane,
    /// The newest piece of its last block, while its agent writes it still.
    pub(crate) newest: Option<Newest<'a>>,
    /// How far it is, where the message comes word by word.
    pub(crate) comes: Option<Comes>,
    pub(crate) written: Option<u64>,
    pub(crate) is_own: bool,
    pub(crate) at_the_right: bool,
    /// The cards of what its words link stand under them.
    pub(crate) unfolds_links: bool,
}

pub(crate) fn menu_of(chat: &Conversation, message: &ChatMessage, pane: Pane) -> Option<Holder> {
    crate::pressed_on::holder(pane, message).filter(|_| chat.opens_over())
}

impl<'a> Whose<'a> {
    pub(crate) fn of(
        chat: &Conversation,
        message: &'a ChatMessage,
        pane: Pane,
        drawn_as: &'a str,
    ) -> Self {
        Self {
            message_id: &message.id,
            drawn_as,
            author: Some(&message.from),
            holder: crate::pressed_on::holder(pane, message),
            menu_of: menu_of(chat, message, pane),
            carded: chat.drawn_by_card(message),
            arrives: chat.arrives(pane, &message.id),
            pane,
            newest: message.newest(),
            comes: chat.comes_in_turn(pane, message),
            written: message.edited_at.or(message.time),
            is_own: full::is_own(chat, message),
            at_the_right: full::is_own(chat, message),
            unfolds_links: chat.host_draws_embeds,
        }
    }

    pub(crate) fn supplied(key: &'a str, author: Option<&'a Principal>, time: u64) -> Self {
        Self {
            message_id: key,
            drawn_as: key,
            author,
            holder: None,
            menu_of: None,
            carded: None,
            arrives: false,
            pane: Pane::Timeline,
            newest: None,
            comes: None,
            written: Some(time),
            is_own: false,
            at_the_right: false,
            unfolds_links: false,
        }
    }

    pub(crate) fn under(self) -> super::embedded::Under {
        super::embedded::Under {
            menu_of: self.menu_of,
            arrives: self.arrives,
            at_the_right: self.at_the_right,
        }
    }

    pub(crate) fn at(self, block: usize, blocks: &[Block]) -> Self {
        let last = block + 1 == blocks.len();
        let before = || crate::message::words_in(&blocks[..block]);
        Self {
            newest: self.newest.filter(|_| last),
            comes: self.comes.map(|comes| comes.past(before())),
            ..self
        }
    }

    /// A piece of the message, which comes in its turn where the message comes word by word.
    pub(crate) fn in_turn(
        self,
        id: &str,
        piece: AnyElement,
        cx: &mut Context<Conversation>,
    ) -> AnyElement {
        let Some(comes) = self.comes else {
            return piece;
        };
        let place = div().id(format!("{id}-comes")).child(piece);
        let place = match comes {
            Comes::Turn(turn) => place.motion(crate::message::comes_at(turn)),
            Comes::Hidden => {
                let seen = cx.listener(|chat, _: &Bounds<Pixels>, _, cx| {
                    chat.first_post_in_sight(cx);
                });
                let sight = design::lies(format!("{id}-in-sight")).on_bounds(seen);
                place.relative().opacity(0.).child(sight)
            }
        };
        place.into_any_element()
    }

    pub(crate) fn written_out(self) -> Self {
        Self {
            newest: None,
            ..self
        }
    }

    pub(crate) fn among_words(self) -> Self {
        Self {
            at_the_right: false,
            ..self
        }
    }

    pub(crate) fn quoting(self, row: &'a MsgRow, drawn_as: &'a str) -> Self {
        Self {
            message_id: &row.message_id,
            drawn_as,
            author: Some(&row.author),
            holder: None,
            menu_of: self.menu_of,
            carded: None,
            arrives: false,
            pane: self.pane,
            newest: None,
            comes: None,
            written: row.edited_at.or(Some(row.time)),
            is_own: self.is_own,
            at_the_right: false,
            unfolds_links: self.unfolds_links,
        }
    }

    pub(crate) fn fence_at(&self, id: &str) -> (String, String) {
        let within = id.strip_prefix(self.drawn_as).unwrap_or(id);
        let block = format!("{}{within}", message_key(self.message_id));
        (block, self.place(id))
    }

    pub(crate) fn place(&self, id: &str) -> String {
        match self.pane {
            Pane::Thread(_) => format!("{id}-in-thread"),
            Pane::Timeline => id.to_owned(),
        }
    }
}

fn quoted(
    chat: &Conversation,
    key: &str,
    (row, blocks): (&MsgRow, &[Block]),
    whose: Whose<'_>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Vec<AnyElement> {
    let whose = whose.quoting(row, key);
    found_drawn(chat, key, blocks, whose, &Found::default(), cx, theme)
        .into_iter()
        .map(|drawn| drawn.piece)
        .collect()
}

pub(super) fn found_drawn(
    chat: &Conversation,
    key: &str,
    blocks: &[Block],
    whose: Whose<'_>,
    found: &Found,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Vec<Drawn> {
    let names = chat.names();
    let files = chat.files();
    let sites = |file: &conversations_contract::message::Attachment| files.holds_a_site(file);
    let depths = conversations_contract::list_depths(blocks);
    let chain = &chat.session.chain_id;
    let pieces = pieces(
        blocks,
        names,
        chain,
        &chat.stored,
        whose.author,
        &sites,
        whose.unfolds_links,
        files.shows.unwrap_or_default(),
        files.host_plays_videos,
    );
    let standing = standing(chat, key, blocks, whose, pieces).into_iter();
    standing
        .map(|stands| {
            let Standing {
                index,
                piece,
                whose,
                goes_on_a_list,
            } = stands;
            let (folds, part) = (piece.folds(), piece.part());
            let id = piece.id(key, index);
            let drawn = piece_view(chat, id.clone(), piece, whose, found, cx, theme);
            let piece = whose.in_turn(&id, nested(&id, depths[index], drawn), cx);
            let drawn = Drawn { folds, part, piece };
            full::set(chat, whose.is_own, goes_on_a_list, drawn)
        })
        .collect()
}

fn piece_view(
    chat: &Conversation,
    id: String,
    piece: Piece<'_>,
    whose: Whose<'_>,
    found: &Found,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> AnyElement {
    match piece {
        Piece::Conversation(block) => block_view(chat, id, block, found, whose, cx, theme),
        Piece::Gallery(files) => {
            let ladder = &chat.layout.ladder;
            crate::ui::attachment::line::view(chat, id, &files, whose, cx, theme, ladder)
        }
        Piece::Embed(link, _) => crate::ui::embedded::view(
            chat,
            id,
            link,
            whose.under(),
            cx,
            theme,
            &chat.layout.ladder,
        ),
        Piece::Remark(link) => {
            let said = match chat.message_at(&link) {
                Some(row) => quoted(
                    chat,
                    &format!("{id}{}", crate::quoting::QUOTED_SOURCE),
                    (row, &row.blocks),
                    whose,
                    cx,
                    theme,
                ),
                None => Vec::new(),
            };
            crate::ui::remark::view(chat, id, &link, said, whose, cx, theme)
        }
        Piece::Quoted(quote) => {
            let source = format!("{id}{}", crate::quoting::QUOTED_SOURCE);
            let body = match quote.shown() {
                Some(shown) => quoted(chat, &source, shown, whose, cx, theme),
                None => Vec::new(),
            };
            crate::quoting::card(chat, &id, &quote, body, whose, cx, theme)
        }
        Piece::Fenced(lang, text) => {
            let (block, place) = whose.fence_at(&id);
            let (block, place) = (&*block, &*place);
            if whose.newest.is_some() {
                return code_panel(chat, place, lang, text, cx, theme);
            }
            let fence = Fence {
                key: Key { block, place },
                lang,
                text,
                source: Source::Read,
                stance: full::stance(chat),
                written: whose.written,
                asks_its_reader: true,
                code: code_panel(chat, place, lang, text, cx, theme),
            };
            chat.fences.draw(fence, &chat.layout.ladder, theme, cx)
        }
        Piece::Markdown(block) => {
            let opens = opens(chat, whose.menu_of, cx, theme);
            let drawn = match (&block, chat.full_width) {
                (markdown::Block::Table(rows), true) => {
                    markdown::desktop::ruled_table(&id, rows, theme, &opens)
                }
                _ => markdown::desktop::block(&id, &block, theme, &opens, &mut markdown::as_code),
            };
            div().cursor_text().child(drawn).into_any_element()
        }
    }
}

fn code_panel(
    chat: &Conversation,
    key: &str,
    lang: &str,
    text: &str,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> AnyElement {
    if chat.full_width {
        return full::code(chat, key, (lang, text), cx, theme, &chat.layout.ladder);
    }
    let copy = crate::ui::snippet::copy(
        chat,
        format!("{key}-copy"),
        text,
        design::POINTER.secondary.size,
        cx,
        theme,
        &chat.layout.ladder,
    );
    markdown::desktop::code_with(key, lang, text, Some(copy.into_any_element()), theme)
}

fn edited_mark(message: &ChatMessage, theme: &Theme) -> Option<AnyElement> {
    message.edited.then(|| caption(words::EDITED, theme))
}

fn open_mark(message: &ChatMessage, theme: &Theme) -> Option<AnyElement> {
    (message.in_the_open).then(|| caption(words::EVERYONE_CAN_READ_THIS, theme))
}

fn caption(said: view::Words, theme: &Theme) -> AnyElement {
    div()
        .text_type(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(said)
        .into_any_element()
}

fn shown_from_its_thread(message: &ChatMessage, pane: Pane) -> bool {
    pane == Pane::Timeline && message.thread.is_some()
}

fn replies(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cells: &Cells,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Option<AnyElement> {
    let answering = answering_under(chat, pane, message.seq);
    let mark = crate::ui::answering::mark(&message.id, &answering, theme)
        .map(|mark| mark.text_type(design::text::SECONDARY));
    if let Some(thread) = ThreadButton::on(chat, message, pane) {
        let at = message.in_thread();
        let part = match shown_from_its_thread(message, pane) {
            true => "in-thread",
            false => "replies",
        };
        let id = format!("chat-message-{}-{part}", message.id);
        let active = cells.on(&Control::Replies(at));
        let press = acts(pane, message.seq, Control::Replies(at), cx);
        if thread.hides {
            let name = thread.name.clone();
            let hung = (message.seq, thread);
            let label = super::below::label(chat, hung, mark, theme, &chat.layout.ladder)
                .id(id.clone())
                .h(px(REPLIES_HEIGHT))
                .aria_label(name)
                .on_click(press)
                .consumes_click();
            let label = design::item(label, view::Role::Button, active);
            return Some(grid_cell(&id, true, label).w_full().into_any_element());
        }
        let button = replies_button(id.clone(), thread, chat.full_width, (theme, active), press);
        let line = div()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .pt(design::space::XXS)
            .child(cell(&id, true, button))
            .children(mark);
        return Some(line.into_any_element());
    }
    let separates = pane.root() == Some(message.seq) && !chat.flat();
    if !separates {
        return mark.map(|mark| {
            div()
                .flex()
                .pt(design::space::XXS)
                .child(mark)
                .into_any_element()
        });
    }
    let separator = div()
        .id(format!("chat-message-{}-reply-separator", message.id))
        .flex()
        .items_center()
        .gap(design::space::SM)
        .pt(design::space::XXS)
        .child(
            div()
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(words::replies(message.reply_count)),
        )
        .child(div().h(px(1.)).flex_1().bg(theme.border));
    Some(separator.into_any_element())
}

pub(super) fn header_badge(
    chat: &Conversation,
    pane: Pane,
    message: &ChatMessage,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let is_left_out = chat.full_width || chat.said_alone || chat.hangs(pane);
    let shown = !is_left_out && (!ladder.touch || message.agent);
    let label = message.badge.as_ref().filter(|_| shown)?;
    let (foreground, background) = match message.agent {
        true => (theme.highlight, theme.highlight_soft),
        false => (theme.muted, theme.surface_raised),
    };
    let badge = badge(
        format!("chat-message-{}-badge", message.id),
        label.clone(),
        ladder,
        foreground,
        background,
    );
    let wraps = ladder.touch && ladder.narrow;
    if wraps {
        return Some(badge.into_any_element());
    }
    let badge = badge.min_w(CUT_TO).flex_shrink(BADGE_YIELDS).truncate();
    let badge = badge.when(ladder.touch, |badge| {
        let height = design::rem(design::height::touch::BADGE);
        badge.block().line_height(height).text_center()
    });
    Some(badge.into_any_element())
}

fn header(
    chat: &Conversation,
    (message, face): (&ChatMessage, Option<AnyElement>),
    pane: Pane,
    cells: &Cells,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let name = Head::of(chat, pane, ladder).name;
    let stands = super::story::by_the_name(chat, message, name.size, (theme, ladder));
    let badge = header_badge(chat, pane, message, theme, ladder);
    let author = div()
        .id(format!("chat-message-{}-author", message.id))
        .when(badge.is_some(), |author| author.min_w(px(0.)).truncate())
        .text_type(name)
        .font_weight(view::FontWeight::MEDIUM)
        .child(message.author.clone());
    let author = match message.from.account() {
        Some(account) => {
            let open = acts(pane, message.seq, Control::Profile(account), cx);
            author
                .role(view::Role::Button)
                .aria_label(words::opens_the_card_of(&message.spoken))
                .on_click(open)
                .consumes_click()
        }
        None => author,
    };
    let mut header = div()
        .id(format!("chat-message-{}-header", message.id))
        .flex()
        .items_center()
        .gap(design::space::XXS)
        .children(face.map(|face| div().mr(design::space::XXS).child(face)))
        .child(author)
        .children(stands);
    if let Some(origin) = crate::origins::draw(message, pane, cx, theme, ladder) {
        header = header.child(match crate::origins::control(message) {
            Some(control) => {
                let origin = design::item(origin, view::Role::Link, cells.on(&control));
                grid_cell(&crate::origins::id(message), true, origin)
                    .min_w(px(0.))
                    .flex_shrink(ORIGIN_YIELDS)
                    .into_any_element()
            }
            None => origin.flex_shrink(ORIGIN_YIELDS).into_any_element(),
        });
    }
    let status = crate::statuses::draw(chat, message, pane, cx, theme, ladder);
    let status = status.map(|status| div().flex_1().min_w(CUT_TO).flex().child(status));
    let after = after_the_name(chat, message, pane, cells, cx, theme, ladder);
    let header = header.children(badge).children(after).children(status);
    (chat.accounts.once_named(header, [message.author.as_str()])).into_any_element()
}

fn after_the_name(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cells: &Cells,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let mut after = Vec::new();
    let name = Head::of(chat, pane, ladder).name;
    if let Some(time) = message.time {
        after.push(
            div()
                .id(format!("chat-message-{}-time", message.id))
                .text_type(design::text::SECONDARY)
                .map(|said| design::on_baseline(said, design::text::SECONDARY.size, name.size))
                .text_color(theme.muted)
                .whitespace_nowrap()
                .child(design::clock(time))
                .into_any_element(),
        );
    }
    if !full::is_own(chat, message) {
        after.extend(delivery(chat, message, cx, theme, ladder));
    }
    after.extend(lock(chat, message, pane, cells, cx, theme, ladder));
    let look = (theme, ladder);
    after.extend(accessory(
        chat,
        message,
        Slot::Byline,
        pane,
        cells,
        cx,
        look,
    ));
    let saved =
        (chat.is_saved(message.seq)).then(|| crate::saved::saved_mark(&message.id, theme, ladder));
    after.extend(saved.map(IntoElement::into_any_element));
    after
}

// Where the program itself shows the room its post is about: named once a run in the program's own
// room, on each line elsewhere.
fn program_door(chat: &Conversation, message: &ChatMessage, post: &SystemLine) -> Option<String> {
    let elsewhere = post.room != chat.room_id();
    let named = message.show_author || elsewhere;
    let link = named.then(|| crate::links::program_link(&chat.session.chain_id, post));
    link.flatten()
}

// A program's own post: what it says, quiet and mono, and its door.
fn program_post(
    chat: &Conversation,
    message: &ChatMessage,
    post: &SystemLine,
    cells: &Cells,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> AnyElement {
    let mut line = div()
        .id(format!("chat-message-{}-program", message.id))
        .flex()
        .items_center()
        .gap(design::space::SM)
        .text_type(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(design::mono(post.said.clone()));
    if let Some(link) = program_door(chat, message, post) {
        let address = link.clone();
        let active = cells.on(&Control::ProgramOpen(link.clone()));
        let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            chat.open_link(link.clone(), cx);
        });
        let theme = *theme;
        let id = format!("chat-message-{}-program-open", message.id);
        let open = div()
            .id(id.clone())
            .resource(address)
            .text_color(theme.accent)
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

fn reacts_with(reaction: &conversations_contract::Reaction) -> Control {
    Control::Reaction {
        emoji: reaction.emoji.clone(),
        add: !reaction.reacted_by_me,
    }
}

fn reactions(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cells: &Cells,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> AnyElement {
    let seq = message.seq;
    let reacts = chat.offered(pane, seq).react;
    let mut reactions = div()
        .id(format!("chat-message-{}-reactions", message.id))
        .flex()
        .flex_wrap()
        .gap(design::space::XXS);
    for reaction in &message.reactions {
        let control = reacts_with(reaction);
        let active = cells.on(&control);
        let id = format!("chat-message-{}-reaction-{}", message.id, reaction.emoji);
        let text = design::text::SECONDARY;
        let face = Face::Emoji {
            glyph: chat.custom.glyph(&reaction.emoji, text),
            emoji: &reaction.emoji,
            count: reaction.count,
            who: chat.who_chose(seq, &reaction.emoji, reaction.count),
        };
        let click = acts(pane, seq, control, cx);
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
    let picks = !chat.only_reads() & chat.opens_over();
    let add = picks.then(|| {
        let active = cells.on(&Control::AddReaction);
        let id = format!("chat-message-{}-reaction-add", message.id);
        let add = reaction_button(
            id.clone(),
            Face::Add,
            false,
            theme,
            reacts,
            active,
            acts(pane, seq, Control::AddReaction, cx),
        );
        cell(&id, reacts, add)
    });
    reactions.children(add).into_any_element()
}

fn block_view(
    chat: &Conversation,
    key: String,
    block: &Block,
    found: &Found,
    whose: Whose<'_>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> AnyElement {
    let id = ElementId::from(key.clone());
    match block {
        Block::Citations(citations) => {
            let rows = citations
                .iter()
                .enumerate()
                .map(|(number, citation)| {
                    let spans = crate::message::citation_spans(citation, number);
                    rich_line(
                        chat,
                        ElementId::from(format!("{key}-source-{}", citation.reference)),
                        &spans,
                        found,
                        whose,
                        cx,
                        theme,
                    )
                })
                .collect::<Vec<_>>();
            div()
                .id(id)
                .flex()
                .flex_col()
                .gap(design::space::XXS)
                .pt(design::space::SM)
                .border_t_1()
                .border_color(theme.border)
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(say!(sources))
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
            let summary = rich_line(chat, said_id, &said, found, whose, cx, theme);
            let folded = chat.opened(&key).then(|| {
                let folded_key = folded_key(&key);
                let whose = whose.among_words();
                let drawn = found_drawn(chat, &folded_key, blocks, whose, found, cx, theme);
                drawn.into_iter().map(|drawn| drawn.piece).collect()
            });
            let summary = summary.into_any_element();
            crate::ui::folded::view(key, label, summary, folded, cx, theme, &chat.layout.ladder)
        }
        Block::Divider => div()
            .id(id)
            .h(px(1.))
            .w_full()
            .bg(theme.border)
            .into_any_element(),
        Block::Code { lang, text } => {
            let lang = lang.as_deref().unwrap_or_default();
            let named = full::names_its_code(chat, lang).then(|| {
                div()
                    .text_type(design::text::SECONDARY)
                    .text_color(theme.muted)
                    .child(lang.to_owned())
            });
            div()
                .id(id)
                .flex()
                .flex_col()
                .cursor_text()
                .children(named)
                .child(code_panel(chat, &key, lang, text, cx, theme))
                .into_any_element()
        }
        Block::Quote(spans) => div()
            .border_l_2()
            .border_color(theme.border_strong)
            .pl(design::space::SM)
            .cursor_text()
            .text_color(theme.muted)
            .child(rich_line(chat, id, spans, found, whose, cx, theme))
            .into_any_element(),
        Block::Attachment(file) => crate::ui::attachment::view(
            chat,
            match chat.files().plays_video(file) {
                true => whose.place(&key),
                false => key,
            },
            file,
            whose.holder,
            Some(whose.pane),
            cx,
            theme,
            &chat.layout.ladder,
        ),
        Block::Notice(notice) => div()
            .id(format!("{key}-notice"))
            .flex()
            .gap(design::space::SM)
            .cursor_text()
            .text_type(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(
                div()
                    .flex_none()
                    .text_color(crate::message::notice_tone(notice.status, theme))
                    .child(words::NOTICE_MARK),
            )
            .child(
                rich_line(
                    chat,
                    id,
                    &crate::message::notice_spans(notice, &chat.session.chain_id),
                    found,
                    whose,
                    cx,
                    theme,
                )
                .flex_1()
                .min_w(px(0.)),
            )
            .into_any_element(),
        Block::Paragraph(spans) => match conversations_contract::list_item(spans) {
            Some((marker, item)) => div()
                .id(format!("{key}-item"))
                .cursor_text()
                .flex()
                .gap(design::space::SM)
                .child(
                    div()
                        .flex_none()
                        .min_w(LIST_MARKER)
                        .whitespace_nowrap()
                        .text_color(theme.muted)
                        .child(match marker {
                            conversations_contract::ListMarker::Bullet => "•".to_owned(),
                            conversations_contract::ListMarker::Ordered(number) => {
                                format!("{number}.")
                            }
                        }),
                )
                .child(
                    written_line(chat, id, &item, found, whose, cx, theme)
                        .flex_1()
                        .min_w(px(0.)),
                )
                .into_any_element(),
            None => written_line(chat, id, spans, found, whose, cx, theme)
                .cursor_text()
                .into_any_element(),
        },
    }
}

pub(crate) fn pending_delivery<'a>(
    chat: &'a Conversation,
    message: &ChatMessage,
) -> Option<std::cell::Ref<'a, crate::composer::Waiting>> {
    if !message.pending {
        return None;
    }
    chat.delivery_for(&message.id, message.thread)
}

pub(crate) fn in_flight(
    chat: &Conversation,
    message: &ChatMessage,
    theme: &Theme,
) -> Option<Stateful<view::Div>> {
    let post = pending_delivery(chat, message).filter(|_| !message.sealed)?;
    let is_held = chat.accessory_in(&message.id, Slot::Under).is_some();
    let is_seen = is_held || chat.waits_for_the_network(&post);
    let said = on_its_way(&post).filter(|_| !is_seen)?;
    let id = format!("delivery-{}-sending", message.id);
    Some(design::dots(id, said, theme))
}

pub(crate) fn on_its_way(post: &crate::composer::Waiting) -> Option<Words> {
    use crate::delivery::Stage;
    if post.counts_as_sent() {
        return None;
    }
    match &post.stage {
        Stage::Registered | Stage::Failed(_) | Stage::Lost => None,
        Stage::Uploading => Some(words::ATTACHING),
        Stage::Unknown(_) => Some(words::CHECKING),
        _ => Some(words::SENDING),
    }
}

pub(crate) fn in_gutter(
    chat: &Conversation,
    message: &ChatMessage,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if message.show_author | full::is_own(chat, message) {
        return None;
    }
    let mark = in_flight(chat, message, theme)?;
    Some(beside_the_first_line(mark, ladder))
}

pub(crate) fn beside_the_first_line(mark: impl IntoElement, ladder: &Ladder) -> AnyElement {
    let line = div().flex().items_center().text_type(ladder.body);
    line.child("\u{200b}").child(mark).into_any_element()
}

fn lock(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cells: &Cells,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let lock = proof::lock(chat, message)?;
    let mark = proof::mark(&lock, message, theme, ladder);
    let mark = match lock.opens {
        true => {
            let active = cells.on(&Control::Proof);
            let open = acts(pane, message.seq, Control::Proof, cx);
            let mark = mark.on_click(open).consumes_click();
            design::item(mark, view::Role::Button, active)
        }
        false => mark,
    };
    Some(cell(&proof::key(message), true, mark))
}

pub(crate) fn delivery(
    chat: &Conversation,
    message: &ChatMessage,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    use crate::delivery::{Control, Stage};
    if let Some(mark) = in_flight(chat, message, theme) {
        return Some(mark.into_any_element());
    }
    let post = pending_delivery(chat, message)?;
    let narrow = chat.layout.narrow();
    if let Some(said) = chat.says_what_it_waits_for(&post) {
        let waits = div()
            .id(format!("delivery-{}-waits", message.id))
            .role(view::Role::Label)
            .min_w_0()
            .when(!narrow, |waits| waits.truncate())
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(said);
        return Some(waits.into_any_element());
    }
    let (said, why, whole) = match &post.stage {
        Stage::Failed(why) => (words::NOT_SENT, why.as_str(), words::not_sent(why)),
        Stage::Lost => (
            words::NOT_CONFIRMED,
            words::NEVER_TWICE.said(),
            words::MAY_BE_SENT.to_owned(),
        ),
        _ => return None,
    };
    let button = |action: Control, label: String, name: &str| {
        let attempt = post.attempt();
        let id = format!("delivery-{}-{name}", message.id);
        let click = cx.listener(move |chat, _: &ClickEvent, _, cx| {
            chat.control_send(&attempt, action.clone(), cx)
        });
        design::button(id, label, ladder, theme, click).small()
    };
    let missing = post.files.iter().find(|file| file.failed().is_some());
    let again = match missing {
        Some(file) if file.can_go_again() => Some((
            Control::Replace(file.id),
            words::SEND_AGAIN.to_owned(),
            "retry",
        )),
        Some(file) if file.voice.is_some() => None,
        Some(file) => Some((
            Control::Replace(file.id),
            words::attach_again(&file.original),
            "attach",
        )),
        None => Some((Control::Retry, words::SEND_AGAIN.to_owned(), "retry")),
    };
    let again = again.map(|(action, label, name)| button(action, label, name));
    let discard = button(Control::Discard, words::DISCARD.to_owned(), "discard");
    let state = div()
        .id(format!("delivery-{}-failed", message.id))
        .role(view::Role::Label)
        .min_w_0()
        .flex()
        .when(narrow, |state| state.flex_wrap())
        .gap_x(design::space::XS)
        .text_type(ladder.secondary)
        .child(
            div()
                .flex_none()
                .whitespace_nowrap()
                .text_color(theme.danger)
                .child(said),
        )
        .child(
            div()
                .min_w_0()
                .when(!narrow, |why| why.truncate())
                .text_color(theme.muted)
                .child(why.to_owned()),
        );
    let state = crate::ui::accessory::hinted(state, whole, theme);
    let line = div()
        .min_w_0()
        .flex()
        .when(narrow, |line| line.flex_wrap().justify_end())
        .items_center()
        .gap(design::space::XS)
        .child(state)
        .children(again)
        .child(discard.kind(design::Kind::Quiet));
    Some(line.into_any_element())
}
