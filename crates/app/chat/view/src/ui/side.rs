//! Thread and channel-details panes: the thread beside the room is conversations-view's, drawn in an
//! embed under chat's header. Each pane beside the room slides in as it opens and out as it shuts
//! ([`open`], [`shut`]).

use view::motion::{Exit, Motion};
use view::prelude::*;
use view::{Div, Stateful, relative};

use crate::frame::out_of_sight;
use crate::members::{Line, Seatable};
use crate::ui::{Sides, button, empty_state};
use crate::ui::{dialogs, notices, room, sealing, widget};
use crate::words;
use crate::{ChannelInfo, Chat, Details, Press};
use chat_contract::Principal;
use view::design::{Ladder, Moved, SidePane};

pub(super) const DETAILS_CLOSE: &str = "chat-details-close";
pub(crate) const THREAD_PANE: &str = "chat-thread-pane";
const THREAD_FRAME: &str = "chat-thread-frame";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Beside {
    Details,
    Thread,
    Widget,
}

/// What stood beside each room and what came of it, so that a pane slides as it opens or shuts, never
/// as the room comes with it.
pub(crate) type Turns = design::Moves<Option<String>, Option<Beside>>;

impl Beside {
    pub(super) const EVERY: [Self; 3] = [Self::Details, Self::Widget, Self::Thread];

    /// Its place beside the room, and what slides in there.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Details => ("chat-details-place", "chat-details-slides"),
            Self::Thread => ("chat-thread-place", "chat-thread-slides"),
            Self::Widget => ("chat-widget-place", "chat-widget-slides"),
        }
    }

    /// The pane it is beside the room, where the view is wide enough to dock it.
    pub(super) fn docked(self, chat: &Chat, cx: &App) -> Option<SidePane> {
        let side = match self {
            Self::Details | Self::Widget => chat.layout.details_pane(),
            Self::Thread => chat.thread_pane(cx),
        };
        Some(side).filter(|&side| cx.measure(move |size| side.docks(size.width)))
    }

    /// How it goes to where it is, now that `now` stands beside the room. Of two panes that take turns
    /// neither slides: the place beside the room stays open.
    pub(super) fn goes(self, now: Option<Self>, turn: Option<&Moved<Option<Self>>>) -> Motion {
        match (now, turn.map(|turn| turn.from)) {
            (Some(now), Some(None)) if now == self => design::eases(design::ARRIVE),
            (None, Some(Some(was))) if was == self => design::eases(design::LEAVE),
            _ => design::stands(),
        }
    }

    pub(super) fn of(chat: &Chat, cx: &App) -> Option<Self> {
        let details = chat.details.is_some() && chat.room.is_some();
        let thread = chat.thread_beside(cx).is_some();
        match (details, thread, chat.widget_side_shown()) {
            (true, _, _) => Some(Self::Details),
            (false, true, _) => Some(Self::Thread),
            (false, false, true) => Some(Self::Widget),
            (false, false, false) => None,
        }
    }
}

impl Chat {
    /// Its reader shuts the pane beside the room, and the keys go to what opens it again, or from a
    /// thread to the room's composer.
    pub(super) fn shut(&mut self, beside: Beside, window: &mut Window, cx: &mut Context<Self>) {
        match beside {
            Beside::Details => {
                self.toggle_details(cx);
                window.focus(room::DETAILS);
            }
            Beside::Thread => {
                self.close_thread_beside(cx);
                self.write_at(None);
            }
            Beside::Widget => {
                self.toggle_widget_side(cx);
                window.focus(widget::SIDE_BUTTON);
            }
        }
        cx.notify();
    }
}

/// Where a pane stands beside the room, as wide open as shut. It is drawn either way: the app eases only
/// what it drew before, and turns back what is still on its way from where that is.
fn place(beside: Beside, side: SidePane) -> Stateful<Div> {
    let (place, _) = beside.names();
    side.pane(div().id(place).h_full())
}

/// What slides in the pane's place, and lies past the view's right edge while that is shut.
fn slides(beside: Beside, is_open: bool, goes: Motion, theme: &Theme) -> Stateful<Div> {
    let (_, slides) = beside.names();
    let past_the_edge = match is_open {
        true => 0.,
        false => 1.,
    };
    div()
        .id(slides)
        .relative()
        .left(relative(past_the_edge))
        .size_full()
        .bg(theme.background)
        .motion(goes)
}

/// The open pane in its place, in a row with the room: that gives way at once, so its words wrap once.
pub(super) fn open(
    beside: Beside,
    side: SidePane,
    goes: Motion,
    pane: Stateful<Div>,
    theme: &Theme,
) -> Stateful<Div> {
    let pane = match beside {
        Beside::Details | Beside::Widget => pane.motion(stays_as_it_leaves()),
        Beside::Thread => pane,
    };
    place(beside, side)
        .motion(design::stands())
        .child(slides(beside, true, goes, theme).child(pane))
}

/// The place of a pane that is shut, over the room, which has its whole width again at once. The pane
/// takes its edge along as it slides out, and no press: one would take the keys with it.
pub(super) fn shut(
    chat: &Chat,
    beside: Beside,
    side: SidePane,
    goes: Motion,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let left = match beside {
        Beside::Details | Beside::Widget => None,
        Beside::Thread => thread_left(chat, cx, theme, ladder),
    };
    let line = || div().w(px(1.)).h_full();
    let edge = line().absolute().top_0().left(px(-1.)).bg(theme.border);
    let no_press = div().absolute().inset_0().occlude();
    let slides = slides(beside, false, goes.clone(), theme)
        .child(edge)
        .children(left)
        .child(no_press);
    let place = place(beside, side).invisible().motion(goes);
    div()
        .absolute()
        .inset_0()
        .flex()
        .overflow_hidden()
        .child(side.rest(div()))
        .child(line().flex_none())
        .child(place.child(slides))
}

/// What a pane holds goes as its state does. The app draws it on for as long as its place slides out.
fn stays_as_it_leaves() -> Motion {
    Motion {
        exit: Some(Exit {
            timing: design::LEAVE,
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub fn thread(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let shown = chat.thread_beside(cx);
    let pane = thread_headed(chat, shown, cx, theme, ladder)
        .focusable()
        .tab_stop(false);
    match chat.room.as_ref().zip(shown) {
        Some((open, root)) => pane.child(room::frame(
            chat,
            THREAD_FRAME,
            &open.id,
            Some(root),
            cx,
            (theme, ladder),
        )),
        None => pane.child(empty_state(
            "chat-thread-empty",
            "messages-square",
            say!(no_thread_open),
            say!(choose_reply_from_room),
            ladder,
            theme,
        )),
    }
}

/// The thread that stood beside the room last, as it slides out. Its frame goes on past the edge, for
/// the thread that opens next.
fn thread_left(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let (id, root) = chat.frames.thread_stood.as_ref()?;
    let frame = chat.frame_hidden(THREAD_FRAME, id, Some(*root), cx)?;
    let pane = thread_headed(chat, Some(*root), cx, theme, ladder);
    Some(pane.child(frame.flex_1().min_h(px(0.)).w_full()))
}

fn thread_headed(
    chat: &Chat,
    shown: Option<u64>,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let docked = Beside::Thread.docked(chat, cx);
    let heading = super::heading_ladder(cx, ladder, move |width| {
        docked.map_or(width, |side| px(side.width(width)))
    });
    let ladder = &heading;
    let close =
        cx.listener(|chat, _: &ClickEvent, window, cx| chat.shut(Beside::Thread, window, cx));
    let offers = |root: &u64| chat.offers_huddle(Some(*root));
    let huddle = shown.filter(offers).map(|root| {
        let open = cx.listener(move |chat, _: &ClickEvent, _, cx| chat.open_huddle(Some(root), cx));
        let live = chat.huddle(Some(root));
        let is_live = live.is_some();
        let label = crate::huddles::label(live);
        let named = words::in_this_thread(&label);
        design::header_action(
            "chat-thread-huddle",
            "headphones",
            label,
            ladder,
            theme,
            open,
        )
        .named(named)
        .live(is_live)
    });
    div()
        .id(THREAD_PANE)
        .h_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .child(
            design::section(theme)
                .id("chat-thread-header")
                .child(design::section_bar(
                    div()
                        .id("chat-thread-title")
                        .text_type(ladder.body)
                        .font_weight(view::FontWeight::MEDIUM)
                        .role(Role::Heading)
                        .aria_level(2)
                        .child(words::THREAD),
                    div()
                        .flex()
                        .items_center()
                        .gap(design::space::SM)
                        .children(huddle)
                        .child(design::header_action(
                            "chat-thread-close",
                            "x",
                            say!(close_thread),
                            ladder,
                            theme,
                            close,
                        )),
                )),
        )
}

/// The thread that stood, kept over a room too narrow to have it beside, where it opens over all of it.
pub(super) fn thread_kept_over(chat: &Chat, cx: &mut Context<Chat>) -> Option<AnyElement> {
    let pane = chat.thread_kept(THREAD_PANE, cx)?;
    Some(out_of_sight(chat.thread_pane(cx).pane(pane)))
}

pub(super) fn details_title(chat: &Chat) -> &'static str {
    match chat_contract::is_direct(&chat.room_id()) {
        true => words::CONVERSATION_DETAILS.said(),
        false => words::CHANNEL_DETAILS.said(),
    }
}

/// The open channel's details: its name, archiving, and its members. A
/// dm seats its two peers for good: it lists them, with no way to add or
/// remove one.
pub fn details(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let pane = div()
        .id("chat-details-pane")
        .h_full()
        .flex()
        .flex_col()
        .bg(theme.background);
    if chat.is_unheld(&chat.room_id()) {
        return pane.child(unheld(chat, cx, theme, ladder));
    }
    let details = chat.details.as_ref().filter(|_| chat.room_info().is_some());
    let Some(seats) = details.and_then(|details| details.seats.as_ref()) else {
        return pane;
    };
    let (of_theme, of_ladder) = (*theme, *ladder);
    let line = cx.processor(move |chat: &mut Chat, index: usize, _, cx| {
        details_line(chat, index, cx, &of_theme, &of_ladder)
    });
    pane.child(
        list("chat-details-lines", seats.lines.clone(), line)
            .flex_1()
            .min_h(px(0.)),
    )
}

/// What the details say of a room the network does not hold: a direct room before its first message
/// has its two people already, and a link to nothing has nobody.
fn unheld(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> Div {
    let said = words::unheld(chat_contract::is_direct(&chat.room_id()));
    let people = chat.dm_pair().map(|pair| {
        let people = (1..).zip(pair);
        let rows: Vec<_> = people
            .map(|(index, principal)| member(chat, index, principal, false, cx, theme))
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .px(design::space::BLOCK)
            .pt(design::space::MD)
            .child(section(words::PEOPLE, theme))
            .children(rows)
    });
    let header = details_header(details_title(chat), cx, theme, ladder);
    div()
        .w_full()
        .flex()
        .flex_col()
        .child(design::section(theme).child(header))
        .child(
            div()
                .id("chat-details-unheld")
                .px(design::space::BLOCK)
                .pt(design::space::MD)
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(said),
        )
        .children(people)
}

fn details_line(
    chat: &Chat,
    index: usize,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let (Some(details), Some(info)) = (chat.details.as_ref(), chat.room_info()) else {
        return div().into_any_element();
    };
    let Some(seats) = &details.seats else {
        return div().into_any_element();
    };
    let dm = chat_contract::is_direct(&info.channel.id);
    if !notices::stand_still(chat, dm) {
        return match seats.line(index) {
            Line::Head => details_on_their_way(chat, cx, theme, ladder),
            _ => div().into_any_element(),
        };
    }
    let said = |said: String| {
        div()
            .id("chat-details-no-members")
            .text_type(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(said)
    };
    let under = match seats.line(index) {
        Line::Head => return details_head(chat, details, info, cx, theme, ladder),
        Line::Foot => {
            let foot = div()
                .w_full()
                .px(design::space::BLOCK)
                .pb(design::space::MD)
                .border_b_1()
                .border_color(theme.border);
            let leave = leave(chat, cx, theme, ladder);
            return foot
                .children(leave.map(|leave| div().pt(design::space::SM).child(leave)))
                .into_any_element();
        }
        Line::Member(principal) => {
            if !chat.names().listed(&principal) {
                return div().into_any_element();
            }
            let removable = !dm & chat.may_change_room();
            member(chat, index, principal, removable, cx, theme)
        }
        Line::More => design::reading("chat-details-more-members", words::READING_MEMBERS, theme),
        Line::Nobody => match (seats.failed(), seats.is_loading()) {
            (Some(refusal), _) => {
                return crate::members::unread(refusal, cx, theme, ladder);
            }
            (None, true) => {
                let id = "chat-details-no-members";
                let members = design::coming(id, words::READING_MEMBERS, ladder, theme);
                let members = members.names(design::Lead::Face, design::placeholder::PAGE);
                return members.build().into_any_element();
            }
            (None, false) => said(words::NO_MEMBERS.to_owned()),
        },
    };
    div()
        .w_full()
        .px(design::space::BLOCK)
        .pt(design::space::SM)
        .child(under)
        .into_any_element()
}

fn details_on_their_way(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let header = details_header(details_title(chat), cx, theme, ladder);
    let reading = design::coming(
        "chat-details-reading",
        words::READING_DETAILS,
        ladder,
        theme,
    );
    let reading = reading.facts(3);
    let reading = reading.names(design::Lead::Face, design::placeholder::PAGE);
    div()
        .w_full()
        .flex()
        .flex_col()
        .child(design::section(theme).child(header))
        .child(reading.build())
        .into_any_element()
}

fn details_head(
    chat: &Chat,
    details: &Details,
    info: &ChannelInfo,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let dm = chat_contract::is_direct(&info.channel.id);
    let title = details_title(chat);
    let head = div()
        .w_full()
        .flex()
        .flex_col()
        .child(design::section(theme).child(details_header(title, cx, theme, ladder)));
    let notices = chat.holds_account().then(|| {
        design::section(theme)
            .child(section(words::NOTIFICATIONS, theme))
            .child(notices::choices(
                chat,
                &info.channel.id,
                dm,
                cx,
                theme,
                ladder,
            ))
            .children(agents_section(chat, dm, cx, theme, ladder))
    });
    let over_members = div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .pt(design::space::MD);
    let changes = !dm & chat.may_change_room();
    let named = changes.then(|| {
        let named = name_section(chat, details, info.channel.archived, cx, theme, ladder);
        design::section(theme).children(named)
    });
    let adder =
        (!dm & chat.may_add_members()).then(|| member_adder(chat, details, cx, theme, ladder));
    let head = match dm {
        true => head
            .children(super::seal::readers(chat, cx, theme, ladder))
            .children(notices)
            .child(over_members.child(section(words::PEOPLE, theme))),
        false => head
            .children(crate::policies::room_row(chat, ladder, theme))
            .children(crate::ui::channel_meta::sections(chat, cx, theme, ladder))
            .children(notices)
            .children(seal_section(chat, cx, theme, ladder))
            .children(named)
            .child(
                over_members
                    .child(section(words::MEMBERS, theme))
                    .children(adder.into_iter().flatten()),
            ),
    };
    head.into_any_element()
}

fn seal_section(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let id = chat.room_id();
    let caption = |said: Words| {
        div()
            .text_type(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(said)
    };
    if chat.sealed(&id) {
        let sealed = design::section(theme)
            .child(section(words::SEALING, theme))
            .child(caption(words::SEALED_GROUP));
        return Some(sealed.into_any_element());
    }
    if !chat.sealable_group(&id) {
        return None;
    }
    let act = match sealing::asks(chat) {
        true => sealing::slide(chat, cx, theme, ladder).into_any_element(),
        false => {
            let ask = cx.listener(|chat, _: &ClickEvent, _window, cx| sealing::ask(chat, cx));
            let title = words::SEAL_CHANNEL;
            button("chat-details-seal", title, ladder, theme, ask).into_any_element()
        }
    };
    let offer = design::section(theme)
        .child(section(words::SEALING, theme))
        .child(caption(words::SEAL_CHANNEL_CAPTION))
        .child(div().pt(design::space::SM).child(act));
    Some(offer.into_any_element())
}

fn leave(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if !chat.joined_here() {
        return None;
    }
    let leave = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.join_room(false, cx)
    });
    let button = design::button(
        "chat-details-leave",
        words::LEAVE_CHANNEL,
        ladder,
        theme,
        leave,
    )
    .busy(chat.waits_for_its_seat(&chat.room_id()));
    Some(div().pt(design::space::SM).child(button).into_any_element())
}

fn agents_section(
    chat: &Chat,
    dm: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let agents = notices::agents(chat, dm, false, cx, theme, ladder);
    if agents.is_empty() {
        return Vec::new();
    }
    vec![
        section(words::AGENTS_NOTICES, theme).into_any_element(),
        div().flex().flex_col().children(agents).into_any_element(),
    ]
}

fn details_header(
    title: &'static str,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let close =
        cx.listener(|chat, _: &ClickEvent, window, cx| chat.shut(Beside::Details, window, cx));
    div()
        .id("chat-details-header")
        .flex()
        .items_center()
        .child(
            div()
                .id("chat-details-title")
                .flex_1()
                .text_type(ladder.body)
                .font_weight(view::FontWeight::MEDIUM)
                .role(Role::Heading)
                .aria_level(2)
                .child(title),
        )
        .child(
            design::header_action(
                DETAILS_CLOSE,
                "x",
                words::CLOSE.said(),
                ladder,
                theme,
                close,
            )
            .icon_only(),
        )
}

fn name_section(
    chat: &Chat,
    details: &Details,
    archived: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let rename = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.rename(cx)
    });
    let submit = cx.listener(|chat, _: &(), _window, cx| {
        cx.notify();
        chat.rename(cx)
    });
    let archive = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.set_archived(!archived, cx);
    });
    let archive_label = match archived {
        true => words::UNARCHIVE_CHANNEL,
        false => words::ARCHIVE_CHANNEL,
    };
    vec![
        section(words::NAME, theme).into_any_element(),
        field(
            "chat-details-name-input",
            &details.name_draft,
            crate::sentences::channel_name,
            theme,
        )
        .on_submit(submit)
        .into_any_element(),
        button(
            "chat-details-rename-button",
            words::RENAME,
            ladder,
            theme,
            rename,
        )
        .enabled(details.is_renamed())
        .busy(chat.is_on_its_way(Press::Rename))
        .into_any_element(),
        button(
            "chat-details-archive",
            archive_label,
            ladder,
            theme,
            archive,
        )
        .busy(chat.is_on_its_way(Press::Archive))
        .into_any_element(),
    ]
}

fn member_adder(
    chat: &Chat,
    details: &Details,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let add_member = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.add_member(cx);
    });
    let submit = cx.listener(|chat, _: &(), _window, cx| {
        cx.notify();
        chat.add_member(cx);
    });
    let input = field(
        "chat-details-member-input",
        &details.member_draft,
        words::NAME_OR_NUMBER,
        theme,
    )
    .placeholder(words::NAME_OR_NUMBER)
    .on_submit(submit);
    let found = (details.adding()).map(|_| found_people(chat, details, cx, theme, ladder));
    let add = button(
        "chat-details-add-member",
        say!(add_member),
        ladder,
        theme,
        add_member,
    )
    .enabled(chat.typed_member().is_some())
    .busy(chat.is_on_its_way(Press::Member));
    std::iter::once(input.into_any_element())
        .chain(found.into_iter().flatten())
        .chain([add.into_any_element()])
        .collect()
}

/// Whom the typed text finds, a press seating one, and what is said when there is nobody to seat.
fn found_people(
    chat: &Chat,
    details: &Details,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let Seatable { accounts, nobody } = chat.seatable(details);
    let is_on_its_way = chat.is_on_its_way(Press::Member);
    let mut offers = Vec::new();
    for account in accounts {
        let pick = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.seat_member(Principal::Account(account), cx);
        });
        let name = chat.names().spoken(&Principal::Account(account));
        let id = format!("chat-details-person-{account}");
        let offer = design::button(id, name, ladder, theme, pick).enabled(!is_on_its_way);
        offers.push(offer.into_any_element());
    }
    let offered = (!offers.is_empty()).then(|| {
        div()
            .id("chat-details-people")
            .max_h(px(dialogs::OFFERS_TALLEST))
            .overflow_y_scroll()
            .flex()
            .flex_wrap()
            .gap(design::space::XXS)
            .children(offers)
            .into_any_element()
    });
    let nobody = nobody.map(|said| {
        div()
            .id("chat-details-nobody")
            .text_type(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(said)
            .into_any_element()
    });
    let more = dialogs::more_people(chat, Sides::Kept, cx, theme, ladder);
    offered.into_iter().chain(nobody).chain(more).collect()
}

fn section(name: Words, theme: &Theme) -> impl IntoElement {
    design::row_title(name, &design::POINTER, theme)
}

fn field(id: &'static str, value: &TextField, label: Words, theme: &Theme) -> Input {
    design::field_box(Input::new(id, value, label), &design::POINTER, theme)
}

fn member(
    chat: &Chat,
    index: usize,
    principal: Principal,
    removable: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> Stateful<Div> {
    let names = chat.names();
    let spoken = names.spoken(&principal);
    let label = div()
        .id(format!(
            "chat-details-member-name-{}",
            mention_view::roster::mention_token(&principal)
        ))
        .child(names.member(&principal));
    let label = match &principal {
        Principal::Account(account) => {
            let account = account.to_string();
            let address = chat.pressed_link(account.clone());
            let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
                chat.open_link(account.clone(), cx);
            });
            label
                .when_some(address, |label, address| label.resource(address))
                .role(Role::Link)
                .aria_label(words::profile_of(&spoken))
                .focusable()
                .hover(|name| name.text_decoration_1())
                .on_click(open)
        }
        Principal::Root => label,
    };
    let name = say!(remove_spoken, spoken);
    let is_going = chat.is_leaving(&principal);
    let remove = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.unseat_member(principal.clone(), cx);
    });
    let remove = div()
        .id(ElementId::named_usize("chat-details-remove", index))
        .px(design::space::SM)
        .py(design::space::XXS)
        .bg(theme.surface)
        .hover(|s| s.bg(theme.surface_raised))
        .role(Role::Button)
        .aria_label(name)
        .focusable()
        .child(say!(remove))
        .on_click(remove)
        .when(is_going, |remove| {
            design::spinner_after(remove.aria_busy(true), theme)
        });
    design::table_row(
        ElementId::named_usize("chat-details-member", index),
        &design::POINTER,
        theme,
    )
    .child(design::cell(design::Column::Share(1.), label))
    .when(removable, |row| row.child(remove))
}
