//! The room list's rows while they are read, as the SDK's shapes laid out as the rows that replace
//! them, on the desktop and the phone, and a room's place until how the reader would have it is read,
//! as the rows a host draws there before this view and after it.
use view::design::placeholder::{self, PAGE};
use view::design::{Ladder, Type};
use view::prelude::*;
use view::{Div, Stateful};

use crate::words;

// The room list's rows while the rooms are read, as a channel's row lays out
// (`sidebar.rs` `channel_button`): the lead column, then the name's bar, on the sidebar's ground.
pub(crate) fn sidebar_rooms(theme: &Theme) -> Stateful<Div> {
    let fill = theme.sidebar_raised;
    let body = Type::size(design::text::BODY);
    let shapes = div()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .children((0..PAGE).map(move |at| {
            div()
                .opacity(placeholder::faint(at, PAGE))
                .flex()
                .w_full()
                .items_center()
                .gap(design::space::XXS)
                .min_h(design::size::CONTROL)
                .px(design::space::XXS)
                .child(design::lead(placeholder::bar(fill).size(body.size)))
                .child(
                    placeholder::line(body, placeholder::title_at(at), fill)
                        .flex_1()
                        .min_w_0(),
                )
        }));
    placeholder::region("chat-sidebar-loading", words::LOADING_ROOMS, shapes)
}

pub(crate) fn phone_rooms(theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let rooms = design::coming("chat-rooms-loading", words::LOADING_ROOMS, ladder, theme);
    rooms.names(design::Lead::Icon, PAGE).build()
}

pub(crate) fn conversation(theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let said = words::LOADING_CHANNEL;
    let rows = design::coming("chat-conversation-loading", said, ladder, theme);
    rows.rows(design::Lead::Nothing, PAGE).build().flex_1()
}

pub(crate) fn room(theme: &Theme, ladder: &Ladder) -> Div {
    let to_be_named = div().h(ladder.body.line_h());
    let header = design::section(theme).child(design::section_bar(to_be_named, div()));
    let room = div().flex_1().min_w_0().h_full().flex().flex_col();
    room.child(header).child(conversation(theme, ladder))
}
